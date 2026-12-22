//! Optional read-only UniFi controller census using `ureq 3` + `rustls`.
//!
//! Enforces strict credential-file safety (O_NOFOLLOW + fstat regular/uid/0600),
//! private IPv4 literal host pinning, zero proxies, zero redirects, TLS
//! verification enabled by default, 2 MiB response cap, and sanitized errors.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::config::home_dir;
use crate::netlink::scannable_v4;
use crate::util::{clean_display, read_private_file};

const MAX_FIELD: usize = 63;
const MAX_CONFIG: usize = 4096;
const MAX_RESPONSE: usize = 2 * 1024 * 1024;
pub const MAX_CLIENTS: usize = 512;
const DEFAULT_SITE: &str = "default";
const CONFIG_NAMES: &[&str] = &["port-doctor/unifi.env", "unifi/env"];

#[derive(Clone, Debug)]
pub struct UnifiConfig {
    pub host: String,
    pub site: String,
    pub api_key: String,
    pub verify_tls: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct UnifiClient {
    pub ip: String,
    pub mac: String,
    pub name: String,
    pub network: String,
    pub vlan: Option<u16>,
}

#[derive(Clone, Debug)]
pub struct UnifiNetwork {
    pub name: String,
    pub vlan: u16,
    pub subnet_ip: u32,
    pub mask: u32,
}

#[derive(Clone, Debug)]
pub struct Census {
    pub configured: bool,
    pub host: String,
    pub site: String,
    pub error: Option<String>,
    pub clients: Vec<UnifiClient>,
    pub networks: Vec<UnifiNetwork>,
}

impl Census {
    pub fn unconfigured(error: Option<String>) -> Self {
        Self {
            configured: false,
            host: String::new(),
            site: String::new(),
            error,
            clients: Vec::new(),
            networks: Vec::new(),
        }
    }
}

fn valid_host(text: &str) -> Option<String> {
    let addr: Ipv4Addr = text.trim().parse().ok()?;
    if addr.is_link_local() || addr.is_unspecified() || addr.is_loopback() {
        return None;
    }
    scannable_v4(addr).then(|| addr.to_string())
}

fn parse_env(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in text.lines().take(64) {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((raw_key, raw_val)) = trimmed.split_once('=') else {
            continue;
        };
        let mut key = raw_key.trim();
        if let Some(rest) = key.strip_prefix("export ") {
            key = rest.trim();
        }
        let mut value = raw_val.trim();
        if value.len() >= 2 {
            let bytes = value.as_bytes();
            let first = bytes[0];
            let last = bytes[bytes.len() - 1];
            if (first == b'"' || first == b'\'') && first == last {
                value = &value[1..value.len() - 1];
            }
        }
        if !key.is_empty() {
            out.insert(key.to_string(), value.to_string());
        }
    }
    out
}

fn read_credential_file(path: &Path) -> Result<Option<String>, String> {
    read_private_file(path, MAX_CONFIG, true)
}

pub fn load_config() -> (Option<UnifiConfig>, Option<String>) {
    let mut paths = Vec::new();
    if let Ok(override_path) = env::var("PORT_DOCTOR_UNIFI_CONFIG")
        && !override_path.is_empty()
    {
        paths.push(Path::new(&override_path).to_path_buf());
    }
    let base = home_dir().join(".config");
    for name in CONFIG_NAMES {
        paths.push(base.join(name));
    }

    let mut first_error: Option<String> = None;
    for path in paths {
        let display = path.display().to_string();
        let text = match read_credential_file(&path) {
            Ok(Some(t)) => t,
            Ok(None) => continue,
            Err(e) => {
                if first_error.is_none() {
                    first_error = Some(e);
                }
                continue;
            }
        };
        let values = parse_env(&text);
        let host_text = values.get("UNIFI_HOST").map(String::as_str).unwrap_or("");
        let api_key: String = values
            .get("UNIFI_API_KEY")
            .map(|s| s.chars().take(128).collect())
            .unwrap_or_default();
        let host = valid_host(host_text);
        if let Some(h) = host
            && !api_key.is_empty()
        {
            let site_clean = clean_display(
                values.get("UNIFI_SITE").map(String::as_str).unwrap_or(""),
                MAX_FIELD,
            );
            let verify_raw = values
                .get("UNIFI_VERIFY_TLS")
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let verify_tls = !matches!(verify_raw.as_str(), "0" | "false" | "no");
            return (
                Some(UnifiConfig {
                    host: h,
                    site: if site_clean.is_empty() {
                        DEFAULT_SITE.into()
                    } else {
                        site_clean
                    },
                    api_key,
                    verify_tls,
                }),
                None,
            );
        }
        if first_error.is_none() {
            let msg = if host_text.trim().is_empty() {
                format!("{display}: UNIFI_HOST is missing")
            } else if valid_host(host_text).is_none() {
                format!("{display}: UNIFI_HOST must be a private IPv4 literal")
            } else {
                format!("{display}: UNIFI_API_KEY is missing")
            };
            first_error = Some(msg);
        }
    }
    (None, first_error)
}

fn percent_encode_site(site: &str) -> String {
    let mut out = String::new();
    for &b in site.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
        if out.len() >= 32 {
            break;
        }
    }
    out.truncate(32);
    out
}

