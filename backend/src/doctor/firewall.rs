//! Optional, default-off, read-only local firewall exposure check.
//!
//! Never requests root elevation and never invokes a shell. Inspects readable
//! effective runtime firewall state (`firewalld` runtime D-Bus API
//! `org.fedoraproject.FirewallD1` or readable `ufw` rules) when explicitly
//! enabled by the user (`firewallCheck: true`). When runtime rules cannot be
//! verified reliably, reports `"unknown"` instead of guessing `"blocked"`.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use zbus::zvariant::OwnedValue;

use crate::netlink;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleProto {
    Tcp,
    Udp,
    Any,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortRule {
    pub proto: RuleProto,
    pub lo: u16,
    pub hi: u16,
    pub allow: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FirewallState {
    pub active: bool,
    pub backend: &'static str,
    pub default_deny: bool,
    pub accept_all: bool,
    pub rules: Vec<PortRule>,
}

impl FirewallState {
    pub fn evaluate(&self, proto: &str, port: u16, is_local_only: bool) -> &'static str {
        if is_local_only {
            return "local";
        }
        if !self.active {
            return "open";
        }
        let is_udp = proto.starts_with("udp");
        for rule in &self.rules {
            let proto_matches = match rule.proto {
                RuleProto::Tcp => !is_udp,
                RuleProto::Udp => is_udp,
                RuleProto::Any => true,
            };
            if proto_matches && port >= rule.lo && port <= rule.hi {
                return if rule.allow { "allowed" } else { "blocked" };
            }
        }
        if self.accept_all {
            "allowed"
        } else if self.default_deny {
            "blocked"
        } else {
            "unknown"
        }
    }
}

/// Inspect effective host firewall state without privilege escalation.
/// Checks all available backends before concluding no firewall is active, so a
/// disabled UFW installation never masks an active `firewalld` daemon.
pub fn inspect_firewall() -> FirewallState {
    select_active_firewall(
        inspect_ufw(Path::new("/etc/ufw"), Path::new("/etc/default/ufw")),
        || inspect_firewalld(Path::new("/etc/firewalld")),
    )
}

fn select_active_firewall<F>(ufw: Option<FirewallState>, inspect_fwd: F) -> FirewallState
where
    F: FnOnce() -> Option<FirewallState>,
{
    if let Some(ref st) = ufw
        && st.active
    {
        return st.clone();
    }
    if let Some(fwd) = inspect_fwd() {
        if fwd.active {
            return fwd;
        }
        return ufw.unwrap_or(fwd);
    }
    ufw.unwrap_or_default()
}

fn parse_ufw_default_input_policy(text: &str) -> Option<&'static str> {
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(rest) = line.strip_prefix("DEFAULT_INPUT_POLICY=") else {
            continue;
        };
        let value = rest
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim();
        if value.eq_ignore_ascii_case("DROP") || value.eq_ignore_ascii_case("REJECT") {
            return Some("deny");
        }
        if value.eq_ignore_ascii_case("ACCEPT") {
            return Some("accept");
        }
        return None;
    }
    None
}

fn inspect_ufw(base: &Path, defaults_path: &Path) -> Option<FirewallState> {
    let conf = fs::read_to_string(base.join("ufw.conf")).ok()?;
    let enabled = conf
        .lines()
        .map(str::trim)
        .any(|l| l.eq_ignore_ascii_case("ENABLED=yes"));
    if !enabled {
        return Some(FirewallState {
            active: false,
            backend: "ufw",
            ..Default::default()
        });
    }

    let policy = fs::read_to_string(defaults_path)
        .ok()
        .as_deref()
        .and_then(parse_ufw_default_input_policy);

    let mut state = FirewallState {
        active: true,
        backend: "ufw",
        default_deny: false,
        accept_all: false,
        rules: Vec::new(),
    };

    let mut read_any = false;
    let mut has_unmodeled_rules = false;
    for rules_file in ["user.rules", "user6.rules"] {
        if let Ok(text) = fs::read_to_string(base.join(rules_file)) {
            if parse_ufw_rules(&text, &mut state) {
                has_unmodeled_rules = true;
            }
            read_any = true;
        }
    }
    if read_any && !has_unmodeled_rules {
        match policy {
            Some("deny") => state.default_deny = true,
            Some("accept") => state.accept_all = true,
            _ => {}
        }
    }
    Some(state)
}

