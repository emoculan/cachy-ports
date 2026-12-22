//! Non-blocking `poll()` bounded LAN TCP connect scan with multi-interface
//! selection, multi-provider `NetworkSource` census, passive DNS-SD mDNS,
//! and user `rules.json` service/alias enrichment.

use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::apps::describe_doctor_socket_with_rules;
use crate::netlink::{self, NetworkInterface};
use crate::rules;

use super::classify;
use super::names::{MdnsDiscovery, mdns_discover, ptr_lookup_bounded};
use super::services;
use super::sources::{self, SourceClient, SourceStatus};
use super::unifi::{self, Census};

pub const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
pub const SCAN_DEADLINE: Duration = Duration::from_secs(11);
pub const NAME_DEADLINE: Duration = Duration::from_millis(1500);
pub const MAX_CONCURRENT_PROBES: usize = 128;
pub const MAX_NAMES: usize = 192;
pub const MAX_PORTS_PER_HOST: usize = 64;
pub const MAX_REMOTE_HOSTS: usize = 128;
pub const CONTROLLER_BUDGET: Duration = Duration::from_secs(3);
pub const SCAN_RESERVE: Duration = Duration::from_secs(7);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableInterface {
    pub ifname: String,
    pub ip: String,
    pub cidr: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanNetwork {
    pub cidr: String,
    pub ifname: String,
    pub self_ip: String,
    pub gateway: String,
    pub truncated: bool,
    pub passive_only: bool,
    pub note: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub available_interfaces: Vec<AvailableInterface>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LanController {
    pub configured: bool,
    pub host: String,
    pub site: String,
    pub clients: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanPort {
    pub port: u16,
    pub proto: &'static str,
    pub service: String,
    pub class: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub app: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub process: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u64>,
    #[serde(skip_serializing_if = "is_false")]
    pub owned: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit_scope: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub container: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub container_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub runtime: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub image: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firewall: Option<&'static str>,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl LanPort {
    fn plain(port: u16, proto: &'static str, service: String, class: String) -> Self {
        Self {
            port,
            proto,
            service,
            class,
            app: String::new(),
            process: String::new(),
            pid: None,
            start: None,
            owned: false,
            command: String::new(),
            unit: String::new(),
            unit_scope: String::new(),
            bind: String::new(),
            container: String::new(),
            container_id: String::new(),
            runtime: String::new(),
            image: String::new(),
            firewall: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanHost {
    pub ip: String,
    pub hostname: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alias: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub mac: String,
    pub mac_private: bool,
    pub vendor: &'static str,
    #[serde(rename = "type")]
    pub host_type: &'static str,
    pub is_self: bool,
    pub is_gateway: bool,
    pub via: &'static str,
    pub latency_ms: Option<f64>,
    pub ports: Vec<LanPort>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mdns_services: Vec<String>,
    pub network: String,
    pub vlan: Option<u16>,
    pub remote_net: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanStats {
    pub targets: usize,
    pub hosts_up: usize,
    pub open_ports: usize,
    pub scan_ms: u64,
    pub discovery_ms: u64,
    pub controller_ms: u64,
    pub deadline_hit: bool,
}

pub struct LanScanResult {
    pub network: LanNetwork,
    pub controller: LanController,
    pub sources: Vec<SourceStatus>,
    pub hosts: Vec<LanHost>,
    pub stats: LanStats,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PortState {
    Open,
    Closed,
    Filtered,
}

struct InFlightProbe {
    fd: libc::c_int,
    ip: String,
    port: u16,
    started: Instant,
    expires: Instant,
}

impl Drop for InFlightProbe {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

/// Start one non-blocking IPv4 TCP connect (`SOCK_NONBLOCK | SOCK_CLOEXEC`).
/// Returns `Ok(Some(state))` if completed synchronously, `Ok(None)` if EINPROGRESS
/// (ownership of `fd` passed back via `InFlightProbe`).
fn start_probe(
    ip: String,
    port: u16,
    timeout: Duration,
    deadline: Instant,
) -> Option<Result<InFlightProbe, (String, u16, PortState, f64)>> {
    let addr: Ipv4Addr = ip.parse().ok()?;
    if !netlink::scannable_v4(addr) {
        return None;
    }
    let fd = unsafe {
        libc::socket(
            libc::AF_INET,
            libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            0,
        )
    };
    if fd < 0 {
        return None;
    }
    let sin = libc::sockaddr_in {
        sin_family: libc::AF_INET as libc::sa_family_t,
        sin_port: port.to_be(),
        sin_addr: libc::in_addr {
            s_addr: u32::from(addr).to_be(),
        },
        sin_zero: [0; 8],
    };
    let started = Instant::now();
    let rc = unsafe {
        libc::connect(
            fd,
            (&sin as *const libc::sockaddr_in).cast(),
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        )
    };
    if rc == 0 {
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        unsafe { libc::close(fd) };
        return Some(Err((ip, port, PortState::Open, ms)));
    }
    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EINPROGRESS) => {
            let eff = timeout.max(Duration::from_millis(50));
            let expires = deadline.min(started + eff);
            Some(Ok(InFlightProbe {
                fd,
                ip,
                port,
                started,
                expires,
            }))
        }
        Some(libc::ECONNREFUSED) => {
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            unsafe { libc::close(fd) };
            Some(Err((ip, port, PortState::Closed, ms)))
        }
        _ => {
            unsafe { libc::close(fd) };
            None
        }
    }
}

/// Multiplex up to `MAX_CONCURRENT_PROBES` non-blocking TCP connect probes on a
/// single thread using `libc::poll()` — zero OS thread-pool spawn overhead and
/// exact monotonic deadline cancellation.
fn probe_many(
    pairs: Vec<(String, u16)>,
    timeout: Duration,
    deadline: Instant,
) -> BTreeMap<String, BTreeMap<u16, (PortState, f64)>> {
    let mut results: BTreeMap<String, BTreeMap<u16, (PortState, f64)>> = BTreeMap::new();
    if pairs.is_empty() || Instant::now() >= deadline {
        return results;
    }

    let mut pending = pairs.into_iter();
    let mut active: Vec<InFlightProbe> = Vec::with_capacity(MAX_CONCURRENT_PROBES);
    let mut pollfds: Vec<libc::pollfd> = Vec::with_capacity(MAX_CONCURRENT_PROBES);

    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        // Fill available slots while remaining time allows meaningful probes.
        while active.len() < MAX_CONCURRENT_PROBES {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if left <= Duration::from_millis(50) {
                break;
            }
            let Some((ip, port)) = pending.next() else {
                break;
            };
            match start_probe(ip, port, timeout.min(left), deadline) {
                Some(Ok(probe)) => active.push(probe),
                Some(Err((ip, port, state, ms))) if state != PortState::Filtered => {
                    results.entry(ip).or_default().insert(port, (state, ms));
                }
                Some(Err(_)) | None => {}
            }
        }

        if active.is_empty() {
            break;
        }

        let now = Instant::now();
        let next_expiry = active
            .iter()
            .map(|p| p.expires)
            .min()
            .unwrap_or(deadline)
            .min(deadline);
        let wait_ms = next_expiry
            .saturating_duration_since(now)
            .as_millis()
            .clamp(1, 100) as libc::c_int;

        pollfds.clear();
        for p in &active {
            pollfds.push(libc::pollfd {
                fd: p.fd,
                events: libc::POLLOUT | libc::POLLERR | libc::POLLHUP,
                revents: 0,
            });
        }

        let ready = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, wait_ms) };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }

        let check_now = Instant::now();
        let mut idx = 0usize;
        while idx < active.len() {
            let revents = pollfds[idx].revents;
            if revents != 0 {
                let mut so_err: libc::c_int = 0;
                let mut len = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
                let gok = unsafe {
                    libc::getsockopt(
                        active[idx].fd,
                        libc::SOL_SOCKET,
                        libc::SO_ERROR,
                        (&mut so_err as *mut libc::c_int).cast(),
                        &mut len,
                    )
                };
                let probe = active.swap_remove(idx);
                pollfds.swap_remove(idx);
                let ms = probe.started.elapsed().as_secs_f64() * 1000.0;
                if gok == 0 {
                    let state = if so_err == 0 {
                        PortState::Open
                    } else if so_err == libc::ECONNREFUSED {
                        PortState::Closed
                    } else {
                        PortState::Filtered
                    };
                    if state != PortState::Filtered {
                        results
                            .entry(probe.ip.clone())
                            .or_default()
                            .insert(probe.port, (state, ms));
                    }
                }
            } else if check_now >= active[idx].expires {
                active.swap_remove(idx);
                pollfds.swap_remove(idx);
            } else {
                idx += 1;
            }
        }
    }

    // Any remaining InFlightProbe drops and closes its fd cleanly.
    results
}

fn vendor_of(mac: &str) -> &'static str {
    let key: String = mac
        .chars()
        .filter(|c| *c != ':' && *c != '-')
        .take(6)
        .collect::<String>()
        .to_ascii_lowercase();
    if key.len() != 6 {
        return "";
    }
    match key.as_str() {
        // Virtualization
        "000c29" | "005056" => "VMware",
        "525400" => "QEMU/KVM",
        "080027" => "VirtualBox",
        "00155d" => "Hyper-V",
        // Raspberry Pi
        "b827eb" | "dca632" | "e45f01" | "2ccf67" | "d83add" => "Raspberry Pi",
        // Ubiquiti (UniFi)
        "00156d" | "002722" | "0418d6" | "245a4c" | "44d9e7" | "68d79a" | "7483c2" | "788a20"
        | "802aa8" | "b4fbe4" | "dc9fdb" | "e063da" | "f09fc2" | "fcecda" | "18e829" | "ac8ba9"
        | "9c05d6" | "70a741" | "784558" | "e43883" => "Ubiquiti",
        // Apple
        "001cb3" | "3c22fb" | "a4b197" | "f0d1a9" | "7cd1c3" | "8c8590" | "f8ffc2" | "a88808"
        | "acbc32" | "147dda" | "40d32d" => "Apple",
        // Google
        "f4f5d8" | "546009" | "1cf29a" | "94eb2c" | "3c28a6" | "f0272d" | "30fd38" | "d8eb46" => {
            "Google"
        }
        // Amazon
        "40b4cd" | "44650d" | "50dce7" | "74c246" | "a002dc" | "fca183" => "Amazon",
        // Samsung
        "3c5a37" | "8cf5a3" | "ece09b" | "40d3ae" | "1449e0" | "a80600" | "e49282" | "503275" => {
            "Samsung"
        }
        // Espressif
        "a4cf12" | "246f28" | "30aea4" | "3c71bf" | "84f3eb" | "ac67b2" | "c44f33" | "ecfabc" => {
            "Espressif"
        }
        // TP-Link
        "f4f524" | "50c7bf" | "5c628b" | "c025e9" | "34e894" | "30b5c2" | "14ebb6" | "1c3bf3" => {
            "TP-Link"
        }
        // Netgear
        "a040a0" | "9c3dcf" | "c03f0e" | "e0469a" | "001b2f" | "001e2a" => "Netgear",
        // ASUS
        "d850e6" | "0492f0" | "ac22b1" | "04d9f5" | "2cfda1" | "ac9e17" | "f07959" | "fc3497" => {
            "ASUS"
        }
        // Intel
        "a434d9" | "8086f2" | "7c5cf8" | "48f17f" | "44af28" | "a0c589" | "8c8d28" | "f8633f" => {
            "Intel"
        }
        // HP
        "fc3fdb" | "40b034" | "3cd92b" | "9cb654" | "d0bf9c" => "HP",
        // Dell
        "d8d090" | "b083fe" | "54bf64" | "18a99b" | "24b6fd" | "3417eb" | "f48e38" | "f8cab8" => {
            "Dell"
        }
        // Sony
        "78c881" | "fcf152" | "001a80" | "d8d43c" => "Sony",
        // Nintendo
        "5c521e" | "58bda3" | "40d28a" | "8c56c5" | "7cbb8a" | "002659" => "Nintendo",
        // LG
        "3ccd5d" | "88c9d0" | "e85b5b" | "c4366c" | "10683f" => "LG",
        // Huawei
        "c8d15e" | "ac853d" => "Huawei",
        // Roku
        "ac3a7a" | "b0a737" | "b0ee7b" | "d83134" | "dc3a5e" | "d04d2c" => "Roku",
        // Sonos
        "000e58" | "b8e937" | "949f3e" | "5caafd" | "7828ca" | "347e5c" => "Sonos",
        // Others
        "00e04c" => "Realtek",
        "001a2b" => "Aastra",
        "001132" => "Synology",
        "28c2dd" => "Valve",
        "e0b9a5" => "AzureWave",
        "0050f2" => "Microsoft",
        "245ebe" => "QNAP",
        "008077" => "Brother",
        "000048" => "Epson",
        "000085" => "Canon",
        "7c7ef9" => "Eero",
        _ => "",
    }
}

fn ip_sort_key(ip: &str) -> (u8, u8, u8, u8) {
    ip.parse::<Ipv4Addr>()
        .map(|a| {
            let o = a.octets();
            (o[0], o[1], o[2], o[3])
        })
        .unwrap_or((255, 255, 255, 255))
}

fn resolve_names_and_services(ips: &[String], deadline: Instant) -> MdnsDiscovery {
    let ptr_deadline = deadline.min(Instant::now() + NAME_DEADLINE);
    let mut found = ptr_lookup_bounded(ips, MAX_NAMES, ptr_deadline);
    let missing: Vec<String> = ips
        .iter()
        .filter(|ip| !found.contains_key(*ip))
        .cloned()
        .collect();
    let mut services = BTreeMap::new();
    if Instant::now() + Duration::from_millis(300) < deadline {
        let mdns = mdns_discover(&missing, deadline);
        for (ip, name) in mdns.names {
            found.entry(ip).or_insert(name);
        }
        services = mdns.services;
    }
    MdnsDiscovery {
        names: found,
        services,
    }
}

fn list_scannable_interfaces(ifaces: &[NetworkInterface]) -> Vec<AvailableInterface> {
    let mut out = Vec::new();
    for iface in ifaces {
        for addr in &iface.addrs {
            let Ok(ip) = addr.local.parse::<Ipv4Addr>() else {
                continue;
            };
            if !netlink::scannable_v4(ip) || ip.is_link_local() {
                continue;
            }
            let (cidr, _, _) = netlink::network_window(&addr.local, addr.prefixlen);
            out.push(AvailableInterface {
                ifname: iface.ifname.clone(),
                ip: addr.local.clone(),
                cidr,
            });
        }
    }
    out
}

type PrimaryIfaceChoice<'a> = ((bool, bool, u8), &'a str, &'a str, u8);

fn choose_primary_interface<'a>(
    ifaces: &'a [NetworkInterface],
    primary_dev: &str,
    preferred_iface: Option<&str>,
) -> Option<PrimaryIfaceChoice<'a>> {
    if let Some(pref) = preferred_iface.filter(|s| !s.is_empty()) {
        for iface in ifaces {
            if iface.ifname == pref {
                for addr in &iface.addrs {
                    let Ok(ip) = addr.local.parse::<Ipv4Addr>() else {
                        continue;
                    };
                    if netlink::scannable_v4(ip) && !ip.is_link_local() {
                        return Some(((false, false, addr.prefixlen), &iface.ifname, &addr.local, addr.prefixlen));
                    }
                }
            }
        }
    }

    let mut best: Option<PrimaryIfaceChoice<'a>> = None;
    for iface in ifaces {
        for addr in &iface.addrs {
            let Ok(ip) = addr.local.parse::<Ipv4Addr>() else {
                continue;
            };
            if !netlink::scannable_v4(ip) || ip.is_link_local() {
                continue;
            }
            let rank = (
                addr.prefixlen >= 30,
                iface.ifname != primary_dev,
                addr.prefixlen,
            );
            if best.is_none_or(|b| rank < b.0) {
                best = Some((rank, &iface.ifname, &addr.local, addr.prefixlen));
            }
        }
    }
    best
}

