//! Live machine snapshot from `/proc/net/{tcp,tcp6,udp,udp6}` with
//! inode-filtered `/proc` lookup, systemd unit attribution, Docker/Podman/Distrobox
//! Unix-socket matching, `rules.json` service overrides, and optional firewall status.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::apps::{describe_doctor_socket_with_rules, resolve_app_label};
use crate::config;
use crate::helper::{current_env_map, sanitized_environment};
use crate::netlink::{decode_proc_endpoint, scannable_v4};
use crate::ports::docker::{local_socket_present, running_container_ports};
use crate::procfs;
use crate::rules::{self, UserRules};
use crate::util::clean_display;

use super::firewall;
use super::identity::get_hostname;
use super::names::ptr_lookup_bounded;

const MAX_LINES: usize = 65_536;
pub const MAX_LISTENERS: usize = 256;
pub const MAX_CONNECTIONS: usize = 512;
const MAX_NAMES: usize = 24;
const NAME_DEADLINE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineListener {
    pub proto: &'static str,
    pub port: u16,
    pub bind: String,
    pub scope: &'static str,
    pub process: String,
    pub app: String,
    pub pid: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u64>,
    pub owned: bool,
    pub command: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit_scope: String,
    pub container: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub container_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub runtime: String,
    pub image: String,
    pub service: String,
    pub class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firewall: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineConnection {
    pub proto: &'static str,
    pub state: String,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_ip: String,
    pub remote_port: u16,
    pub remote_kind: &'static str,
    pub process: String,
    pub app: String,
    pub pid: Option<i32>,
    pub remote_name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineStats {
    pub listeners: usize,
    pub connections: usize,
    pub truncated_listeners: usize,
    pub truncated_connections: usize,
}

pub struct MachineSnapshot {
    pub hostname: String,
    pub listeners: Vec<MachineListener>,
    pub connections: Vec<MachineConnection>,
    pub stats: MachineStats,
}

struct RawSocket {
    proto: &'static str,
    state: String,
    local_ip: IpAddr,
    local_port: u16,
    remote_ip: IpAddr,
    remote_port: u16,
    inode: u64,
}

struct PidMeta {
    app: String,
    command: String,
    start: Option<u64>,
    owned: bool,
    unit: String,
    unit_scope: String,
}

struct ContainerMatch {
    id: String,
    name: String,
    image: String,
    runtime: &'static str,
}

fn tcp_state(hex: &str) -> String {
    match hex {
        "01" => "established".into(),
        "02" => "syn-sent".into(),
        "03" => "syn-recv".into(),
        "04" => "fin-wait1".into(),
        "05" => "fin-wait2".into(),
        "06" => "time-wait".into(),
        "07" => "close".into(),
        "08" => "close-wait".into(),
        "09" => "last-ack".into(),
        "0A" => "listening".into(),
        "0B" => "closing".into(),
        other => format!("state-{}", other.to_ascii_lowercase().chars().take(4).collect::<String>()),
    }
}

fn parse_net_file(path: &Path, v6: bool, proto: &'static str, listeners_only: bool, out: &mut Vec<RawSocket>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for line in text.lines().skip(1).take(MAX_LINES) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 10 {
            continue;
        }
        let Some((local_ip, local_port)) = decode_proc_endpoint(parts[1], v6) else {
            continue;
        };
        let Some((remote_ip, remote_port)) = decode_proc_endpoint(parts[2], v6) else {
            continue;
        };
        let state = if proto.starts_with("tcp") {
            tcp_state(&parts[3].to_ascii_uppercase())
        } else if remote_port == 0 {
            "bound".into()
        } else {
            "connected".into()
        };
        let is_listener = matches!(state.as_str(), "listening" | "bound");
        if listeners_only && !is_listener {
            continue;
        }
        if !is_listener && matches!(state.as_str(), "close" | "time-wait") {
            continue;
        }
        let inode = parts[9].parse::<u64>().unwrap_or(0);
        out.push(RawSocket {
            proto,
            state,
            local_ip,
            local_port,
            remote_ip,
            remote_port,
            inode,
        });
    }
}

fn bind_scope(ip: IpAddr) -> &'static str {
    if ip.is_unspecified() {
        "all interfaces"
    } else if ip.is_loopback() {
        "loopback only"
    } else {
        "one interface"
    }
}

fn parse_cidr(cidr: &str) -> Option<(u32, u32)> {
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
    Some((u32::from(ip) & mask, mask))
}