/// Parse UFW `user.rules` / `user6.rules` input rules.
/// Returns `true` if any input rule could not be mapped to a simple port/proto
/// pair (e.g. source-scoped or protocol-wide rule), signaling callers to degrade
/// unmatched ports to `"unknown"`.
fn parse_ufw_rules(text: &str, state: &mut FirewallState) -> bool {
    let mut unmodeled = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("-A ufw-user-input") && !trimmed.starts_with("-A ufw6-user-input") {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        let mut proto = "";
        let mut dport = "";
        let mut target = "";
        let mut scoped = false;
        let mut i = 0;
        while i < tokens.len() {
            match tokens[i] {
                "-p" if i + 1 < tokens.len() => {
                    proto = tokens[i + 1];
                    i += 2;
                }
                "--dport" | "--dports" if i + 1 < tokens.len() => {
                    dport = tokens[i + 1];
                    i += 2;
                }
                "-j" if i + 1 < tokens.len() => {
                    target = tokens[i + 1];
                    i += 2;
                }
                "-s" | "-d" | "-i" | "--sport" | "--sports" if i + 1 < tokens.len() => {
                    scoped = true;
                    i += 2;
                }
                _ => i += 1,
            }
        }
        let is_accept = target == "ACCEPT";
        let is_deny = target == "DROP" || target == "REJECT";
        if !is_accept && !is_deny {
            continue;
        }
        if dport.is_empty() || scoped {
            unmodeled = true;
            continue;
        }
        for spec in dport.split(',') {
            if let Some((a, b)) = spec.split_once(':') {
                if let (Ok(start), Ok(end)) = (a.parse::<u16>(), b.parse::<u16>()) {
                    push_port_range(state, proto, start.min(end), start.max(end), is_accept);
                }
            } else if let Ok(p) = spec.parse::<u16>() {
                push_port_range(state, proto, p, p, is_accept);
            }
        }
    }
    unmodeled
}

fn parse_rule_proto(proto: &str) -> RuleProto {
    match proto {
        "tcp" => RuleProto::Tcp,
        "udp" => RuleProto::Udp,
        _ => RuleProto::Any,
    }
}

fn push_port_range(state: &mut FirewallState, proto: &str, lo: u16, hi: u16, allow: bool) {
    state.rules.push(PortRule {
        proto: parse_rule_proto(proto),
        lo,
        hi,
        allow,
    });
}

fn insert_port_spec(state: &mut FirewallState, port_spec: &str, proto: &str) {
    if let Some((a, b)) = port_spec.split_once('-') {
        if let (Ok(start), Ok(end)) = (a.parse::<u16>(), b.parse::<u16>()) {
            push_port_range(state, proto, start.min(end), start.max(end), true);
        }
    } else if let Ok(p) = port_spec.parse::<u16>() {
        push_port_range(state, proto, p, p, true);
    }
}

/// Pure representation of one active firewalld runtime zone snapshot.
#[derive(Clone, Debug, Default)]
struct RuntimeZoneSnapshot {
    target: String,
    ports: Vec<(String, String)>,
    services: Vec<String>,
    has_unmodeled_rules: bool,
}

fn apply_firewalld_runtime_zones<F>(
    zones: &[RuntimeZoneSnapshot],
    mut resolve_service: F,
) -> FirewallState
where
    F: FnMut(&str) -> Option<Vec<(String, String)>>,
{
    let mut state = FirewallState {
        active: true,
        backend: "firewalld",
        default_deny: !zones.is_empty(),
        accept_all: false,
        rules: Vec::new(),
    };

    for zone in zones {
        if zone.target.eq_ignore_ascii_case("ACCEPT") {
            state.accept_all = true;
            state.default_deny = false;
            return state;
        }
        let known_deny_target = zone.target.is_empty()
            || zone.target.eq_ignore_ascii_case("default")
            || zone.target.eq_ignore_ascii_case("DROP")
            || zone.target.eq_ignore_ascii_case("%%REJECT%%");
        if !known_deny_target || zone.has_unmodeled_rules {
            state.default_deny = false;
        }
        for (port_spec, proto) in &zone.ports {
            insert_port_spec(&mut state, port_spec, proto);
        }
        for svc in &zone.services {
            if let Some(svc_ports) = resolve_service(svc) {
                for (port_spec, proto) in svc_ports {
                    insert_port_spec(&mut state, &port_spec, &proto);
                }
            } else {
                // Unknown/unreadable runtime service definition: do not falsely label
                // unmatched ports as blocked.
                state.default_deny = false;
            }
        }
    }
    state
}

