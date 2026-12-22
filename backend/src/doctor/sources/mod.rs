//! Pluggable read-only `NetworkSource` providers for Port Doctor.
//!
//! Unifies external network censuses behind one trait:
//!   * UniFi controller (existing `~/.config/port-doctor/unifi.env`)
//!   * Tailscale LocalAPI (`/run/tailscale/tailscaled.sock`, zero config)
//!   * Pi-hole / AdGuard Home (optional `~/.config/port-doctor/sources.json`)
//!   * OpenWrt / OPNsense / MikroTik (optional `~/.config/port-doctor/sources.json`)
//!
//! All HTTP providers enforce private IPv4 literals only, zero proxies, zero
//! redirects, strict credential permissions, and bounded timeouts.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::config::home_dir;
use crate::netlink::scannable_v4;
use crate::unix_http;
use crate::util::{clean_display, read_private_file};

use super::unifi::{self, Census, UnifiClient, UnifiNetwork};

const MAX_RESPONSE: usize = 2 * 1024 * 1024;
const MAX_CLIENTS: usize = 512;

/// Shared monotonic deadline carried across every HTTP step of a provider so
/// multi-step sources (Pi-hole, OpenWrt, OPNsense) never exceed their budget.
struct BudgetDeadline(Instant);

impl BudgetDeadline {
    fn new(budget: Duration) -> Self {
        Self(Instant::now() + budget)
    }

    fn step(&self, max_step: Duration) -> Option<Duration> {
        let rem = self.0.saturating_duration_since(Instant::now());
        (rem >= Duration::from_millis(50)).then(|| rem.min(max_step))
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub id: String,
    pub name: String,
    pub configured: bool,
    pub endpoint: String,
    pub clients: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SourceClient {
    pub ip: String,
    pub mac: String,
    pub name: String,
    pub network: String,
    pub vlan: Option<u16>,
    pub source: &'static str,
}

#[derive(Clone, Debug)]
pub struct SourceCensus {
    pub status: SourceStatus,
    pub clients: Vec<SourceClient>,
    pub networks: Vec<UnifiNetwork>,
    pub unifi_raw: Option<Census>,
}

pub trait NetworkSource: Sync {
    fn id(&self) -> &'static str;
    fn collect(&self, budget: Duration) -> SourceCensus;
}

/// Optional JSON config for non-UniFi sources (`~/.config/port-doctor/sources.json`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourcesFile {
    #[serde(default)]
    pihole: Option<HttpSourceConfig>,
    #[serde(default)]
    adguard: Option<HttpSourceConfig>,
    #[serde(default)]
    router: Option<RouterSourceConfig>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HttpSourceConfig {
    host: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    https: bool,
    #[serde(default = "default_true")]
    verify_tls: bool,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RouterSourceConfig {
    kind: String, // "openwrt" | "opnsense" | "mikrotik"
    host: String,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default = "default_true")]
    https: bool,
    #[serde(default = "default_true")]
    verify_tls: bool,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    token: String,
}

fn default_true() -> bool {
    true
}

pub fn sources_config_path() -> PathBuf {
    if let Ok(override_path) = std::env::var("PORT_DOCTOR_SOURCES_CONFIG")
        && !override_path.is_empty()
    {
        return PathBuf::from(override_path);
    }
    home_dir().join(".config/port-doctor/sources.json")
}

fn load_sources_file_from(path: &std::path::Path) -> (SourcesFile, Option<String>) {
    let text = match read_private_file(path, 64 * 1024, true) {
        Ok(Some(t)) => t,
        Ok(None) => return (SourcesFile::default(), None),
        Err(err) => return (SourcesFile::default(), Some(err)),
    };
    match serde_json::from_str::<SourcesFile>(&text) {
        Ok(cfg) => (cfg, None),
        Err(e) => (
            SourcesFile::default(),
            Some(format!("{}: invalid JSON ({e})", path.display())),
        ),
    }
}

fn load_sources_file() -> (SourcesFile, Option<String>) {
    load_sources_file_from(&sources_config_path())
}

fn read_bounded_json(label: &str, resp: ureq::http::Response<ureq::Body>) -> Result<Value, String> {
    let mut buf = Vec::new();
    resp.into_body()
        .into_reader()
        .take((MAX_RESPONSE + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| format!("{label} response read failed"))?;
    if buf.len() > MAX_RESPONSE {
        return Err(format!("{label} response exceeded {MAX_RESPONSE} byte limit"));
    }
    serde_json::from_slice::<Value>(&buf).map_err(|_| format!("{label} response unreadable"))
}

fn fetch_private_json_headers(
    label: &str,
    url: &str,
    verify_tls: bool,
    timeout: Duration,
    headers: &[(&str, &str)],
) -> Result<Value, String> {
    let agent = build_http_agent(verify_tls, timeout);
    let mut req = agent.get(url);
    for (hdr_name, hdr_val) in headers {
        req = req.header(*hdr_name, *hdr_val);
    }
    let resp = req.call().map_err(|err| match err {
        ureq::Error::StatusCode(code) => format!("{label} HTTP {code}"),
        _ => format!("{label} connection failed"),
    })?;
    read_bounded_json(label, resp)
}

fn post_private_json(
    label: &str,
    url: &str,
    verify_tls: bool,
    timeout: Duration,
    body: &Value,
    headers: &[(&str, &str)],
) -> Result<Value, String> {
    let payload = serde_json::to_vec(body).map_err(|_| format!("{label} request encode failed"))?;
    let agent = build_http_agent(verify_tls, timeout);
    let mut req = agent.post(url).content_type("application/json");
    for (hdr_name, hdr_val) in headers {
        req = req.header(*hdr_name, *hdr_val);
    }
    let resp = req.send(payload.as_slice()).map_err(|err| match err {
        ureq::Error::StatusCode(code) => format!("{label} HTTP {code}"),
        _ => format!("{label} connection failed"),
    })?;
    read_bounded_json(label, resp)
}

fn delete_private_best_effort(
    url: &str,
    verify_tls: bool,
    timeout: Duration,
    headers: &[(&str, &str)],
) {
    let agent = build_http_agent(verify_tls, timeout);
    let mut req = agent.delete(url);
    for (hdr_name, hdr_val) in headers {
        req = req.header(*hdr_name, *hdr_val);
    }
    let _ = req.call();
}

fn valid_private_host(raw: &str) -> Option<String> {
    let addr: Ipv4Addr = raw.trim().parse().ok()?;
    if addr.is_loopback() || addr.is_link_local() || addr.is_unspecified() {
        return None;
    }
    scannable_v4(addr).then(|| addr.to_string())
}

fn build_http_agent(verify_tls: bool, timeout: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .disable_verification(!verify_tls)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(timeout))
        .http_status_as_error(true)
        .build()
        .into()
}

fn basic_auth_header(user: &str, pass: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let input = format!("{user}:{pass}");
    let bytes = input.as_bytes();
    let mut out = String::from("Basic ");
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if i + 1 < bytes.len() {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if i + 2 < bytes.len() {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
        i += 3;
    }
    out
}

// ------------------------------------------------------------------ UniFi

struct UnifiSource;

impl NetworkSource for UnifiSource {
    fn id(&self) -> &'static str {
        "unifi"
    }

    fn collect(&self, budget: Duration) -> SourceCensus {
        let census = unifi::controller_census(budget);
        let clients: Vec<SourceClient> = census
            .clients
            .iter()
            .map(|c: &UnifiClient| SourceClient {
                ip: c.ip.clone(),
                mac: c.mac.clone(),
                name: c.name.clone(),
                network: c.network.clone(),
                vlan: c.vlan,
                source: "unifi",
            })
            .collect();
        let status = SourceStatus {
            id: "unifi".into(),
            name: "UniFi Controller".into(),
            configured: census.configured,
            endpoint: census.host.clone(),
            clients: clients.len(),
            error: census.error.clone(),
        };
        let networks = census.networks.clone();
        SourceCensus {
            status,
            clients,
            networks,
            unifi_raw: Some(census),
        }
    }
}

// ------------------------------------------------------------------ Tailscale

struct TailscaleSource {
    socket_path: PathBuf,
}

impl TailscaleSource {
    fn default_local() -> Self {
        let path = std::env::var("CACHY_PORTS_TAILSCALE_SOCK")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/run/tailscale/tailscaled.sock"));
        Self { socket_path: path }
    }
}

impl NetworkSource for TailscaleSource {
    fn id(&self) -> &'static str {
        "tailscale"
    }

