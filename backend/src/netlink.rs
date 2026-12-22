//! Direct Linux network inspection via Netlink, getifaddrs, and /proc/net.
//!
//! Eliminates `ss` and `ip` subprocess spawns on both Ports and Port Doctor.

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::util::truncate;

pub const MAX_SCAN_HOSTS: usize = 256;
pub const SCAN_PREFIX_FLOOR: u8 = 24;

// Netlink constants (Linux uapi/linux/netlink.h, sock_diag.h, inet_diag.h, rtnetlink.h, neighbour.h)
const NETLINK_ROUTE: libc::c_int = 0;
const NETLINK_SOCK_DIAG: libc::c_int = 4;

const NLMSG_NOOP: u16 = 1;
const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;

const NLM_F_REQUEST: u16 = 0x01;
const NLM_F_DUMP: u16 = 0x300;

const SOCK_DIAG_BY_FAMILY: u16 = 20;
const RTM_GETNEIGH: u16 = 30;

const TCP_LISTEN: u32 = 1 << 10;
const TCP_CLOSE: u32 = 1 << 7; // UDP bound/unconnected state in kernel inet_diag

const NDA_DST: u16 = 1;
const NDA_LLADDR: u16 = 2;

const NUD_INCOMPLETE: u16 = 0x01;
const NUD_REACHABLE: u16 = 0x02;
const NUD_STALE: u16 = 0x04;
const NUD_DELAY: u16 = 0x08;
const NUD_PROBE: u16 = 0x10;
const NUD_FAILED: u16 = 0x20;
const NUD_NOARP: u16 = 0x40;
const NUD_PERMANENT: u16 = 0x80;

const NLMSG_HDR_LEN: usize = 16;
const NLMSG_ERR_LEN: usize = 20;
const INET_DIAG_MSG_LEN: usize = 72;
const NDMSG_LEN: usize = 12;

/// One listening/bound socket returned by `NETLINK_SOCK_DIAG` (or `/proc/net` fallback).
#[derive(Clone, Debug)]
pub struct ListeningSocket {
    pub proto: &'static str,
    pub address: String,
    pub port: u16,
    pub interface: String,
    pub inode: u64,
}

/// One IPv4 interface address.
#[derive(Clone, Debug)]
pub struct IfaceAddr {
    pub local: String,
    pub prefixlen: u8,
}

/// One UP, non-loopback IPv4 interface.
#[derive(Clone, Debug)]
pub struct NetworkInterface {
    pub ifname: String,
    pub addrs: Vec<IfaceAddr>,
}

/// One IPv4 default gateway entry.
#[derive(Clone, Debug)]
pub struct DefaultGateway {
    pub gateway: String,
    pub dev: String,
}

/// One neighbor/ARP cache entry.
#[derive(Clone, Debug)]
pub struct NeighborEntry {
    pub mac: String,
    pub dev: String,
    pub state: String,
}

/// RAII wrapper for a raw file descriptor.
struct OwnedFd(libc::c_int);

impl Drop for OwnedFd {
    fn drop(&mut self) {
        if self.0 >= 0 {
            unsafe {
                libc::close(self.0);
            }
        }
    }
}

fn nl_align(len: usize) -> usize {
    (len + 3) & !3
}

fn open_netlink(protocol: libc::c_int) -> io::Result<OwnedFd> {
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            protocol,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let tv = libc::timeval {
        tv_sec: 2,
        tv_usec: 0,
    };
    unsafe {
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&tv as *const libc::timeval).cast(),
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        if libc::bind(
            fd,
            (&addr as *const libc::sockaddr_nl).cast(),
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        ) < 0
        {
            let err = io::Error::last_os_error();
            libc::close(fd);
            return Err(err);
        }
    }
    Ok(OwnedFd(fd))
}

