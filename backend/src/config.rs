//! Shared JSON configuration store and Plasma applet config sync.
//!
//! Store: `$XDG_CONFIG_HOME/cachy-ports/config.json` (overridden by
//! `CACHY_PORTS_CONFIG_DIR`).
//!
//! Port Doctor's `scanIntervalSec` lives at the top level so `HostConfig`
//! watches the same file. `kb2uka.port-doctor` is an alias for that key.
//! `dev.reuk.ports` settings are read from matching `org.cachy.ports` Plasma
//! applet groups first (strictly filtered by `plugin=org.cachy.ports`), then
//! fall back to `config.json` and defaults.

use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Map, Value};

use crate::util::{atomic_write, which};

pub const DEFAULT_SCAN_INTERVAL_SEC: i64 = 300;
pub const MIN_SCAN_INTERVAL_SEC: i64 = 30;
pub const MAX_SCAN_INTERVAL_SEC: i64 = 3600;

pub const PORT_DOCTOR_PLUGIN: &str = "kb2uka.port-doctor";
pub const PORTS_PLUGIN: &str = "dev.reuk.ports";
pub const KNOWN_PLUGINS: &[&str] = &[PORT_DOCTOR_PLUGIN, PORTS_PLUGIN];
pub const PLASMA_PLUGIN_ID: &str = "org.cachy.ports";

#[derive(Debug, Clone)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub const ICON_ALERT_VALUES: &[&str] = &["Network", "Network and VPN", "Never"];
pub const THEME_MODE_VALUES: &[&str] = &["omarchy", "plasma"];

pub const PORTS_BOOL_KEYS: &[&str] = &[
    "showSystem",
    "showGuesses",
    "includeDocker",
    "includeUdp",
    "confirmActions",
];

pub const PORTS_STRING_KEYS: &[&str] = &["iconAlert", "ignoredPorts", "hiddenNames", "themeMode"];

pub const DOCTOR_KEYS: &[&str] = &[
    "scanIntervalSec",
    "themeMode",
    "notificationsEnabled",
    "firewallCheck",
    "preferredInterface",
];

pub fn ports_default(key: &str) -> Option<Value> {
    match key {
        "refreshIntervalSec" => Some(Value::from(5)),
        "iconAlert" => Some(Value::from("Network")),
        "ignoredPorts" => Some(Value::from("53,631,5353")),
        "hiddenNames" => Some(Value::from("")),
        "showSystem" => Some(Value::from(true)),
        "showGuesses" => Some(Value::from(true)),
        "includeDocker" => Some(Value::from(true)),
        "includeUdp" => Some(Value::from(false)),
        "confirmActions" => Some(Value::from(true)),
        "themeMode" => Some(Value::from("omarchy")),
        _ => None,
    }
}

pub fn firewall_check_enabled() -> bool {
    let data = read_raw(&config_path());
    data.get("firewallCheck").is_some_and(flag)
}

pub fn config_dir() -> PathBuf {
    if let Ok(override_dir) = env::var("CACHY_PORTS_CONFIG_DIR")
        && !override_dir.is_empty()
    {
        return expand_tilde(&override_dir);
    }
    xdg_config_home().join("cachy-ports")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

fn xdg_config_home() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return expand_tilde(&xdg);
    }
    home_dir().join(".config")
}

pub fn home_dir() -> PathBuf {
    if let Ok(home) = env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home);
    }
    PathBuf::from("/")
}

fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        return home_dir();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(raw)
}