fn firewalld_running() -> bool {
    Path::new("/run/firewalld/firewalld.pid").exists()
        || fs::read_dir("/proc").ok().is_some_and(|rd| {
            rd.flatten().take(4096).any(|e| {
                fs::read_to_string(e.path().join("comm"))
                    .map(|c| c.trim() == "firewalld")
                    .unwrap_or(false)
            })
        })
}

fn inspect_firewalld(base: &Path) -> Option<FirewallState> {
    if !Path::new("/run/firewalld").exists() && !base.join("firewalld.conf").exists() {
        return None;
    }
    if !firewalld_running() {
        return Some(FirewallState {
            active: false,
            backend: "firewalld",
            ..Default::default()
        });
    }

    // Query effective runtime state via system D-Bus (`org.fedoraproject.FirewallD1`).
    // Never fall back to permanent XML under `/etc/firewalld/zones/` because runtime-only
    // rules (without `--permanent`) are absent there and would mislabel allowed ports as
    // `blocked`. If runtime D-Bus inspection is unavailable, report `unknown`.
    if let Some(runtime_state) = inspect_firewalld_runtime_dbus() {
        return Some(runtime_state);
    }

    Some(FirewallState {
        active: true,
        backend: "firewalld",
        default_deny: false,
        accept_all: false,
        rules: Vec::new(),
    })
}

/// Pick the active runtime zone governing primary LAN ingress so unrelated
/// container/VM zones (e.g. `docker0` -> `trusted`) do not override LAN status.
///
/// If any active zone is bound by source CIDR (`sources`), firewalld evaluates
/// matching peers against that source-bound zone instead of the interface or
/// default zone; because a single port-level verdict cannot represent per-peer
/// source policies, return an empty list so callers degrade to `"unknown"`.
fn select_effective_firewalld_zones(
    active_map: &HashMap<String, HashMap<String, Vec<String>>>,
    primary_dev: Option<&str>,
    default_zone: Option<&str>,
) -> Vec<String> {
    let has_source_bindings = active_map.values().any(|bindings| {
        bindings
            .get("sources")
            .is_some_and(|srcs| srcs.iter().any(|s| !s.trim().is_empty()))
    });
    if has_source_bindings {
        return Vec::new();
    }
    if let Some(dev) = primary_dev.filter(|d| !d.is_empty()) {
        let mut matched: Vec<String> = active_map
            .iter()
            .filter_map(|(zone, bindings)| {
                let ifaces = bindings.get("interfaces")?;
                ifaces.iter().any(|i| i == dev).then(|| zone.clone())
            })
            .collect();
        matched.sort();
        if !matched.is_empty() {
            return matched;
        }
    }
    if let Some(def) = default_zone.filter(|z| !z.is_empty()) {
        return vec![def.to_string()];
    }
    let mut all: Vec<String> = active_map.keys().cloned().collect();
    all.sort();
    all
}

