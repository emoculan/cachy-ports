//! Unified passive service catalog and local application name resolver.
//!
//! Used by both Ports (`ports::`) and Port Doctor (`doctor::`) so every port
//! shares one curated catalog and generic runtimes (`python`, `node`, `java`,
//! etc.) resolve to the actual script, module, JAR, or untruncated binary name.

use std::path::Path;

use crate::util::clean_display;

pub const MAX_APP_LABEL: usize = 64;

/// A curated service description aligned with `Palette.js` class hues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServiceEntry {
    pub slug: &'static str,
    pub display: &'static str,
    pub class: &'static str,
}

impl ServiceEntry {
    const fn new(slug: &'static str, display: &'static str, class: &'static str) -> Self {
        Self {
            slug,
            display,
            class,
        }
    }
}

/// Exact 89-entry `WELL_KNOWN` table from upstream `omarchy-ports/bin/ports.py`
/// used for honest `Unknown` owner guesses (e.g. `"Redis?"`).
pub fn well_known_ports_guess(port: u16) -> Option<&'static str> {
    Some(match port {
        // Core network services
        21 => "FTP",
        22 => "SSH",
        23 => "Telnet",
        25 => "SMTP",
        53 => "DNS",
        67 => "DHCP",
        69 => "TFTP",
        80 => "HTTP",
        110 => "POP3",
        111 => "rpcbind",
        123 => "NTP",
        137 => "NetBIOS",
        139 => "SMB (NetBIOS)",
        143 => "IMAP",
        161 => "SNMP",
        389 => "LDAP",
        443 => "HTTPS",
        445 => "SMB",
        465 => "SMTPS",
        514 => "Syslog",
        554 => "RTSP",
        587 => "SMTP submission",
        631 => "CUPS",
        636 => "LDAPS",
        853 => "DNS over TLS",
        873 => "rsync",
        993 => "IMAPS",
        995 => "POP3S",
        1080 => "SOCKS proxy",
        1194 => "OpenVPN",
        1900 => "SSDP",
        2049 => "NFS",
        3128 => "Squid",
        3389 => "RDP",
        3478 => "STUN",
        5353 => "mDNS",
        5355 => "LLMNR",
        5900 => "VNC",
        6000 => "X11",
        9050 => "Tor",
        9051 => "Tor control",
        41641 => "Tailscale",
        51820 => "WireGuard",
        // Desktop
        1716 => "KDE Connect",
        4713 => "PulseAudio",
        5037 => "ADB",
        24800 => "Barrier",
        27036 => "Steam",
        47990 => "Sunshine",
        57621 => "Spotify Connect",
        // Media and self-hosted
        1935 => "RTMP",
        6881 => "BitTorrent",
        7359 => "Jellyfin discovery",
        7878 => "Radarr",
        8096 => "Jellyfin",
        8123 => "Home Assistant",
        8384 => "Syncthing",
        8686 => "Lidarr",
        8920 => "Jellyfin HTTPS",
        8989 => "Sonarr",
        9091 => "Transmission",
        9443 => "Portainer",
        9696 => "Prowlarr",
        10000 => "Webmin",
        19999 => "Netdata",
        21027 => "Syncthing discovery",
        22000 => "Syncthing",
        25565 => "Minecraft",
        32400 => "Plex",
        // Databases, queues and infrastructure
        1433 => "SQL Server",
        1521 => "Oracle DB",
        1883 => "MQTT",
        2181 => "ZooKeeper",
        2375 => "Docker API",
        2376 => "Docker API (TLS)",
        2379 => "etcd",
        3306 => "MySQL",
        4222 => "NATS",
        4317 => "OpenTelemetry",
        4318 => "OpenTelemetry",
        5222 => "XMPP",
        5432 => "PostgreSQL",
        5601 => "Kibana",
        5672 => "RabbitMQ",
        5984 => "CouchDB",
        6379 => "Redis",
        6443 => "Kubernetes API",
        6667 => "IRC",
        7233 => "Temporal",
        8086 => "InfluxDB",
        8200 => "Vault",
        8233 => "Temporal UI",
        8500 => "Consul",
        8883 => "MQTT (TLS)",
        9042 => "Cassandra",
        9092 => "Kafka",
        9200 => "Elasticsearch",
        9300 => "Elasticsearch",
        9418 => "Git daemon",
        10250 => "kubelet",
        11211 => "Memcached",
        11434 => "Ollama",
        15672 => "RabbitMQ UI",
        27017 => "MongoDB",
        _ => return None,
    })
}

