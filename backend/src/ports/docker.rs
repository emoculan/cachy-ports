//! Local-only Docker, Podman, and Distrobox container discovery and stop via
//! direct HTTP/1.1 over Unix domain sockets (zero CLI subprocess spawns).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::config::home_dir;
use crate::unix_http::{self, DEFAULT_MAX_BODY};
use crate::util::truncate;

pub const REMOTE_HOST: &str = "DOCKER_HOST isn't a local socket";
pub const REMOTE_DOCKER: &str = "Docker skipped: DOCKER_HOST isn't a local socket";

const SOCKET_TIMEOUT: Duration = Duration::from_secs(3);
const STOP_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub enum DockerError {
    Remote(String),
    Other(String),
}

#[derive(Clone, Debug)]
pub struct ContainerIdentity {
    pub id: String,
    pub name: String,
    pub image: String,
    pub project: String,
    pub service: String,
    pub runtime: &'static str, // "docker" | "podman" | "distrobox"
    pub started_at: u64,
}

#[derive(Clone, Debug)]
pub struct ContainerBinding {
    pub proto: String,
    pub port: u16,
    pub address: String,
    pub container_port: u16,
    pub container: ContainerIdentity,
}

#[derive(Clone, Debug)]
struct SocketTarget {
    path: PathBuf,
    default_runtime: &'static str,
}

pub fn is_local_unix_socket(host: &str) -> bool {
    let Some(rest) = host.strip_prefix("unix://") else {
        return false;
    };
    !rest.is_empty() && !rest.chars().any(char::is_whitespace)
}

pub fn is_valid_container_id(id: &str) -> bool {
    (12..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn is_valid_context_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-'))
}

/// Resolve a custom Docker context endpoint purely from `~/.docker` JSON metadata
/// (no `docker context inspect` subprocess).
fn resolve_docker_context_endpoint(base_env: &BTreeMap<String, String>) -> Result<Option<String>, DockerError> {
    let cfg_dir = base_env
        .get("DOCKER_CONFIG")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".docker"));

    let ctx_name = if let Some(ctx) = base_env.get("DOCKER_CONTEXT").filter(|s| !s.is_empty()) {
        ctx.clone()
    } else {
        let cfg_path = cfg_dir.join("config.json");
        let Ok(text) = fs::read_to_string(&cfg_path) else {
            return Ok(None);
        };
        let Ok(val) = serde_json::from_str::<Value>(&text) else {
            return Ok(None);
        };
        let Some(name) = val.get("currentContext").and_then(Value::as_str) else {
            return Ok(None);
        };
        if name.is_empty() || name == "default" {
            return Ok(None);
        }
        name.to_string()
    };

    if ctx_name == "default" {
        return Ok(None);
    }

    // Walk `<cfg_dir>/contexts/meta/*/meta.json` looking for matching Name.
    let meta_root = cfg_dir.join("contexts/meta");
    if let Ok(entries) = fs::read_dir(&meta_root) {
        for entry in entries.flatten().take(512) {
            let meta_file = entry.path().join("meta.json");
            let Ok(text) = fs::read_to_string(&meta_file) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if val.get("Name").and_then(Value::as_str) == Some(ctx_name.as_str()) {
                let host = val
                    .get("Endpoints")
                    .and_then(|e| e.get("docker"))
                    .and_then(|d| d.get("Host"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if is_local_unix_socket(host) {
                    return Ok(Some(host.to_string()));
                }
                let label = if is_valid_context_name(&ctx_name) {
                    format!("context \"{ctx_name}\"")
                } else {
                    "the current Docker context".to_string()
                };
                return Err(DockerError::Remote(format!("{label} isn't a local socket")));
            }
        }
    }
    // Fail closed when a non-default context was explicitly selected (via
    // `DOCKER_CONTEXT` or `config.json.currentContext`) but cannot be resolved,
    // so scans and stop actions never silently fall back to the default daemon.
    let label = if is_valid_context_name(&ctx_name) {
        format!("Docker context \"{ctx_name}\"")
    } else {
        "the current Docker context".to_string()
    };
    Err(DockerError::Other(format!("{label} could not be resolved")))
}

fn discover_sockets(base_env: &BTreeMap<String, String>) -> Result<Vec<SocketTarget>, DockerError> {
    if let Some(host) = base_env.get("DOCKER_HOST").filter(|s| !s.is_empty()) {
        if let Some(raw_path) = host.strip_prefix("unix://")
            && is_local_unix_socket(host)
        {
            let p = PathBuf::from(raw_path);
            let runtime = if raw_path.contains("podman") {
                "podman"
            } else {
                "docker"
            };
            return Ok(if p.exists() {
                vec![SocketTarget {
                    path: p,
                    default_runtime: runtime,
                }]
            } else {
                Vec::new()
            });
        }
        return Err(DockerError::Remote(REMOTE_HOST.into()));
    }

    let mut targets = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push_if_exists = |path: PathBuf, runtime: &'static str| {
        if !path.exists() {
            return;
        }
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.insert(canon) {
            targets.push(SocketTarget {
                path,
                default_runtime: runtime,
            });
        }
    };

    if let Some(ctx_host) = resolve_docker_context_endpoint(base_env)?
        && let Some(raw_path) = ctx_host.strip_prefix("unix://")
    {
        let runtime = if raw_path.contains("podman") {
            "podman"
        } else {
            "docker"
        };
        push_if_exists(PathBuf::from(raw_path), runtime);
        return Ok(targets);
    }

    // Standard Docker sockets (system + rootless).
    push_if_exists(PathBuf::from("/run/docker.sock"), "docker");
    push_if_exists(PathBuf::from("/var/run/docker.sock"), "docker");
    if let Ok(xdg_rt) = std::env::var("XDG_RUNTIME_DIR")
        && !xdg_rt.is_empty()
    {
        push_if_exists(Path::new(&xdg_rt).join("docker.sock"), "docker");
        // Rootless Podman & Distrobox socket.
        push_if_exists(Path::new(&xdg_rt).join("podman/podman.sock"), "podman");
    }
    // System Podman socket.
    push_if_exists(PathBuf::from("/run/podman/podman.sock"), "podman");

    Ok(targets)
}