pub fn read_raw(path: &Path) -> Map<String, Value> {
    let Ok(text) = fs::read_to_string(path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// Upstream `Panel.qml` rule: finite 30..=3600 seconds, half-up rounded; else 300.
pub fn normalize_scan_interval(value: Option<&Value>) -> i64 {
    let Some(val) = value else {
        return DEFAULT_SCAN_INTERVAL_SEC;
    };
    let num = match val {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    let Some(n) = num else {
        return DEFAULT_SCAN_INTERVAL_SEC;
    };
    if !n.is_finite() || n < MIN_SCAN_INTERVAL_SEC as f64 || n > MAX_SCAN_INTERVAL_SEC as f64 {
        return DEFAULT_SCAN_INTERVAL_SEC;
    }
    (n + 0.5).floor() as i64
}

/// Strict CLI validation for `scanIntervalSec` (rejects out-of-range/garbage).
pub fn validate_scan_interval(raw: &Value, from_json: bool) -> Result<i64, ConfigError> {
    let num = if from_json {
        match raw {
            Value::Number(n) => n
                .as_f64()
                .ok_or_else(|| ConfigError("scanIntervalSec must be finite".into()))?,
            _ => return Err(ConfigError("scanIntervalSec must be a number".into())),
        }
    } else {
        let text = match raw {
            Value::String(s) => s.trim().to_string(),
            Value::Number(n) => n.to_string(),
            _ => {
                return Err(ConfigError(format!(
                    "scanIntervalSec is not a number: {raw}"
                )));
            }
        };
        let parsed = text
            .parse::<f64>()
            .map_err(|_| ConfigError(format!("scanIntervalSec is not a number: {text:?}")))?;
        if !parsed.is_finite() {
            return Err(ConfigError("scanIntervalSec must be finite".into()));
        }
        parsed
    };
    if !num.is_finite() {
        return Err(ConfigError("scanIntervalSec must be finite".into()));
    }
    if num < MIN_SCAN_INTERVAL_SEC as f64 || num > MAX_SCAN_INTERVAL_SEC as f64 {
        return Err(ConfigError(format!(
            "scanIntervalSec must be between {MIN_SCAN_INTERVAL_SEC} and {MAX_SCAN_INTERVAL_SEC}"
        )));
    }
    Ok((num + 0.5).floor() as i64)
}

/// Upstream `Panel.qml` `flag()` rule: `"false"`, `"off"`, `"no"`, `"0"` are false;
/// any other string (including empty string) is true.
pub fn flag(value: &Value) -> bool {
    match value {
        Value::String(s) => {
            let text = s.trim().to_ascii_lowercase();
            !matches!(text.as_str(), "false" | "off" | "no" | "0")
        }
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0),
        Value::Null => true,
        _ => true,
    }
}

pub fn validate_ports_value(key: &str, raw: &Value, from_json: bool) -> Result<Value, ConfigError> {
    if ports_default(key).is_none() {
        return Err(ConfigError(format!("unknown {PORTS_PLUGIN} setting: {key}")));
    }
    if key == "refreshIntervalSec" {
        let num = if from_json {
            match raw {
                Value::Number(n) => n
                    .as_f64()
                    .ok_or_else(|| ConfigError("refreshIntervalSec must be finite".into()))?,
                _ => return Err(ConfigError("refreshIntervalSec must be a number".into())),
            }
        } else {
            let text = match raw {
                Value::String(s) => s.trim().to_string(),
                Value::Number(n) => n.to_string(),
                _ => {
                    return Err(ConfigError(format!(
                        "refreshIntervalSec is not a number: {raw}"
                    )));
                }
            };
            text.parse::<f64>().map_err(|_| {
                ConfigError(format!("refreshIntervalSec is not a number: {text:?}"))
            })?
        };
        if !num.is_finite() || num.fract() != 0.0 {
            return Err(ConfigError("refreshIntervalSec must be an integer".into()));
        }
        let int_val = num as i64;
        if !(2..=120).contains(&int_val) {
            return Err(ConfigError(
                "refreshIntervalSec must be between 2 and 120".into(),
            ));
        }
        return Ok(Value::from(int_val));
    }
    if key == "iconAlert" {
        let text = if from_json {
            raw.as_str()
                .ok_or_else(|| ConfigError("iconAlert must be a string".into()))?
                .to_string()
        } else {
            value_to_plain_string(raw)
        };
        if !ICON_ALERT_VALUES.contains(&text.as_str()) {
            return Err(ConfigError(format!(
                "iconAlert must be one of: {}",
                ICON_ALERT_VALUES.join(", ")
            )));
        }
        return Ok(Value::from(text));
    }
    if key == "themeMode" {
        let text = if from_json {
            raw.as_str()
                .ok_or_else(|| ConfigError("themeMode must be a string".into()))?
                .to_ascii_lowercase()
        } else {
            value_to_plain_string(raw).trim().to_ascii_lowercase()
        };
        if !THEME_MODE_VALUES.contains(&text.as_str()) {
            return Err(ConfigError(format!(
                "themeMode must be one of: {}",
                THEME_MODE_VALUES.join(", ")
            )));
        }
        return Ok(Value::from(text));
    }
    if PORTS_STRING_KEYS.contains(&key) {
        let text = if from_json {
            raw.as_str()
                .ok_or_else(|| ConfigError(format!("{key} must be a string")))?
                .to_string()
        } else {
            value_to_plain_string(raw)
        };
        return Ok(Value::from(text));
    }
    if PORTS_BOOL_KEYS.contains(&key) {
        if from_json {
            match raw {
                Value::Bool(_) | Value::String(_) => return Ok(Value::from(flag(raw))),
                Value::Number(n) if n.is_i64() || n.is_u64() => {
                    return Ok(Value::from(flag(raw)));
                }
                _ => return Err(ConfigError(format!("{key} must be a boolean"))),
            }
        }
        return Ok(Value::from(flag(&Value::String(value_to_plain_string(raw)))));
    }
    Err(ConfigError(format!("unknown {PORTS_PLUGIN} setting: {key}")))
}

fn value_to_plain_string(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn plasma_config_candidates(base: &Path) -> Vec<PathBuf> {
    vec![
        base.join("plasma-org.kde.plasma.desktop-appletsrc"),
        base.join("plasmawindowedrc"),
    ]
}

fn parse_group_header(line: &str) -> Option<Vec<String>> {
    let stripped = line.trim();
    if stripped.starts_with('[') && stripped.ends_with(']') && stripped.len() >= 2 {
        let inner = &stripped[1..stripped.len() - 1];
        return Some(inner.split("][").map(str::to_string).collect());
    }
    None
}

/// Nested `[group]` paths of `[Configuration][General]` sections belonging
/// strictly to applets whose `plugin=` equals `plugin_id`.
pub fn applet_config_groups(path: &Path, plugin_id: &str) -> Vec<Vec<String>> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let target = format!("plugin={plugin_id}");
    let mut matched: Vec<Vec<String>> = Vec::new();
    let mut current: Option<Vec<String>> = None;
    let mut has_plugin = false;

    let flush = |group: Option<Vec<String>>, matched_plugin: bool, out: &mut Vec<Vec<String>>| {
        if let Some(parts) = group
            && matched_plugin
        {
            out.push(parts);
        }
    };

    for line in text.lines() {
        if let Some(header) = parse_group_header(line) {
            flush(current.take(), has_plugin, &mut matched);
            current = Some(header);
            has_plugin = false;
        } else if current.is_some() {
            let compact: String = line.trim().chars().filter(|c| *c != ' ').collect();
            if compact == target {
                has_plugin = true;
            }
        }
    }
    flush(current, has_plugin, &mut matched);

    let mut result = Vec::new();
    for mut parts in matched {
        let is_containment_applet =
            parts.len() == 4 && parts[0] == "Containments" && parts[2] == "Applets";
        let is_windowed_applet = parts.len() == 2 && parts[0] == "Applets";
        if is_containment_applet || is_windowed_applet {
            parts.push("Configuration".to_string());
            parts.push("General".to_string());
            result.push(parts);
        }
    }
    result
}

/// Read `key` from an existing `org.cachy.ports` applet `[Configuration][General]` group.
/// Strictly ignores groups belonging to unrelated Plasma applets.
fn plasma_applet_setting(base: &Path, key: &str) -> Option<String> {
    for path in plasma_config_candidates(base) {
        if !path.is_file() {
            continue;
        }
        let allowed = applet_config_groups(&path, PLASMA_PLUGIN_ID);
        if allowed.is_empty() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let mut current: Option<Vec<String>> = None;
        for line in text.lines() {
            if let Some(header) = parse_group_header(line) {
                current = Some(header);
                continue;
            }
            let Some(ref group) = current else {
                continue;
            };
            if !allowed.iter().any(|g| g == group) {
                continue;
            }
            if let Some((name, value)) = line.trim().split_once('=')
                && name.trim() == key
            {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

fn normalize_plasma_value(key: &str, text: &str) -> Value {
    if PORTS_BOOL_KEYS.contains(&key) {
        return Value::from(flag(&Value::String(text.to_string())));
    }
    if key == "refreshIntervalSec" {
        return match text.trim().parse::<f64>() {
            Ok(n) if !n.is_finite() || n == 0.0 => Value::from(5),
            Ok(n) => Value::from(((n + 0.5).floor() as i64).clamp(2, 120)),
            Err(_) => Value::from(text.to_string()),
        };
    }
    Value::from(text.to_string())
}

fn sync_plasma_applet_setting(base: &Path, key: &str, value: &Value) -> Result<(), ConfigError> {
    let path_env = env::var("PATH").ok();
    let writer = which("kwriteconfig6", path_env.as_deref());
    let plain = match value {
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };

    for path in plasma_config_candidates(base) {
        if !path.is_file() {
            continue;
        }
        let groups = applet_config_groups(&path, PLASMA_PLUGIN_ID);
        if groups.is_empty() {
            continue;
        }
        if let Some(ref bin) = writer {
            for parts in &groups {
                let mut cmd = Command::new(bin);
                cmd.arg("--file").arg(&path).arg("--notify");
                for part in parts {
                    cmd.arg("--group").arg(part);
                }
                cmd.arg("--key").arg(key);
                if value.is_boolean() {
                    cmd.arg("--type").arg("bool");
                }
                cmd.arg(&plain);
                let out = cmd.output().map_err(|e| {
                    ConfigError(format!(
                        "could not update Plasma config {}: {e}",
                        path.display()
                    ))
                })?;
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    return Err(ConfigError(format!(
                        "could not update Plasma config {}: {}",
                        path.display(),
                        stderr.trim()
                    )));
                }
            }
        } else {
            edit_kconfig_ini(&path, &groups, key, &plain).map_err(|e| {
                ConfigError(format!(
                    "could not update Plasma config {}: {e}",
                    path.display()
                ))
            })?;
        }
    }
    Ok(())
}

fn edit_kconfig_ini(
    path: &Path,
    groups: &[Vec<String>],
    key: &str,
    line_value: &str,
) -> std::io::Result<()> {
    let mut text = fs::read_to_string(path)?;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for parts in groups {
        let header = format!("[{}]", parts.join("]["));
        let lines: Vec<&str> = text.lines().collect();
        if let Some(header_idx) = lines.iter().position(|l| l.trim() == header) {
            let mut end_idx = lines.len();
            for (idx, line) in lines.iter().enumerate().skip(header_idx + 1) {
                if parse_group_header(line).is_some() {
                    end_idx = idx;
                    break;
                }
            }
            let mut updated: Vec<String> = lines.iter().map(|s| (*s).to_string()).collect();
            let mut replaced = false;
            for line in &mut updated[(header_idx + 1)..end_idx] {
                if let Some((name, _)) = line.trim().split_once('=')
                    && name.trim() == key
                {
                    *line = format!("{key}={line_value}");
                    replaced = true;
                    break;
                }
            }
            if !replaced {
                updated.insert(header_idx + 1, format!("{key}={line_value}"));
            }
            text = updated.join("\n");
            text.push('\n');
        } else {
            text.push('\n');
            text.push_str(&header);
            text.push('\n');
            text.push_str(&format!("{key}={line_value}\n"));
        }
    }
    atomic_write(path, text.as_bytes())
}

pub fn get_value(plugin: Option<&str>, key: &str) -> Result<Value, ConfigError> {
    get_value_at(plugin, key, &config_path(), &xdg_config_home())
}

pub fn get_value_at(
    plugin: Option<&str>,
    key: &str,
    json_path: &Path,
    plasma_base: &Path,
) -> Result<Value, ConfigError> {
    let data = read_raw(json_path);
    match plugin {
        None | Some(PORT_DOCTOR_PLUGIN) => match key {
            "scanIntervalSec" => Ok(Value::from(normalize_scan_interval(
                data.get("scanIntervalSec"),
            ))),
            "themeMode" => {
                let val = data
                    .get("themeMode")
                    .and_then(Value::as_str)
                    .map(str::to_ascii_lowercase)
                    .filter(|s| THEME_MODE_VALUES.contains(&s.as_str()))
                    .unwrap_or_else(|| "omarchy".into());
                Ok(Value::from(val))
            }
            "notificationsEnabled" => Ok(Value::from(
                data.get("notificationsEnabled").is_some_and(flag),
            )),
            "firewallCheck" => Ok(Value::from(
                data.get("firewallCheck").is_some_and(flag),
            )),
            "preferredInterface" => Ok(Value::from(
                data.get("preferredInterface")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            )),
            _ => Err(ConfigError(format!(
                "unknown {PORT_DOCTOR_PLUGIN} setting: {key}"
            ))),
        },
        Some(PORTS_PLUGIN) => {
            let Some(default_val) = ports_default(key) else {
                return Err(ConfigError(format!("unknown {PORTS_PLUGIN} setting: {key}")));
            };
            if let Some(plasma_val) = plasma_applet_setting(plasma_base, key) {
                return Ok(normalize_plasma_value(key, &plasma_val));
            }
            if let Some(Value::Object(plugins)) = data.get("plugins")
                && let Some(Value::Object(section)) = plugins.get(PORTS_PLUGIN)
                && let Some(val) = section.get(key)
            {
                if PORTS_BOOL_KEYS.contains(&key) {
                    return Ok(Value::from(flag(val)));
                }
                return Ok(val.clone());
            }
            Ok(default_val)
        }
        Some(other) => Err(ConfigError(format!("unknown plugin: {other}"))),
    }
}

pub fn set_value(
    plugin: Option<&str>,
    key: &str,
    raw_value: &Value,
    from_json: bool,
) -> Result<Value, ConfigError> {
    set_value_at(plugin, key, raw_value, from_json, &config_path(), &xdg_config_home())
}

pub fn set_value_at(
    plugin: Option<&str>,
    key: &str,
    raw_value: &Value,
    from_json: bool,
    json_path: &Path,
    plasma_base: &Path,
) -> Result<Value, ConfigError> {
    let mut data = read_raw(json_path);
    data.entry("version".to_string())
        .or_insert_with(|| Value::from(1));

    match plugin {
        None | Some(PORT_DOCTOR_PLUGIN) => match key {
            "scanIntervalSec" => {
                let value = validate_scan_interval(raw_value, from_json)?;
                data.insert("scanIntervalSec".to_string(), Value::from(value));
                write_json_map(json_path, &data)?;
                Ok(Value::from(value))
            }
            "themeMode" => {
                let text = if from_json {
                    raw_value
                        .as_str()
                        .ok_or_else(|| ConfigError("themeMode must be a string".into()))?
                        .to_ascii_lowercase()
                } else {
                    value_to_plain_string(raw_value).trim().to_ascii_lowercase()
                };
                if !THEME_MODE_VALUES.contains(&text.as_str()) {
                    return Err(ConfigError(format!(
                        "themeMode must be one of: {}",
                        THEME_MODE_VALUES.join(", ")
                    )));
                }
                data.insert("themeMode".to_string(), Value::from(text.clone()));
                write_json_map(json_path, &data)?;
                Ok(Value::from(text))
            }
            "notificationsEnabled" | "firewallCheck" => {
                let val = if from_json {
                    match raw_value {
                        Value::Bool(_) | Value::String(_) => flag(raw_value),
                        Value::Number(n) if n.is_i64() || n.is_u64() => flag(raw_value),
                        _ => return Err(ConfigError(format!("{key} must be a boolean"))),
                    }
                } else {
                    flag(&Value::String(value_to_plain_string(raw_value)))
                };
                data.insert(key.to_string(), Value::from(val));
                write_json_map(json_path, &data)?;
                Ok(Value::from(val))
            }
            "preferredInterface" => {
                let text = if from_json {
                    raw_value
                        .as_str()
                        .ok_or_else(|| ConfigError("preferredInterface must be a string".into()))?
                        .to_string()
                } else {
                    value_to_plain_string(raw_value)
                };
                data.insert("preferredInterface".to_string(), Value::from(text.clone()));
                write_json_map(json_path, &data)?;
                Ok(Value::from(text))
            }
            _ => Err(ConfigError(format!(
                "unknown {PORT_DOCTOR_PLUGIN} setting: {key}"
            ))),
        },
        Some(PORTS_PLUGIN) => {
            let value = validate_ports_value(key, raw_value, from_json)?;
            // Update Plasma first so a kwriteconfig6 failure leaves config.json untouched.
            sync_plasma_applet_setting(plasma_base, key, &value)?;
            let plugins = data
                .entry("plugins".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if !plugins.is_object() {
                *plugins = Value::Object(Map::new());
            }
            let section = plugins
                .as_object_mut()
                .expect("object")
                .entry(PORTS_PLUGIN.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if !section.is_object() {
                *section = Value::Object(Map::new());
            }
            section
                .as_object_mut()
                .expect("object")
                .insert(key.to_string(), value.clone());
            write_json_map(json_path, &data)?;
            Ok(value)
        }
        Some(other) => Err(ConfigError(format!("unknown plugin: {other}"))),
    }
}

fn write_json_map(path: &Path, map: &Map<String, Value>) -> Result<(), ConfigError> {
    let mut bytes = serde_json::to_vec_pretty(&Value::Object(map.clone()))
        .map_err(|e| ConfigError(format!("could not serialize config: {e}")))?;
    bytes.push(b'\n');
    atomic_write(path, &bytes)
        .map_err(|e| ConfigError(format!("could not write {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("{prefix}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn plasma_applet_setting_ignores_unrelated_applets() {
        let dir = temp_dir("cachy-cfg-filter");
        let cfg = dir.join("config.json");
        let xdg = dir.join("xdg");
        fs::create_dir_all(&xdg).unwrap();
        let rc = xdg.join("plasmawindowedrc");
        fs::write(
            &rc,
            "[Applets][1]\nplugin=org.kde.plasma.digitalclock\n\n\
             [Applets][1][Configuration][General]\nrefreshIntervalSec=99\nshowSystem=false\n",
        )
        .unwrap();

        // Must ignore digitalclock's keys and fall back to defaults.
        assert_eq!(
            get_value_at(Some(PORTS_PLUGIN), "refreshIntervalSec", &cfg, &xdg).unwrap(),
            Value::from(5)
        );
        assert_eq!(
            get_value_at(Some(PORTS_PLUGIN), "showSystem", &cfg, &xdg).unwrap(),
            Value::from(true)
        );

        // Now add our applet AFTER digitalclock; must read only our applet's values.
        fs::write(
            &rc,
            "[Applets][1]\nplugin=org.kde.plasma.digitalclock\n\n\
             [Applets][1][Configuration][General]\nrefreshIntervalSec=99\nshowSystem=false\n\n\
             [Applets][2]\nplugin=org.cachy.ports\n\n\
             [Applets][2][Configuration][General]\nrefreshIntervalSec=17\nshowSystem=true\n",
        )
        .unwrap();
        assert_eq!(
            get_value_at(Some(PORTS_PLUGIN), "refreshIntervalSec", &cfg, &xdg).unwrap(),
            Value::from(17)
        );
        assert_eq!(
            get_value_at(Some(PORTS_PLUGIN), "showSystem", &cfg, &xdg).unwrap(),
            Value::from(true)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn half_up_rounding_matches_js_math_round() {
        assert_eq!(validate_scan_interval(&Value::from("30.5"), false).unwrap(), 31);
        assert_eq!(validate_scan_interval(&Value::from("3599.5"), false).unwrap(), 3600);
        assert_eq!(validate_scan_interval(&Value::from("30.49"), false).unwrap(), 30);
    }

    #[test]
    fn flag_matches_upstream_rules() {
        for raw in ["false", "off", "no", "0", " FALSE ", "Off", "No"] {
            assert!(!flag(&Value::from(raw)), "expected false for {raw:?}");
        }
        for raw in ["true", "on", "yes", "1", "maybe?", ""] {
            assert!(flag(&Value::from(raw)), "expected true for {raw:?}");
        }
    }
}
