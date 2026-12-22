//! Heuristic device typing matching `port_doctor/classify.py`.

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::Path;

const CAMERA_NAMES: &[&str] = &[
    "cam", "reolink", "hikvision", "dahua", "ring", "wyze", "amcrest", "doorbell",
];
const TV_NAMES: &[&str] = &[
    "tv", "bravia", "roku", "firetv", "fire-tv", "appletv", "apple-tv", "chromecast", "shield",
];
const NAS_NAMES: &[&str] = &[
    "nas", "diskstation", "ds918", "ds920", "qnap", "truenas", "freenas", "unraid", "synology",
];
const CONSOLE_NAMES: &[&str] = &["xbox", "playstation", "ps5", "ps4", "nintendo", "switch"];

pub fn chassis_type(sys_root: &Path) -> &'static str {
    let Ok(mut file) = fs::File::open(sys_root.join("class/dmi/id/chassis_type")) else {
        return "computer";
    };
    let mut buf = [0u8; 8];
    let Ok(n) = file.read(&mut buf) else {
        return "computer";
    };
    let value = String::from_utf8_lossy(&buf[..n]);
    match value.trim() {
        "8" | "9" | "10" | "14" | "30" | "31" | "32" | "34" => "laptop",
        "3" | "4" | "5" | "6" | "7" | "13" | "15" | "16" => "desktop",
        _ => "computer",
    }
}

fn has_any(ports: &BTreeSet<u16>, targets: &[u16]) -> bool {
    targets.iter().any(|p| ports.contains(p))
}

pub fn classify(
    is_gateway: bool,
    is_self: bool,
    hostname: &str,
    vendor: &str,
    ports: &BTreeSet<u16>,
    self_chassis: &'static str,
) -> &'static str {
    if is_gateway {
        return "router";
    }
    if is_self {
        return self_chassis;
    }

    let name = hostname.to_ascii_lowercase();
    if name.contains("eero") || name.contains("airport") || name.contains("extender") {
        return "router";
    }
    if name.contains("macbook") {
        return "laptop";
    }
    if name.contains("mac-mini") || name.contains("mac mini") || name.contains("imac") {
        return "desktop";
    }
    if name.starts_with("mac-") || name.ends_with("-mac") {
        return "computer";
    }
    if vendor == "Raspberry Pi" {
        return "raspberry-pi";
    }
    if name.contains("iphone") || name.contains("android") || name.contains("pixel") {
        return "phone";
    }
    if name.contains("ipad") {
        return "tablet";
    }
    if CAMERA_NAMES.iter().any(|t| name.contains(t)) {
        return "camera";
    }
    if has_any(ports, &[554]) && !has_any(ports, &[22, 445, 3389]) {
        return "camera";
    }
    if CONSOLE_NAMES.iter().any(|t| name.contains(t)) {
        return "console";
    }
    if vendor == "Microsoft" && !has_any(ports, &[445, 3389, 22]) {
        return "console";
    }
    if NAS_NAMES.iter().any(|t| name.contains(t)) || matches!(vendor, "Synology" | "QNAP") {
        return "nas";
    }
    if has_any(ports, &[9100]) {
        return "printer";
    }
    if matches!(vendor, "HP" | "Brother" | "Epson" | "Canon") && has_any(ports, &[631, 515]) {
        return "printer";
    }
    if vendor == "Roku" || TV_NAMES.iter().any(|t| name.contains(t)) {
        return "tv";
    }
    if matches!(vendor, "LG" | "Samsung" | "Sony") && has_any(ports, &[8009, 7000, 8060]) {
        return "tv";
    }
    if vendor == "Espressif" || has_any(ports, &[1883, 8883, 5683]) {
        return "iot";
    }
    if name.contains("homeassistant") || name.contains("home-assistant") || name.contains("hass") {
        return "iot";
    }
    if has_any(ports, &[445, 548]) && has_any(ports, &[5000, 5001]) {
        return "nas";
    }
    if matches!(
        vendor,
        "Apple"
            | "Dell"
            | "HP"
            | "ASUS"
            | "Intel"
            | "Microsoft"
            | "Lenovo"
            | "QEMU/KVM"
            | "VMware"
            | "VirtualBox"
            | "Hyper-V"
    ) {
        return "computer";
    }
    "unknown"
}