/// Fast, side-effect-free check for whether any local Docker/Podman socket exists.
pub fn local_socket_present(base_env: &BTreeMap<String, String>) -> bool {
    if let Some(host) = base_env.get("DOCKER_HOST").filter(|s| !s.is_empty()) {
        // Return true for remote DOCKER_HOST so the caller surfaces the exact Remote warning.
        if !is_local_unix_socket(host) {
            return true;
        }
        return host
            .strip_prefix("unix://")
            .is_some_and(|path| Path::new(path).exists());
    }
    discover_sockets(base_env).map_or(true, |list| !list.is_empty())
}

/// Query all running local Docker, Podman, and Distrobox containers via direct
/// Unix-socket HTTP (`GET /containers/json`), spawning zero child processes.
pub fn running_container_ports(base_env: &BTreeMap<String, String>) -> Result<Vec<ContainerBinding>, DockerError> {
    let targets = discover_sockets(base_env)?;
    if targets.is_empty() {
        return Ok(Vec::new());
    }

    let mut all_bindings = Vec::new();
    let mut first_err: Option<DockerError> = None;

    for target in targets {
        match query_socket_containers(&target) {
            Ok(mut bindings) => all_bindings.append(&mut bindings),
            Err(err) => {
                if first_err.is_none() {
                    first_err = Some(err);
                }
            }
        }
    }

    if all_bindings.is_empty()
        && let Some(err) = first_err
    {
        return Err(err);
    }
    Ok(all_bindings)
}

fn query_socket_containers(target: &SocketTarget) -> Result<Vec<ContainerBinding>, DockerError> {
    let resp = unix_http::request(
        &target.path,
        "GET",
        "/containers/json?all=false",
        "localhost",
        SOCKET_TIMEOUT,
        DEFAULT_MAX_BODY,
    )
    .map_err(|e| DockerError::Other(format!("container socket {}: {e}", target.path.display())))?;

    if resp.status < 200 || resp.status >= 300 {
        return Err(DockerError::Other(format!(
            "container API returned HTTP {}",
            resp.status
        )));
    }
    let items: Vec<Value> = serde_json::from_slice(&resp.body)
        .map_err(|_| DockerError::Other("container API returned unreadable JSON".into()))?;
    Ok(extract_containers_json(&items, target.default_runtime))
}