fn inspect_firewalld_runtime_dbus() -> Option<FirewallState> {
    const DEST: &str = "org.fedoraproject.FirewallD1";
    const PATH: &str = "/org/fedoraproject/FirewallD1";
    const ZONE_IFACE: &str = "org.fedoraproject.FirewallD1.zone";

    let conn = zbus::blocking::Connection::system().ok()?;

    let active_msg = conn
        .call_method(Some(DEST), PATH, Some(ZONE_IFACE), "getActiveZones", &())
        .ok()?;
    let active_map: HashMap<String, HashMap<String, Vec<String>>> =
        active_msg.body().deserialize().ok()?;

    let default_zone = conn
        .call_method(Some(DEST), PATH, Some(DEST), "getDefaultZone", &())
        .ok()
        .and_then(|m| m.body().deserialize::<String>().ok());

    let primary_dev = netlink::default_gateways()
        .into_iter()
        .next()
        .map(|g| g.dev);

    let zone_names = select_effective_firewalld_zones(
        &active_map,
        primary_dev.as_deref(),
        default_zone.as_deref(),
    );
    if zone_names.is_empty() {
        return None;
    }

    let mut snapshots = Vec::with_capacity(zone_names.len());
    for zone in &zone_names {
        let msg = conn
            .call_method(
                Some(DEST),
                PATH,
                Some(ZONE_IFACE),
                "getZoneSettings2",
                &(zone.as_str(),),
            )
            .ok()?;
        let settings: HashMap<String, OwnedValue> = msg.body().deserialize().ok()?;
        snapshots.push(parse_runtime_zone_settings(&settings));
    }

    let mut svc_cache: HashMap<String, Option<Vec<(String, String)>>> = HashMap::new();
    let state = apply_firewalld_runtime_zones(&snapshots, |svc| {
        if let Some(cached) = svc_cache.get(svc) {
            return cached.clone();
        }
        let mut visited = BTreeSet::new();
        let resolved = query_firewalld_service_ports(&conn, svc, &mut visited, 0);
        svc_cache.insert(svc.to_string(), resolved.clone());
        resolved
    });
    Some(state)
}

fn decode_port_pairs(val: &OwnedValue) -> Vec<(String, String)> {
    if let Ok(pairs) = Vec::<(String, String)>::try_from(val.clone()) {
        return pairs;
    }
    if let Ok(rows) = Vec::<Vec<String>>::try_from(val.clone()) {
        return rows
            .into_iter()
            .filter_map(|mut row| {
                if row.len() >= 2 {
                    let proto = row.remove(1);
                    let port = row.remove(0);
                    Some((port, proto))
                } else {
                    None
                }
            })
            .collect();
    }
    Vec::new()
}

fn parse_runtime_zone_settings(settings: &HashMap<String, OwnedValue>) -> RuntimeZoneSnapshot {
    let target = settings
        .get("target")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();

    let ports = settings
        .get("ports")
        .map(decode_port_pairs)
        .unwrap_or_default();

    let services = settings
        .get("services")
        .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
        .unwrap_or_default();

    let has_non_empty_str_list = |key: &str| {
        settings
            .get(key)
            .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
            .is_some_and(|v| !v.is_empty())
    };
    let has_rich = has_non_empty_str_list("rules_str")
        || has_non_empty_str_list("rich_rules")
        || has_non_empty_str_list("rules");
    let has_protocols = has_non_empty_str_list("protocols");
    let has_forward = settings
        .get("forward_ports")
        .and_then(|v| Vec::<(String, String, String, String)>::try_from(v.clone()).ok())
        .is_some_and(|v| !v.is_empty());
    let has_source_ports = settings
        .get("source_ports")
        .map(decode_port_pairs)
        .is_some_and(|v| !v.is_empty());

    RuntimeZoneSnapshot {
        target,
        ports,
        services,
        has_unmodeled_rules: has_rich || has_protocols || has_forward || has_source_ports,
    }
}