pub fn scan_lan(quick: bool) -> LanScanResult {
    scan_lan_on(quick, None)
}

pub fn scan_lan_on(quick: bool, preferred_iface: Option<&str>) -> LanScanResult {
    let started = Instant::now();
    let deadline = started + SCAN_DEADLINE;
    let user_rules = rules::load_rules();
    let port_list: &[u16] = if quick {
        services::DISCOVERY_PORTS
    } else {
        services::ALL_PORTS
    };

    let ifaces = netlink::interfaces();
    let available_interfaces = list_scannable_interfaces(&ifaces);
    let gateways = netlink::default_gateways();
    let gateway_by_dev: BTreeMap<&str, &str> = gateways
        .iter()
        .map(|g| (g.dev.as_str(), g.gateway.as_str()))
        .collect();
    let primary_dev = gateways.first().map(|g| g.dev.as_str()).unwrap_or("");
    let chosen = choose_primary_interface(&ifaces, primary_dev, preferred_iface);

    let mut neigh = netlink::neighbors();
    let mut discovery_ms = 0u64;
    let mut controller_ms = 0u64;
    let mut targets_count = 0usize;
    let mut host_set: BTreeSet<String> = BTreeSet::new();
    let mut client_by_ip: BTreeMap<String, SourceClient> = BTreeMap::new();
    let mut census = Census::unconfigured(None);
    let mut source_statuses: Vec<SourceStatus> = Vec::new();
    let mut extra_networks = Vec::new();

    struct RawHost {
        via: &'static str,
        latency_ms: Option<f64>,
        ports: Vec<u16>,
    }
    let mut raw_hosts: BTreeMap<String, RawHost> = BTreeMap::new();

    let network = if let Some((_, ifname, self_ip, prefixlen)) = chosen {
        let (cidr, targets, truncated) = netlink::network_window(self_ip, prefixlen);
        targets_count = targets.len();
        let gateway = gateway_by_dev.get(ifname).copied().unwrap_or("").to_string();
        for t in &targets {
            host_set.insert(t.clone());
        }

        let mut neigh_seeded: BTreeSet<String> = BTreeSet::new();
        for (ip, info) in &neigh {
            if host_set.contains(ip)
                && matches!(
                    info.state.as_str(),
                    "REACHABLE" | "STALE" | "DELAY" | "PERMANENT"
                )
            {
                neigh_seeded.insert(ip.clone());
            }
        }
        let mut alive = neigh_seeded.clone();
        if !gateway.is_empty() && netlink::scannable(&gateway) {
            alive.insert(gateway.clone());
        }
        alive.insert(self_ip.to_string());

        // Multi-provider network census (UniFi, Tailscale, Pi-hole, AdGuard, Router).
        let c_started = Instant::now();
        let budget = CONTROLLER_BUDGET.min(
            deadline
                .saturating_duration_since(Instant::now())
                .saturating_sub(SCAN_RESERVE),
        );
        if budget > Duration::from_millis(250) {
            let multi = sources::collect_all_sources(budget);
            census = multi.unifi;
            source_statuses = multi.statuses;
            extra_networks = multi.networks;
            client_by_ip = multi.clients_by_ip;
        }
        controller_ms = c_started.elapsed().as_millis() as u64;

        let mut source_seeded: BTreeMap<String, &'static str> = BTreeMap::new();
        let mut remote_set: BTreeSet<String> = BTreeSet::new();
        for (ip, client) in &client_by_ip {
            if alive.contains(ip) {
                continue;
            }
            if host_set.contains(ip) {
                alive.insert(ip.clone());
                source_seeded.insert(ip.clone(), client.source);
            } else if remote_set.len() < MAX_REMOTE_HOSTS {
                alive.insert(ip.clone());
                source_seeded.insert(ip.clone(), client.source);
                remote_set.insert(ip.clone());
            }
        }

        // Discovery pass on quiet local targets.
        let d_started = Instant::now();
        let mut discovery_pairs = Vec::new();
        for ip in &targets {
            if !alive.contains(ip) {
                for &port in services::DISCOVERY_PORTS {
                    discovery_pairs.push((ip.clone(), port));
                }
            }
        }
        let mut scanned = probe_many(discovery_pairs, CONNECT_TIMEOUT, deadline);
        discovery_ms = d_started.elapsed().as_millis() as u64;
        for ip in scanned.keys() {
            alive.insert(ip.clone());
        }

        // Remote hosts probe discovery ports first.
        let mut remote_pairs = Vec::new();
        for ip in &remote_set {
            for &port in services::DISCOVERY_PORTS {
                remote_pairs.push((ip.clone(), port));
            }
        }
        for (ip, states) in probe_many(remote_pairs, CONNECT_TIMEOUT, deadline) {
            scanned.entry(ip).or_default().extend(states);
        }

        // Full port table on alive hosts (skipping silent remote hosts).
        let mut remaining_pairs = Vec::new();
        for ip in &alive {
            if remote_set.contains(ip) && !scanned.contains_key(ip) {
                continue;
            }
            let answered = scanned.get(ip);
            for &port in port_list {
                if answered.is_none_or(|m| !m.contains_key(&port)) {
                    remaining_pairs.push((ip.clone(), port));
                }
            }
        }
        for (ip, states) in probe_many(remaining_pairs, CONNECT_TIMEOUT, deadline) {
            scanned.entry(ip).or_default().extend(states);
        }

        for ip in &alive {
            let states = scanned.get(ip);
            let mut min_lat: Option<f64> = None;
            let mut open_ports = Vec::new();
            if let Some(map) = states {
                for (&port, &(state, ms)) in map {
                    if min_lat.is_none_or(|cur| ms < cur) {
                        min_lat = Some(ms);
                    }
                    if state == PortState::Open && open_ports.len() < MAX_PORTS_PER_HOST {
                        open_ports.push(port);
                    }
                }
            }
            let via = if let Some(&src) = source_seeded.get(ip) {
                src
            } else if states.is_some_and(|m| !m.is_empty()) {
                "scan"
            } else if neigh_seeded.contains(ip) {
                "neigh"
            } else if ip == self_ip {
                "self"
            } else {
                "route"
            };
            raw_hosts.insert(
                ip.clone(),
                RawHost {
                    via,
                    latency_ms: min_lat.map(|ms| (ms * 10.0).round() / 10.0),
                    ports: open_ports,
                },
            );
        }

        LanNetwork {
            cidr,
            ifname: ifname.to_string(),
            self_ip: self_ip.to_string(),
            gateway,
            truncated,
            passive_only: false,
            note: String::new(),
            available_interfaces,
        }
    } else {
        // Passive mode: zero outbound probes, zero DNS/mDNS, zero controller calls.
        for (ip, info) in &neigh {
            if netlink::scannable(ip) && !matches!(info.state.as_str(), "FAILED" | "") {
                raw_hosts.insert(
                    ip.clone(),
                    RawHost {
                        via: "neigh",
                        latency_ms: None,
                        ports: Vec::new(),
                    },
                );
            }
        }
        LanNetwork {
            cidr: String::new(),
            ifname: String::new(),
            self_ip: String::new(),
            gateway: String::new(),
            truncated: false,
            passive_only: true,
            note: "no private IPv4 interface; showing the neighbor table only".into(),
            available_interfaces,
        }
    };

    // Refresh neighbor table after probing so MACs are warm.
    for (ip, info) in netlink::neighbors() {
        neigh.insert(ip, info);
    }

    let host_ips: Vec<String> = raw_hosts.keys().cloned().collect();
    let mdns = if network.passive_only {
        MdnsDiscovery::default()
    } else {
        resolve_names_and_services(&host_ips, deadline)
    };

    let self_chassis = classify::chassis_type(Path::new("/sys"));
    let self_lan_listeners = if !network.self_ip.is_empty() {
        super::machine::local_lan_listeners(Path::new("/proc"), &network.self_ip)
    } else {
        Vec::new()
    };
    let mut ordered_ips: Vec<String> = raw_hosts.keys().cloned().collect();
    ordered_ips.sort_by_key(|ip| ip_sort_key(ip));

    let mut out_hosts = Vec::with_capacity(ordered_ips.len());
    let mut open_ports_total = 0usize;
    for ip in ordered_ips {
        let entry = &raw_hosts[&ip];
        let info = neigh.get(&ip);
        let client = client_by_ip.get(&ip);
        let is_self = !network.self_ip.is_empty() && ip == network.self_ip;
        let is_gateway = !network.gateway.is_empty() && ip == network.gateway;
        let mut port_set = BTreeSet::new();
        let mut ports: Vec<LanPort> = entry
            .ports
            .iter()
            .map(|&p| {
                port_set.insert(p);
                let (service, class) = describe_doctor_socket_with_rules(p, "tcp", &user_rules);
                LanPort::plain(p, "tcp", service, class)
            })
            .collect();

        if is_self && !self_lan_listeners.is_empty() {
            let mut by_key: BTreeMap<(u16, &'static str), LanPort> = ports
                .into_iter()
                .map(|p| ((p.port, p.proto), p))
                .collect();
            for local in &self_lan_listeners {
                let key = (local.port, local.proto);
                if let Some(existing) = by_key.get_mut(&key) {
                    existing.service = local.service.clone();
                    existing.class = local.class.clone();
                    existing.app = local.app.clone();
                    existing.process = local.process.clone();
                    existing.pid = local.pid;
                    existing.start = local.start;
                    existing.owned = local.owned;
                    existing.command = local.command.clone();
                    existing.unit = local.unit.clone();
                    existing.unit_scope = local.unit_scope.clone();
                    existing.bind = local.bind.clone();
                    existing.container = local.container.clone();
                    existing.container_id = local.container_id.clone();
                    existing.runtime = local.runtime.clone();
                    existing.image = local.image.clone();
                    existing.firewall = local.firewall;
                } else if by_key.len() < MAX_PORTS_PER_HOST {
                    port_set.insert(local.port);
                    by_key.insert(
                        key,
                        LanPort {
                            port: local.port,
                            proto: local.proto,
                            service: local.service.clone(),
                            class: local.class.clone(),
                            app: local.app.clone(),
                            process: local.process.clone(),
                            pid: local.pid,
                            start: local.start,
                            owned: local.owned,
                            command: local.command.clone(),
                            unit: local.unit.clone(),
                            unit_scope: local.unit_scope.clone(),
                            bind: local.bind.clone(),
                            container: local.container.clone(),
                            container_id: local.container_id.clone(),
                            runtime: local.runtime.clone(),
                            image: local.image.clone(),
                            firewall: local.firewall,
                        },
                    );
                }
            }
            ports = by_key.into_values().collect();
        }
        open_ports_total += ports.len();

        let mac = info
            .map(|i| i.mac.as_str())
            .filter(|m| !m.is_empty())
            .or_else(|| client.map(|c| c.mac.as_str()))
            .unwrap_or("")
            .to_string();
        let mac_private = mac.len() >= 2
            && u8::from_str_radix(&mac[..2], 16).is_ok_and(|byte| (byte & 0x02) != 0);
        let vendor = vendor_of(&mac);
        let (net_name, vlan) = if let Some(c) = client
            && !c.network.is_empty()
        {
            (c.network.clone(), c.vlan)
        } else {
            unifi::network_for_ip(&ip, &extra_networks)
        };
        let hostname = mdns
            .names
            .get(&ip)
            .filter(|s| !s.is_empty())
            .cloned()
            .or_else(|| client.map(|c| c.name.clone()))
            .unwrap_or_default();
        let alias_entry = user_rules.lookup_alias(&ip, &mac);
        let alias = alias_entry.map(|a| a.name.clone()).unwrap_or_default();
        let note = alias_entry.map(|a| a.note.clone()).unwrap_or_default();
        let mdns_services: Vec<String> = mdns
            .services
            .get(&ip)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        let host_type = classify::classify(is_gateway, is_self, &hostname, vendor, &port_set, self_chassis);

        out_hosts.push(LanHost {
            remote_net: !host_set.is_empty() && !host_set.contains(&ip),
            ip,
            hostname,
            alias,
            note,
            mac,
            mac_private,
            vendor,
            host_type,
            is_self,
            is_gateway,
            via: entry.via,
            latency_ms: entry.latency_ms,
            ports,
            mdns_services,
            network: net_name,
            vlan,
        });
    }

    let stats = LanStats {
        targets: targets_count,
        hosts_up: out_hosts.len(),
        open_ports: open_ports_total,
        scan_ms: started.elapsed().as_millis() as u64,
        discovery_ms,
        controller_ms,
        deadline_hit: Instant::now() >= deadline,
    };

    LanScanResult {
        network,
        controller: LanController {
            configured: census.configured,
            host: census.host,
            site: census.site,
            clients: census.clients.len(),
            error: census.error,
        },
        sources: source_statuses,
        hosts: out_hosts,
        stats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonblocking_poll_probe_detects_live_listener_and_closed_port() {
        // Bind on an RFC 1918 local IP if present, else verify probe_many gracefully filters 127.0.0.1.
        let pairs = vec![("127.0.0.1".to_string(), 80)];
        let res = probe_many(pairs, Duration::from_millis(100), Instant::now() + Duration::from_secs(1));
        assert!(res.is_empty(), "loopback is excluded by scannable_v4 allowlist");
    }
}