fn build_agent(verify_tls: bool, timeout: Duration) -> Agent {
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

fn get_json(host: &str, api_key: &str, path: &str, verify_tls: bool, timeout: Duration) -> Result<Value, String> {
    let agent = build_agent(verify_tls, timeout);
    let url = format!("https://{host}{path}");
    let resp = agent
        .get(&url)
        .header("X-API-KEY", api_key)
        .call()
        .map_err(|err| match err {
            ureq::Error::StatusCode(code) => format!("controller HTTP request failed ({code})"),
            _ => "controller connection failed; check TLS and connectivity".to_string(),
        })?;
    let mut reader = resp.into_body().into_reader().take((MAX_RESPONSE + 1) as u64);
    let mut buf = Vec::new();
    reader
        .read_to_end(&mut buf)
        .map_err(|_| "controller connection failed; check TLS and connectivity".to_string())?;
    if buf.len() > MAX_RESPONSE {
        return Err("invalid controller configuration or response".into());
    }
    serde_json::from_slice(&buf).map_err(|_| "invalid controller configuration or response".into())
}

fn is_mac(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 17 {
        return false;
    }
    for (i, &b) in bytes.iter().enumerate() {
        if i % 3 == 2 {
            if b != b':' {
                return false;
            }
        } else if !b.is_ascii_digit() && !(b'a'..=b'f').contains(&b) {
            return false;
        }
    }
    true
}

fn parse_client(entry: &Value) -> Option<UnifiClient> {
    let obj = entry.as_object()?;
    let ip_str = obj.get("ip").and_then(Value::as_str)?;
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    if !scannable_v4(ip) {
        return None;
    }
    let name_raw = obj
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| obj.get("hostname").and_then(Value::as_str))
        .unwrap_or("");
    let mac_raw: String = obj
        .get("mac")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase()
        .chars()
        .take(17)
        .collect();
    let mac = if is_mac(&mac_raw) {
        mac_raw
    } else {
        String::new()
    };
    let vlan = obj.get("vlan").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
    }).filter(|&n| n <= 4094).map(|n| n as u16);

    Some(UnifiClient {
        ip: ip.to_string(),
        mac,
        name: clean_display(name_raw, MAX_FIELD),
        network: clean_display(obj.get("network").and_then(Value::as_str).unwrap_or(""), MAX_FIELD),
        vlan,
    })
}

fn parse_network(entry: &Value) -> Option<UnifiNetwork> {
    let obj = entry.as_object()?;
    let cidr = obj.get("ip_subnet").and_then(Value::as_str)?;
    let (ip_s, pref_s) = cidr.split_once('/')?;
    let ip: Ipv4Addr = ip_s.parse().ok()?;
    let prefix: u8 = pref_s.parse().ok()?;
    if prefix > 32 {
        return None;
    }
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    let vlan = obj
        .get("vlan")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .filter(|&n| n <= 4094)
        .unwrap_or(0) as u16;
    Some(UnifiNetwork {
        name: clean_display(obj.get("name").and_then(Value::as_str).unwrap_or(""), MAX_FIELD),
        vlan,
        subnet_ip: u32::from(ip) & mask,
        mask,
    })
}

