//! Bounded runner and native entry point for `cachy-ports-helper`.
//!
//! Without `--helper`, executes the native Rust Ports engine directly in-process
//! (zero Python or `ss` spawns). With `--helper <path>`, executes the given
//! Python script under `/usr/bin/python3 -I -B` with the exact same environment
//! whitelist, process-group timeout, and 2 MiB stdout cap.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::ports::{self, docker::is_local_unix_socket};
use crate::util::{BoundedFailure, OutputCap, run_bounded};

pub const STDOUT_LIMIT: usize = 2 * 1024 * 1024;
pub const STDERR_LIMIT: usize = 64 * 1024;
pub const SCAN_TIMEOUT_SEC: f64 = 40.0;
pub const ACTION_TIMEOUT_SEC: f64 = 50.0;

pub const MSG_SCAN_TIMEOUT: &str = "The scan took too long, so it was stopped.";
pub const MSG_SCAN_CAP: &str = "The scan printed too much output, so it was stopped.";
pub const MSG_ACTION_TIMEOUT: &str = "That took too long, so it was stopped.";
pub const MSG_ACTION_CAP: &str = "The action printed too much output, so it was stopped.";

const ENV_KEYS_FOR_PROBE: &[&str] = &["HOME", "DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_CONFIG"];
const PANEL_ENV_KEYS: &[&str] = &[
    "HOME",
    "DOCKER_HOST",
    "DOCKER_CONTEXT",
    "DOCKER_CONFIG",
    "CACHY_PORTS_HELPER",
    "CACHY_PORTS_PORTS_PY",
];

/// Mirror `DockerHost.helperEnvironment` (`lib/dockerHost.js`) exactly.
pub fn sanitized_environment(source: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert("PATH".into(), "/usr/bin:/bin".into());
    env.insert("LC_ALL".into(), "C".into());

    if let Some(host) = source.get("DOCKER_HOST")
        && !host.is_empty()
    {
        if is_local_unix_socket(host) {
            env.insert("DOCKER_HOST".into(), host.clone());
        }
        return env;
    }
    if let Some(ctx) = source.get("DOCKER_CONTEXT")
        && !ctx.is_empty()
    {
        env.insert("DOCKER_CONTEXT".into(), ctx.clone());
    }
    if let Some(cfg) = source.get("DOCKER_CONFIG")
        && !cfg.is_empty()
    {
        env.insert("DOCKER_CONFIG".into(), cfg.clone());
    }
    env
}

pub fn current_env_map() -> BTreeMap<String, String> {
    env::vars().collect()
}

fn emit_json(val: &Value) {
    let mut out = io::stdout().lock();
    let _ = serde_json::to_writer(&mut out, val);
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

fn emit_error(scan: bool, message: &str, code: i32) -> i32 {
    if scan {
        emit_json(&json!({ "error": message }));
    } else {
        emit_json(&json!({ "ok": false, "error": message }));
    }
    code
}

fn emit_env_json(keys: &[&str]) -> i32 {
    let mut map = Map::new();
    for &key in keys {
        map.insert(key.to_string(), Value::String(env::var(key).unwrap_or_default()));
    }
    emit_json(&Value::Object(map));
    0
}

#[derive(Debug, PartialEq)]
struct ParsedArgs<'a> {
    helper: Option<&'a str>,
    timeout: Option<f64>,
    rest: Vec<&'a str>,
}

fn parse_positive_float(text: &str) -> Option<f64> {
    let val = text.parse::<f64>().ok()?;
    (val.is_finite() && val > 0.0).then_some(val)
}

fn parse_args<'a>(args: &'a [String]) -> ParsedArgs<'a> {
    let mut helper = None;
    let mut timeout = None;
    let mut i = 0usize;
    while i < args.len() && args[i].starts_with("--") {
        let arg = args[i].as_str();
        if arg == "--" {
            i += 1;
            break;
        }
        if arg == "--helper" && i + 1 < args.len() {
            helper = Some(args[i + 1].as_str());
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--helper=") {
            helper = Some(val);
            i += 1;
        } else if arg == "--timeout" && i + 1 < args.len() {
            timeout = parse_positive_float(&args[i + 1]);
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--timeout=") {
            timeout = parse_positive_float(val);
            i += 1;
        } else {
            break;
        }
    }
    let rest = args[i..].iter().map(String::as_str).collect();
    ParsedArgs {
        helper,
        timeout,
        rest,
    }
}

pub fn run(args: &[String]) -> i32 {
    if let Some(first) = args.first() {
        if first == "--env-json" {
            return emit_env_json(ENV_KEYS_FOR_PROBE);
        }
        if first == "--panel-env-json" {
            return emit_env_json(PANEL_ENV_KEYS);
        }
    }

    let parsed = parse_args(args);
    let Some(&subcommand) = parsed.rest.first() else {
        return emit_error(true, "ports helper: missing subcommand", 2);
    };
    let scan = subcommand == "scan";

    let env_timeout = env::var("CACHY_PORTS_HELPER_TIMEOUT")
        .ok()
        .and_then(|s| parse_positive_float(&s));
    let timeout_sec = parsed
        .timeout
        .or(env_timeout)
        .unwrap_or(if scan { SCAN_TIMEOUT_SEC } else { ACTION_TIMEOUT_SEC });
    let timeout = Duration::from_secs_f64(timeout_sec);
    let sanitized = sanitized_environment(&current_env_map());

    if let Some(helper_path) = parsed.helper {
        return run_external_helper(helper_path, &parsed.rest, &sanitized, timeout, scan);
    }

    run_native_bounded(&parsed.rest, &sanitized, timeout, scan)
}