fn netlink_dump(
    protocol: libc::c_int,
    msg_type: u16,
    body: &[u8],
    mut on_msg: impl FnMut(&[u8]),
) -> io::Result<()> {
    let fd = open_netlink(protocol)?;
    let total_len = NLMSG_HDR_LEN + body.len();
    let mut req = Vec::with_capacity(total_len);
    req.extend_from_slice(&(total_len as u32).to_ne_bytes());
    req.extend_from_slice(&msg_type.to_ne_bytes());
    req.extend_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    req.extend_from_slice(&1u32.to_ne_bytes()); // seq
    req.extend_from_slice(&0u32.to_ne_bytes()); // pid
    req.extend_from_slice(body);

    let sent = unsafe { libc::send(fd.0, req.as_ptr().cast(), req.len(), 0) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }

    let mut buf = vec![0u8; 65_536];
    let mut count = 0usize;
    loop {
        let n = unsafe { libc::recv(fd.0, buf.as_mut_ptr().cast(), buf.len(), 0) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if n == 0 {
            break;
        }
        let mut offset = 0usize;
        let len = n as usize;
        let mut done = false;
        while offset + NLMSG_HDR_LEN <= len {
            let hdr = &buf[offset..offset + NLMSG_HDR_LEN];
            let nl_len = u32::from_ne_bytes(hdr[0..4].try_into().unwrap()) as usize;
            let nl_type = u16::from_ne_bytes(hdr[4..6].try_into().unwrap());
            if nl_len < NLMSG_HDR_LEN || offset + nl_len > len {
                break;
            }
            let payload = &buf[offset + NLMSG_HDR_LEN..offset + nl_len];
            match nl_type {
                NLMSG_DONE => {
                    done = true;
                    break;
                }
                NLMSG_ERROR => {
                    if nl_len >= NLMSG_ERR_LEN {
                        let code = i32::from_ne_bytes(payload[0..4].try_into().unwrap());
                        if code != 0 {
                            return Err(io::Error::from_raw_os_error(-code));
                        }
                    }
                    done = true;
                    break;
                }
                NLMSG_NOOP => {}
                _ => {
                    count += 1;
                    if count > 65_536 {
                        done = true;
                        break;
                    }
                    on_msg(payload);
                }
            }
            offset += nl_align(nl_len);
        }
        if done {
            break;
        }
    }
    Ok(())
}

fn if_index_to_name(index: u32) -> String {
    if index == 0 {
        return String::new();
    }
    let mut name = [0 as libc::c_char; libc::IFNAMSIZ];
    let res = unsafe { libc::if_indextoname(index, name.as_mut_ptr()) };
    if res.is_null() {
        return String::new();
    }
    let text = unsafe { CStr::from_ptr(name.as_ptr()) }.to_string_lossy();
    truncate(&text, 64)
}

fn format_ipv6(bytes: [u8; 16]) -> String {
    Ipv6Addr::from(bytes).to_string()
}

fn diag_dump_one(
    family: u8,
    ipproto: u8,
    states: u32,
    proto_label: &'static str,
    out: &mut Vec<ListeningSocket>,
) -> io::Result<()> {
    // inet_diag_req_v2: family(1) protocol(1) ext(1) pad(1) states(4) sockid(48) = 56 bytes
    let mut req = [0u8; 56];
    req[0] = family;
    req[1] = ipproto;
    req[4..8].copy_from_slice(&states.to_ne_bytes());

    netlink_dump(NETLINK_SOCK_DIAG, SOCK_DIAG_BY_FAMILY, &req, |payload| {
        if payload.len() < INET_DIAG_MSG_LEN {
            return;
        }
        let msg_family = payload[0];
        let sport_be = u16::from_be_bytes([payload[4], payload[5]]);
        if sport_be == 0 {
            return;
        }
        let src = &payload[8..24];
        let iface_idx = u32::from_ne_bytes(payload[40..44].try_into().unwrap());
        // struct inet_diag_msg: family/state/timer/retrans (4) + sockid (48)
        // + expires/rqueue/wqueue/uid (16) = 68; idiag_inode is bytes 68..72.
        let inode = u32::from_ne_bytes(payload[68..72].try_into().unwrap()) as u64;

        let address = if msg_family == libc::AF_INET as u8 {
            Ipv4Addr::new(src[0], src[1], src[2], src[3]).to_string()
        } else if msg_family == libc::AF_INET6 as u8 {
            let mut b = [0u8; 16];
            b.copy_from_slice(src);
            format_ipv6(b)
        } else {
            return;
        };

        out.push(ListeningSocket {
            proto: proto_label,
            address,
            port: sport_be,
            interface: if_index_to_name(iface_idx),
            inode,
        });
    })
}

/// Query all listening TCP (and optionally bound UDP) sockets via `NETLINK_SOCK_DIAG`,
/// falling back to `/proc/net/{tcp,tcp6,udp,udp6}` if netlink is unavailable.
pub fn query_listening_sockets(include_udp: bool) -> io::Result<Vec<ListeningSocket>> {
    let mut sockets = Vec::new();
    let specs: Vec<(u8, u8, u32, &'static str)> = if include_udp {
        vec![
            (libc::AF_INET as u8, libc::IPPROTO_TCP as u8, TCP_LISTEN, "tcp"),
            (libc::AF_INET6 as u8, libc::IPPROTO_TCP as u8, TCP_LISTEN, "tcp"),
            (libc::AF_INET as u8, libc::IPPROTO_UDP as u8, TCP_CLOSE, "udp"),
            (libc::AF_INET6 as u8, libc::IPPROTO_UDP as u8, TCP_CLOSE, "udp"),
        ]
    } else {
        vec![
            (libc::AF_INET as u8, libc::IPPROTO_TCP as u8, TCP_LISTEN, "tcp"),
            (libc::AF_INET6 as u8, libc::IPPROTO_TCP as u8, TCP_LISTEN, "tcp"),
        ]
    };

    for (family, ipproto, states, label) in specs {
        if let Err(err) = diag_dump_one(family, ipproto, states, label, &mut sockets) {
            let raw = err.raw_os_error().unwrap_or(0);
            if matches!(raw, libc::EPROTONOSUPPORT | libc::EPERM | libc::EACCES | libc::ENOENT) {
                return Ok(proc_net_listening_fallback(include_udp));
            }
            return Err(err);
        }
    }
    Ok(sockets)
}

fn proc_net_listening_fallback(include_udp: bool) -> Vec<ListeningSocket> {
    let mut out = Vec::new();
    let mut files = vec![
        ("/proc/net/tcp", false, "tcp"),
        ("/proc/net/tcp6", true, "tcp"),
    ];
    if include_udp {
        files.push(("/proc/net/udp", false, "udp"));
        files.push(("/proc/net/udp6", true, "udp"));
    }
    for (path, v6, proto) in files {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for line in text.lines().skip(1).take(65_536) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 10 {
                continue;
            }
            let Some((ip, port)) = decode_proc_endpoint(parts[1], v6) else {
                continue;
            };
            let Some((_rip, rport)) = decode_proc_endpoint(parts[2], v6) else {
                continue;
            };
            let state = parts[3];
            let keep = if proto == "tcp" {
                state.eq_ignore_ascii_case("0A")
            } else {
                rport == 0
            };
            if !keep {
                continue;
            }
            let inode = parts[9].parse::<u64>().unwrap_or(0);
            out.push(ListeningSocket {
                proto,
                address: ip.to_string(),
                port,
                interface: String::new(),
                inode,
            });
        }
    }
    out
}