/// Unified TCP service catalog combining all 52 Port Doctor TCP ports (keeping
/// their exact original `slug` and `class`), all Ports `WELL_KNOWN` entries,
/// and common developer/infrastructure ports.
pub fn lookup_tcp(port: u16) -> Option<ServiceEntry> {
    Some(match port {
        // Core network services (Port Doctor exact slugs/classes preserved)
        21 => ServiceEntry::new("ftp", "FTP", "file"),
        22 => ServiceEntry::new("ssh", "SSH", "remote"),
        23 => ServiceEntry::new("telnet", "Telnet", "remote"),
        25 => ServiceEntry::new("smtp", "SMTP", "mail"),
        53 => ServiceEntry::new("dns", "DNS", "infra"),
        67 => ServiceEntry::new("dhcp", "DHCP", "infra"),
        69 => ServiceEntry::new("tftp", "TFTP", "file"),
        80 => ServiceEntry::new("http", "HTTP", "web"),
        88 => ServiceEntry::new("kerberos", "Kerberos", "infra"),
        110 => ServiceEntry::new("pop3", "POP3", "mail"),
        111 => ServiceEntry::new("rpcbind", "rpcbind", "file"),
        123 => ServiceEntry::new("ntp", "NTP", "infra"),
        137 => ServiceEntry::new("netbios-ns", "NetBIOS", "file"),
        139 => ServiceEntry::new("netbios", "SMB (NetBIOS)", "file"),
        143 => ServiceEntry::new("imap", "IMAP", "mail"),
        161 => ServiceEntry::new("snmp", "SNMP", "infra"),
        389 => ServiceEntry::new("ldap", "LDAP", "infra"),
        443 => ServiceEntry::new("https", "HTTPS", "web"),
        445 => ServiceEntry::new("smb", "SMB", "file"),
        465 => ServiceEntry::new("smtps", "SMTPS", "mail"),
        514 => ServiceEntry::new("syslog", "Syslog", "infra"),
        515 => ServiceEntry::new("lpd", "LPD", "print"),
        548 => ServiceEntry::new("afp", "AFP", "file"),
        554 => ServiceEntry::new("rtsp", "RTSP", "media"),
        587 => ServiceEntry::new("submission", "SMTP submission", "mail"),
        631 => ServiceEntry::new("ipp", "CUPS", "print"),
        636 => ServiceEntry::new("ldaps", "LDAPS", "infra"),
        853 => ServiceEntry::new("dns-tls", "DNS over TLS", "infra"),
        873 => ServiceEntry::new("rsync", "rsync", "file"),
        993 => ServiceEntry::new("imaps", "IMAPS", "mail"),
        995 => ServiceEntry::new("pop3s", "POP3S", "mail"),
        1080 => ServiceEntry::new("socks", "SOCKS proxy", "infra"),
        1194 => ServiceEntry::new("openvpn", "OpenVPN", "infra"),
        1900 => ServiceEntry::new("ssdp", "SSDP", "infra"),
        2049 => ServiceEntry::new("nfs", "NFS", "file"),
        2323 => ServiceEntry::new("telnet-alt", "Telnet Alt", "iot"),
        3128 => ServiceEntry::new("squid", "Squid", "web"),
        3389 => ServiceEntry::new("rdp", "RDP", "remote"),
        3478 => ServiceEntry::new("stun", "STUN", "infra"),
        5353 => ServiceEntry::new("mdns", "mDNS", "infra"),
        5355 => ServiceEntry::new("llmnr", "LLMNR", "infra"),
        5357 => ServiceEntry::new("wsd", "WSD", "file"),
        5900 => ServiceEntry::new("vnc", "VNC", "remote"),
        5901 => ServiceEntry::new("vnc-1", "VNC-1", "remote"),
        6000 => ServiceEntry::new("x11", "X11", "remote"),
        9050 => ServiceEntry::new("tor", "Tor", "infra"),
        9051 => ServiceEntry::new("tor-control", "Tor control", "infra"),
        41641 => ServiceEntry::new("tailscale", "Tailscale", "infra"),
        51820 => ServiceEntry::new("wireguard", "WireGuard", "infra"),
        // Desktop
        1716 => ServiceEntry::new("kde-connect", "KDE Connect", "remote"),
        4713 => ServiceEntry::new("pulseaudio", "PulseAudio", "media"),
        5037 => ServiceEntry::new("adb", "ADB", "remote"),
        24800 => ServiceEntry::new("barrier", "Barrier", "remote"),
        27036 => ServiceEntry::new("steam", "Steam", "media"),
        47990 => ServiceEntry::new("sunshine", "Sunshine", "remote"),
        57621 => ServiceEntry::new("spotify-connect", "Spotify Connect", "media"),
        // Media, web & self-hosted
        1935 => ServiceEntry::new("rtmp", "RTMP", "media"),
        3000 => ServiceEntry::new("dev-http", "Dev HTTP", "web"),
        3001 => ServiceEntry::new("dev-http", "Dev HTTP", "web"),
        4173 => ServiceEntry::new("vite", "Vite Preview", "web"),
        4200 => ServiceEntry::new("angular", "Angular Dev", "web"),
        5000 => ServiceEntry::new("dev-http", "Dev HTTP", "web"),
        5173 => ServiceEntry::new("vite", "Vite Dev", "web"),
        5174 => ServiceEntry::new("vite", "Vite Dev", "web"),
        6006 => ServiceEntry::new("storybook", "Storybook", "web"),
        6881 => ServiceEntry::new("bittorrent", "BitTorrent", "file"),
        7000 => ServiceEntry::new("airplay", "AirPlay", "media"),
        7359 => ServiceEntry::new("jellyfin-disc", "Jellyfin discovery", "media"),
        7878 => ServiceEntry::new("radarr", "Radarr", "media"),
        8000 => ServiceEntry::new("http-alt", "HTTP Alt", "web"),
        8008 => ServiceEntry::new("cast-admin", "Cast Admin", "web"),
        8009 => ServiceEntry::new("cast", "Cast", "media"),
        8080 => ServiceEntry::new("http-alt", "HTTP Alt", "web"),
        8081 => ServiceEntry::new("http-alt", "HTTP Alt", "web"),
        8096 => ServiceEntry::new("jellyfin", "Jellyfin", "media"),
        8123 => ServiceEntry::new("home-assistant", "Home Assistant", "iot"),
        8384 => ServiceEntry::new("syncthing-ui", "Syncthing", "file"),
        8443 => ServiceEntry::new("https-alt", "HTTPS Alt", "web"),
        8686 => ServiceEntry::new("lidarr", "Lidarr", "media"),
        8888 => ServiceEntry::new("http-alt", "HTTP Alt", "web"),
        8920 => ServiceEntry::new("jellyfin-tls", "Jellyfin HTTPS", "media"),
        8989 => ServiceEntry::new("sonarr", "Sonarr", "media"),
        9000 => ServiceEntry::new("http-alt", "HTTP Alt", "web"),
        9001 => ServiceEntry::new("minio-console", "MinIO Console", "file"),
        9090 => ServiceEntry::new("prometheus", "Prometheus", "web"),
        9091 => ServiceEntry::new("transmission", "Transmission", "file"),
        9100 => ServiceEntry::new("jetdirect", "JetDirect", "print"),
        9443 => ServiceEntry::new("https-alt", "Portainer", "web"),
        9696 => ServiceEntry::new("prowlarr", "Prowlarr", "media"),
        10000 => ServiceEntry::new("webmin", "Webmin", "web"),
        19999 => ServiceEntry::new("netdata", "Netdata", "web"),
        21027 => ServiceEntry::new("syncthing-disc", "Syncthing discovery", "file"),
        22000 => ServiceEntry::new("syncthing", "Syncthing", "file"),
        25565 => ServiceEntry::new("minecraft", "Minecraft", "media"),
        32400 => ServiceEntry::new("plex", "Plex", "media"),
        // Databases, queues and infrastructure
        1433 => ServiceEntry::new("mssql", "SQL Server", "db"),
        1521 => ServiceEntry::new("oracle", "Oracle DB", "db"),
        1883 => ServiceEntry::new("mqtt", "MQTT", "iot"),
        2181 => ServiceEntry::new("zookeeper", "ZooKeeper", "infra"),
        2375 => ServiceEntry::new("docker", "Docker API", "infra"),
        2376 => ServiceEntry::new("docker-tls", "Docker API (TLS)", "infra"),
        2379 => ServiceEntry::new("etcd", "etcd", "db"),
        3100 => ServiceEntry::new("loki", "Loki", "infra"),
        3306 => ServiceEntry::new("mysql", "MySQL", "db"),
        4222 => ServiceEntry::new("nats", "NATS", "infra"),
        4317 => ServiceEntry::new("otlp-grpc", "OpenTelemetry", "infra"),
        4318 => ServiceEntry::new("otlp-http", "OpenTelemetry", "infra"),
        5222 => ServiceEntry::new("xmpp", "XMPP", "mail"),
        5432 => ServiceEntry::new("postgres", "PostgreSQL", "db"),
        5601 => ServiceEntry::new("kibana", "Kibana", "web"),
        5672 => ServiceEntry::new("rabbitmq", "RabbitMQ", "infra"),
        5984 => ServiceEntry::new("couchdb", "CouchDB", "db"),
        6379 => ServiceEntry::new("redis", "Redis", "db"),
        6443 => ServiceEntry::new("k8s-api", "Kubernetes API", "infra"),
        6667 => ServiceEntry::new("irc", "IRC", "mail"),
        7233 => ServiceEntry::new("temporal", "Temporal", "infra"),
        8086 => ServiceEntry::new("influxdb", "InfluxDB", "db"),
        8200 => ServiceEntry::new("vault", "Vault", "infra"),
        8233 => ServiceEntry::new("temporal-ui", "Temporal UI", "web"),
        8500 => ServiceEntry::new("consul", "Consul", "infra"),
        8883 => ServiceEntry::new("mqtts", "MQTT (TLS)", "iot"),
        9042 => ServiceEntry::new("cassandra", "Cassandra", "db"),
        9092 => ServiceEntry::new("kafka", "Kafka", "infra"),
        9200 => ServiceEntry::new("elasticsearch", "Elasticsearch", "db"),
        9300 => ServiceEntry::new("elasticsearch", "Elasticsearch", "db"),
        9418 => ServiceEntry::new("git", "Git daemon", "file"),
        10250 => ServiceEntry::new("kubelet", "kubelet", "infra"),
        11211 => ServiceEntry::new("memcached", "Memcached", "db"),
        11434 => ServiceEntry::new("ollama", "Ollama", "infra"),
        15672 => ServiceEntry::new("rabbitmq-ui", "RabbitMQ UI", "web"),
        27017 => ServiceEntry::new("mongodb", "MongoDB", "db"),
        _ => return None,
    })
}