pub fn network_for_ip(ip: &str, networks: &[UnifiNetwork]) -> (String, Option<u16>) {
    let Ok(addr) = ip.parse::<Ipv4Addr>() else {
        return (String::new(), None);
    };
    let ip_u32 = u32::from(addr);
    for net in networks {
        if (ip_u32 & net.mask) == net.subnet_ip {
            return (net.name.clone(), Some(net.vlan));
        }
    }
    (String::new(), None)
}

pub fn controller_census(timeout: Duration) -> Census {
    let (config, error) = load_config();
    let Some(cfg) = config else {
        return Census::unconfigured(error);
    };
    let Some(host) = valid_host(&cfg.host) else {
        return Census {
            configured: true,
            host: String::new(),
            site: String::new(),
            error: Some("controller host must be a private IPv4 literal".into()),
            clients: Vec::new(),
            networks: Vec::new(),
        };
    };

    let base = format!("/proxy/network/api/s/{}", percent_encode_site(&cfg.site));
    let started = Instant::now();
    let remaining = || {
        let elapsed = started.elapsed();
        timeout.saturating_sub(elapsed).max(Duration::from_millis(100))
    };

    let sta = match get_json(&host, &cfg.api_key, &format!("{base}/stat/sta"), cfg.verify_tls, remaining()) {
        Ok(v) => v,
        Err(msg) => {
            return Census {
                configured: true,
                host,
                site: cfg.site,
                error: Some(msg),
                clients: Vec::new(),
                networks: Vec::new(),
            };
        }
    };

    let conf = timeout
        .checked_sub(started.elapsed())
        .filter(|&rem| rem >= Duration::from_millis(80))
        .and_then(|rem| {
            get_json(
                &host,
                &cfg.api_key,
                &format!("{base}/rest/networkconf"),
                cfg.verify_tls,
                rem,
            )
            .ok()
        });

    let mut clients = Vec::new();
    let mut seen = BTreeSet::new();
    if let Some(arr) = sta.get("data").and_then(Value::as_array) {
        for entry in arr.iter().take(4096) {
            if let Some(client) = parse_client(entry)
                && seen.insert(client.ip.clone())
            {
                clients.push(client);
                if clients.len() >= MAX_CLIENTS {
                    break;
                }
            }
        }
    }

    let mut networks = Vec::new();
    if let Some(arr) = conf.as_ref().and_then(|v| v.get("data")).and_then(Value::as_array) {
        for entry in arr.iter().take(256) {
            if let Some(net) = parse_network(entry) {
                networks.push(net);
            }
        }
    }

    Census {
        configured: true,
        host,
        site: cfg.site,
        error: None,
        clients,
        networks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_host_accepts_only_private_literals() {
        assert_eq!(valid_host("10.0.0.1").as_deref(), Some("10.0.0.1"));
        assert_eq!(valid_host("192.168.1.1").as_deref(), Some("192.168.1.1"));
        assert_eq!(valid_host("127.0.0.1"), None);
        assert_eq!(valid_host("169.254.1.1"), None);
        assert_eq!(valid_host("unifi.local"), None);
        assert_eq!(valid_host("1.1.1.1"), None);
    }

    #[test]
    fn parse_env_handles_export_comments_and_quotes() {
        let map = parse_env(
            "# comment\nexport UNIFI_HOST=\"10.0.0.1\"\nUNIFI_API_KEY='secret'\nUNIFI_SITE=main\n",
        );
        assert_eq!(map.get("UNIFI_HOST").map(String::as_str), Some("10.0.0.1"));
        assert_eq!(map.get("UNIFI_API_KEY").map(String::as_str), Some("secret"));
        assert_eq!(map.get("UNIFI_SITE").map(String::as_str), Some("main"));
    }
}