/// Decode a `/proc/net` hex `IP:PORT` endpoint.
pub fn decode_proc_endpoint(text: &str, v6: bool) -> Option<(IpAddr, u16)> {
    let (host, port_hex) = text.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let ip = decode_proc_ip(host, v6)?;
    Some((ip, port))
}

/// Decode a `/proc/net` hex IP address, unwrapping IPv4-mapped IPv6 addresses.
pub fn decode_proc_ip(hex: &str, v6: bool) -> Option<IpAddr> {
    if v6 {
        if hex.len() != 32 {
            return None;
        }
        let mut bytes = [0u8; 16];
        for i in 0..4 {
            let start = i * 8;
            let word = u32::from_str_radix(&hex[start..start + 8], 16).ok()?;
            bytes[i * 4..i * 4 + 4].copy_from_slice(&word.to_ne_bytes());
        }
        let addr = Ipv6Addr::from(bytes);
        if let Some(v4) = addr.to_ipv4_mapped() {
            Some(IpAddr::V4(v4))
        } else {
            Some(IpAddr::V6(addr))
        }
    } else {
        if hex.len() != 8 {
            return None;
        }
        let word = u32::from_str_radix(hex, 16).ok()?;
        Some(IpAddr::V4(Ipv4Addr::from(word.to_ne_bytes())))
    }
}

