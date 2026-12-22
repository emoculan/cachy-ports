//! Bounded PTR reverse DNS (with TTL cache), mDNS reverse lookups, and
//! passive DNS-SD mDNS service discovery (`_http._tcp.local`, `_ssh._tcp.local`, etc.).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::CStr;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::util::clean_display;

const MDNS_ADDR: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const MDNS_PORT: u16 = 5353;
const MDNS_WINDOW: Duration = Duration::from_millis(1200);
const MAX_PACKETS: usize = 512;
const MAX_PACKET: usize = 9000;
const MAX_NAME: usize = 63;
const PTR_CACHE_TTL: Duration = Duration::from_secs(60);
const PTR_CACHE_MAX: usize = 1024;

const DNSSD_SERVICES: &[&str] = &[
    "_http._tcp.local",
    "_https._tcp.local",
    "_ssh._tcp.local",
    "_smb._tcp.local",
    "_ipp._tcp.local",
    "_googlecast._tcp.local",
];

type PtrCacheMap = HashMap<String, (Instant, Option<String>)>;

fn ptr_cache() -> &'static Mutex<PtrCacheMap> {
    static CACHE: OnceLock<Mutex<PtrCacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Reverse PTR lookup using `getnameinfo` with a 60s in-process TTL cache on
/// detached threads bounded by a shared `Condvar` deadline.
pub fn ptr_lookup_bounded(
    ips: &[String],
    max_names: usize,
    deadline: Instant,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let now = Instant::now();
    if ips.is_empty() || deadline <= now || deadline - now <= Duration::from_millis(50) {
        return out;
    }

    let mut pending = Vec::new();
    if let Ok(mut cache) = ptr_cache().lock() {
        if cache.len() > PTR_CACHE_MAX {
            cache.retain(|_, (ts, _)| now.saturating_duration_since(*ts) < PTR_CACHE_TTL);
        }
        for ip in ips.iter().take(max_names) {
            if let Some((ts, cached)) = cache.get(ip)
                && now.saturating_duration_since(*ts) < PTR_CACHE_TTL
            {
                if let Some(name) = cached {
                    out.insert(ip.clone(), name.clone());
                }
                continue;
            }
            pending.push(ip.clone());
        }
    } else {
        pending.extend(ips.iter().take(max_names).cloned());
    }

    if pending.is_empty() {
        return out;
    }

    let total = pending.len();
    let shared = Arc::new((Mutex::new((Vec::<(String, Option<String>)>::new(), 0usize)), Condvar::new()));

    for ip in pending {
        let shared = Arc::clone(&shared);
        let _ = thread::Builder::new().spawn(move || {
            let found = reverse_resolve_one(&ip).filter(|n| n.len() <= MAX_NAME);
            let (lock, cv) = &*shared;
            if let Ok(mut guard) = lock.lock() {
                guard.0.push((ip, found));
                guard.1 += 1;
                if guard.1 >= total {
                    cv.notify_all();
                }
            }
        });
    }

    let (lock, cv) = &*shared;
    let resolved_batch = if let Ok(mut guard) = lock.lock() {
        while guard.1 < total {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            if rem.is_zero() {
                break;
            }
            let (next_guard, timeout_res) = cv.wait_timeout(guard, rem).unwrap();
            guard = next_guard;
            if timeout_res.timed_out() {
                break;
            }
        }
        guard.0.clone()
    } else {
        Vec::new()
    };

    let stamp = Instant::now();
    if let Ok(mut cache) = ptr_cache().lock() {
        for (ip, name_opt) in &resolved_batch {
            cache.insert(ip.clone(), (stamp, name_opt.clone()));
        }
    }
    for (ip, name_opt) in resolved_batch {
        if let Some(name) = name_opt {
            out.insert(ip, name);
        }
    }
    out
}

fn reverse_resolve_one(ip: &str) -> Option<String> {
    let addr: std::net::IpAddr = ip.parse().ok()?;
    let mut host = [0 as libc::c_char; libc::NI_MAXHOST as usize];
    let rc = match addr {
        std::net::IpAddr::V4(v4) => {
            let sin = libc::sockaddr_in {
                sin_family: libc::AF_INET as libc::sa_family_t,
                sin_port: 0,
                sin_addr: libc::in_addr {
                    s_addr: u32::from(v4).to_be(),
                },
                sin_zero: [0; 8],
            };
            unsafe {
                libc::getnameinfo(
                    (&sin as *const libc::sockaddr_in).cast(),
                    std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
                    host.as_mut_ptr(),
                    host.len() as libc::socklen_t,
                    std::ptr::null_mut(),
                    0,
                    libc::NI_NAMEREQD,
                )
            }
        }
        std::net::IpAddr::V6(v6) => {
            let sin6 = libc::sockaddr_in6 {
                sin6_family: libc::AF_INET6 as libc::sa_family_t,
                sin6_port: 0,
                sin6_flowinfo: 0,
                sin6_addr: libc::in6_addr {
                    s6_addr: v6.octets(),
                },
                sin6_scope_id: 0,
            };
            unsafe {
                libc::getnameinfo(
                    (&sin6 as *const libc::sockaddr_in6).cast(),
                    std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t,
                    host.as_mut_ptr(),
                    host.len() as libc::socklen_t,
                    std::ptr::null_mut(),
                    0,
                    libc::NI_NAMEREQD,
                )
            }
        }
    };
    if rc != 0 {
        return None;
    }
    let name = unsafe { CStr::from_ptr(host.as_ptr()) }
        .to_string_lossy()
        .trim_end_matches('.')
        .to_string();
    (!name.is_empty()).then_some(name)
}

