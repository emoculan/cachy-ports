//! `/proc` socket ownership attribution, systemd cgroup unit detection,
//! process metadata, and race-free `pidfd` signalling.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use crate::util::{BoundedFailure, OutputCap, clean_display, last_line, run_bounded};

pub const SERVICE_MANAGERS: &[&str] = &["systemd", "init"];
const MAX_PROCS: usize = 8192;
const MAX_FDS_PER_PROC: usize = 2048;
const MAX_COMM: usize = 64;

/// A process currently holding a socket inode.
#[derive(Clone, Debug)]
pub struct SocketHolder {
    pub pid: i32,
    pub fd: i32,
    pub name: String,
}

/// Systemd unit derived purely from `/proc/<pid>/cgroup` (zero subprocess).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemdUnit {
    pub unit: String,
    pub scope: &'static str, // "system" | "user"
}

/// Verified metadata for a single PID.
#[derive(Clone, Debug)]
pub struct ProcessDetails {
    pub owned: bool,
    pub start: u64,
    pub started_at: u64,
    pub args: Vec<String>,
    pub command: String,
    pub cwd: String,
    pub unit: String,
    pub unit_scope: String,
}

/// Error returned when a signal or unit action is refused or fails.
#[derive(Clone, Debug)]
pub struct SignalError(pub String);

struct OwnedPidFd(libc::c_int);

impl Drop for OwnedPidFd {
    fn drop(&mut self) {
        if self.0 >= 0 {
            unsafe {
                libc::close(self.0);
            }
        }
    }
}

pub fn effective_uid() -> u32 {
    unsafe { libc::geteuid() }
}

pub fn clock_ticks() -> u64 {
    let val = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if val > 0 { val as u64 } else { 0 }
}

pub fn boot_time(proc_root: &Path) -> u64 {
    let Ok(text) = fs::read_to_string(proc_root.join("stat")) else {
        return 0;
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("btime ")
            && let Ok(val) = rest.trim().parse::<u64>()
        {
            return val;
        }
    }
    0
}

pub fn started_at(start_ticks: u64, booted: u64, ticks_per_sec: u64) -> u64 {
    if start_ticks == 0 || booted == 0 || ticks_per_sec == 0 {
        return 0;
    }
    booted.saturating_add(start_ticks / ticks_per_sec)
}

/// Read field 22 (`starttime`) of `/proc/<pid>/stat` counting from the last `)`.
pub fn read_start_time(proc_dir: &Path) -> Option<u64> {
    let raw = fs::read_to_string(proc_dir.join("stat")).ok()?;
    let idx = raw.rfind(')')?;
    let after = raw.get(idx + 2..)?;
    after.split_whitespace().nth(19)?.parse::<u64>().ok()
}