/// Enumerate UP, non-loopback IPv4 interfaces via `getifaddrs()`.
pub fn interfaces() -> Vec<NetworkInterface> {
    struct IfAddrsGuard(*mut libc::ifaddrs);
    impl Drop for IfAddrsGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    libc::freeifaddrs(self.0);
                }
            }
        }
    }

    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 || head.is_null() {
        return Vec::new();
    }
    let _guard = IfAddrsGuard(head);

    let mut by_name: BTreeMap<String, Vec<IfaceAddr>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();

    let mut cur = head;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;

        let flags = ifa.ifa_flags as libc::c_int;
        if flags & libc::IFF_LOOPBACK != 0 || flags & libc::IFF_UP == 0 {
            continue;
        }
        if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
            continue;
        }
        let family = unsafe { (*ifa.ifa_addr).sa_family as libc::c_int };
        if family != libc::AF_INET {
            continue;
        }
        let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
        let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
        let prefixlen = if !ifa.ifa_netmask.is_null() {
            let mask_sin = unsafe { &*(ifa.ifa_netmask as *const libc::sockaddr_in) };
            u32::from_be(mask_sin.sin_addr.s_addr).leading_ones() as u8
        } else {
            32
        };

        let raw_name = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_string_lossy();
        let ifname: String = raw_name.chars().take(32).collect();
        if ifname.is_empty() {
            continue;
        }
        let entry = by_name.entry(ifname.clone()).or_insert_with(|| {
            if order.len() < 64 {
                order.push(ifname);
            }
            Vec::new()
        });
        if entry.len() < 8 {
            entry.push(IfaceAddr {
                local: ip.to_string(),
                prefixlen: prefixlen.min(32),
            });
        }
    }

    order
        .into_iter()
        .filter_map(|ifname| {
            let addrs = by_name.remove(&ifname)?;
            (!addrs.is_empty()).then_some(NetworkInterface { ifname, addrs })
        })
        .collect()
}

/// Parse IPv4 default gateways from `/proc/net/route`.
pub fn default_gateways() -> Vec<DefaultGateway> {
    let Ok(text) = fs::read_to_string("/proc/net/route") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        if out.len() >= 8 {
            break;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 8 {
            continue;
        }
        if parts[1] != "00000000" || parts[7] != "00000000" {
            continue;
        }
        let Ok(flags) = u32::from_str_radix(parts[3], 16) else {
            continue;
        };
        if flags & 0x02 == 0 {
            continue;
        }
        let Ok(gw_word) = u32::from_str_radix(parts[2], 16) else {
            continue;
        };
        let gw = Ipv4Addr::from(gw_word.to_ne_bytes());
        let dev: String = parts[0].chars().take(32).collect();
        out.push(DefaultGateway {
            gateway: gw.to_string(),
            dev,
        });
    }
    out
}

fn nud_state_name(state: u16) -> &'static str {
    if state & NUD_PERMANENT != 0 {
        "PERMANENT"
    } else if state & NUD_REACHABLE != 0 {
        "REACHABLE"
    } else if state & NUD_STALE != 0 {
        "STALE"
    } else if state & NUD_DELAY != 0 {
        "DELAY"
    } else if state & NUD_PROBE != 0 {
        "PROBE"
    } else if state & NUD_FAILED != 0 {
        "FAILED"
    } else if state & NUD_NOARP != 0 {
        "NOARP"
    } else if state & NUD_INCOMPLETE != 0 {
        "INCOMPLETE"
    } else {
        ""
    }
}

/// Query the kernel IPv4 neighbor (ARP) table via `NETLINK_ROUTE` `RTM_GETNEIGH`.
pub fn neighbors() -> BTreeMap<String, NeighborEntry> {
    // ndmsg: family(1) pad1(1) pad2(2) ifindex(4) state(2) flags(1) type(1) = 12 bytes
    let mut req = [0u8; NDMSG_LEN];
    req[0] = libc::AF_INET as u8;

    let mut out = BTreeMap::new();
    let _ = netlink_dump(NETLINK_ROUTE, RTM_GETNEIGH, &req, |payload| {
        if out.len() >= 1024 || payload.len() < NDMSG_LEN {
            return;
        }
        let ifindex = i32::from_ne_bytes(payload[4..8].try_into().unwrap());
        let state = u16::from_ne_bytes(payload[8..10].try_into().unwrap());
        let mut dst: Option<Ipv4Addr> = None;
        let mut mac = String::new();

        let mut offset = NDMSG_LEN;
        while offset + 4 <= payload.len() {
            let rta_len = u16::from_ne_bytes(payload[offset..offset + 2].try_into().unwrap()) as usize;
            let rta_type = u16::from_ne_bytes(payload[offset + 2..offset + 4].try_into().unwrap());
            if rta_len < 4 || offset + rta_len > payload.len() {
                break;
            }
            let val = &payload[offset + 4..offset + rta_len];
            match rta_type {
                NDA_DST if val.len() == 4 => {
                    dst = Some(Ipv4Addr::new(val[0], val[1], val[2], val[3]));
                }
                NDA_LLADDR if val.len() == 6 => {
                    mac = format!(
                        "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                        val[0], val[1], val[2], val[3], val[4], val[5]
                    );
                }
                _ => {}
            }
            offset += nl_align(rta_len);
        }

        if let Some(ip) = dst {
            let dev = if ifindex > 0 {
                if_index_to_name(ifindex as u32)
            } else {
                String::new()
            };
            out.insert(
                ip.to_string(),
                NeighborEntry {
                    mac,
                    dev: truncate(&dev, 32),
                    state: nud_state_name(state).to_string(),
                },
            );
        }
    });
    out
}

