//! Port classification, overlay detection, interface-owner guesses, and URL rules.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub fn well_known(port: u16) -> Option<&'static str> {
    crate::apps::well_known_ports_guess(port)
}

pub fn parse_ignored(spec: &str) -> BTreeSet<u16> {
    let mut ignored = BTreeSet::new();
    for token in spec.split(',') {
        let token = token.trim();
        if let Some((low_s, high_s)) = token.split_once('-') {
            if !low_s.is_empty()
                && !high_s.is_empty()
                && low_s.bytes().all(|b| b.is_ascii_digit())
                && high_s.bytes().all(|b| b.is_ascii_digit())
                && let (Ok(a), Ok(b)) = (low_s.parse::<u32>(), high_s.parse::<u32>())
            {
                let first = a.min(b).max(1);
                let last = a.max(b).min(65535);
                for p in first..=last {
                    ignored.insert(p as u16);
                }
            }
        } else if !token.is_empty()
            && token.bytes().all(|b| b.is_ascii_digit())
            && let Ok(p) = token.parse::<u32>()
            && (1..=65535).contains(&p)
        {
            ignored.insert(p as u16);
        }
    }
    ignored
}

pub fn is_wildcard(addr: &str) -> bool {
    matches!(addr, "0.0.0.0" | "::" | "*")
}

fn is_overlay_v4(addr: Ipv4Addr) -> bool {
    let o = addr.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

fn is_overlay_v6(addr: Ipv6Addr) -> bool {
    let s = addr.segments();
    s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0
}

pub fn classify_scope(address: &str) -> &'static str {
    if is_wildcard(address) {
        return "network";
    }
    let clean = address.split('%').next().unwrap_or(address);
    let Ok(ip) = clean.parse::<IpAddr>() else {
        return "network";
    };
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_loopback() {
                "local"
            } else if is_overlay_v4(v4) {
                "overlay"
            } else {
                "network"
            }
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                if mapped.is_loopback() {
                    "local"
                } else if is_overlay_v4(mapped) {
                    "overlay"
                } else {
                    "network"
                }
            } else if v6.is_loopback() {
                "local"
            } else if is_overlay_v6(v6) {
                "overlay"
            } else {
                "network"
            }
        }
    }
}

pub fn scope_rank(scope: &str) -> u8 {
    match scope {
        "local" => 0,
        "overlay" => 1,
        _ => 2,
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Exact match for upstream `INTERFACE_OWNERS`:
/// `tailscale\d*`, `wt\d+`, `zt\w+`, `wg[\w.-]*`.
pub fn interface_owner(interfaces: &[String]) -> Option<&'static str> {
    for iface in interfaces {
        if let Some(rest) = iface.strip_prefix("tailscale")
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return Some("Tailscale");
        }
        if let Some(rest) = iface.strip_prefix("wt")
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
        {
            return Some("NetBird");
        }
        if let Some(rest) = iface.strip_prefix("zt")
            && !rest.is_empty()
            && rest.chars().all(is_word_char)
        {
            return Some("ZeroTier");
        }
        if let Some(rest) = iface.strip_prefix("wg")
            && rest.chars().all(|c| is_word_char(c) || c == '.' || c == '-')
        {
            return Some("WireGuard");
        }
    }
    None
}

pub fn is_tls_port(port: u16) -> bool {
    matches!(port, 443 | 8443 | 8920 | 9443)
}

/// Strict local URL validator: allows only `http://` or `https://` targeting
/// `localhost`, a loopback/private/CGNAT IPv4, or bracketed loopback/private IPv6,
/// with a valid port `1..=65535` and no path/credentials/whitespace.
pub fn is_safe_local_url(url: &str) -> bool {
    let rest = if let Some(r) = url.strip_prefix("http://") {
        r
    } else if let Some(r) = url.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    if rest.is_empty()
        || rest.bytes().any(|b| {
            b < 0x20
                || b == 0x7f
                || b.is_ascii_whitespace()
                || matches!(b, b'@' | b'/' | b'\\' | b'?' | b'#' | b'%' | b';')
        })
    {
        return false;
    }
    let (bracketed_v6, host, port_s) = if let Some(after_open) = rest.strip_prefix('[') {
        let Some((v6, after_close)) = after_open.split_once("]:") else {
            return false;
        };
        (true, v6, after_close)
    } else {
        let Some((h, p)) = rest.rsplit_once(':') else {
            return false;
        };
        (false, h, p)
    };
    if port_s.is_empty()
        || port_s.len() > 5
        || port_s.starts_with('0')
        || !port_s.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let Ok(port) = port_s.parse::<u16>() else {
        return false;
    };
    if port == 0 {
        return false;
    }
    if !bracketed_v6 && host == "localhost" {
        return true;
    }
    if bracketed_v6 {
        let Ok(v6) = host.parse::<Ipv6Addr>() else {
            return false;
        };
        v6.is_loopback()
            || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback() || crate::netlink::scannable_v4(v4))
            || (v6.segments()[0] & 0xfe00) == 0xfc00
            || (v6.segments()[0] & 0xffc0) == 0xfe80
    } else {
        let Ok(v4) = host.parse::<Ipv4Addr>() else {
            return false;
        };
        v4.is_loopback() || crate::netlink::scannable_v4(v4)
    }
}

