//! Native Port Doctor backend (`lan`, `lan-quick`, `machine`, `test-sources`).

pub mod classify;
pub mod firewall;
pub mod identity;
pub mod machine;
pub mod names;
pub mod scan;
pub mod services;
pub mod sources;
pub mod unifi;

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::netlink;
use crate::util::now_iso8601_local;

use self::identity::{Identity, computer_identity};
use self::machine::{MachineConnection, MachineListener, MachineStats};
use self::scan::{LanController, LanHost, LanNetwork, LanStats};
use self::sources::SourceStatus;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPayload {
    pub version: u32,
    pub mode: &'static str,
    pub scanned_at: String,
    pub error: Option<String>,
    pub identity: Identity,
    pub network: LanNetwork,
    pub controller: LanController,
    pub sources: Vec<SourceStatus>,
    pub hosts: Vec<LanHost>,
    pub stats: LanStats,
    pub profile: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachinePayload {
    pub version: u32,
    pub mode: &'static str,
    pub scanned_at: String,
    pub error: Option<String>,
    pub identity: Identity,
    pub hostname: String,
    pub listeners: Vec<MachineListener>,
    pub connections: Vec<MachineConnection>,
    pub stats: MachineStats,
}

pub fn lan_payload(quick: bool) -> LanPayload {
    lan_payload_for_interface(quick, None)
}

pub fn lan_payload_for_interface(quick: bool, iface: Option<&str>) -> LanPayload {
    let mut id = computer_identity(Path::new("/sys"));
    let result = scan::scan_lan_on(quick, iface);
    let mut hosts = result.hosts;
    if !result.network.self_ip.is_empty() && !id.hostname.is_empty() {
        for host in &mut hosts {
            if host.ip == result.network.self_ip && host.hostname.is_empty() {
                host.hostname = id.hostname.clone();
            }
        }
    }
    if id.label.is_empty() {
        id = Identity::empty();
    }
    LanPayload {
        version: 1,
        mode: "lan",
        scanned_at: now_iso8601_local(),
        error: None,
        identity: id,
        network: result.network,
        controller: result.controller,
        sources: result.sources,
        hosts,
        stats: result.stats,
        profile: if quick { "quick" } else { "standard" },
    }
}

pub fn machine_payload() -> MachinePayload {
    let id = computer_identity(Path::new("/sys"));
    let mut cidrs = Vec::new();
    for iface in netlink::interfaces() {
        for addr in iface.addrs {
            if netlink::scannable(&addr.local) {
                let (cidr, _, _) = netlink::network_window(&addr.local, addr.prefixlen);
                cidrs.push(cidr);
            }
        }
    }
    let snap = machine::machine_snapshot(Path::new("/proc"), &cidrs);
    MachinePayload {
        version: 1,
        mode: "machine",
        scanned_at: now_iso8601_local(),
        error: None,
        identity: id,
        hostname: snap.hostname,
        listeners: snap.listeners,
        connections: snap.connections,
        stats: snap.stats,
    }
}

pub fn test_sources_payload() -> Vec<SourceStatus> {
    sources::collect_all_sources(Duration::from_secs(4)).statuses
}