fn run_external_helper(
    helper_path: &str,
    rest: &[&str],
    env: &BTreeMap<String, String>,
    timeout: Duration,
    scan: bool,
) -> i32 {
    if !Path::new(helper_path).is_file() {
        return emit_error(scan, &format!("ports helper not found: {helper_path}"), 2);
    }

    let mut argv: Vec<&str> = Vec::with_capacity(4 + rest.len());
    argv.push("-I");
    argv.push("-B");
    argv.push(helper_path);
    argv.extend_from_slice(rest);

    let out = run_bounded(
        OsStr::new("/usr/bin/python3"),
        &argv,
        Some(env),
        timeout,
        OutputCap::Separate {
            stdout: STDOUT_LIMIT,
            stderr: STDERR_LIMIT,
        },
    );

    match out.failure {
        Some(BoundedFailure::Timeout) => {
            return emit_error(
                scan,
                if scan {
                    MSG_SCAN_TIMEOUT
                } else {
                    MSG_ACTION_TIMEOUT
                },
                124,
            );
        }
        Some(BoundedFailure::Cap) => {
            return emit_error(
                scan,
                if scan { MSG_SCAN_CAP } else { MSG_ACTION_CAP },
                1,
            );
        }
        Some(BoundedFailure::Spawn) => {
            return emit_error(scan, "The helper could not be started.", 127);
        }
        None => {}
    }

    if !out.stderr.is_empty() {
        let mut err = io::stderr().lock();
        let _ = err.write_all(&out.stderr);
        let _ = err.flush();
    }
    if !out.stdout.is_empty() {
        let mut stdout = io::stdout().lock();
        let _ = stdout.write_all(&out.stdout);
        let _ = stdout.flush();
    }

    let Some(status) = out.status else {
        return 1;
    };
    if let Some(code) = status.code() {
        code
    } else if let Some(sig) = status.signal() {
        128 + sig
    } else {
        1
    }
}

pub fn run_native_bounded(
    rest: &[&str],
    docker_env: &BTreeMap<String, String>,
    timeout: Duration,
    scan: bool,
) -> i32 {
    let owned: Vec<String> = rest.iter().map(|s| (*s).to_string()).collect();
    let env_clone = docker_env.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let result = run_native_command(&owned, &env_clone);
        let _ = tx.send(result);
    });

    let (code, bytes) = match rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(_) => {
            return emit_error(
                scan,
                if scan {
                    MSG_SCAN_TIMEOUT
                } else {
                    MSG_ACTION_TIMEOUT
                },
                124,
            );
        }
    };

    if bytes.len() > STDOUT_LIMIT {
        return emit_error(
            scan,
            if scan { MSG_SCAN_CAP } else { MSG_ACTION_CAP },
            1,
        );
    }

    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(&bytes);
    let _ = stdout.flush();
    code
}