fn query_firewalld_service_ports(
    conn: &zbus::blocking::Connection,
    service: &str,
    visited: &mut BTreeSet<String>,
    depth: u8,
) -> Option<Vec<(String, String)>> {
    if depth > 4 || !visited.insert(service.to_string()) {
        return Some(Vec::new());
    }
    const DEST: &str = "org.fedoraproject.FirewallD1";
    const PATH: &str = "/org/fedoraproject/FirewallD1";

    let msg = conn
        .call_method(
            Some(DEST),
            PATH,
            Some(DEST),
            "getServiceSettings2",
            &(service,),
        )
        .ok()?;
    let settings: HashMap<String, OwnedValue> = msg.body().deserialize().ok()?;

    let mut ports = settings
        .get("ports")
        .map(decode_port_pairs)
        .unwrap_or_default();

    if let Some(includes) = settings
        .get("includes")
        .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
    {
        for inc in includes {
            ports.extend(query_firewalld_service_ports(conn, &inc, visited, depth + 1)?);
        }
    }
    Some(ports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ufw_and_firewalld_rules() {
        let mut ufw = FirewallState {
            active: true,
            backend: "ufw",
            default_deny: true,
            ..Default::default()
        };
        parse_ufw_rules(
            "-A ufw-user-input -p tcp --dport 22 -j ACCEPT\n\
             -A ufw-user-input -p tcp --dport 8000:8002 -j ACCEPT\n\
             -A ufw-user-input -p tcp --dport 10000:25000 -j ACCEPT\n",
            &mut ufw,
        );
        assert_eq!(ufw.evaluate("tcp", 22, false), "allowed");
        assert_eq!(ufw.evaluate("tcp", 8001, false), "allowed");
        assert_eq!(ufw.evaluate("tcp", 24999, false), "allowed");
        assert_eq!(ufw.evaluate("tcp", 5432, false), "blocked");
        assert_eq!(ufw.evaluate("tcp", 5432, true), "local");

        // Runtime firewalld zone with runtime-only port, wide port range (> 1024) + resolved service
        let runtime_zones = vec![RuntimeZoneSnapshot {
            target: "default".into(),
            ports: vec![
                ("8080".into(), "tcp".into()),
                ("9000-9002".into(), "udp".into()),
                ("30000-35000".into(), "tcp".into()),
            ],
            services: vec!["ssh".into()],
            has_unmodeled_rules: false,
        }];
        let fwd = apply_firewalld_runtime_zones(&runtime_zones, |svc| match svc {
            "ssh" => Some(vec![("22".into(), "tcp".into())]),
            _ => None,
        });
        assert_eq!(fwd.evaluate("tcp", 22, false), "allowed");
        assert_eq!(fwd.evaluate("tcp", 8080, false), "allowed");
        assert_eq!(fwd.evaluate("udp", 9001, false), "allowed");
        assert_eq!(fwd.evaluate("tcp", 34999, false), "allowed");
        assert_eq!(fwd.evaluate("tcp", 6379, false), "blocked");
        assert_eq!(fwd.evaluate("tcp", 6379, true), "local");
    }

    #[test]
    fn firewalld_reports_unknown_when_runtime_incomplete_or_unreadable() {
        // Active runtime zone with rich rules cannot prove unmatched ports are blocked.
        let with_rich = vec![RuntimeZoneSnapshot {
            target: "default".into(),
            ports: vec![("8080".into(), "tcp".into())],
            services: Vec::new(),
            has_unmodeled_rules: true,
        }];
        let state = apply_firewalld_runtime_zones(&with_rich, |_| None);
        assert_eq!(state.evaluate("tcp", 8080, false), "allowed");
        assert_eq!(state.evaluate("tcp", 6379, false), "unknown");

        // Unresolvable service definition also degrades unmatched ports to "unknown".
        let unresolved_svc = vec![RuntimeZoneSnapshot {
            target: "default".into(),
            ports: Vec::new(),
            services: vec!["custom-app".into()],
            has_unmodeled_rules: false,
        }];
        let state2 = apply_firewalld_runtime_zones(&unresolved_svc, |_| None);
        assert_eq!(state2.evaluate("tcp", 6379, false), "unknown");

        // ACCEPT target (e.g. `trusted` zone) allows all non-local ports.
        let trusted = vec![RuntimeZoneSnapshot {
            target: "ACCEPT".into(),
            ..Default::default()
        }];
        let state3 = apply_firewalld_runtime_zones(&trusted, |_| None);
        assert_eq!(state3.evaluate("tcp", 6379, false), "allowed");
        assert_eq!(state3.evaluate("tcp", 6379, true), "local");

        // Fallback state when runtime D-Bus inspection is unavailable reports "unknown".
        let unreadable = FirewallState {
            active: true,
            backend: "firewalld",
            default_deny: false,
            ..Default::default()
        };
        assert_eq!(unreadable.evaluate("tcp", 6379, false), "unknown");
        assert_eq!(unreadable.evaluate("tcp", 6379, true), "local");

        // Primary LAN interface selects its bound active zone rather than docker0's trusted zone.
        let mut active_map: HashMap<String, HashMap<String, Vec<String>>> = HashMap::new();
        active_map.insert(
            "trusted".into(),
            HashMap::from([("interfaces".into(), vec!["docker0".into()])]),
        );
        active_map.insert(
            "public".into(),
            HashMap::from([("interfaces".into(), vec!["wlan0".into()])]),
        );
        assert_eq!(
            select_effective_firewalld_zones(&active_map, Some("wlan0"), Some("public")),
            vec!["public".to_string()]
        );
        assert_eq!(
            select_effective_firewalld_zones(&active_map, Some("eth0"), Some("home")),
            vec!["home".to_string()]
        );

        // Source-bound active zones override interface/default zones for matching CIDRs,
        // so selection must return empty (degrading LAN exposure status to "unknown").
        active_map.insert(
            "home".into(),
            HashMap::from([("sources".into(), vec!["192.168.1.0/24".into()])]),
        );
        assert!(select_effective_firewalld_zones(&active_map, Some("wlan0"), Some("public")).is_empty());
    }

    #[test]
    fn ufw_honors_default_input_policy_and_unknown_fallback() {
        let dir = std::env::temp_dir().join(format!("cachy-ufw-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let etc_ufw = dir.join("etc-ufw");
        fs::create_dir_all(&etc_ufw).unwrap();
        fs::write(etc_ufw.join("ufw.conf"), "ENABLED=yes\n").unwrap();
        fs::write(
            etc_ufw.join("user.rules"),
            "-A ufw-user-input -p tcp --dport 22 -j ACCEPT\n\
             -A ufw-user-input -p tcp --dport 5432 -j DROP\n",
        )
        .unwrap();

        // 1) DEFAULT_INPUT_POLICY="ACCEPT" -> unmatched ports are allowed, explicit DROP is blocked.
        let defaults_accept = dir.join("ufw-accept");
        fs::write(&defaults_accept, "DEFAULT_INPUT_POLICY=\"ACCEPT\"\n").unwrap();
        let st_accept = inspect_ufw(&etc_ufw, &defaults_accept).unwrap();
        assert_eq!(st_accept.evaluate("tcp", 22, false), "allowed");
        assert_eq!(st_accept.evaluate("tcp", 8080, false), "allowed");
        assert_eq!(st_accept.evaluate("tcp", 5432, false), "blocked");

        // 2) DEFAULT_INPUT_POLICY="DROP" -> unmatched ports are blocked.
        let defaults_drop = dir.join("ufw-drop");
        fs::write(&defaults_drop, "DEFAULT_INPUT_POLICY=\"DROP\"\n").unwrap();
        let st_drop = inspect_ufw(&etc_ufw, &defaults_drop).unwrap();
        assert_eq!(st_drop.evaluate("tcp", 22, false), "allowed");
        assert_eq!(st_drop.evaluate("tcp", 8080, false), "blocked");

        // 3) Missing / unreadable /etc/default/ufw -> unmatched ports degrade to "unknown".
        let st_missing = inspect_ufw(&etc_ufw, &dir.join("missing-defaults")).unwrap();
        assert_eq!(st_missing.evaluate("tcp", 22, false), "allowed");
        assert_eq!(st_missing.evaluate("tcp", 5432, false), "blocked");
        assert_eq!(st_missing.evaluate("tcp", 8080, false), "unknown");

        // 4) Disabled UFW (`ENABLED=no`) must NOT mask an active firewalld backend.
        fs::write(etc_ufw.join("ufw.conf"), "ENABLED=no\n").unwrap();
        let st_disabled_ufw = inspect_ufw(&etc_ufw, &defaults_drop);
        assert!(st_disabled_ufw.as_ref().is_some_and(|s| !s.active));
        let resolved = select_active_firewall(st_disabled_ufw, || {
            Some(FirewallState {
                active: true,
                backend: "firewalld",
                default_deny: true,
                rules: vec![PortRule {
                    proto: RuleProto::Tcp,
                    lo: 22,
                    hi: 22,
                    allow: true,
                }],
                ..Default::default()
            })
        });
        assert!(resolved.active);
        assert_eq!(resolved.backend, "firewalld");
        assert_eq!(resolved.evaluate("tcp", 22, false), "allowed");
        assert_eq!(resolved.evaluate("tcp", 8080, false), "blocked");

        let _ = fs::remove_dir_all(&dir);
    }
}