/// Curated UDP service catalog.
pub fn lookup_udp(port: u16) -> Option<ServiceEntry> {
    Some(match port {
        53 => ServiceEntry::new("dns", "DNS", "infra"),
        67 | 68 => ServiceEntry::new("dhcp", "DHCP", "infra"),
        69 => ServiceEntry::new("tftp", "TFTP", "file"),
        123 => ServiceEntry::new("ntp", "NTP", "infra"),
        137 | 138 => ServiceEntry::new("netbios", "NetBIOS", "file"),
        161 => ServiceEntry::new("snmp", "SNMP", "infra"),
        500 => ServiceEntry::new("isakmp", "ISAKMP", "infra"),
        514 => ServiceEntry::new("syslog", "Syslog", "infra"),
        1194 => ServiceEntry::new("openvpn", "OpenVPN", "infra"),
        1716 => ServiceEntry::new("kde-connect", "KDE Connect", "remote"),
        1900 => ServiceEntry::new("ssdp", "SSDP", "infra"),
        3478 => ServiceEntry::new("stun", "STUN", "infra"),
        4500 => ServiceEntry::new("ipsec-nat", "IPsec NAT-T", "infra"),
        5353 => ServiceEntry::new("mdns", "mDNS", "infra"),
        5355 => ServiceEntry::new("llmnr", "LLMNR", "infra"),
        7359 => ServiceEntry::new("jellyfin-disc", "Jellyfin discovery", "media"),
        21027 => ServiceEntry::new("syncthing-disc", "Syncthing discovery", "file"),
        27036 => ServiceEntry::new("steam", "Steam", "media"),
        41641 => ServiceEntry::new("tailscale", "Tailscale", "infra"),
        51820 => ServiceEntry::new("wireguard", "WireGuard", "infra"),
        57621 => ServiceEntry::new("spotify-connect", "Spotify Connect", "media"),
        _ => return None,
    })
}