fn extract_containers_json(items: &[Value], default_runtime: &'static str) -> Vec<ContainerBinding> {
    let mut published = Vec::new();
    for container in items {
        let state = container.get("State").and_then(Value::as_str).unwrap_or("");
        if !state.is_empty() && !state.eq_ignore_ascii_case("running") {
            continue;
        }
        let id = container
            .get("Id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !is_valid_container_id(&id) {
            continue;
        }
        let name = truncate(
            container
                .get("Names")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim_start_matches('/'),
            512,
        );
        let image = truncate(
            container.get("Image").and_then(Value::as_str).unwrap_or(""),
            512,
        );
        let labels = container.get("Labels").and_then(Value::as_object);
        let project = truncate(
            labels
                .and_then(|l| l.get("com.docker.compose.project"))
                .and_then(Value::as_str)
                .unwrap_or(""),
            512,
        );
        let service = truncate(
            labels
                .and_then(|l| l.get("com.docker.compose.service"))
                .and_then(Value::as_str)
                .unwrap_or(""),
            512,
        );
        let is_distrobox = labels
            .and_then(|l| l.get("manager"))
            .and_then(Value::as_str)
            .is_some_and(|v| v.eq_ignore_ascii_case("distrobox"));
        let runtime = if is_distrobox {
            "distrobox"
        } else {
            default_runtime
        };
        let started_at = container
            .get("Created")
            .and_then(Value::as_u64)
            .unwrap_or(0);

        let identity = ContainerIdentity {
            id,
            name,
            image,
            project,
            service,
            runtime,
            started_at,
        };

        let Some(ports) = container.get("Ports").and_then(Value::as_array) else {
            continue;
        };
        for p in ports {
            let Some(public_port) = p.get("PublicPort").and_then(Value::as_u64) else {
                continue;
            };
            if public_port == 0 || public_port > 65535 {
                continue;
            }
            let private_port = p
                .get("PrivatePort")
                .and_then(Value::as_u64)
                .filter(|&v| v <= 65535)
                .unwrap_or(public_port) as u16;
            let proto = match p.get("Type").and_then(Value::as_str) {
                Some(t) if !t.is_empty() => t.to_ascii_lowercase(),
                _ => "tcp".to_string(),
            };
            let address = match p.get("IP").and_then(Value::as_str) {
                Some(ip) if !ip.is_empty() => ip.to_string(),
                _ => "0.0.0.0".to_string(),
            };
            published.push(ContainerBinding {
                proto,
                port: public_port as u16,
                address,
                container_port: private_port,
                container: identity.clone(),
            });
        }
    }
    published
}