/// Execute native Ports subcommands (`scan`, `signal`, `stop`) returning `(exit_code, json_line)`.
pub fn run_native_command(args: &[String], docker_env: &BTreeMap<String, String>) -> (i32, Vec<u8>) {
    let Some(sub) = args.first().map(String::as_str) else {
        return err_bytes("ports: missing subcommand", 2);
    };
    let rest = &args[1..];

    match sub {
        "scan" => {
            let mut include_udp = false;
            let mut include_docker = true;
            let mut ignored = String::new();
            let mut i = 0;
            while i < rest.len() {
                let arg = rest[i].as_str();
                if arg == "--udp" {
                    include_udp = true;
                } else if arg == "--no-docker" {
                    include_docker = false;
                } else if let Some(val) = arg.strip_prefix("--ignore=") {
                    ignored = val.to_string();
                } else if arg == "--ignore" && i + 1 < rest.len() {
                    ignored = rest[i + 1].clone();
                    i += 1;
                } else {
                    return err_bytes(&format!("ports scan: unknown argument {arg:?}"), 2);
                }
                i += 1;
            }
            let payload = ports::scan(include_udp, include_docker, &ignored, docker_env);
            ok_json_bytes(&payload)
        }
        "signal" => {
            let mut pid: Option<i32> = None;
            let mut start: Option<u64> = None;
            let mut sig = "term".to_string();
            let mut i = 0;
            while i < rest.len() {
                let arg = rest[i].as_str();
                if arg == "--pid" && i + 1 < rest.len() {
                    pid = rest[i + 1].parse().ok();
                    i += 1;
                } else if let Some(v) = arg.strip_prefix("--pid=") {
                    pid = v.parse().ok();
                } else if arg == "--start" && i + 1 < rest.len() {
                    start = rest[i + 1].parse().ok();
                    i += 1;
                } else if let Some(v) = arg.strip_prefix("--start=") {
                    start = v.parse().ok();
                } else if arg == "--signal" && i + 1 < rest.len() {
                    sig = rest[i + 1].clone();
                    i += 1;
                } else if let Some(v) = arg.strip_prefix("--signal=") {
                    sig = v.to_string();
                } else {
                    return err_bytes(&format!("ports signal: unknown argument {arg:?}"), 2);
                }
                i += 1;
            }
            let (Some(p), Some(s)) = (pid, start) else {
                return err_bytes("ports signal: --pid and --start are required", 2);
            };
            match ports::signal_pid(p, s, &sig) {
                Ok(()) => ok_json_bytes(&json!({ "ok": true })),
                Err(msg) => err_bytes(&msg, 1),
            }
        }
        "stop" => {
            let mut container: Option<String> = None;
            let mut i = 0;
            while i < rest.len() {
                let arg = rest[i].as_str();
                if arg == "--container" && i + 1 < rest.len() {
                    container = Some(rest[i + 1].clone());
                    i += 1;
                } else if let Some(v) = arg.strip_prefix("--container=") {
                    container = Some(v.to_string());
                } else {
                    return err_bytes(&format!("ports stop: unknown argument {arg:?}"), 2);
                }
                i += 1;
            }
            let Some(id) = container else {
                return err_bytes("ports stop: --container is required", 2);
            };
            match ports::stop_docker_container(&id, docker_env) {
                Ok(()) => ok_json_bytes(&json!({ "ok": true })),
                Err(msg) => err_bytes(&msg, 1),
            }
        }
        "unit" => {
            let mut unit: Option<String> = None;
            let mut action = "stop".to_string();
            let mut i = 0;
            while i < rest.len() {
                let arg = rest[i].as_str();
                if arg == "--unit" && i + 1 < rest.len() {
                    unit = Some(rest[i + 1].clone());
                    i += 1;
                } else if let Some(v) = arg.strip_prefix("--unit=") {
                    unit = Some(v.to_string());
                } else if arg == "--action" && i + 1 < rest.len() {
                    action = rest[i + 1].clone();
                    i += 1;
                } else if let Some(v) = arg.strip_prefix("--action=") {
                    action = v.to_string();
                } else {
                    return err_bytes(&format!("ports unit: unknown argument {arg:?}"), 2);
                }
                i += 1;
            }
            let Some(u) = unit else {
                return err_bytes("ports unit: --unit is required", 2);
            };
            match ports::control_user_unit(&u, &action) {
                Ok(()) => ok_json_bytes(&json!({ "ok": true })),
                Err(msg) => err_bytes(&msg, 1),
            }
        }
        other => err_bytes(&format!("ports: unknown subcommand {other:?}"), 2),
    }
}

fn ok_json_bytes<T: serde::Serialize>(val: &T) -> (i32, Vec<u8>) {
    let mut bytes = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    bytes.push(b'\n');
    (0, bytes)
}

fn err_bytes(msg: &str, code: i32) -> (i32, Vec<u8>) {
    let mut bytes = serde_json::to_vec(&json!({ "error": msg })).unwrap_or_default();
    bytes.push(b'\n');
    (code, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_env_matches_upstream_docker_host_js() {
        let mut src = BTreeMap::new();
        src.insert("HOME".into(), "/home/secret".into());
        src.insert("PATH".into(), "/evil".into());
        src.insert("DOCKER_HOST".into(), "tcp://192.0.2.1:2375".into());
        src.insert("DOCKER_CONTEXT".into(), "prod".into());
        src.insert("DOCKER_CONFIG".into(), "/secret".into());
        let out = sanitized_environment(&src);
        assert_eq!(out.len(), 2);
        assert_eq!(out.get("PATH").map(String::as_str), Some("/usr/bin:/bin"));
        assert_eq!(out.get("LC_ALL").map(String::as_str), Some("C"));

        src.insert("DOCKER_HOST".into(), "unix:///run/user/1000/docker.sock".into());
        let out = sanitized_environment(&src);
        assert_eq!(out.len(), 3);
        assert_eq!(
            out.get("DOCKER_HOST").map(String::as_str),
            Some("unix:///run/user/1000/docker.sock")
        );
        assert!(!out.contains_key("DOCKER_CONTEXT"));

        src.remove("DOCKER_HOST");
        let out = sanitized_environment(&src);
        assert_eq!(out.get("DOCKER_CONTEXT").map(String::as_str), Some("prod"));
        assert_eq!(out.get("DOCKER_CONFIG").map(String::as_str), Some("/secret"));
    }

    #[test]
    fn parse_args_stops_at_subcommand() {
        let argv: Vec<String> = ["scan", "--helper", "/not/ours"]
            .into_iter()
            .map(String::from)
            .collect();
        let parsed = parse_args(&argv);
        assert_eq!(parsed.helper, None);
        assert_eq!(parsed.rest, vec!["scan", "--helper", "/not/ours"]);
    }
}