fn encode_name(name: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(name.len() + 2);
    for label in name.split('.') {
        if !label.is_ascii() {
            return None;
        }
        let capped = &label.as_bytes()[..label.len().min(63)];
        out.push(capped.len() as u8);
        out.extend_from_slice(capped);
    }
    out.push(0);
    Some(out)
}

fn read_name(buf: &[u8], offset: usize) -> Option<(String, usize)> {
    let mut labels = Vec::new();
    let mut jumped = false;
    let mut next_offset = offset;
    let mut pos = offset;
    for _ in 0..24 {
        let &length = buf.get(pos)?;
        if length & 0xC0 == 0xC0 {
            let &second = buf.get(pos + 1)?;
            if !jumped {
                next_offset = pos + 2;
                jumped = true;
            }
            pos = (((length & 0x3F) as usize) << 8) | (second as usize);
            continue;
        }
        if length == 0 {
            let end = if jumped { next_offset } else { pos + 1 };
            return Some((labels.join("."), end));
        }
        pos += 1;
        let end = pos.checked_add(length as usize)?;
        let label = buf.get(pos..end)?;
        labels.push(String::from_utf8_lossy(label).into_owned());
        pos = end;
    }
    None
}

fn query_packet(name: &str) -> Option<Vec<u8>> {
    let mut pkt = vec![0u8; 12];
    pkt[4] = 0;
    pkt[5] = 1; // qdcount = 1
    pkt.extend_from_slice(&encode_name(name)?);
    pkt.extend_from_slice(&12u16.to_be_bytes()); // PTR
    pkt.extend_from_slice(&0x8001u16.to_be_bytes()); // IN + QU (unicast reply)
    Some(pkt)
}

fn reverse_name(ip: &str) -> Option<String> {
    let addr: Ipv4Addr = ip.parse().ok()?;
    let o = addr.octets();
    Some(format!("{}.{}.{}.{}.in-addr.arpa", o[3], o[2], o[1], o[0]))
}

#[derive(Default, Debug)]
pub struct MdnsDiscovery {
    /// IPv4 -> resolved mDNS hostname (`foo.local`)
    pub names: BTreeMap<String, String>,
    /// IPv4 -> discovered DNS-SD advertised service types (e.g. `http`, `ssh`, `ipp`)
    pub services: BTreeMap<String, BTreeSet<String>>,
}

pub fn parse_mdns_answers(
    buf: &[u8],
    wanted: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut disc = MdnsDiscovery::default();
    parse_mdns_packet(buf, wanted, &mut disc);
    disc.names
}

