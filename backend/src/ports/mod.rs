//! Native Ports backend (`scan`, `signal`, `stop`, `unit`) with direct Unix
//! socket Docker/Podman/Distrobox discovery, inode-filtered `/proc` lookup,
//! systemd cgroup attribution, user `rules.json`, and optional firewall check.

pub mod classify;
pub mod docker;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::config;
use crate::doctor::firewall;
use crate::netlink;
use crate::procfs::{self, SERVICE_MANAGERS};
use crate::rules;
use crate::util::truncate;

use self::classify::{classify_scope, interface_owner, listener_url, parse_ignored, scope_rank, well_known};
use self::docker::{ContainerBinding, DockerError, local_socket_present, running_container_ports, stop_container};

pub const MAX_TEXT: usize = 512;
pub const MAX_LISTENERS: usize = 512;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanPayload {
    pub scanned_at: u64,
    pub listeners: Vec<ListenerJson>,
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
pub struct ListenerJson {
    pub key: String,
    pub proto: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firewall: Option<&'static str>,
    pub addresses: Vec<String>,
    pub interfaces: Vec<String>,
    pub scope: &'static str,
    pub url: Option<String>,
    pub owner: OwnerJson,
    pub actions: Vec<&'static str>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OwnerJson {
    Process {
        name: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        app: String,
        #[serde(skip_serializing_if = "String::is_empty")]
        unit: String,
        #[serde(rename = "unitScope", skip_serializing_if = "String::is_empty")]
        unit_scope: String,
        pid: i32,
        verified: bool,
        owned: bool,
        start: u64,
        #[serde(rename = "startedAt")]
        started_at: u64,
        command: String,
        cwd: String,
    },
    Container {
        id: String,
        name: String,
        image: String,
        project: String,
        service: String,
        #[serde(skip_serializing_if = "str::is_empty")]
        runtime: &'static str,
        #[serde(rename = "startedAt")]
        started_at: u64,
        #[serde(rename = "containerPort")]
        container_port: u16,
    },
    Unknown {
        guess: Option<&'static str>,
        #[serde(rename = "guessFrom")]
        guess_from: Option<&'static str>,
    },
}

struct GroupEntry {
    proto: String,
    port: u16,
    addresses: Vec<String>,
    interfaces: Vec<String>,
    owner: Option<OwnerJson>,
}

impl GroupEntry {
    fn add_address(&mut self, addr: &str, iface: &str) {
        if !self.addresses.iter().any(|a| a == addr) {
            self.addresses.push(addr.to_string());
        }
        if !iface.is_empty() && !self.interfaces.iter().any(|i| i == iface) {
            self.interfaces.push(iface.to_string());
        }
    }
}

fn unknown_owner(port: u16, interfaces: &[String]) -> OwnerJson {
    if let Some(by_iface) = interface_owner(interfaces) {
        return OwnerJson::Unknown {
            guess: Some(by_iface),
            guess_from: Some("interface"),
        };
    }
    let by_port = well_known(port);
    OwnerJson::Unknown {
        guess: by_port,
        guess_from: by_port.map(|_| "port"),
    }
}

pub fn scan(
    include_udp: bool,
    include_docker: bool,
    ignored_spec: &str,
    docker_env: &BTreeMap<String, String>,
) -> ScanPayload {
    let mut warnings = Vec::new();
    let ignored: BTreeSet<u16> = parse_ignored(ignored_spec);
    let user_rules = rules::load_rules();
    let fw_enabled = config::firewall_check_enabled();
    let fw_state = if fw_enabled {
        Some(firewall::inspect_firewall())
    } else {
        None
    };

    let sockets = match netlink::query_listening_sockets(include_udp) {
        Ok(list) => list,
        Err(err) => {
            warnings.push(format!("Could not query sockets: {err}"));
            Vec::new()
        }
    };

    let proc_root = Path::new("/proc");
    let booted = procfs::boot_time(proc_root);
    let ticks = procfs::clock_ticks();
    let target_inodes: HashSet<u64> = sockets
        .iter()
        .filter(|s| s.inode != 0 && !ignored.contains(&s.port))
        .map(|s| s.inode)
        .collect();
    let holders_by_inode = if !target_inodes.is_empty() {
        procfs::socket_holders_filtered(proc_root, false, Some(&target_inodes))
    } else {
        std::collections::HashMap::new()
    };

    let containers: Vec<ContainerBinding> =
        if include_docker && local_socket_present(docker_env) {
            match running_container_ports(docker_env) {
                Ok(list) => list,
                Err(DockerError::Remote(msg)) => {
                    warnings.push(format!("Docker skipped: {msg}"));
                    Vec::new()
                }
                Err(DockerError::Other(msg)) => {
                    warnings.push(format!("Docker: {msg}"));
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

    let mut groups: BTreeMap<(String, u16, &'static str, String), GroupEntry> = BTreeMap::new();

    for sock in &sockets {
        if ignored.contains(&sock.port) {
            continue;
        }
        let mut holders = holders_by_inode
            .get(&sock.inode)
            .cloned()
            .unwrap_or_default();
        holders.sort_by_key(|h| h.pid);
        let holder = holders
            .iter()
            .find(|h| !SERVICE_MANAGERS.contains(&h.name.as_str()))
            .or_else(|| holders.first());

        let pid_key = holder
            .map(|h| h.pid.to_string())
            .unwrap_or_else(|| "None".to_string());
        let key = (sock.proto.to_string(), sock.port, "pid", pid_key);
        let entry = groups.entry(key).or_insert_with(|| GroupEntry {
            proto: sock.proto.to_string(),
            port: sock.port,
            addresses: Vec::new(),
            interfaces: Vec::new(),
            owner: None,
        });
        entry.add_address(&sock.address, &sock.interface);

        if let Some(h) = holder
            && entry.owner.is_none()
        {
            let details =
                procfs::describe_holder(h.pid, &h.name, h.fd, sock.inode, proc_root, booted, ticks);
            let is_mgr = SERVICE_MANAGERS.contains(&h.name.as_str());
            let owner = match details {
                Some(d) => {
                    let resolved = crate::apps::resolve_app_label(&h.name, &d.args);
                    let app = if !resolved.is_empty() && !resolved.eq_ignore_ascii_case(&h.name) {
                        truncate(&resolved, MAX_TEXT)
                    } else {
                        String::new()
                    };
                    OwnerJson::Process {
                        name: truncate(&h.name, MAX_TEXT),
                        app,
                        unit: truncate(&d.unit, 128),
                        unit_scope: d.unit_scope,
                        pid: h.pid,
                        verified: true,
                        owned: if is_mgr { false } else { d.owned },
                        start: d.start,
                        started_at: d.started_at,
                        command: truncate(&d.command, MAX_TEXT),
                        cwd: truncate(&d.cwd, MAX_TEXT),
                    }
                }
                None => OwnerJson::Process {
                    name: truncate(&h.name, MAX_TEXT),
                    app: String::new(),
                    unit: String::new(),
                    unit_scope: String::new(),
                    pid: h.pid,
                    verified: false,
                    owned: false,
                    start: 0,
                    started_at: 0,
                    command: String::new(),
                    cwd: String::new(),
                },
            };
            entry.owner = Some(owner);
        }
    }

    for binding in containers {
        if ignored.contains(&binding.port) {
            continue;
        }
        if !include_udp && binding.proto == "udp" {
            continue;
        }
        let anon_key = (binding.proto.clone(), binding.port, "pid", "None".to_string());
        let anonymous = groups.remove(&anon_key);
        let key = (
            binding.proto.clone(),
            binding.port,
            "container",
            binding.container.id.clone(),
        );
        let entry = groups.entry(key).or_insert_with(|| GroupEntry {
            proto: binding.proto.clone(),
            port: binding.port,
            addresses: Vec::new(),
            interfaces: Vec::new(),
            owner: Some(OwnerJson::Container {
                id: binding.container.id.clone(),
                name: binding.container.name.clone(),
                image: binding.container.image.clone(),
                project: binding.container.project.clone(),
                service: binding.container.service.clone(),
                runtime: binding.container.runtime,
                started_at: binding.container.started_at,
                container_port: binding.container_port,
            }),
        });
        if let Some(anon) = anonymous {
            for addr in &anon.addresses {
                entry.add_address(addr, "");
            }
            for iface in &anon.interfaces {
                if !entry.interfaces.iter().any(|i| i == iface) {
                    entry.interfaces.push(iface.clone());
                }
            }
        }
        entry.add_address(&binding.address, "");
    }

    let mut listeners: Vec<ListenerJson> = groups
        .into_iter()
        .map(|((proto, port, kind, id), entry)| {
            let owner = entry
                .owner
                .unwrap_or_else(|| unknown_owner(entry.port, &entry.interfaces));
            let url = listener_url(&entry.proto, entry.port, &entry.addresses);
            let mut actions = if url.is_some() {
                vec!["open", "copy"]
            } else {
                Vec::new()
            };
            match &owner {
                OwnerJson::Container { .. } => actions.push("stop"),
                OwnerJson::Process {
                    owned: true,
                    start,
                    ..
                } if *start > 0 => {
                    actions.push("terminate");
                    actions.push("kill");
                }
                _ => {}
            }
            let scope = entry
                .addresses
                .iter()
                .map(|a| classify_scope(a))
                .max_by_key(|s| scope_rank(s))
                .unwrap_or("network");
            let service = crate::apps::well_known_display_with_rules(entry.port, &entry.proto, &user_rules);
            let fw = fw_state
                .as_ref()
                .map(|f| f.evaluate(&entry.proto, entry.port, scope == "local"));
            ListenerJson {
                key: format!("{proto}:{port}:{kind}:{id}"),
                proto: entry.proto,
                port: entry.port,
                service,
                firewall: fw,
                addresses: entry.addresses,
                interfaces: entry.interfaces,
                scope,
                url,
                owner,
                actions,
            }
        })
        .collect();

    listeners.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.proto.cmp(&b.proto)));
    if listeners.len() > MAX_LISTENERS {
        warnings.push(format!(
            "Showing the first {MAX_LISTENERS} of {} listeners",
            listeners.len()
        ));
        listeners.truncate(MAX_LISTENERS);
    }

    let scanned_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    ScanPayload {
        scanned_at,
        listeners,
        warnings,
    }
}

pub fn signal_pid(pid: i32, start: u64, signal_name: &str) -> Result<(), String> {
    procfs::signal_process(pid, start, signal_name).map_err(|e| e.0)
}

pub fn stop_docker_container(
    container_id: &str,
    docker_env: &BTreeMap<String, String>,
) -> Result<(), String> {
    stop_container(container_id, docker_env)
}

pub fn control_user_unit(unit: &str, action: &str) -> Result<(), String> {
    procfs::control_user_service(unit, action).map_err(|e| e.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_attributes_live_tcp_listener_to_current_process() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let payload = scan(false, false, "", &BTreeMap::new());
        let entry = payload
            .listeners
            .iter()
            .find(|l| l.proto == "tcp" && l.port == port)
            .expect("live TCP listener should be reported by scan()");
        match &entry.owner {
            OwnerJson::Process {
                pid,
                verified,
                owned,
                start,
                ..
            } => {
                assert_eq!(*pid, std::process::id() as i32);
                assert!(*verified);
                assert!(*owned);
                assert!(*start > 0);
            }
            _ => panic!("expected OwnerJson::Process for live listener"),
        }
        assert!(entry.actions.contains(&"terminate"));
        assert!(entry.actions.contains(&"kill"));
        drop(listener);
    }

    #[test]
    fn tls_ports_generate_https_url() {
        assert_eq!(
            listener_url("tcp", 443, &["127.0.0.1".into()]).as_deref(),
            Some("https://localhost:443")
        );
        assert_eq!(
            listener_url("tcp", 8443, &["0.0.0.0".into()]).as_deref(),
            Some("https://localhost:8443")
        );
        assert_eq!(
            listener_url("tcp", 8080, &["127.0.0.1".into()]).as_deref(),
            Some("http://localhost:8080")
        );
    }
}