fn remote_kind(ip: IpAddr, lan_prefixes: &[(u32, u32)]) -> &'static str {
    if ip.is_loopback() {
        return "loopback";
    }
    match ip {
        IpAddr::V4(v4) => {
            let u = u32::from(v4);
            for &(net_u, mask) in lan_prefixes {
                if (u & mask) == net_u {
                    return "lan";
                }
            }
            if scannable_v4(v4) || v4.is_private() || v4.is_link_local() {
                "private"
            } else {
                "internet"
            }
        }
        IpAddr::V6(v6) => {
            let s = v6.segments();
            if (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 {
                "private"
            } else {
                "internet"
            }
        }
    }
}

fn base_proto(proto: &str) -> &'static str {
    if proto.starts_with("udp") {
        "udp"
    } else {
        "tcp"
    }
}

fn load_container_bindings(proc_root: &Path) -> BTreeMap<(&'static str, u16), ContainerMatch> {
    let mut map = BTreeMap::new();
    if proc_root != Path::new("/proc") {
        return map;
    }
    let env = sanitized_environment(&current_env_map());
    if !local_socket_present(&env) {
        return map;
    }
    if let Ok(bindings) = running_container_ports(&env) {
        for b in bindings {
            let p = base_proto(&b.proto);
            map.entry((p, b.port)).or_insert_with(|| ContainerMatch {
                id: b.container.id,
                name: b.container.name,
                image: b.container.image,
                runtime: b.container.runtime,
            });
        }
    }
    map
}

fn lookup_pid_meta(
    cache: &mut HashMap<i32, PidMeta>,
    proc_root: &Path,
    pid: i32,
    comm: &str,
) -> (String, String, Option<u64>, bool, String, String) {
    if let Some(c) = cache.get(&pid) {
        return (
            c.app.clone(),
            c.command.clone(),
            c.start,
            c.owned,
            c.unit.clone(),
            c.unit_scope.clone(),
        );
    }
    let proc_dir = proc_root.join(pid.to_string());
    let args = procfs::read_cmdline_args(&proc_dir);
    let app = resolve_app_label(comm, &args);
    let command = clean_display(&args.join(" "), 256);
    let start = procfs::read_start_time(&proc_dir);
    let owned = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(&proc_dir)
            .map(|m| m.uid() == procfs::effective_uid())
            .unwrap_or(false)
            && !procfs::SERVICE_MANAGERS.contains(&comm)
    };
    let (unit, unit_scope) = match procfs::read_systemd_unit(&proc_dir) {
        Some(u) => (u.unit, u.scope.to_string()),
        None => (String::new(), String::new()),
    };
    let meta = PidMeta {
        app: app.clone(),
        command: command.clone(),
        start,
        owned,
        unit: unit.clone(),
        unit_scope: unit_scope.clone(),
    };
    cache.insert(pid, meta);
    (app, command, start, owned, unit, unit_scope)
}

fn build_local_sockets(
    proc_root: &Path,
    lan_cidrs: &[String],
    listeners_only: bool,
    user_rules: &UserRules,
) -> (Vec<MachineListener>, Vec<MachineConnection>) {
    let mut sockets = Vec::new();
    let net_dir = proc_root.join("net");
    parse_net_file(&net_dir.join("tcp"), false, "tcp", listeners_only, &mut sockets);
    parse_net_file(&net_dir.join("tcp6"), true, "tcp6", listeners_only, &mut sockets);
    parse_net_file(&net_dir.join("udp"), false, "udp", listeners_only, &mut sockets);
    parse_net_file(&net_dir.join("udp6"), true, "udp6", listeners_only, &mut sockets);

    let target_inodes: HashSet<u64> = sockets
        .iter()
        .filter(|s| s.inode != 0)
        .map(|s| s.inode)
        .collect();
    let holders = procfs::socket_holders_filtered(proc_root, true, Some(&target_inodes));
    let container_map = load_container_bindings(proc_root);
    let fw_state = if config::firewall_check_enabled() {
        Some(firewall::inspect_firewall())
    } else {
        None
    };

    let mut pid_cache: HashMap<i32, PidMeta> = HashMap::new();
    let prefixes: Vec<(u32, u32)> = lan_cidrs.iter().filter_map(|c| parse_cidr(c)).collect();

    let mut listeners = Vec::new();
    let mut connections = Vec::new();
    for sock in sockets {
        let owner = holders.get(&sock.inode).and_then(|list| list.first());
        let mut process = owner.map(|o| o.name.clone()).unwrap_or_default();
        let pid = owner.map(|o| o.pid);
        let (mut app, command, start, owned, unit, unit_scope) = match pid {
            Some(p) => lookup_pid_meta(&mut pid_cache, proc_root, p, &process),
            None => (String::new(), String::new(), None, false, String::new(), String::new()),
        };

        if matches!(sock.state.as_str(), "listening" | "bound") {
            let (service, class) = describe_doctor_socket_with_rules(sock.local_port, sock.proto, user_rules);
            let mut container = String::new();
            let mut container_id = String::new();
            let mut runtime = String::new();
            let mut image = String::new();
            if process.is_empty()
                && let Some(cm) = container_map.get(&(base_proto(sock.proto), sock.local_port))
            {
                container = cm.name.clone();
                container_id = cm.id.clone();
                runtime = cm.runtime.to_string();
                image = cm.image.clone();
                app = cm.name.clone();
                process = cm.runtime.to_string();
            }
            let scope = bind_scope(sock.local_ip);
            let fw = fw_state
                .as_ref()
                .map(|f| f.evaluate(sock.proto, sock.local_port, scope == "loopback only"));
            listeners.push(MachineListener {
                proto: sock.proto,
                port: sock.local_port,
                bind: sock.local_ip.to_string(),
                scope,
                process,
                app,
                pid,
                start,
                owned,
                command,
                unit,
                unit_scope,
                container,
                container_id,
                runtime,
                image,
                service,
                class,
                firewall: fw,
            });
        } else if !listeners_only {
            let kind = remote_kind(sock.remote_ip, &prefixes);
            connections.push(MachineConnection {
                proto: sock.proto,
                state: sock.state,
                local_ip: sock.local_ip.to_string(),
                local_port: sock.local_port,
                remote_ip: sock.remote_ip.to_string(),
                remote_port: sock.remote_port,
                remote_kind: kind,
                process,
                app,
                pid,
                remote_name: String::new(),
            });
        }
    }

    (listeners, connections)
}