pub fn read_comm(pid: i32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Parse `/proc/<pid>/cgroup` to attribute a process to its systemd unit
/// (`nginx.service`, `postgresql.service`, or a user unit under `user@<uid>.service`).
pub fn read_systemd_unit(proc_dir: &Path) -> Option<SystemdUnit> {
    let text = fs::read_to_string(proc_dir.join("cgroup")).ok()?;
    parse_cgroup_systemd_unit(&text)
}

pub fn parse_cgroup_systemd_unit(text: &str) -> Option<SystemdUnit> {
    for line in text.lines() {
        let mut parts = line.splitn(3, ':');
        let _id = parts.next()?;
        let controllers = parts.next()?;
        let path = parts.next()?.trim();
        // Prefer cgroup v2 unified hierarchy (`0::/...`) or `name=systemd`.
        if !controllers.is_empty() && !controllers.contains("systemd") {
            continue;
        }
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        if segments.is_empty() {
            continue;
        }
        // User session service: `user.slice/user-1000.slice/user@1000.service/.../foo.service`
        // Only attribute real `.service` units (skip transient KDE desktop `.scope` wrappers).
        if let Some(user_idx) = segments
            .iter()
            .position(|s| s.starts_with("user@") && s.ends_with(".service"))
        {
            for seg in segments[user_idx + 1..].iter().rev() {
                if seg.ends_with(".service") {
                    let clean = clean_display(seg, 96);
                    if !clean.is_empty() {
                        return Some(SystemdUnit {
                            unit: clean,
                            scope: "user",
                        });
                    }
                }
            }
            continue;
        }
        // System service: `system.slice/nginx.service`
        if segments.first().is_some_and(|s| *s == "system.slice") {
            for seg in segments.iter().rev() {
                if seg.ends_with(".service") || seg.ends_with(".socket") {
                    let clean = clean_display(seg, 96);
                    if !clean.is_empty() {
                        return Some(SystemdUnit {
                            unit: clean,
                            scope: "system",
                        });
                    }
                }
            }
        }
    }
    None
}

/// Scan `/proc` once and map `socket_inode -> holders`.
pub fn socket_holders(proc_root: &Path, euid_only: bool) -> HashMap<u64, Vec<SocketHolder>> {
    socket_holders_filtered(proc_root, euid_only, None)
}

/// Scan `/proc` once, keeping only socket inodes in `target_inodes` when provided.
/// Dramatically reduces allocations and `/proc/<pid>/comm` reads by ignoring
/// non-listening Unix/PipeWire/Wayland/D-Bus sockets.
pub fn socket_holders_filtered(
    proc_root: &Path,
    euid_only: bool,
    target_inodes: Option<&HashSet<u64>>,
) -> HashMap<u64, Vec<SocketHolder>> {
    let mut map: HashMap<u64, Vec<SocketHolder>> = HashMap::new();
    if let Some(set) = target_inodes
        && set.is_empty()
    {
        return map;
    }
    let euid = effective_uid();
    let Ok(entries) = fs::read_dir(proc_root) else {
        return map;
    };

    for (scanned, entry) in entries.flatten().enumerate() {
        if scanned >= MAX_PROCS {
            break;
        }
        let name_os = entry.file_name();
        let Some(name_str) = name_os.to_str() else {
            continue;
        };
        let Ok(pid) = name_str.parse::<i32>() else {
            continue;
        };
        if pid <= 0 {
            continue;
        }
        let base = entry.path();
        if euid_only {
            let Ok(meta) = fs::metadata(&base) else {
                continue;
            };
            if meta.uid() != euid {
                continue;
            }
        }
        let Ok(fds) = fs::read_dir(base.join("fd")) else {
            continue;
        };

        let mut found: Vec<(i32, u64)> = Vec::new();
        for (fd_idx, fd_entry) in fds.flatten().enumerate() {
            if fd_idx >= MAX_FDS_PER_PROC {
                break;
            }
            let fd_name = fd_entry.file_name();
            let Some(fd_str) = fd_name.to_str() else {
                continue;
            };
            let Ok(fd_num) = fd_str.parse::<i32>() else {
                continue;
            };
            let Ok(target) = fs::read_link(fd_entry.path()) else {
                continue;
            };
            let Some(target_str) = target.to_str() else {
                continue;
            };
            if let Some(inode) = parse_socket_inode(target_str) {
                if let Some(wanted) = target_inodes
                    && !wanted.contains(&inode)
                {
                    continue;
                }
                found.push((fd_num, inode));
            }
        }
        if found.is_empty() {
            continue;
        }

        let comm = fs::read_to_string(base.join("comm"))
            .map(|s| s.trim_end_matches('\n').chars().take(MAX_COMM).collect::<String>())
            .unwrap_or_default();

        for (fd, inode) in found {
            map.entry(inode).or_default().push(SocketHolder {
                pid,
                fd,
                name: comm.clone(),
            });
        }
    }
    map
}

fn parse_socket_inode(link: &str) -> Option<u64> {
    let inner = link.strip_prefix("socket:[")?.strip_suffix(']')?;
    inner.parse::<u64>().ok()
}

/// Read up to 8 KiB (at most 64 argv entries) from `<proc_dir>/cmdline`.
pub fn read_cmdline_args(proc_dir: &Path) -> Vec<String> {
    use std::io::Read;

    let Ok(mut file) = fs::File::open(proc_dir.join("cmdline")) else {
        return Vec::new();
    };
    let mut buf = [0u8; 8192];
    let n = file.read(&mut buf).unwrap_or(0);
    if n == 0 {
        return Vec::new();
    }
    buf[..n]
        .split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .take(64)
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

pub fn describe_process(pid: i32, proc_root: &Path, booted: u64, ticks: u64) -> Option<ProcessDetails> {
    let proc_dir = proc_root.join(pid.to_string());
    let uid = fs::metadata(&proc_dir).ok()?.uid();
    let start = read_start_time(&proc_dir)?;
    let args = read_cmdline_args(&proc_dir);
    let command = args.join(" ");
    let cwd = fs::read_link(proc_dir.join("cwd"))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (unit, unit_scope) = match read_systemd_unit(&proc_dir) {
        Some(u) => (u.unit, u.scope.to_string()),
        None => (String::new(), String::new()),
    };

    Some(ProcessDetails {
        owned: uid == effective_uid(),
        start,
        started_at: started_at(start, booted, ticks),
        args,
        command,
        cwd,
        unit,
        unit_scope,
    })
}

/// Race-free `describe_process` verified against the socket inode and holder comm.
pub fn describe_holder(
    pid: i32,
    expected_name: &str,
    fd: i32,
    inode: u64,
    proc_root: &Path,
    booted: u64,
    ticks: u64,
) -> Option<ProcessDetails> {
    if fd < 0 || inode == 0 {
        return None;
    }
    let proc_dir = proc_root.join(pid.to_string());
    let before = read_start_time(&proc_dir)?;
    let link = fs::read_link(proc_dir.join("fd").join(fd.to_string())).ok()?;
    let expected_link = format!("socket:[{inode}]");
    if link.to_str()? != expected_link {
        return None;
    }
    let comm = fs::read_to_string(proc_dir.join("comm")).ok()?;
    let comm_trimmed = comm.trim_end_matches('\n');
    if !expected_name.is_empty() && comm_trimmed != expected_name {
        return None;
    }
    let details = describe_process(pid, proc_root, booted, ticks)?;
    let after = read_start_time(&proc_dir)?;
    if before != details.start || details.start != after {
        return None;
    }
    Some(details)
}

/// Send SIGTERM or SIGKILL to `pid` only if it is still the exact same
/// user-owned non-service-manager process pinned by `pidfd_open`.
pub fn signal_process(pid: i32, start: u64, signal_name: &str) -> Result<(), SignalError> {
    let sig = match signal_name {
        "term" => libc::SIGTERM,
        "kill" => libc::SIGKILL,
        other => return Err(SignalError(format!("Unknown signal {other:?}"))),
    };
    if pid <= 1 {
        return Err(SignalError("Refusing to signal init".into()));
    }

    let raw_fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0 as libc::c_uint) } as libc::c_int;
    if raw_fd < 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH) {
            return Err(SignalError(format!("PID {pid} has already exited")));
        }
        return Err(SignalError(format!("Could not open PID {pid}: {err}")));
    }
    let pidfd = OwnedPidFd(raw_fd);

    let proc_root = Path::new("/proc");
    let booted = boot_time(proc_root);
    let ticks = clock_ticks();
    let Some(details) = describe_process(pid, proc_root, booted, ticks) else {
        return Err(SignalError(format!("PID {pid} has already exited")));
    };
    if !details.owned {
        return Err(SignalError(format!("PID {pid} belongs to another user")));
    }
    let comm = read_comm(pid);
    if SERVICE_MANAGERS.contains(&comm.as_str()) {
        return Err(SignalError(format!(
            "PID {pid} is a service manager; stop the service instead"
        )));
    }
    if details.start != start {
        return Err(SignalError(format!(
            "PID {pid} is a different process now. Refresh and try again."
        )));
    }

    let rc = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            pidfd.0,
            sig,
            std::ptr::null::<libc::siginfo_t>(),
            0 as libc::c_uint,
        )
    };
    if rc < 0 {
        let err = std::io::Error::last_os_error();
        return match err.raw_os_error() {
            Some(libc::ESRCH) => Err(SignalError(format!("PID {pid} has already exited"))),
            Some(libc::EPERM) => Err(SignalError(format!("Not allowed to signal PID {pid}"))),
            _ => Err(SignalError(format!("Could not signal PID {pid}: {err}"))),
        };
    }
    Ok(())
}

