//! Rust D-Bus user service (`org.cachy.Ports1`) and Plasma KRunner plugin
//! (`org.kde.krunner1` at `/KRunner`), plus desktop notifications via
//! `org.freedesktop.Notifications`.
//!
//! All potentially blocking operations (scans, container stops, systemd calls)
//! run on worker threads via a minimal zero-dependency future (`spawn_blocking`)
//! so the `zbus` dispatch loop never stalls and no nested `block_on` is used.

use std::collections::HashMap;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, connection, interface};

use crate::VERSION;
use crate::config::{PORTS_PLUGIN, get_value, set_value};
use crate::doctor;
use crate::helper::{current_env_map, sanitized_environment};
use crate::ports::{self, ListenerJson, OwnerJson, classify::is_safe_local_url};
use crate::util::which;

pub const BUS_NAME: &str = "org.cachy.Ports1";
pub const SERVICE_PATH: &str = "/org/cachy/Ports1";
pub const KRUNNER_PATH: &str = "/KRunner";

const MAX_BLOCKING_WORKERS: usize = 32;
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

struct WorkerSlot;
impl Drop for WorkerSlot {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Zero-dependency blocking-offload future for async `zbus` handlers.
/// Bounds concurrent worker threads and always wakes on panic so an RPC never hangs.
struct BlockingFuture<T> {
    state: Arc<Mutex<(Option<T>, Option<Waker>)>>,
}

impl<T: Send + 'static> Future for BlockingFuture<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(val) = guard.0.take() {
            return Poll::Ready(val);
        }
        guard.1 = Some(cx.waker().clone());
        Poll::Pending
    }
}

fn spawn_blocking_or<F, T>(fallback: T, f: F) -> BlockingFuture<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Clone + Send + 'static,
{
    let state: Arc<Mutex<(Option<T>, Option<Waker>)>> = Arc::new(Mutex::new((None, None)));
    let prev = ACTIVE_WORKERS.fetch_add(1, Ordering::AcqRel);
    if prev >= MAX_BLOCKING_WORKERS {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::AcqRel);
        if let Ok(mut guard) = state.lock() {
            guard.0 = Some(fallback);
        }
        return BlockingFuture { state };
    }
    let worker_state = Arc::clone(&state);
    let worker_fallback = fallback.clone();
    if thread::Builder::new()
        .name("cachy-dbus-work".into())
        .spawn(move || {
            let _slot = WorkerSlot;
            let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or(worker_fallback);
            let mut guard = worker_state.lock().unwrap_or_else(|e| e.into_inner());
            guard.0 = Some(result);
            if let Some(waker) = guard.1.take() {
                waker.wake();
            }
        })
        .is_err()
    {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::AcqRel);
        if let Ok(mut guard) = state.lock() {
            guard.0 = Some(fallback);
        }
    }
    BlockingFuture { state }
}

fn spawn_blocking<F, T>(f: F) -> BlockingFuture<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Clone + Default + Send + 'static,
{
    spawn_blocking_or(T::default(), f)
}

async fn sleep_async(dur: Duration) {
    spawn_blocking(move || thread::sleep(dur)).await;
}

/// Send an optional KDE/FreeDesktop notification over the session D-Bus.
pub fn send_notification(summary: &str, body: &str, urgency: u8) -> Result<u32, String> {
    zbus::block_on(send_notification_async(summary, body, urgency))
}

async fn send_notification_async(summary: &str, body: &str, urgency: u8) -> Result<u32, String> {
    let conn = Connection::session()
        .await
        .map_err(|e| format!("session D-Bus unavailable: {e}"))?;
    let mut hints: HashMap<&str, zbus::zvariant::Value<'_>> = HashMap::new();
    hints.insert("urgency", zbus::zvariant::Value::U8(urgency.min(2)));
    let actions: Vec<&str> = Vec::new();
    let msg = conn
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Port Doctor",
                0u32,
                "network-wired",
                summary,
                body,
                actions,
                hints,
                5000i32,
            ),
        )
        .await
        .map_err(|e| format!("Notify failed: {e}"))?;
    let id: u32 = msg.body().deserialize().unwrap_or(0);
    Ok(id)
}