/// Service `(slug, class)` for Port Doctor sockets.
pub fn describe_doctor_socket(port: u16, proto: &str) -> (&'static str, &'static str) {
    if proto.starts_with("udp")
        && let Some(entry) = lookup_udp(port)
    {
        return (entry.slug, entry.class);
    }
    if let Some(entry) = lookup_tcp(port) {
        return (entry.slug, entry.class);
    }
    match proto {
        "tcp" => ("tcp", "unknown"),
        "tcp6" => ("tcp6", "unknown"),
        "udp" => ("udp", "unknown"),
        "udp6" => ("udp6", "unknown"),
        _ => ("unknown", "unknown"),
    }
}

/// Human-readable service display label for Ports widget rows.
pub fn well_known_display(port: u16, proto: &str) -> Option<&'static str> {
    if proto.starts_with("udp") {
        return lookup_udp(port)
            .or_else(|| lookup_tcp(port))
            .map(|e| e.display);
    }
    lookup_tcp(port).map(|e| e.display)
}

/// Service `(slug, class)` incorporating optional user-defined `rules.json` overrides.
pub fn describe_doctor_socket_with_rules(
    port: u16,
    proto: &str,
    rules: &crate::rules::UserRules,
) -> (String, String) {
    if let Some(custom) = rules.lookup_service(port, proto)
        && !custom.slug.is_empty()
    {
        return (custom.slug.clone(), custom.class.clone());
    }
    let (s, c) = describe_doctor_socket(port, proto);
    (s.to_string(), c.to_string())
}

