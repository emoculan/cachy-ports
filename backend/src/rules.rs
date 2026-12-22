//! User-extensible rules, custom service catalog, watch rules/suppressions,
//! and optional device aliases stored in `$CACHY_PORTS_CONFIG_DIR/rules.json`
//! (default `~/.config/cachy-ports/rules.json`).
//!
//! Privacy default: this file is NEVER created automatically. Only when a user
//! explicitly creates it (or saves an alias/suppression) are rules loaded.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::config_dir;
use crate::util::{atomic_write, clean_display, read_private_file};

pub const MAX_RULES_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UserRules {
    #[serde(default = "default_version")]
    pub version: u32,
    /// Map of `"tcp:9229"` or `"udp:51820"` or `"9229"` -> custom service info.
    #[serde(default)]
    pub services: BTreeMap<String, CustomService>,
    /// Watch/vulnerability rule extensions and suppressions.
    #[serde(default)]
    pub watch: WatchConfig,
    /// Optional per-IP or per-MAC device alias and note.
    #[serde(default)]
    pub aliases: BTreeMap<String, DeviceAlias>,
}

fn default_version() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomService {
    pub slug: String,
    pub display: String,
    #[serde(default = "default_class")]
    pub class: String,
}

fn default_class() -> String {
    "infra".into()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WatchConfig {
    #[serde(default)]
    pub suppress: Vec<WatchSuppression>,
    #[serde(default)]
    pub rules: Vec<CustomWatchRule>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WatchSuppression {
    #[serde(default)]
    pub ip: String,
    pub port: u16,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomWatchRule {
    pub ports: Vec<u16>,
    #[serde(default = "default_severity")]
    pub severity: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
}

fn default_severity() -> String {
    "note".into()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeviceAlias {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub note: String,
}

pub fn rules_path() -> PathBuf {
    config_dir().join("rules.json")
}

pub fn load_rules() -> UserRules {
    load_rules_from(&rules_path()).unwrap_or_default()
}

pub fn load_rules_from(path: &Path) -> Result<UserRules, String> {
    let Some(text) = read_private_file(path, MAX_RULES_BYTES, false)? else {
        return Ok(UserRules::default());
    };
    let mut rules: UserRules = serde_json::from_str(&text)
        .map_err(|e| format!("invalid JSON in {}: {e}", path.display()))?;
    sanitize_rules(&mut rules);
    Ok(rules)
}

fn sanitize_rules(rules: &mut UserRules) {
    for svc in rules.services.values_mut() {
        svc.slug = clean_display(&svc.slug, 32);
        svc.display = clean_display(&svc.display, 48);
        svc.class = match svc.class.as_str() {
            "remote" | "web" | "media" | "file" | "print" | "iot" | "db" | "mail" | "infra" => {
                svc.class.clone()
            }
            _ => "unknown".into(),
        };
    }
    for rule in &mut rules.watch.rules {
        rule.severity = if rule.severity.eq_ignore_ascii_case("review") {
            "review".into()
        } else {
            "note".into()
        };
        rule.title = clean_display(&rule.title, 80);
        rule.detail = clean_display(&rule.detail, 200);
    }
    for sup in &mut rules.watch.suppress {
        sup.ip = clean_display(&sup.ip, 64);
        sup.reason = clean_display(&sup.reason, 120);
    }
    for alias in rules.aliases.values_mut() {
        alias.name = clean_display(&alias.name, 63);
        alias.note = clean_display(&alias.note, 160);
    }
}

pub fn save_rules(rules: &UserRules) -> Result<(), String> {
    save_rules_to(&rules_path(), rules)
}

pub fn save_rules_to(path: &Path, rules: &UserRules) -> Result<(), String> {
    let mut clean = rules.clone();
    sanitize_rules(&mut clean);
    let mut bytes = serde_json::to_vec_pretty(&clean)
        .map_err(|e| format!("cannot serialize rules: {e}"))?;
    bytes.push(b'\n');
    atomic_write(path, &bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

impl UserRules {
    pub fn lookup_service(&self, port: u16, proto: &str) -> Option<&CustomService> {
        let base = if proto.starts_with("udp") { "udp" } else { "tcp" };
        self.services
            .get(&format!("{base}:{port}"))
            .or_else(|| self.services.get(&port.to_string()))
    }

    pub fn lookup_alias(&self, ip: &str, mac: &str) -> Option<&DeviceAlias> {
        if !mac.is_empty()
            && let Some(a) = self.aliases.get(&mac.to_ascii_lowercase())
        {
            return Some(a);
        }
        self.aliases.get(ip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_roundtrip_and_lookup() {
        let dir = std::env::temp_dir().join(format!("cachy-rules-{}", std::process::id()));
        let path = dir.join("rules.json");
        let _ = std::fs::remove_dir_all(&dir);

        let mut rules = UserRules::default();
        rules.services.insert(
            "tcp:9229".into(),
            CustomService {
                slug: "node-debug".into(),
                display: "Node Inspector".into(),
                class: "web".into(),
            },
        );
        rules.aliases.insert(
            "192.168.1.50".into(),
            DeviceAlias {
                name: "TrueNAS".into(),
                note: "Main NAS".into(),
            },
        );
        save_rules_to(&path, &rules).unwrap();

        let loaded = load_rules_from(&path).unwrap();
        let svc = loaded.lookup_service(9229, "tcp6").unwrap();
        assert_eq!(svc.display, "Node Inspector");
        assert_eq!(svc.class, "web");
        assert_eq!(loaded.lookup_alias("192.168.1.50", "").unwrap().name, "TrueNAS");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rules_loader_rejects_symlinks() {
        let dir = std::env::temp_dir().join(format!("cachy-rules-sym-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let real = dir.join("real.json");
        let link = dir.join("rules.json");
        std::fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let err = load_rules_from(&link).unwrap_err();
        assert!(err.contains("symlink"), "expected symlink error, got {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