/// Stop a running local Docker/Podman/Distrobox container via Unix-socket HTTP.
pub fn stop_container(container_id: &str, base_env: &BTreeMap<String, String>) -> Result<(), String> {
    if !is_valid_container_id(container_id) {
        return Err("Not a Docker container id".into());
    }
    let targets = discover_sockets(base_env).map_err(|e| match e {
        DockerError::Remote(m) | DockerError::Other(m) => m,
    })?;
    if targets.is_empty() {
        return Err("No local Docker or Podman socket found".into());
    }

    let mut last_err = String::from("Container not found");
    for target in targets {
        let inspect_path = format!("/containers/{container_id}/json");
        let Ok(resp) = unix_http::request(
            &target.path,
            "GET",
            &inspect_path,
            "localhost",
            SOCKET_TIMEOUT,
            DEFAULT_MAX_BODY,
        ) else {
            continue;
        };
        if resp.status == 404 {
            continue;
        }
        if resp.status < 200 || resp.status >= 300 {
            last_err = format!("container inspect returned HTTP {}", resp.status);
            continue;
        }
        let Ok(info) = serde_json::from_slice::<Value>(&resp.body) else {
            last_err = "container inspect returned unreadable JSON".into();
            continue;
        };
        let running = info
            .get("State")
            .and_then(|s| s.get("Running"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !running {
            return Err("That container is no longer running".into());
        }
        let stop_path = format!("/containers/{container_id}/stop?t=10");
        let stop_resp = unix_http::request(
            &target.path,
            "POST",
            &stop_path,
            "localhost",
            STOP_TIMEOUT,
            64 * 1024,
        )
        .map_err(|e| format!("could not stop container: {e}"))?;
        if matches!(stop_resp.status, 200 | 204 | 304) {
            return Ok(());
        }
        return Err(format!("container stop failed (HTTP {})", stop_resp.status));
    }

    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn docker_host_and_container_id_validation() {
        assert!(is_local_unix_socket("unix:///run/user/1000/docker.sock"));
        assert!(!is_local_unix_socket("unix://"));
        assert!(!is_local_unix_socket("unix:///a b"));
        assert!(!is_local_unix_socket("tcp://192.0.2.1:2375"));
        assert!(is_valid_container_id("a1b2c3d4e5f6"));
        assert!(!is_valid_container_id("short"));
        assert!(!is_valid_container_id("ABCDEF123456"));
    }

    #[test]
    fn direct_unix_socket_lists_and_stops_containers() {
        let dir = std::env::temp_dir().join(format!("cachy-dock-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let sock = dir.join("podman.sock");
        let _ = fs::remove_file(&sock);

        let cid = "a1b2c3d4e5f6a1b2c3d4e5f6";
        let list_json = format!(
            r#"[{{"Id":"{cid}","Names":["/dev-db"],"Image":"postgres:16","Created":1700000000,"State":"running","Labels":{{"com.docker.compose.project":"app","com.docker.compose.service":"db"}},"Ports":[{{"IP":"0.0.0.0","PrivatePort":5432,"PublicPort":5432,"Type":"tcp"}}]}}]"#
        );
        let inspect_json = r#"{"State":{"Running":true}}"#.to_string();

        let listener = UnixListener::bind(&sock).unwrap();
        let server = thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 1024];
                let n = stream.read(&mut req_buf).unwrap();
                let req = String::from_utf8_lossy(&req_buf[..n]);
                if req.starts_with("GET /containers/json") {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                        list_json.len(),
                        list_json
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                } else if req.contains("/stop") {
                    stream.write_all(b"HTTP/1.1 204 No Content\r\n\r\n").unwrap();
                } else {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                        inspect_json.len(),
                        inspect_json
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                }
            }
        });

        let mut env = BTreeMap::new();
        env.insert("DOCKER_HOST".into(), format!("unix://{}", sock.display()));
        assert!(local_socket_present(&env));

        let ports = running_container_ports(&env).unwrap();
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].port, 5432);
        assert_eq!(ports[0].container.name, "dev-db");
        assert_eq!(ports[0].container.runtime, "podman");
        assert_eq!(ports[0].container.project, "app");

        stop_container(cid, &env).unwrap();

        server.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unresolved_non_default_docker_context_fails_closed() {
        let dir = std::env::temp_dir().join(format!("cachy-dock-ctx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1) Explicit DOCKER_CONTEXT whose metadata does not exist must return Err.
        let mut env = BTreeMap::new();
        env.insert("DOCKER_CONFIG".into(), dir.display().to_string());
        env.insert("DOCKER_CONTEXT".into(), "missing-ctx".into());
        let err = discover_sockets(&env).unwrap_err();
        match err {
            DockerError::Other(msg) => assert!(msg.contains("missing-ctx"), "got {msg}"),
            other => panic!("expected DockerError::Other, got {other:?}"),
        }
        let stop_err = stop_container("a1b2c3d4e5f6", &env).unwrap_err();
        assert!(stop_err.contains("missing-ctx"), "got {stop_err}");

        // 2) config.json currentContext selecting an unresolved context must also fail closed.
        fs::write(dir.join("config.json"), r#"{"currentContext":"ghost-ctx"}"#).unwrap();
        let mut env2 = BTreeMap::new();
        env2.insert("DOCKER_CONFIG".into(), dir.display().to_string());
        let err2 = discover_sockets(&env2).unwrap_err();
        match err2 {
            DockerError::Other(msg) => assert!(msg.contains("ghost-ctx"), "got {msg}"),
            other => panic!("expected DockerError::Other, got {other:?}"),
        }

        // 3) Explicitly selecting "default" stays allowed and uses standard socket discovery.
        env2.insert("DOCKER_CONTEXT".into(), "default".into());
        assert!(discover_sockets(&env2).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }
}