/// Strictly validate a systemd user `.service` unit name.
pub fn is_valid_user_service_unit(unit: &str) -> bool {
    if unit.is_empty() || unit.len() > 128 || !unit.ends_with(".service") {
        return false;
    }
    if unit.starts_with('-') || unit.contains("..") || unit.contains('/') {
        return false;
    }
    unit.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'@' | b':'))
}

/// Stop or restart a user-owned `systemd --user` service without invoking a shell.
pub fn control_user_service(unit: &str, action: &str) -> Result<(), SignalError> {
    if !matches!(action, "stop" | "restart") {
        return Err(SignalError(format!("Unsupported unit action {action:?}")));
    }
    if !is_valid_user_service_unit(unit) {
        return Err(SignalError(format!("Invalid systemd user service name: {unit:?}")));
    }
    let out = run_bounded(
        OsStr::new("/usr/bin/systemctl"),
        &["--user", action, "--", unit],
        None,
        Duration::from_secs(15),
        OutputCap::Combined(64 * 1024),
    );
    match out.failure {
        Some(BoundedFailure::Spawn) => {
            return Err(SignalError("systemctl is not available".into()));
        }
        Some(BoundedFailure::Timeout) => {
            return Err(SignalError(format!("systemctl --user {action} {unit} timed out")));
        }
        Some(BoundedFailure::Cap) => {
            return Err(SignalError("systemctl printed too much output".into()));
        }
        None => {}
    }
    if out.status.is_some_and(|s| s.success()) {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = last_line(&stderr);
        Err(SignalError(if msg.is_empty() {
            format!("systemctl --user {action} {unit} failed")
        } else {
            msg
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_socket_inode_accepts_only_socket_links() {
        assert_eq!(parse_socket_inode("socket:[12345]"), Some(12345));
        assert_eq!(parse_socket_inode("pipe:[12345]"), None);
        assert_eq!(parse_socket_inode("socket:[abc]"), None);
    }

    #[test]
    fn signal_refuses_init_and_unknown_signal() {
        assert!(signal_process(1, 1, "term").unwrap_err().0.contains("init"));
        assert!(signal_process(99999, 1, "hup").unwrap_err().0.contains("Unknown signal"));
    }

    #[test]
    fn read_start_time_handles_self_proc() {
        let start = read_start_time(Path::new("/proc/self")).unwrap();
        assert!(start > 0);
    }

    #[test]
    fn parse_cgroup_extracts_system_and_user_units() {
        assert_eq!(
            parse_cgroup_systemd_unit("0::/system.slice/nginx.service\n"),
            Some(SystemdUnit {
                unit: "nginx.service".into(),
                scope: "system",
            })
        );
        assert_eq!(
            parse_cgroup_systemd_unit(
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/cachy-ports.service\n"
            ),
            Some(SystemdUnit {
                unit: "cachy-ports.service".into(),
                scope: "user",
            })
        );
        assert_eq!(parse_cgroup_systemd_unit("0::/init.scope\n"), None);
    }

    #[test]
    fn user_service_validation_rejects_traversal_and_flags() {
        assert!(is_valid_user_service_unit("cachy-ports.service"));
        assert!(is_valid_user_service_unit("syncthing@demo.service"));
        assert!(!is_valid_user_service_unit("-bad.service"));
        assert!(!is_valid_user_service_unit("ssh.socket"));
        assert!(!is_valid_user_service_unit("../evil.service"));
        assert!(!is_valid_user_service_unit("a;rm.service"));
    }
}