pub fn listener_url(proto: &str, port: u16, addresses: &[String]) -> Option<String> {
    if proto != "tcp" {
        return None;
    }
    let host = if addresses
        .iter()
        .any(|a| is_wildcard(a) || classify_scope(a) == "local")
    {
        "localhost".to_string()
    } else {
        let first = addresses.first()?;
        if first.contains(':') {
            if let Ok(v6) = first.parse::<Ipv6Addr>()
                && let Some(mapped) = v6.to_ipv4_mapped()
            {
                mapped.to_string()
            } else {
                format!("[{first}]")
            }
        } else {
            first.clone()
        }
    };
    let scheme = if is_tls_port(port) { "https" } else { "http" };
    Some(format!("{scheme}://{host}:{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_classification_matches_upstream() {
        assert_eq!(classify_scope("127.0.0.1"), "local");
        assert_eq!(classify_scope("::1"), "local");
        assert_eq!(classify_scope("::ffff:127.0.0.1"), "local");
        assert_eq!(classify_scope("100.64.0.5"), "overlay");
        assert_eq!(classify_scope("fd7a:115c:a1e0::1"), "overlay");
        assert_eq!(classify_scope("0.0.0.0"), "network");
        assert_eq!(classify_scope("::"), "network");
        assert_eq!(classify_scope("192.168.1.5"), "network");
    }

    #[test]
    fn interface_owner_matches_all_four_vpns() {
        assert_eq!(interface_owner(&["tailscale0".into()]), Some("Tailscale"));
        assert_eq!(interface_owner(&["wt0".into()]), Some("NetBird"));
        assert_eq!(interface_owner(&["ztabc123".into()]), Some("ZeroTier"));
        assert_eq!(interface_owner(&["wg-home.1".into()]), Some("WireGuard"));
        assert_eq!(interface_owner(&["eth0".into()]), None);
    }

    #[test]
    fn parse_ignored_handles_ranges_and_junk() {
        let set = parse_ignored("53, 631, 8000-8002, bad, 99999");
        assert_eq!(set, BTreeSet::from([53, 631, 8000, 8001, 8002]));
    }

    #[test]
    fn safe_local_url_rejects_public_and_malformed_urls() {
        assert!(is_safe_local_url("http://localhost:3000"));
        assert!(is_safe_local_url("https://192.168.1.1:8443"));
        assert!(is_safe_local_url("http://[::1]:8080"));
        assert!(is_safe_local_url("http://[::ffff:127.0.0.1]:8080"));
        assert!(!is_safe_local_url("https://example.com:443"));
        assert!(!is_safe_local_url("http://1.1.1.1:80"));
        assert!(!is_safe_local_url("http://0.0.0.0:80"));
        assert!(!is_safe_local_url("http://[::]:80"));
        assert!(!is_safe_local_url("http://[127.0.0.1]:8080"));
        assert!(!is_safe_local_url("http://::1:8080"));
        assert!(!is_safe_local_url("http://[localhost]:8080"));
        assert!(!is_safe_local_url("http://localhost:+80"));
        assert!(!is_safe_local_url("http://127.0.0.1:0080"));
        assert!(!is_safe_local_url("http://012.0.0.1:80"));
        assert!(!is_safe_local_url("http://127.0.0.1:80?"));
        assert!(!is_safe_local_url("http://[::1%lo]:80"));
        assert!(!is_safe_local_url("http://localhost:0"));
        assert!(!is_safe_local_url("http://user@localhost:3000"));
        assert!(!is_safe_local_url("javascript:alert(1)"));
    }
}