fn parse_mdns_packet(
    buf: &[u8],
    wanted: &BTreeMap<String, String>,
    out: &mut MdnsDiscovery,
) {
    if buf.len() < 12 {
        return;
    }
    let qdcount = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let ancount = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    let nscount = u16::from_be_bytes([buf[8], buf[9]]) as usize;
    let arcount = u16::from_be_bytes([buf[10], buf[11]]) as usize;
    let total_rr = ancount.saturating_add(nscount).saturating_add(arcount).min(192);
    let mut pos = 12usize;

    for _ in 0..qdcount.min(64) {
        let Some((_, next)) = read_name(buf, pos) else {
            return;
        };
        pos = match next.checked_add(4) {
            Some(p) => p,
            None => return,
        };
    }

    // Collect SRV target -> service label and A target -> IPv4 so we can correlate
    // passive DNS-SD advertisements within a single mDNS response packet.
    let mut srv_by_target: Vec<(String, String)> = Vec::new();
    let mut a_by_host: BTreeMap<String, String> = BTreeMap::new();

    for _ in 0..total_rr {
        let Some((name, next)) = read_name(buf, pos) else {
            break;
        };
        pos = next;
        let Some(header) = buf.get(pos..pos + 10) else {
            break;
        };
        let rtype = u16::from_be_bytes([header[0], header[1]]);
        let rdlen = u16::from_be_bytes([header[8], header[9]]) as usize;
        let rdata_start = pos + 10;
        let Some(rdata_end) = rdata_start.checked_add(rdlen) else {
            break;
        };
        if rdata_end > buf.len() {
            break;
        }

        match rtype {
            // PTR
            12 => {
                if let Some(ip) = wanted.get(&name)
                    && let Some((target, end)) = read_name(buf, rdata_start)
                    && end == rdata_end
                {
                    let clean = clean_display(target.trim_end_matches('.'), MAX_NAME);
                    if !clean.is_empty() {
                        out.names.entry(ip.clone()).or_insert(clean);
                    }
                }
            }
            // A (IPv4)
            1 if rdlen == 4 => {
                let ip = Ipv4Addr::new(
                    buf[rdata_start],
                    buf[rdata_start + 1],
                    buf[rdata_start + 2],
                    buf[rdata_start + 3],
                )
                .to_string();
                let host = clean_display(name.trim_end_matches('.'), MAX_NAME);
                if !host.is_empty() {
                    a_by_host.insert(host.to_ascii_lowercase(), ip.clone());
                    out.names.entry(ip).or_insert(host);
                }
            }
            // SRV (priority:2, weight:2, port:2, target:name)
            33 if rdlen > 6 => {
                if let Some((target, _)) = read_name(buf, rdata_start + 6) {
                    let target_clean = target.trim_end_matches('.').to_ascii_lowercase();
                    if let Some(svc) = extract_dnssd_service(&name) {
                        srv_by_target.push((target_clean, svc));
                    }
                }
            }
            _ => {}
        }
        pos = rdata_end;
    }

    for (target, svc) in srv_by_target {
        if let Some(ip) = a_by_host.get(&target) {
            out.services.entry(ip.clone()).or_default().insert(svc);
        }
    }
}

fn extract_dnssd_service(instance_name: &str) -> Option<String> {
    for part in instance_name.split('.') {
        if let Some(svc) = part.strip_prefix('_')
            && !matches!(svc, "tcp" | "udp" | "local" | "services" | "dns-sd")
            && !svc.is_empty()
        {
            return Some(clean_display(svc, 24).to_ascii_lowercase());
        }
    }
    None
}

/// Send mDNS reverse PTR queries (up to 64 IPv4s) plus passive DNS-SD service
/// probes inside one shared 1.2s window.
pub fn mdns_discover(ips: &[String], deadline: Instant) -> MdnsDiscovery {
    let mut out = MdnsDiscovery::default();
    let mut wanted = BTreeMap::new();
    for ip in ips.iter().take(64) {
        if let Some(rev) = reverse_name(ip) {
            wanted.insert(rev, ip.clone());
        }
    }
    let window_end = deadline.min(Instant::now() + MDNS_WINDOW);
    let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
        return out;
    };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(150)));
    let target = SocketAddrV4::new(MDNS_ADDR, MDNS_PORT);

    for rev in wanted.keys() {
        if let Some(pkt) = query_packet(rev) {
            let _ = sock.send_to(&pkt, target);
        }
    }
    for &svc in DNSSD_SERVICES {
        if let Some(pkt) = query_packet(svc) {
            let _ = sock.send_to(&pkt, target);
        }
    }

    let mut buf = vec![0u8; MAX_PACKET];
    let mut received = 0usize;
    while Instant::now() < window_end {
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                received += 1;
                if received > MAX_PACKETS {
                    break;
                }
                parse_mdns_packet(&buf[..n], &wanted, &mut out);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    out
}

/// Backward-compatible wrapper returning only mDNS hostnames.
pub fn mdns_reverse_names(ips: &[String], deadline: Instant) -> BTreeMap<String, String> {
    mdns_discover(ips, deadline).names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mdns_ptr_answer_with_compression() {
        let mut wanted = BTreeMap::new();
        wanted.insert("1.1.168.192.in-addr.arpa".into(), "192.168.1.1".into());
        let mut pkt = vec![0u8; 12];
        pkt[7] = 1; // ancount = 1
        pkt.extend_from_slice(&encode_name("1.1.168.192.in-addr.arpa").unwrap());
        pkt.extend_from_slice(&12u16.to_be_bytes()); // PTR
        pkt.extend_from_slice(&1u16.to_be_bytes()); // IN
        pkt.extend_from_slice(&120u32.to_be_bytes()); // TTL
        let target = encode_name("router.local").unwrap();
        pkt.extend_from_slice(&(target.len() as u16).to_be_bytes());
        pkt.extend_from_slice(&target);
        let parsed = parse_mdns_answers(&pkt, &wanted);
        assert_eq!(parsed.get("192.168.1.1").map(String::as_str), Some("router.local"));
    }

    #[test]
    fn dnssd_service_extraction_handles_standard_instances() {
        assert_eq!(
            extract_dnssd_service("Office Printer._ipp._tcp.local"),
            Some("ipp".into())
        );
        assert_eq!(
            extract_dnssd_service("nas._smb._tcp.local"),
            Some("smb".into())
        );
    }
}