    fn collect(&self, budget: Duration) -> SourceCensus {
        if !self.socket_path.exists() {
            return SourceCensus {
                status: SourceStatus {
                    id: "tailscale".into(),
                    name: "Tailscale".into(),
                    configured: false,
                    endpoint: String::new(),
                    clients: 0,
                    error: None,
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            };
        }

        let resp = match unix_http::request(
            &self.socket_path,
            "GET",
            "/localapi/v0/status",
            "local-tailscaled.sock",
            budget.min(Duration::from_secs(2)),
            MAX_RESPONSE,
        ) {
            Ok(r) if (200..300).contains(&r.status) => r,
            Ok(r) => {
                return SourceCensus {
                    status: SourceStatus {
                        id: "tailscale".into(),
                        name: "Tailscale".into(),
                        configured: true,
                        endpoint: self.socket_path.display().to_string(),
                        clients: 0,
                        error: Some(format!("Tailscale LocalAPI HTTP {}", r.status)),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                };
            }
            Err(e) => {
                return SourceCensus {
                    status: SourceStatus {
                        id: "tailscale".into(),
                        name: "Tailscale".into(),
                        configured: true,
                        endpoint: self.socket_path.display().to_string(),
                        clients: 0,
                        error: Some(format!("Tailscale socket unreadable: {e}")),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                };
            }
        };

        let Ok(json) = serde_json::from_slice::<Value>(&resp.body) else {
            return SourceCensus {
                status: SourceStatus {
                    id: "tailscale".into(),
                    name: "Tailscale".into(),
                    configured: true,
                    endpoint: self.socket_path.display().to_string(),
                    clients: 0,
                    error: Some("Tailscale status JSON unreadable".into()),
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            };
        };

        let mut clients = Vec::new();
        let mut seen = BTreeSet::new();
        if let Some(peers) = json.get("Peer").and_then(Value::as_object) {
            for peer in peers.values().take(MAX_CLIENTS) {
                let online = peer.get("Online").and_then(Value::as_bool).unwrap_or(false);
                if !online {
                    continue;
                }
                let ip = peer
                    .get("TailscaleIPs")
                    .and_then(Value::as_array)
                    .and_then(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .find(|s| s.parse::<Ipv4Addr>().is_ok_and(scannable_v4))
                    });
                let Some(ip_str) = ip else {
                    continue;
                };
                if !seen.insert(ip_str.to_string()) {
                    continue;
                }
                let dns_name = peer
                    .get("DNSName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim_end_matches('.');
                let host_name = peer
                    .get("HostName")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let raw_name = if !host_name.is_empty() {
                    host_name
                } else {
                    dns_name.split('.').next().unwrap_or("")
                };
                clients.push(SourceClient {
                    ip: ip_str.to_string(),
                    mac: String::new(),
                    name: clean_display(raw_name, 63),
                    network: "Tailscale".into(),
                    vlan: None,
                    source: "tailscale",
                });
            }
        }

        SourceCensus {
            status: SourceStatus {
                id: "tailscale".into(),
                name: "Tailscale".into(),
                configured: true,
                endpoint: self.socket_path.display().to_string(),
                clients: clients.len(),
                error: None,
            },
            clients,
            networks: Vec::new(),
            unifi_raw: None,
        }
    }
}

// ------------------------------------------------------------------ Pi-hole / AdGuard

struct DnsApplianceSource {
    kind: &'static str, // "pihole" | "adguard"
    cfg: Option<HttpSourceConfig>,
}

fn parse_dns_appliance_leases(kind: &'static str, json: &Value) -> Vec<SourceClient> {
    let mut clients = Vec::new();
    let mut seen = BTreeSet::new();
    for field in ["leases", "static_leases"] {
        let Some(arr) = json.get(field).and_then(Value::as_array) else {
            continue;
        };
        for entry in arr {
            if clients.len() >= MAX_CLIENTS {
                break;
            }
            let ip = entry.get("ip").and_then(Value::as_str).unwrap_or("");
            if valid_private_host(ip).is_none() || !seen.insert(ip.to_string()) {
                continue;
            }
            let mac = entry
                .get("hwaddr")
                .or_else(|| entry.get("mac"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let name = entry
                .get("name")
                .or_else(|| entry.get("hostname"))
                .and_then(Value::as_str)
                .unwrap_or("");
            clients.push(SourceClient {
                ip: ip.to_string(),
                mac: clean_display(&mac, 17),
                name: clean_display(name, 63),
                network: String::new(),
                vlan: None,
                source: kind,
            });
        }
    }
    clients
}

/// Pi-hole v6 session-based API flow:
///   1. When a password or application password is configured (`apiKey` or `password`),
///      exchange it via `POST /api/auth` for a live session ID (`X-FTL-SID`).
///   2. Fetch `GET /api/dhcp/leases` with `X-FTL-SID` (and `X-FTL-CSRF` when returned).
///   3. Log out via best-effort `DELETE /api/auth` so periodic scans never exhaust
///      Pi-hole's concurrent session limit.
fn collect_pihole_at(
    base_url: &str,
    cfg: &HttpSourceConfig,
    budget: Duration,
) -> Result<Vec<SourceClient>, String> {
    let deadline = BudgetDeadline::new(budget);
    let secret = if !cfg.api_key.is_empty() {
        cfg.api_key.as_str()
    } else {
        cfg.password.as_str()
    };

    let auth_url = format!("{base_url}/api/auth");
    let leases_url = format!("{base_url}/api/dhcp/leases");

    let json = if !secret.is_empty() {
        let t_auth = deadline
            .step(Duration::from_secs(2))
            .ok_or_else(|| "Pi-hole timed out".to_string())?;
        let auth_resp = post_private_json(
            "Pi-hole",
            &auth_url,
            cfg.verify_tls,
            t_auth,
            &json!({ "password": secret }),
            &[],
        )?;
        let session = auth_resp.get("session");
        let valid = session
            .and_then(|s| s.get("valid"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let sid = session
            .and_then(|s| s.get("sid"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Pi-hole authentication failed".to_string())?;
        if !valid {
            return Err("Pi-hole authentication failed".to_string());
        }
        let csrf = session
            .and_then(|s| s.get("csrf"))
            .and_then(Value::as_str)
            .unwrap_or("");

        let mut headers = vec![("X-FTL-SID", sid)];
        if !csrf.is_empty() {
            headers.push(("X-FTL-CSRF", csrf));
        }
        let leases_res = match deadline.step(Duration::from_secs(2)) {
            Some(t_leases) => fetch_private_json_headers(
                "Pi-hole",
                &leases_url,
                cfg.verify_tls,
                t_leases,
                &headers,
            ),
            None => Err("Pi-hole timed out".to_string()),
        };
        if let Some(t_logout) = deadline.step(Duration::from_millis(500)) {
            delete_private_best_effort(
                &auth_url,
                cfg.verify_tls,
                t_logout,
                &[("X-FTL-SID", sid)],
            );
        }
        leases_res?
    } else {
        let t_leases = deadline
            .step(Duration::from_secs(2))
            .ok_or_else(|| "Pi-hole timed out".to_string())?;
        fetch_private_json_headers("Pi-hole", &leases_url, cfg.verify_tls, t_leases, &[])?
    };

    Ok(parse_dns_appliance_leases("pihole", &json))
}

fn collect_adguard_at(
    base_url: &str,
    cfg: &HttpSourceConfig,
    budget: Duration,
) -> Result<Vec<SourceClient>, String> {
    let url = format!("{base_url}/control/dhcp/status");
    let basic = (!cfg.username.is_empty()).then(|| basic_auth_header(&cfg.username, &cfg.password));
    let headers: Vec<(&str, &str)> = basic
        .as_deref()
        .map(|b| vec![("Authorization", b)])
        .unwrap_or_default();
    let json = fetch_private_json_headers(
        "AdGuard Home",
        &url,
        cfg.verify_tls,
        budget.min(Duration::from_secs(2)),
        &headers,
    )?;
    Ok(parse_dns_appliance_leases("adguard", &json))
}

impl NetworkSource for DnsApplianceSource {
    fn id(&self) -> &'static str {
        self.kind
    }

    fn collect(&self, budget: Duration) -> SourceCensus {
        let label = if self.kind == "pihole" {
            "Pi-hole"
        } else {
            "AdGuard Home"
        };
        let Some(cfg) = &self.cfg else {
            return SourceCensus {
                status: SourceStatus {
                    id: self.kind.into(),
                    name: label.into(),
                    configured: false,
                    endpoint: String::new(),
                    clients: 0,
                    error: None,
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            };
        };

        let Some(host) = valid_private_host(&cfg.host) else {
            return SourceCensus {
                status: SourceStatus {
                    id: self.kind.into(),
                    name: label.into(),
                    configured: true,
                    endpoint: String::new(),
                    clients: 0,
                    error: Some(format!("{label} host must be a private IPv4 literal")),
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            };
        };

        let scheme = if cfg.https { "https" } else { "http" };
        let port = cfg.port.unwrap_or(if cfg.https { 443 } else { 80 });
        let base_url = format!("{scheme}://{host}:{port}");
        let res = if self.kind == "pihole" {
            collect_pihole_at(&base_url, cfg, budget)
        } else {
            collect_adguard_at(&base_url, cfg, budget)
        };

        match res {
            Ok(clients) => SourceCensus {
                status: SourceStatus {
                    id: self.kind.into(),
                    name: label.into(),
                    configured: true,
                    endpoint: host,
                    clients: clients.len(),
                    error: None,
                },
                clients,
                networks: Vec::new(),
                unifi_raw: None,
            },
            Err(err_msg) => SourceCensus {
                status: SourceStatus {
                    id: self.kind.into(),
                    name: label.into(),
                    configured: true,
                    endpoint: host,
                    clients: 0,
                    error: Some(err_msg),
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            },
        }
    }
}

// ------------------------------------------------------------------ Router (OpenWrt / OPNsense / MikroTik)

const OPENWRT_NULL_SESSION: &str = "00000000000000000000000000000000";

/// OpenWrt `ubus` HTTP JSON-RPC flow (`POST /ubus`):
///   1. Obtain a session ID via `session.login` (unless an explicit `token` SID is provided).
///   2. Invoke `luci-rpc.getDHCPLeases` and parse `result[1].dhcp_leases`.
///   3. Destroy the temporary session via best-effort `session.destroy`.
fn collect_openwrt_at(
    base_url: &str,
    cfg: &RouterSourceConfig,
    budget: Duration,
) -> Result<Vec<SourceClient>, String> {
    let deadline = BudgetDeadline::new(budget);
    let ubus_url = format!("{base_url}/ubus");

    let (sid, created_session) = if !cfg.token.is_empty() {
        (cfg.token.clone(), false)
    } else if !cfg.username.is_empty() || !cfg.password.is_empty() {
        let user = if cfg.username.is_empty() {
            "root"
        } else {
            cfg.username.as_str()
        };
        let login_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "call",
            "params": [
                OPENWRT_NULL_SESSION,
                "session",
                "login",
                {
                    "username": user,
                    "password": cfg.password,
                    "timeout": 30
                }
            ]
        });
        let t_login = deadline
            .step(Duration::from_secs(2))
            .ok_or_else(|| "OpenWrt timed out".to_string())?;
        let login_resp =
            post_private_json("OpenWrt", &ubus_url, cfg.verify_tls, t_login, &login_body, &[])?;
        if login_resp.get("error").is_some() {
            return Err("OpenWrt login failed".into());
        }
        let result = login_resp
            .get("result")
            .and_then(Value::as_array)
            .ok_or_else(|| "OpenWrt login response unreadable".to_string())?;
        let status = result.first().and_then(Value::as_i64).unwrap_or(-1);
        if status != 0 {
            return Err(format!("OpenWrt login failed (ubus code {status})"));
        }
        let session_id = result
            .get(1)
            .and_then(|v| v.get("ubus_rpc_session"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "OpenWrt login did not return a session ID".to_string())?;
        (session_id.to_string(), true)
    } else {
        return Err("OpenWrt requires username/password or session token".into());
    };

    let leases_body = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "call",
        "params": [&sid, "luci-rpc", "getDHCPLeases", {}]
    });
    let leases_res = match deadline.step(Duration::from_secs(2)) {
        Some(t_leases) => {
            post_private_json("OpenWrt", &ubus_url, cfg.verify_tls, t_leases, &leases_body, &[])
        }
        None => Err("OpenWrt timed out".to_string()),
    };

    if created_session
        && let Some(t_destroy) = deadline.step(Duration::from_millis(500))
    {
        let destroy_body = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "call",
            "params": [&sid, "session", "destroy", {}]
        });
        let _ = post_private_json(
            "OpenWrt",
            &ubus_url,
            cfg.verify_tls,
            t_destroy,
            &destroy_body,
            &[],
        );
    }

    let leases_resp = leases_res?;
    if leases_resp.get("error").is_some() {
        return Err("OpenWrt ubus RPC error".into());
    }
    let result = leases_resp
        .get("result")
        .and_then(Value::as_array)
        .ok_or_else(|| "OpenWrt DHCP leases response unreadable".to_string())?;
    let code = result.first().and_then(Value::as_i64).unwrap_or(-1);
    if code != 0 {
        return Err(format!(
            "OpenWrt luci-rpc.getDHCPLeases failed (ubus code {code})"
        ));
    }
    let payload = result
        .get(1)
        .and_then(Value::as_object)
        .ok_or_else(|| "OpenWrt DHCP leases payload unreadable".to_string())?;
    let leases = payload
        .get("dhcp_leases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut clients = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in leases.iter().take(MAX_CLIENTS) {
        let ip = entry
            .get("ipaddr")
            .or_else(|| entry.get("ip"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if valid_private_host(ip).is_none() || !seen.insert(ip.to_string()) {
            continue;
        }
        let mac = entry
            .get("macaddr")
            .or_else(|| entry.get("mac"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = entry
            .get("hostname")
            .or_else(|| entry.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        clients.push(SourceClient {
            ip: ip.to_string(),
            mac: clean_display(&mac, 17),
            name: clean_display(name, 63),
            network: String::new(),
            vlan: None,
            source: "router",
        });
    }
    Ok(clients)
}

fn parse_router_client_list(json: &Value) -> Vec<SourceClient> {
    let arr = json
        .as_array()
        .or_else(|| json.get("rows").and_then(Value::as_array))
        .cloned()
        .unwrap_or_default();
    let mut clients = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in arr.iter().take(MAX_CLIENTS) {
        let ip = entry
            .get("ip")
            .or_else(|| entry.get("address"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if valid_private_host(ip).is_none() || !seen.insert(ip.to_string()) {
            continue;
        }
        let mac = entry
            .get("mac")
            .or_else(|| entry.get("mac-address"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = entry
            .get("hostname")
            .or_else(|| entry.get("host-name"))
            .or_else(|| entry.get("comment"))
            .and_then(Value::as_str)
            .unwrap_or("");
        clients.push(SourceClient {
            ip: ip.to_string(),
            mac: clean_display(&mac, 17),
            name: clean_display(name, 63),
            network: String::new(),
            vlan: None,
            source: "router",
        });
    }
    clients
}

fn router_auth_header(cfg: &RouterSourceConfig) -> Option<String> {
    if !cfg.token.is_empty() {
        Some(format!("Bearer {}", cfg.token))
    } else if !cfg.username.is_empty() {
        Some(basic_auth_header(&cfg.username, &cfg.password))
    } else {
        None
    }
}

/// OPNsense 25.7+ exposes `/api/diagnostics/interface/get_arp` under the
/// `Diagnostics: ARP Table` ACL; fall back to legacy `getArp` on 404/403.
fn collect_opnsense_at(
    base_url: &str,
    cfg: &RouterSourceConfig,
    budget: Duration,
) -> Result<Vec<SourceClient>, String> {
    let deadline = BudgetDeadline::new(budget);
    let auth_val = router_auth_header(cfg);
    let headers: Vec<(&str, &str)> = auth_val
        .as_deref()
        .map(|v| vec![("Authorization", v)])
        .unwrap_or_default();

    let primary = format!("{base_url}/api/diagnostics/interface/get_arp");
    let t1 = deadline
        .step(Duration::from_secs(2))
        .ok_or_else(|| "OPNsense timed out".to_string())?;
    let json = match fetch_private_json_headers("OPNsense", &primary, cfg.verify_tls, t1, &headers) {
        Ok(v) => v,
        Err(err) if err == "OPNsense HTTP 404" || err == "OPNsense HTTP 403" => {
            let t2 = deadline
                .step(Duration::from_secs(2))
                .ok_or_else(|| "OPNsense timed out".to_string())?;
            let legacy = format!("{base_url}/api/diagnostics/interface/getArp");
            fetch_private_json_headers("OPNsense", &legacy, cfg.verify_tls, t2, &headers)?
        }
        Err(err) => return Err(err),
    };
    Ok(parse_router_client_list(&json))
}

struct RouterSource {
    cfg: Option<RouterSourceConfig>,
}

impl NetworkSource for RouterSource {
    fn id(&self) -> &'static str {
        "router"
    }

    fn collect(&self, budget: Duration) -> SourceCensus {
        let Some(cfg) = &self.cfg else {
            return SourceCensus {
                status: SourceStatus {
                    id: "router".into(),
                    name: "Router API".into(),
                    configured: false,
                    endpoint: String::new(),
                    clients: 0,
                    error: None,
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            };
        };
        let kind = cfg.kind.to_ascii_lowercase();
        let label = match kind.as_str() {
            "openwrt" => "OpenWrt",
            "opnsense" => "OPNsense",
            "mikrotik" => "MikroTik",
            _ => "Router",
        };
        let Some(host) = valid_private_host(&cfg.host) else {
            return SourceCensus {
                status: SourceStatus {
                    id: "router".into(),
                    name: label.into(),
                    configured: true,
                    endpoint: String::new(),
                    clients: 0,
                    error: Some(format!("{label} host must be a private IPv4 literal")),
                },
                clients: Vec::new(),
                networks: Vec::new(),
                unifi_raw: None,
            };
        };

        let scheme = if cfg.https { "https" } else { "http" };
        let port = cfg.port.unwrap_or(if cfg.https { 443 } else { 80 });
        let base_url = format!("{scheme}://{host}:{port}");

        if kind == "openwrt" || kind == "opnsense" {
            let res = if kind == "openwrt" {
                collect_openwrt_at(&base_url, cfg, budget)
            } else {
                collect_opnsense_at(&base_url, cfg, budget)
            };
            return match res {
                Ok(clients) => SourceCensus {
                    status: SourceStatus {
                        id: "router".into(),
                        name: label.into(),
                        configured: true,
                        endpoint: host,
                        clients: clients.len(),
                        error: None,
                    },
                    clients,
                    networks: Vec::new(),
                    unifi_raw: None,
                },
                Err(err_msg) => SourceCensus {
                    status: SourceStatus {
                        id: "router".into(),
                        name: label.into(),
                        configured: true,
                        endpoint: host,
                        clients: 0,
                        error: Some(err_msg),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                },
            };
        }

        let path = match kind.as_str() {
            "mikrotik" => "/rest/ip/dhcp-server/lease",
            _ => {
                return SourceCensus {
                    status: SourceStatus {
                        id: "router".into(),
                        name: label.into(),
                        configured: true,
                        endpoint: host,
                        clients: 0,
                        error: Some(format!(
                            "Unsupported router kind '{}'",
                            clean_display(&cfg.kind, 32)
                        )),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                };
            }
        };
        let url = format!("{base_url}{path}");
        let auth_val = router_auth_header(cfg);
        let headers: Vec<(&str, &str)> = auth_val
            .as_deref()
            .map(|v| vec![("Authorization", v)])
            .unwrap_or_default();

        let json = match fetch_private_json_headers(
            label,
            &url,
            cfg.verify_tls,
            budget.min(Duration::from_secs(2)),
            &headers,
        ) {
            Ok(v) => v,
            Err(err_msg) => {
                return SourceCensus {
                    status: SourceStatus {
                        id: "router".into(),
                        name: label.into(),
                        configured: true,
                        endpoint: host,
                        clients: 0,
                        error: Some(err_msg),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                };
            }
        };

        let clients = parse_router_client_list(&json);

        SourceCensus {
            status: SourceStatus {
                id: "router".into(),
                name: label.into(),
                configured: true,
                endpoint: host,
                clients: clients.len(),
                error: None,
            },
            clients,
            networks: Vec::new(),
            unifi_raw: None,
        }
    }
}

/// Aggregated result across all enabled `NetworkSource` providers.
pub struct MultiSourceResult {
    pub unifi: Census,
    pub statuses: Vec<SourceStatus>,
    pub clients_by_ip: BTreeMap<String, SourceClient>,
    pub networks: Vec<UnifiNetwork>,
}

fn collect_providers(providers: &[&dyn NetworkSource], budget: Duration) -> MultiSourceResult {
    // Run every configured source concurrently within the shared wall-clock
    // budget so one slow or unreachable endpoint (e.g. a down UniFi controller)
    // can never starve or hide healthy independent sources.
    let results: Vec<SourceCensus> = std::thread::scope(|scope| {
        let handles: Vec<_> = providers
            .iter()
            .map(|provider| {
                let p = *provider;
                scope.spawn(move || p.collect(budget))
            })
            .collect();
        handles
            .into_iter()
            .zip(providers.iter())
            .map(|(handle, provider)| {
                handle.join().unwrap_or_else(|_| SourceCensus {
                    status: SourceStatus {
                        id: provider.id().into(),
                        name: provider.id().into(),
                        configured: false,
                        endpoint: String::new(),
                        clients: 0,
                        error: Some("source worker failed".into()),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                })
            })
            .collect()
    });

    let mut unifi_census = Census::unconfigured(None);
    let mut statuses = Vec::with_capacity(results.len());
    let mut clients_by_ip: BTreeMap<String, SourceClient> = BTreeMap::new();
    let mut networks = Vec::new();

    for res in results {
        if let Some(u) = res.unifi_raw {
            unifi_census = u;
        }
        networks.extend(res.networks);
        for client in res.clients {
            clients_by_ip.entry(client.ip.clone()).or_insert(client);
        }
        statuses.push(res.status);
    }

    MultiSourceResult {
        unifi: unifi_census,
        statuses,
        clients_by_ip,
        networks,
    }
}

pub fn collect_all_sources(budget: Duration) -> MultiSourceResult {
    let (cfg, cfg_err) = load_sources_file();

    let unifi = UnifiSource;
    let tailscale = TailscaleSource::default_local();
    let pihole = DnsApplianceSource {
        kind: "pihole",
        cfg: cfg.pihole,
    };
    let adguard = DnsApplianceSource {
        kind: "adguard",
        cfg: cfg.adguard,
    };
    let router = RouterSource { cfg: cfg.router };

    let providers: [&dyn NetworkSource; 5] = [&unifi, &tailscale, &pihole, &adguard, &router];
    let mut result = collect_providers(&providers, budget);

    if let Some(err) = cfg_err {
        result.statuses.push(SourceStatus {
            id: "sources-config".into(),
            name: "sources.json".into(),
            configured: false,
            endpoint: sources_config_path().display().to_string(),
            clients: 0,
            error: Some(err),
        });
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn http_source_defaults_tls_verification_to_true() {
        let cfg: SourcesFile = serde_json::from_str(
            r#"{"pihole":{"host":"192.168.1.2","https":true,"apiKey":"k"}}"#,
        )
        .unwrap();
        assert!(cfg.pihole.unwrap().verify_tls);
    }

    #[test]
    fn sources_file_rejects_group_readable_and_symlinks() {
        let dir = std::env::temp_dir().join(format!("cachy-src-sec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let bad_mode = dir.join("sources-644.json");
        fs::write(&bad_mode, "{}").unwrap();
        fs::set_permissions(&bad_mode, fs::Permissions::from_mode(0o644)).unwrap();
        let (_, err) = load_sources_file_from(&bad_mode);
        assert!(err.unwrap().contains("0600"));

        let good = dir.join("real.json");
        fs::write(&good, "{}").unwrap();
        fs::set_permissions(&good, fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("sources-link.json");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        let (_, sym_err) = load_sources_file_from(&link);
        assert!(sym_err.unwrap().contains("symlink"));

        let (_, ok_err) = load_sources_file_from(&good);
        assert!(ok_err.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tailscale_source_parses_localapi_peers() {
        let dir = std::env::temp_dir().join(format!("cachy-ts-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let sock = dir.join("tailscaled.sock");
        let _ = fs::remove_file(&sock);

        let body = r#"{"Peer":{"k1":{"Online":true,"HostName":"homelab","DNSName":"homelab.tail.ts.net.","TailscaleIPs":["100.64.0.10","fd7a:115c::1"]},"k2":{"Online":false,"HostName":"offline-box","TailscaleIPs":["100.64.0.11"]}}}"#;
        let listener = UnixListener::bind(&sock).unwrap();
        let server = thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let _ = conn.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            conn.write_all(resp.as_bytes()).unwrap();
        });

        let src = TailscaleSource { socket_path: sock };
        let census = src.collect(Duration::from_secs(2));
        assert!(census.status.configured);
        assert!(census.status.error.is_none());
        assert_eq!(census.clients.len(), 1);
        assert_eq!(census.clients[0].ip, "100.64.0.10");
        assert_eq!(census.clients[0].name, "homelab");
        assert_eq!(census.clients[0].network, "Tailscale");

        server.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn basic_auth_encoding_is_rfc7617() {
        assert_eq!(basic_auth_header("Aladdin", "open sesame"), "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==");
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> (String, String, String, String) {
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut buf).unwrap();
            assert!(n > 0, "unexpected EOF reading HTTP request");
            raw.extend_from_slice(&buf[..n]);
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let header_text = String::from_utf8_lossy(&raw[..header_end]).into_owned();
        let mut lines = header_text.lines();
        let req_line = lines.next().unwrap_or("");
        let mut parts = req_line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let path = parts.next().unwrap_or("").to_string();

        let mut content_len = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("content-length")
            {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
        let mut body = raw[header_end..].to_vec();
        while body.len() < content_len {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n]);
        }
        body.truncate(content_len);
        (
            method,
            path,
            header_text,
            String::from_utf8_lossy(&body).into_owned(),
        )
    }

    fn write_http_response(stream: &mut std::net::TcpStream, status: &str, body: &str) {
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
        stream.flush().unwrap();
    }

    #[test]
    fn pihole_exchanges_password_for_sid_fetches_leases_and_logs_out() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            // 1) POST /api/auth
            let (mut s1, _) = listener.accept().unwrap();
            let (m1, p1, _, b1) = read_http_request(&mut s1);
            assert_eq!(m1, "POST");
            assert_eq!(p1, "/api/auth");
            let req1: Value = serde_json::from_str(&b1).unwrap();
            assert_eq!(req1["password"], "app-secret-42");
            write_http_response(
                &mut s1,
                "200 OK",
                r#"{"session":{"valid":true,"sid":"live-sid-xyz","csrf":"csrf-tok"}}"#,
            );

            // 2) GET /api/dhcp/leases with X-FTL-SID
            let (mut s2, _) = listener.accept().unwrap();
            let (m2, p2, h2, _) = read_http_request(&mut s2);
            assert_eq!(m2, "GET");
            assert_eq!(p2, "/api/dhcp/leases");
            assert!(h2.to_ascii_lowercase().contains("x-ftl-sid: live-sid-xyz"));
            assert!(h2.to_ascii_lowercase().contains("x-ftl-csrf: csrf-tok"));
            assert!(!h2.contains("app-secret-42"));
            write_http_response(
                &mut s2,
                "200 OK",
                r#"{"leases":[{"ip":"192.168.1.42","hwaddr":"AA:BB:CC:DD:EE:01","name":"nas"}]}"#,
            );

            // 3) DELETE /api/auth cleanup
            let (mut s3, _) = listener.accept().unwrap();
            let (m3, p3, h3, _) = read_http_request(&mut s3);
            assert_eq!(m3, "DELETE");
            assert_eq!(p3, "/api/auth");
            assert!(h3.to_ascii_lowercase().contains("x-ftl-sid: live-sid-xyz"));
            write_http_response(&mut s3, "204 No Content", "");
        });

        let cfg = HttpSourceConfig {
            host: "192.168.1.2".into(),
            port: Some(port),
            https: false,
            verify_tls: true,
            api_key: "app-secret-42".into(),
            username: String::new(),
            password: String::new(),
        };
        let clients = collect_pihole_at(&format!("http://127.0.0.1:{port}"), &cfg, Duration::from_secs(4))
            .unwrap();
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0].ip, "192.168.1.42");
        assert_eq!(clients[0].mac, "aa:bb:cc:dd:ee:01");
        assert_eq!(clients[0].name, "nas");
        assert_eq!(clients[0].source, "pihole");

        server.join().unwrap();
    }

    #[test]
    fn pihole_rejects_invalid_session_response() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut s1, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut s1);
            write_http_response(&mut s1, "200 OK", r#"{"session":{"valid":false,"sid":""}}"#);
        });

        let cfg = HttpSourceConfig {
            host: "192.168.1.2".into(),
            port: Some(port),
            https: false,
            verify_tls: true,
            api_key: "bad-pass".into(),
            username: String::new(),
            password: String::new(),
        };
        let err = collect_pihole_at(&format!("http://127.0.0.1:{port}"), &cfg, Duration::from_secs(4))
            .unwrap_err();
        assert!(err.contains("authentication failed"), "unexpected error: {err}");
        server.join().unwrap();
    }

    #[test]
    fn openwrt_logs_in_invokes_luci_rpc_get_dhcp_leases_and_destroys_session() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            // 1) session.login
            let (mut s1, _) = listener.accept().unwrap();
            let (m1, p1, _, b1) = read_http_request(&mut s1);
            assert_eq!(m1, "POST");
            assert_eq!(p1, "/ubus");
            let req1: Value = serde_json::from_str(&b1).unwrap();
            assert_eq!(req1["method"], "call");
            assert_eq!(req1["params"][0], OPENWRT_NULL_SESSION);
            assert_eq!(req1["params"][1], "session");
            assert_eq!(req1["params"][2], "login");
            assert_eq!(req1["params"][3]["username"], "root");
            assert_eq!(req1["params"][3]["password"], "router-pw");
            write_http_response(
                &mut s1,
                "200 OK",
                r#"{"jsonrpc":"2.0","id":1,"result":[0,{"ubus_rpc_session":"sid-openwrt-99"}]}"#,
            );

            // 2) luci-rpc.getDHCPLeases
            let (mut s2, _) = listener.accept().unwrap();
            let (m2, p2, _, b2) = read_http_request(&mut s2);
            assert_eq!(m2, "POST");
            assert_eq!(p2, "/ubus");
            let req2: Value = serde_json::from_str(&b2).unwrap();
            assert_eq!(req2["params"][0], "sid-openwrt-99");
            assert_eq!(req2["params"][1], "luci-rpc");
            assert_eq!(req2["params"][2], "getDHCPLeases");
            write_http_response(
                &mut s2,
                "200 OK",
                r#"{"jsonrpc":"2.0","id":2,"result":[0,{"dhcp_leases":[{"ipaddr":"192.168.1.145","macaddr":"00:E0:4C:68:4A:2F","hostname":"workstation"}]}]}"#,
            );

            // 3) session.destroy
            let (mut s3, _) = listener.accept().unwrap();
            let (m3, p3, _, b3) = read_http_request(&mut s3);
            assert_eq!(m3, "POST");
            assert_eq!(p3, "/ubus");
            let req3: Value = serde_json::from_str(&b3).unwrap();
            assert_eq!(req3["params"][0], "sid-openwrt-99");
            assert_eq!(req3["params"][1], "session");
            assert_eq!(req3["params"][2], "destroy");
            write_http_response(&mut s3, "200 OK", r#"{"jsonrpc":"2.0","id":3,"result":[0]}"#);
        });

        let cfg = RouterSourceConfig {
            kind: "openwrt".into(),
            host: "192.168.1.1".into(),
            port: Some(port),
            https: false,
            verify_tls: true,
            username: "root".into(),
            password: "router-pw".into(),
            token: String::new(),
        };
        let clients = collect_openwrt_at(&format!("http://127.0.0.1:{port}"), &cfg, Duration::from_secs(4))
            .unwrap();
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0].ip, "192.168.1.145");
        assert_eq!(clients[0].mac, "00:e0:4c:68:4a:2f");
        assert_eq!(clients[0].name, "workstation");
        assert_eq!(clients[0].source, "router");

        server.join().unwrap();
    }

    #[test]
    fn openwrt_surfaces_ubus_permission_denied_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut s1, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut s1);
            write_http_response(&mut s1, "200 OK", r#"{"jsonrpc":"2.0","id":2,"result":[6]}"#);
        });

        let cfg = RouterSourceConfig {
            kind: "openwrt".into(),
            host: "192.168.1.1".into(),
            port: Some(port),
            https: false,
            verify_tls: true,
            username: String::new(),
            password: String::new(),
            token: "existing-sid".into(),
        };
        let err = collect_openwrt_at(&format!("http://127.0.0.1:{port}"), &cfg, Duration::from_secs(4))
            .unwrap_err();
        assert!(err.contains("ubus code 6"), "unexpected error: {err}");
        server.join().unwrap();
    }

    #[test]
    fn collect_providers_runs_concurrently_so_slow_source_does_not_starve_others() {
        struct SlowSource;
        impl NetworkSource for SlowSource {
            fn id(&self) -> &'static str {
                "slow"
            }
            fn collect(&self, budget: Duration) -> SourceCensus {
                thread::sleep(budget);
                SourceCensus {
                    status: SourceStatus {
                        id: "slow".into(),
                        name: "Slow Controller".into(),
                        configured: true,
                        endpoint: "192.168.1.9".into(),
                        clients: 0,
                        error: Some("Slow Controller connection failed".into()),
                    },
                    clients: Vec::new(),
                    networks: Vec::new(),
                    unifi_raw: None,
                }
            }
        }

        struct FastSource;
        impl NetworkSource for FastSource {
            fn id(&self) -> &'static str {
                "fast"
            }
            fn collect(&self, _budget: Duration) -> SourceCensus {
                SourceCensus {
                    status: SourceStatus {
                        id: "fast".into(),
                        name: "Pi-hole".into(),
                        configured: true,
                        endpoint: "192.168.1.2".into(),
                        clients: 1,
                        error: None,
                    },
                    clients: vec![SourceClient {
                        ip: "192.168.1.50".into(),
                        mac: "aa:bb:cc:dd:ee:ff".into(),
                        name: "healthy-host".into(),
                        network: String::new(),
                        vlan: None,
                        source: "pihole",
                    }],
                    networks: Vec::new(),
                    unifi_raw: None,
                }
            }
        }

        let slow = SlowSource;
        let fast = FastSource;
        let providers: [&dyn NetworkSource; 2] = [&slow, &fast];
        let budget = Duration::from_millis(200);
        let started = std::time::Instant::now();
        let res = collect_providers(&providers, budget);
        let elapsed = started.elapsed();

        assert_eq!(res.statuses.len(), 2, "every provider status must be preserved");
        assert_eq!(res.statuses[0].id, "slow");
        assert_eq!(res.statuses[1].id, "fast");
        assert_eq!(res.clients_by_ip.len(), 1);
        assert_eq!(res.clients_by_ip["192.168.1.50"].name, "healthy-host");
        assert!(
            elapsed < Duration::from_millis(500),
            "providers should run concurrently, took {elapsed:?}"
        );
    }

    #[test]
    fn opnsense_uses_get_arp_and_falls_back_to_legacy_route() {
        // 1) Current OPNsense 25.7+ route `/api/diagnostics/interface/get_arp`
        let l1 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p1 = l1.local_addr().unwrap().port();
        let srv1 = thread::spawn(move || {
            let (mut s, _) = l1.accept().unwrap();
            let (m, path, _, _) = read_http_request(&mut s);
            assert_eq!(m, "GET");
            assert_eq!(path, "/api/diagnostics/interface/get_arp");
            write_http_response(
                &mut s,
                "200 OK",
                r#"[{"ip":"192.168.1.77","mac":"aa:bb:cc:dd:ee:77","hostname":"opn-host"}]"#,
            );
        });
        let cfg1 = RouterSourceConfig {
            kind: "opnsense".into(),
            host: "192.168.1.1".into(),
            port: Some(p1),
            https: false,
            verify_tls: true,
            username: "key".into(),
            password: "secret".into(),
            token: String::new(),
        };
        let clients1 = collect_opnsense_at(&format!("http://127.0.0.1:{p1}"), &cfg1, Duration::from_secs(4)).unwrap();
        assert_eq!(clients1.len(), 1);
        assert_eq!(clients1[0].ip, "192.168.1.77");
        assert_eq!(clients1[0].name, "opn-host");
        srv1.join().unwrap();

        // 2) Legacy OPNsense returns 404 on `get_arp` -> transparently falls back to `getArp`.
        let l2 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p2 = l2.local_addr().unwrap().port();
        let srv2 = thread::spawn(move || {
            let (mut s1, _) = l2.accept().unwrap();
            let (_, path1, _, _) = read_http_request(&mut s1);
            assert_eq!(path1, "/api/diagnostics/interface/get_arp");
            write_http_response(&mut s1, "404 Not Found", "{}");

            let (mut s2, _) = l2.accept().unwrap();
            let (_, path2, _, _) = read_http_request(&mut s2);
            assert_eq!(path2, "/api/diagnostics/interface/getArp");
            write_http_response(
                &mut s2,
                "200 OK",
                r#"[{"ip":"192.168.1.78","mac":"aa:bb:cc:dd:ee:78","hostname":"legacy-host"}]"#,
            );
        });
        let cfg2 = RouterSourceConfig {
            kind: "opnsense".into(),
            host: "192.168.1.1".into(),
            port: Some(p2),
            https: false,
            verify_tls: true,
            username: "key".into(),
            password: "secret".into(),
            token: String::new(),
        };
        let clients2 = collect_opnsense_at(&format!("http://127.0.0.1:{p2}"), &cfg2, Duration::from_secs(4)).unwrap();
        assert_eq!(clients2.len(), 1);
        assert_eq!(clients2[0].ip, "192.168.1.78");
        assert_eq!(clients2[0].name, "legacy-host");
        srv2.join().unwrap();
    }

    #[test]
    fn pihole_respects_shared_budget_across_multi_step_requests() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut s1, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut s1);
            // Consume almost the entire 200ms budget during step 1 (/api/auth).
            thread::sleep(Duration::from_millis(180));
            write_http_response(
                &mut s1,
                "200 OK",
                r#"{"session":{"valid":true,"sid":"sid-budget","csrf":""}}"#,
            );
        });

        let cfg = HttpSourceConfig {
            host: "192.168.1.2".into(),
            port: Some(port),
            https: false,
            verify_tls: true,
            api_key: "secret".into(),
            username: String::new(),
            password: String::new(),
        };
        let started = Instant::now();
        let err = collect_pihole_at(
            &format!("http://127.0.0.1:{port}"),
            &cfg,
            Duration::from_millis(200),
        )
        .unwrap_err();
        let elapsed = started.elapsed();
        assert!(err.contains("timed out") || err.contains("connection failed"), "got {err}");
        assert!(
            elapsed < Duration::from_millis(450),
            "multi-step source must not reset full timeout per request, took {elapsed:?}"
        );
        server.join().unwrap();
    }
}