/// Return LAN-reachable local listening sockets (unspecified `0.0.0.0`/`::` or
/// bound directly to `self_ip`), excluding loopback and multicast, deduplicated
/// by `(tcp|udp, port)`. Uses `listeners_only: true` to skip active connections.
pub fn local_lan_listeners(proc_root: &Path, self_ip: &str) -> Vec<MachineListener> {
    let user_rules = rules::load_rules();
    let (all_listeners, _) = build_local_sockets(proc_root, &[], true, &user_rules);
    let mut best: BTreeMap<(u16, &'static str), MachineListener> = BTreeMap::new();

    for mut l in all_listeners {
        let Ok(addr) = l.bind.parse::<IpAddr>() else {
            continue;
        };
        if addr.is_loopback() || addr.is_multicast() {
            continue;
        }
        let lan_bind = addr.is_unspecified() || (!self_ip.is_empty() && l.bind == self_ip);
        if !lan_bind {
            continue;
        }
        let proto = base_proto(l.proto);
        l.proto = proto;
        let key = (l.port, proto);
        let new_score = (
            l.pid.is_some(),
            !l.container.is_empty(),
            !l.process.is_empty(),
            !l.app.is_empty(),
        );
        let replace = match best.get(&key) {
            None => true,
            Some(cur) => {
                let cur_score = (
                    cur.pid.is_some(),
                    !cur.container.is_empty(),
                    !cur.process.is_empty(),
                    !cur.app.is_empty(),
                );
                new_score > cur_score
            }
        };
        if replace {
            best.insert(key, l);
        }
    }

    best.into_values().collect()
}

pub fn machine_snapshot(proc_root: &Path, lan_cidrs: &[String]) -> MachineSnapshot {
    let user_rules = rules::load_rules();
    let (mut listeners, mut connections) = build_local_sockets(proc_root, lan_cidrs, false, &user_rules);

    listeners.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.proto.cmp(b.proto)));
    connections.sort_by(|a, b| {
        (a.remote_kind != "lan")
            .cmp(&(b.remote_kind != "lan"))
            .then_with(|| a.process.cmp(&b.process))
            .then_with(|| a.remote_ip.cmp(&b.remote_ip))
            .then_with(|| a.remote_port.cmp(&b.remote_port))
    });

    let truncated_listeners = listeners.len().saturating_sub(MAX_LISTENERS);
    let truncated_connections = connections.len().saturating_sub(MAX_CONNECTIONS);
    listeners.truncate(MAX_LISTENERS);
    connections.truncate(MAX_CONNECTIONS);

    let remote_set: BTreeSet<String> = connections
        .iter()
        .filter(|c| !matches!(c.remote_kind, "loopback" | "unknown"))
        .map(|c| c.remote_ip.clone())
        .collect();
    let remote_ips: Vec<String> = remote_set.into_iter().collect();
    let names = ptr_lookup_bounded(&remote_ips, MAX_NAMES, Instant::now() + NAME_DEADLINE);
    for conn in &mut connections {
        if let Some(name) = names.get(&conn.remote_ip) {
            conn.remote_name = name.clone();
        }
    }

    let hostname: String = get_hostname().chars().take(63).collect();
    let stats = MachineStats {
        listeners: listeners.len(),
        connections: connections.len(),
        truncated_listeners,
        truncated_connections,
    };

    MachineSnapshot {
        hostname,
        listeners,
        connections,
        stats,
    }
}