fn spawn_and_reap(bin: &Path, args: &[&str]) -> bool {
    match Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

fn spawn_detached(program: &str, args: &[&str]) -> bool {
    let Some(bin) = which(program, Some("/usr/bin:/bin:/usr/local/bin")) else {
        return false;
    };
    spawn_and_reap(&bin, args)
}

pub fn launch_port_doctor(page: &str, search: &str) -> bool {
    let mut argv: Vec<&str> = Vec::new();
    if matches!(
        page,
        "topology" | "devices" | "ports" | "services" | "machine" | "watch" | "history" | "settings"
    ) {
        argv.push("--page");
        argv.push(page);
    }
    let trimmed_search: String = search.trim().chars().take(128).collect();
    if !trimmed_search.is_empty() {
        argv.push("--search");
        argv.push(&trimmed_search);
    }
    if spawn_detached("/usr/bin/cachy-port-doctor", &argv) {
        return true;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(root) = exe.parent().and_then(Path::parent).and_then(Path::parent)
    {
        let dev_script = root.join("scripts/cachy-port-doctor");
        if dev_script.is_file() {
            return spawn_and_reap(&dev_script, &argv);
        }
    }
    false
}

struct PortsService {
    last_snapshot: Arc<Mutex<String>>,
}

#[interface(name = "org.cachy.Ports1")]
impl PortsService {
    #[zbus(property)]
    fn version(&self) -> String {
        VERSION.to_string()
    }

    #[zbus(property)]
    fn last_snapshot(&self) -> String {
        self.last_snapshot
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    async fn scan_ports(
        &self,
        include_udp: bool,
        include_docker: bool,
        ignored_ports: String,
    ) -> String {
        let snap = Arc::clone(&self.last_snapshot);
        spawn_blocking(move || {
            let env = sanitized_environment(&current_env_map());
            let payload = ports::scan(include_udp, include_docker, &ignored_ports, &env);
            let text = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
            if let Ok(mut guard) = snap.lock() {
                *guard = text.clone();
            }
            text
        })
        .await
    }

    async fn signal_process(&self, pid: i32, start: u64, sig: String) -> String {
        spawn_blocking(move || match ports::signal_pid(pid, start, &sig) {
            Ok(()) => json!({ "ok": true }).to_string(),
            Err(msg) => json!({ "ok": false, "error": msg }).to_string(),
        })
        .await
    }

    async fn stop_container(&self, container_id: String) -> String {
        spawn_blocking(move || {
            let env = sanitized_environment(&current_env_map());
            match ports::stop_docker_container(&container_id, &env) {
                Ok(()) => json!({ "ok": true }).to_string(),
                Err(msg) => json!({ "ok": false, "error": msg }).to_string(),
            }
        })
        .await
    }

    async fn control_user_service(&self, unit: String, action: String) -> String {
        spawn_blocking(move || match ports::control_user_unit(&unit, &action) {
            Ok(()) => json!({ "ok": true }).to_string(),
            Err(msg) => json!({ "ok": false, "error": msg }).to_string(),
        })
        .await
    }

    async fn scan_machine(&self) -> String {
        spawn_blocking(|| {
            serde_json::to_string(&doctor::machine_payload()).unwrap_or_else(|_| "{}".to_string())
        })
        .await
    }

    async fn scan_lan(&self, quick: bool, iface: String) -> String {
        spawn_blocking(move || {
            let opt = (!iface.is_empty()).then_some(iface.as_str());
            serde_json::to_string(&doctor::lan_payload_for_interface(quick, opt))
                .unwrap_or_else(|_| "{}".to_string())
        })
        .await
    }

    async fn test_sources(&self) -> String {
        spawn_blocking(|| {
            serde_json::to_string(&doctor::test_sources_payload())
                .unwrap_or_else(|_| "[]".to_string())
        })
        .await
    }

    async fn get_config(&self, plugin: String, key: String) -> String {
        spawn_blocking(move || {
            let p = (!plugin.is_empty()).then_some(plugin.as_str());
            match get_value(p, &key) {
                Ok(v) => json!({ "ok": true, "value": v }).to_string(),
                Err(e) => json!({ "ok": false, "error": e.0 }).to_string(),
            }
        })
        .await
    }

    async fn set_config(&self, plugin: String, key: String, value: String) -> String {
        spawn_blocking(move || {
            let p = (!plugin.is_empty()).then_some(plugin.as_str());
            match set_value(p, &key, &Value::String(value), false) {
                Ok(v) => json!({ "ok": true, "value": v }).to_string(),
                Err(e) => json!({ "ok": false, "error": e.0 }).to_string(),
            }
        })
        .await
    }

    fn open_port_doctor(&self, page: &str, search: &str) -> bool {
        launch_port_doctor(page, search)
    }

    async fn notify(&self, summary: &str, body: &str, urgency: u8) -> u32 {
        send_notification_async(summary, body, urgency).await.unwrap_or(0)
    }

    #[zbus(signal)]
    async fn ports_changed(emitter: &SignalEmitter<'_>, payload_json: &str) -> zbus::Result<()>;
}

// ------------------------------------------------------------------ KRunner (`org.kde.krunner1`)

#[derive(Clone, Debug)]
struct CachedRunnerMatch {
    port: u16,
    url: Option<String>,
    pid: Option<i32>,
    start: Option<u64>,
    owned: bool,
    container_id: Option<String>,
}

struct KRunnerService {
    matches: Arc<Mutex<HashMap<String, CachedRunnerMatch>>>,
}

type KRunnerMatchTuple = (String, String, String, i32, f64, HashMap<String, OwnedValue>);

fn listener_title(l: &ListenerJson) -> String {
    match &l.owner {
        OwnerJson::Process { app, name, .. } => {
            if !app.is_empty() {
                app.clone()
            } else {
                name.clone()
            }
        }
        OwnerJson::Container { name, .. } => name.clone(),
        OwnerJson::Unknown { guess, .. } => guess
            .map(|g| format!("{g}?"))
            .unwrap_or_else(|| "Unknown".into()),
    }
}

fn listener_subtext(l: &ListenerJson) -> String {
    let mut parts = Vec::new();
    parts.push(l.proto.to_uppercase());
    if l.scope == "network" {
        parts.push("LAN".into());
    } else if l.scope == "overlay" {
        parts.push("VPN".into());
    } else {
        parts.push("local".into());
    }
    if let Some(svc) = &l.service {
        parts.push(svc.clone());
    }
    match &l.owner {
        OwnerJson::Process { pid, unit, .. } => {
            if !unit.is_empty() {
                parts.push(unit.clone());
            }
            parts.push(format!("PID {pid}"));
        }
        OwnerJson::Container { image, runtime, .. } => {
            if !runtime.is_empty() {
                parts.push((*runtime).to_string());
            }
            if !image.is_empty() {
                parts.push(image.clone());
            }
        }
        OwnerJson::Unknown { .. } => {
            parts.push(l.addresses.join(", "));
        }
    }
    parts.join(" · ")
}

/// Pure query parser for KRunner: returns `Some(filter_text)` when query is
/// intended for cachy-ports (`:3000`, `port 5432`, `ports`, `ports lan`, etc.).
pub fn parse_krunner_query(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix(':') {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return Some(rest.to_string());
        }
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "ports" || lower == "port" {
        return Some(String::new());
    }
    if let Some(rest) = lower.strip_prefix("ports ") {
        return Some(rest.trim().to_string());
    }
    if let Some(rest) = lower.strip_prefix("port ") {
        return Some(rest.trim().to_string());
    }
    if let Some(rest) = lower.strip_prefix("port:") {
        return Some(rest.trim().to_string());
    }
    None
}

#[interface(name = "org.kde.krunner1")]
impl KRunnerService {
    fn teardown(&self) {
        if let Ok(mut map) = self.matches.lock() {
            map.clear();
        }
    }

    fn set_activation_token(&self, _token: &str) {}

    fn actions(&self) -> Vec<(String, String, String)> {
        vec![
            ("open".into(), "Open in Browser".into(), "internet-web-browser".into()),
            ("copy".into(), "Copy URL".into(), "edit-copy".into()),
            ("terminate".into(), "Stop / Terminate".into(), "process-stop".into()),
            ("doctor".into(), "Inspect in Port Doctor".into(), "network-wired".into()),
        ]
    }

    #[zbus(name = "Match")]
    async fn match_query(&self, query: String) -> Vec<KRunnerMatchTuple> {
        let Some(needle) = parse_krunner_query(&query) else {
            return Vec::new();
        };
        let matches_ref = Arc::clone(&self.matches);
        spawn_blocking(move || {
            let env = sanitized_environment(&current_env_map());
            let ignored = get_value(Some(PORTS_PLUGIN), "ignoredPorts")
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| "53,631,5353".into());
            let include_udp = get_value(Some(PORTS_PLUGIN), "includeUdp")
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let include_docker = get_value(Some(PORTS_PLUGIN), "includeDocker")
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            let payload = ports::scan(include_udp, include_docker, &ignored, &env);
            let mut results = Vec::new();
            let mut cache_updates = HashMap::new();

            for l in payload.listeners {
                let title = listener_title(&l);
                let subtext = listener_subtext(&l);
                let hay = format!(
                    "{} {} {} {} {} {}",
                    l.port,
                    l.proto,
                    l.scope,
                    title,
                    l.service.as_deref().unwrap_or(""),
                    subtext
                )
                .to_ascii_lowercase();

                let matched = if needle.is_empty() {
                    true
                } else if needle == "lan" {
                    l.scope == "network"
                } else if needle == "vpn" {
                    l.scope == "overlay"
                } else if needle == "docker" || needle == "container" {
                    matches!(l.owner, OwnerJson::Container { .. })
                } else {
                    hay.contains(&needle)
                };
                if !matched {
                    continue;
                }

                let exact_port = l.port.to_string() == needle;
                let relevance = if exact_port { 1.0 } else { 0.8 };
                let match_type = if exact_port { 100 } else { 70 };
                let icon = match l.scope {
                    "network" => "network-wired",
                    "overlay" => "network-vpn",
                    _ => "network-server",
                };

                let mut action_ids: Vec<String> = Vec::new();
                if l.url.as_deref().is_some_and(is_safe_local_url) {
                    action_ids.push("open".into());
                    action_ids.push("copy".into());
                }
                let (pid, start, owned, container_id) = match &l.owner {
                    OwnerJson::Process {
                        pid,
                        start,
                        owned,
                        ..
                    } => {
                        if *owned && *start > 0 {
                            action_ids.push("terminate".into());
                        }
                        (Some(*pid), Some(*start), *owned, None)
                    }
                    OwnerJson::Container { id, .. } => {
                        action_ids.push("terminate".into());
                        (None, None, false, Some(id.clone()))
                    }
                    OwnerJson::Unknown { .. } => (None, None, false, None),
                };
                action_ids.push("doctor".into());

                let mut props: HashMap<String, OwnedValue> = HashMap::new();
                if let Ok(v) = OwnedValue::try_from(zbus::zvariant::Value::from(subtext.clone())) {
                    props.insert("subtext".into(), v);
                }
                if let Ok(v) = OwnedValue::try_from(zbus::zvariant::Value::from("Ports")) {
                    props.insert("category".into(), v);
                }
                if let Ok(v) = OwnedValue::try_from(zbus::zvariant::Value::from(action_ids)) {
                    props.insert("actions".into(), v);
                }

                cache_updates.insert(
                    l.key.clone(),
                    CachedRunnerMatch {
                        port: l.port,
                        url: l.url.clone(),
                        pid,
                        start,
                        owned,
                        container_id,
                    },
                );

                results.push((
                    l.key,
                    format!(":{} — {title}", l.port),
                    icon.into(),
                    match_type,
                    relevance,
                    props,
                ));

                if results.len() >= 12 {
                    break;
                }
            }

            if let Ok(mut guard) = matches_ref.lock() {
                *guard = cache_updates;
            }
            results
        })
        .await
    }

    async fn run(&self, match_id: String, action_id: String) {
        let entry = self
            .matches
            .lock()
            .ok()
            .and_then(|map| map.get(&match_id).cloned());
        let Some(m) = entry else {
            return;
        };

        spawn_blocking(move || {
            let effective = if action_id.is_empty() {
                if m.url.as_deref().is_some_and(is_safe_local_url) {
                    "open"
                } else {
                    "doctor"
                }
            } else {
                action_id.as_str()
            };

            match effective {
                "open" => {
                    if let Some(url) = &m.url
                        && is_safe_local_url(url)
                    {
                        let _ = spawn_detached("/usr/bin/xdg-open", &[url]);
                    }
                }
                "copy" => {
                    if let Some(url) = &m.url
                        && is_safe_local_url(url)
                    {
                        let _ = spawn_detached("/usr/bin/wl-copy", &["--", url]);
                    }
                }
                "terminate" => {
                    if let Some(cid) = &m.container_id {
                        let env = sanitized_environment(&current_env_map());
                        let _ = ports::stop_docker_container(cid, &env);
                    } else if m.owned
                        && let (Some(pid), Some(start)) = (m.pid, m.start)
                    {
                        let _ = ports::signal_pid(pid, start, "term");
                    }
                }
                _ => {
                    launch_port_doctor("ports", &m.port.to_string());
                }
            }
        })
        .await;
    }
}

/// Start the long-running session D-Bus service (`org.cachy.Ports1` + KRunner).
pub fn run_daemon() -> Result<(), String> {
    zbus::block_on(async {
        let last_snapshot = Arc::new(Mutex::new(String::new()));
        let service = PortsService {
            last_snapshot: Arc::clone(&last_snapshot),
        };
        let runner = KRunnerService {
            matches: Arc::new(Mutex::new(HashMap::new())),
        };

        let conn = connection::Builder::session()
            .map_err(|e| format!("session D-Bus builder failed: {e}"))?
            .name(BUS_NAME)
            .map_err(|e| format!("cannot register D-Bus name {BUS_NAME}: {e}"))?
            .serve_at(SERVICE_PATH, service)
            .map_err(|e| format!("cannot serve {SERVICE_PATH}: {e}"))?
            .serve_at(KRUNNER_PATH, runner)
            .map_err(|e| format!("cannot serve {KRUNNER_PATH}: {e}"))?
            .build()
            .await
            .map_err(|e| format!("D-Bus daemon startup failed: {e}"))?;

        // Cooperative async diff publisher (zero nested `block_on`).
        let mut prev_listeners = String::new();
        loop {
            let (interval, full, changed) = spawn_blocking_or((5u64, None, false), {
                let prev = prev_listeners.clone();
                move || {
                    let interval = get_value(Some(PORTS_PLUGIN), "refreshIntervalSec")
                        .ok()
                        .and_then(|v| v.as_u64())
                        .unwrap_or(5)
                        .clamp(2, 120);
                    let ignored = get_value(Some(PORTS_PLUGIN), "ignoredPorts")
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_else(|| "53,631,5353".into());
                    let include_udp = get_value(Some(PORTS_PLUGIN), "includeUdp")
                        .ok()
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let include_docker = get_value(Some(PORTS_PLUGIN), "includeDocker")
                        .ok()
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let env = sanitized_environment(&current_env_map());
                    let payload = ports::scan(include_udp, include_docker, &ignored, &env);
                    let listeners_key = serde_json::to_string(&payload.listeners).unwrap_or_default();
                    if listeners_key != prev {
                        let full = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
                        (interval, Some((listeners_key, full)), true)
                    } else {
                        (interval, None, false)
                    }
                }
            })
            .await;

            if changed
                && let Some((listeners_key, full_json)) = full
            {
                prev_listeners = listeners_key;
                if let Ok(mut guard) = last_snapshot.lock() {
                    *guard = full_json.clone();
                }
                if let Ok(iface_ref) = conn
                    .object_server()
                    .interface::<_, PortsService>(SERVICE_PATH)
                    .await
                {
                    let _ = PortsService::ports_changed(iface_ref.signal_emitter(), &full_json).await;
                }
            }
            sleep_async(Duration::from_secs(interval)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn krunner_query_parser_handles_ports_and_colon_prefix() {
        assert_eq!(parse_krunner_query(":3000"), Some("3000".into()));
        assert_eq!(parse_krunner_query("port 5432"), Some("5432".into()));
        assert_eq!(parse_krunner_query("ports lan"), Some("lan".into()));
        assert_eq!(parse_krunner_query("ports"), Some("".into()));
        assert_eq!(parse_krunner_query("firefox"), None);
        assert_eq!(parse_krunner_query(":abc"), None);
    }

    #[test]
    fn spawn_blocking_or_recovers_on_panic_without_hanging() {
        let out = zbus::block_on(spawn_blocking_or(42u32, || -> u32 {
            panic!("synthetic worker panic");
        }));
        assert_eq!(out, 42);
    }
}