/// Human-readable service label incorporating optional user-defined `rules.json`.
pub fn well_known_display_with_rules(
    port: u16,
    proto: &str,
    rules: &crate::rules::UserRules,
) -> Option<String> {
    if let Some(custom) = rules.lookup_service(port, proto)
        && !custom.display.is_empty()
    {
        return Some(custom.display.clone());
    }
    well_known_display(port, proto).map(str::to_string)
}

fn is_python_runtime(name: &str) -> bool {
    name == "python"
        || name == "python3"
        || name
            .strip_prefix("python")
            .is_some_and(|rest| {
                !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            })
}

fn is_js_runtime(name: &str) -> bool {
    matches!(name, "node" | "nodejs" | "bun" | "deno" | "electron")
}

fn is_shell_or_script_runtime(name: &str) -> bool {
    matches!(name, "sh" | "bash" | "zsh" | "dash" | "ruby" | "php" | "perl")
}

fn is_generic_runtime(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_python_runtime(&lower)
        || is_js_runtime(&lower)
        || is_shell_or_script_runtime(&lower)
        || matches!(lower.as_str(), "java" | "dotnet" | "env")
}

fn basename(raw: &str) -> &str {
    let trimmed = raw.trim().trim_end_matches('/');
    Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed)
}

fn is_generic_dir(dir: &str) -> bool {
    matches!(
        dir,
        "" | "/" | "." | ".." | "bin" | "sbin" | "lib" | "libexec" | "src" | "dist" | "build"
            | "app" | "apps" | "server" | "scripts" | "script" | "usr" | "local" | "opt"
            | "home" | "var" | "tmp" | "srv" | "etc" | "share"
    )
}