/// Explicit RFC 1918 + CGNAT + link-local allowlist matching `port_doctor/net.py`.
pub fn scannable(ip: &str) -> bool {
    let Ok(addr) = ip.parse::<Ipv4Addr>() else {
        return false;
    };
    scannable_v4(addr)
}

pub fn scannable_v4(addr: Ipv4Addr) -> bool {
    let o = addr.octets();
    o[0] == 10
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 100 && (64..=127).contains(&o[1]))
        || (o[0] == 169 && o[1] == 254)
}

/// Return `(cidr, host_ips, truncated)` for an interface address, collapsing
/// prefixes wider than `/24` to the `/24` containing `local`.
pub fn network_window(local: &str, prefixlen: u8) -> (String, Vec<String>, bool) {
    let addr = local.parse::<Ipv4Addr>().unwrap_or(Ipv4Addr::UNSPECIFIED);
    let effective = prefixlen.clamp(SCAN_PREFIX_FLOOR, 32);
    let mut truncated = effective != prefixlen;
    let ip_u32 = u32::from(addr);
    let mask = if effective == 0 {
        0
    } else {
        u32::MAX << (32 - effective)
    };
    let net_u32 = ip_u32 & mask;
    let bcast_u32 = net_u32 | !mask;
    let cidr = format!("{}/{}", Ipv4Addr::from(net_u32), effective);

    let mut hosts = Vec::new();
    if effective < 31 {
        let mut cur = net_u32.saturating_add(1);
        while cur < bcast_u32 {
            if hosts.len() >= MAX_SCAN_HOSTS {
                truncated = true;
                break;
            }
            hosts.push(Ipv4Addr::from(cur).to_string());
            cur += 1;
        }
    }
    if hosts.is_empty() {
        hosts.push(addr.to_string());
    }
    (cidr, hosts, truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scannable_matches_explicit_allowlist() {
        assert!(scannable("10.0.0.1"));
        assert!(scannable("172.16.5.1"));
        assert!(scannable("192.168.1.42"));
        assert!(scannable("100.64.0.1"));
        assert!(scannable("169.254.1.2"));
        assert!(!scannable("192.0.2.1"));
        assert!(!scannable("1.1.1.1"));
        assert!(!scannable("127.0.0.1"));
        assert!(!scannable("not-an-ip"));
    }

    #[test]
    fn network_window_collapses_wide_and_handles_point_to_point() {
        let (cidr, hosts, trunc) = network_window("10.20.30.5", 16);
        assert_eq!(cidr, "10.20.30.0/24");
        assert_eq!(hosts.len(), 254);
        assert!(trunc);

        let (cidr, hosts, trunc) = network_window("192.168.1.10", 24);
        assert_eq!(cidr, "192.168.1.0/24");
        assert_eq!(hosts.len(), 254);
        assert!(!trunc);

        let (cidr, hosts, trunc) = network_window("192.168.1.10", 31);
        assert_eq!(cidr, "192.168.1.10/31");
        assert_eq!(hosts, vec!["192.168.1.10"]);
        assert!(!trunc);
    }

    #[test]
    fn decode_proc_ip_unwraps_ipv4_mapped() {
        let addr = decode_proc_ip("0000000000000000FFFF00000100007F", true).unwrap();
        assert_eq!(addr.to_string(), "127.0.0.1");
        let v4 = decode_proc_ip("0100007F", false).unwrap();
        assert_eq!(v4.to_string(), "127.0.0.1");
    }

    #[test]
    fn query_listening_sockets_reports_real_socket_inode() {
        use std::os::unix::io::AsRawFd;

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let link = fs::read_link(format!("/proc/self/fd/{}", listener.as_raw_fd())).unwrap();
        let expected_inode: u64 = link
            .to_str()
            .unwrap()
            .strip_prefix("socket:[")
            .unwrap()
            .strip_suffix(']')
            .unwrap()
            .parse()
            .unwrap();

        let sockets = query_listening_sockets(false).unwrap();
        let found = sockets
            .iter()
            .find(|s| s.proto == "tcp" && s.port == port && s.address == "127.0.0.1")
            .expect("bound loopback listener should appear in query_listening_sockets");
        assert!(found.inode > 0);
        assert_eq!(found.inode, expected_inode);
    }
}