fn script_label(raw: &str, generic_files: &[&str]) -> String {
    let cleaned = raw.trim().trim_end_matches('/');
    if let Some(idx) = cleaned.find("node_modules/.bin/") {
        let rest = &cleaned[idx + "node_modules/.bin/".len()..];
        let tool = rest.split('/').next().unwrap_or(rest);
        if !tool.is_empty() {
            return tool.to_string();
        }
    }
    let path = Path::new(cleaned);
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cleaned);
    if generic_files.contains(&file)
        && let Some(parent) = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
        && !is_generic_dir(parent)
    {
        return format!("{parent}/{file}");
    }
    file.to_string()
}

fn resolve_python(args: &[String]) -> Option<String> {
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            return args
                .get(i + 1)
                .map(|s| script_label(s, GENERIC_PYTHON_FILES));
        }
        if arg == "-m" {
            let module = args.get(i + 1)?;
            return (!module.is_empty()).then(|| module.clone());
        }
        if arg == "-c" {
            return None;
        }
        if matches!(arg, "-W" | "-X") {
            i += 2;
            continue;
        }
        if arg.starts_with("-m") && arg.len() > 2 {
            return Some(arg[2..].to_string());
        }
        if let Some(stripped) = arg.strip_prefix('-') {
            // Skip bundled single-letter flags like `-I`, `-B`, `-u`, `-IB`.
            if arg.starts_with("-W") || arg.starts_with("-X") || arg.len() == 2 {
                i += 1;
                continue;
            }
            if stripped
                .bytes()
                .all(|b| matches!(b, b'I' | b'B' | b'u' | b'O' | b'E' | b's' | b'S' | b'v' | b'q'))
            {
                i += 1;
                continue;
            }
            i += 1;
            continue;
        }
        return Some(script_label(arg, GENERIC_PYTHON_FILES));
    }
    None
}

fn resolve_java(args: &[String]) -> Option<String> {
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-jar" {
            let jar = args.get(i + 1)?;
            let name = basename(jar);
            return (!name.is_empty()).then(|| name.to_string());
        }
        if matches!(arg, "-cp" | "-classpath" | "-p" | "--module-path" | "-m" | "--module") {
            if arg == "-m" || arg == "--module" {
                let spec = args.get(i + 1)?;
                let main = spec.split('/').next_back().unwrap_or(spec);
                let tail = main.rsplit('.').next().unwrap_or(main);
                return (!tail.is_empty()).then(|| tail.to_string());
            }
            i += 2;
            continue;
        }
        if arg.starts_with('-') || arg.starts_with('@') {
            i += 1;
            continue;
        }
        let tail = arg.rsplit('.').next().unwrap_or(arg);
        return (!tail.is_empty()).then(|| tail.to_string());
    }
    None
}

fn resolve_js(runtime: &str, args: &[String]) -> Option<String> {
    let mut i = 1usize;
    let mut skipped_subcmd = false;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            return args.get(i + 1).map(|s| script_label(s, GENERIC_JS_FILES));
        }
        if matches!(
            arg,
            "-r" | "--require" | "--loader" | "--import" | "-C" | "--conditions" | "--env-file"
        ) {
            i += 2;
            continue;
        }
        if arg == "-e" || arg == "--eval" || arg == "-p" || arg == "--print" {
            return None;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        if !skipped_subcmd
            && matches!(runtime, "bun" | "deno")
            && matches!(arg, "run" | "serve" | "start" | "dev")
        {
            skipped_subcmd = true;
            i += 1;
            continue;
        }
        return Some(script_label(arg, GENERIC_JS_FILES));
    }
    None
}

fn resolve_dotnet(args: &[String]) -> Option<String> {
    for arg in args.iter().skip(1) {
        if arg.starts_with('-') {
            continue;
        }
        if let Some(stem) = basename(arg).strip_suffix(".dll")
            && !stem.is_empty()
        {
            return Some(stem.to_string());
        }
    }
    None
}

fn resolve_script_runtime(args: &[String]) -> Option<String> {
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "-c" || arg == "-e" {
            return None;
        }
        if arg == "--" {
            return args.get(i + 1).map(|s| basename(s).to_string());
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        let name = basename(arg);
        return (!name.is_empty()).then(|| name.to_string());
    }
    None
}

fn resolve_env(args: &[String]) -> Option<String> {
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            i += 1;
            break;
        }
        if arg == "-u" || arg == "-C" || arg == "-S" {
            i += 2;
            continue;
        }
        if arg.starts_with('-') || arg.contains('=') {
            i += 1;
            continue;
        }
        break;
    }
    let next = args.get(i)?;
    let cmd = basename(next);
    if cmd.is_empty() || cmd == "env" {
        return None;
    }
    Some(resolve_app_label(cmd, &args[i..]))
}

const GENERIC_PYTHON_FILES: &[&str] = &[
    "main.py",
    "app.py",
    "server.py",
    "manage.py",
    "__main__.py",
    "run.py",
    "wsgi.py",
    "asgi.py",
];

const GENERIC_JS_FILES: &[&str] = &[
    "index.js",
    "server.js",
    "app.js",
    "cli.js",
    "launch.mjs",
    "main.mjs",
    "index.mjs",
    "server.mjs",
    "index.ts",
    "server.ts",
    "app.ts",
];

/// Derive a concise, human-friendly application label for a local process.
///
/// For non-runtime binaries whose Linux `comm` was truncated at 15 bytes,
/// expands to `args[0]`'s basename when it starts with `comm`.
/// For generic runtimes (`python`, `node`, `java`, etc.), resolves the script,
/// module, JAR, or main class.
pub fn resolve_app_label(comm: &str, args: &[String]) -> String {
    let comm_clean = clean_display(comm, MAX_APP_LABEL);
    let comm_lower = comm_clean.to_ascii_lowercase();

    let raw = if !is_generic_runtime(&comm_lower) {
        if !comm_clean.is_empty()
            && let Some(arg0) = args.first()
        {
            let base = basename(arg0).trim_start_matches('-');
            if base.len() > comm_clean.len()
                && base.len() <= MAX_APP_LABEL
                && !base.contains(char::is_whitespace)
                && base.to_ascii_lowercase().starts_with(&comm_lower)
            {
                base.to_string()
            } else {
                comm_clean
            }
        } else {
            comm_clean
        }
    } else {
        let resolved = if is_python_runtime(&comm_lower) {
            resolve_python(args)
        } else if comm_lower == "java" {
            resolve_java(args)
        } else if is_js_runtime(&comm_lower) {
            resolve_js(&comm_lower, args)
        } else if comm_lower == "dotnet" {
            resolve_dotnet(args)
        } else if comm_lower == "env" {
            resolve_env(args)
        } else {
            resolve_script_runtime(args)
        };
        resolved.unwrap_or(comm_clean)
    };

    clean_display(&raw, MAX_APP_LABEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn service_catalog_preserves_port_doctor_and_ports_entries() {
        assert_eq!(lookup_tcp(22).unwrap().slug, "ssh");
        assert_eq!(lookup_tcp(22).unwrap().class, "remote");
        assert_eq!(lookup_tcp(53).unwrap().slug, "dns");
        assert_eq!(lookup_tcp(3000).unwrap().slug, "dev-http");
        assert_eq!(lookup_tcp(5432).unwrap().slug, "postgres");
        assert_eq!(lookup_tcp(8080).unwrap().slug, "http-alt");
        assert_eq!(lookup_tcp(8888).unwrap().slug, "http-alt");

        assert_eq!(lookup_tcp(1716).unwrap().display, "KDE Connect");
        assert_eq!(lookup_tcp(5037).unwrap().display, "ADB");
        assert_eq!(lookup_tcp(5355).unwrap().display, "LLMNR");
        assert_eq!(lookup_tcp(27036).unwrap().display, "Steam");
        assert_eq!(lookup_tcp(5173).unwrap().slug, "vite");

        assert_eq!(describe_doctor_socket(53, "udp"), ("dns", "infra"));
        assert_eq!(describe_doctor_socket(53, "tcp"), ("dns", "infra"));
        assert_eq!(describe_doctor_socket(1716, "tcp6"), ("kde-connect", "remote"));
        assert_eq!(describe_doctor_socket(5355, "udp6"), ("llmnr", "infra"));
        assert_eq!(describe_doctor_socket(27036, "udp6"), ("steam", "media"));
        assert_eq!(describe_doctor_socket(45678, "tcp"), ("tcp", "unknown"));

        assert_eq!(well_known_display(1716, "tcp"), Some("KDE Connect"));
        assert_eq!(well_known_display(5353, "udp"), Some("mDNS"));
        assert_eq!(well_known_ports_guess(8080), None);
        assert_eq!(well_known_ports_guess(6379), Some("Redis"));
    }

    #[test]
    fn resolve_app_label_handles_python_variants() {
        assert_eq!(
            resolve_app_label("python3", &s(&["/usr/bin/python3", "-m", "http.server", "8080"])),
            "http.server"
        );
        assert_eq!(
            resolve_app_label(
                "python",
                &s(&["/opt/venv/bin/python", "-I", "-B", "/opt/demo/worker_api.py", "--port", "8888"])
            ),
            "worker_api.py"
        );
        assert_eq!(
            resolve_app_label("python3", &s(&["python3", "/srv/demoapp/main.py"])),
            "demoapp/main.py"
        );
        assert_eq!(
            resolve_app_label("python3", &s(&["python3", "-c", "print(1)"])),
            "python3"
        );
    }

    #[test]
    fn resolve_app_label_handles_js_and_java_variants() {
        assert_eq!(
            resolve_app_label("node", &s(&["node", "/home/demo/my-api/server.js"])),
            "my-api/server.js"
        );
        assert_eq!(
            resolve_app_label(
                "node",
                &s(&["node", "/home/demo/web/node_modules/.bin/vite", "--port", "5173"])
            ),
            "vite"
        );
        assert_eq!(
            resolve_app_label("java", &s(&["java", "-Xmx512m", "-jar", "/opt/app/kafka-ui.jar"])),
            "kafka-ui.jar"
        );
        assert_eq!(
            resolve_app_label(
                "java",
                &s(&["java", "-cp", "/opt/lib/*", "org.apache.kafka.Kafka"])
            ),
            "Kafka"
        );
        assert_eq!(
            resolve_app_label("dotnet", &s(&["dotnet", "/srv/api/Billing.Api.dll"])),
            "Billing.Api"
        );
    }

    #[test]
    fn resolve_app_label_expands_truncated_linux_comm() {
        assert_eq!(
            resolve_app_label("example-desktop", &s(&["example-desktop-app"])),
            "example-desktop-app"
        );
        assert_eq!(
            resolve_app_label(
                "metrics-collect",
                &s(&["/opt/demo/bin/metrics-collector-daemon", "--daemon"])
            ),
            "metrics-collector-daemon"
        );
        assert_eq!(
            resolve_app_label("postgres", &s(&["/usr/bin/postgres", "-D", "/var/lib/pg"])),
            "postgres"
        );
        assert_eq!(
            resolve_app_label("demoapp", &s(&["/tmp/.mount/demoapp --no-sandbox"])),
            "demoapp"
        );
    }
}
