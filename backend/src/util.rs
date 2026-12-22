//! Small shared utilities: text clamping, timestamps, atomic writes, bounded subprocesses.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Truncate `text` to at most `limit` Unicode scalar values, appending `…`.
pub fn truncate(text: &str, limit: usize) -> String {
    if limit == 0 {
        return String::new();
    }
    let count = text.chars().count();
    if count <= limit {
        return text.to_string();
    }
    if limit == 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(limit - 1).collect();
    out.push('…');
    out
}

/// Keep a single display-safe line of printable characters, trimmed and capped.
pub fn clean_display(text: &str, max_len: usize) -> String {
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|ch| !ch.is_control() && (*ch == ' ' || !ch.is_whitespace()))
        .take(max_len)
        .collect();
    cleaned.trim().to_string()
}

/// Last non-empty trimmed line of `text`, truncated to 240 chars.
pub fn last_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(|line| line.chars().take(240).collect())
        .unwrap_or_default()
}

/// Current local time formatted as ISO-8601 (`YYYY-MM-DDTHH:MM:SS±HH:MM`).
pub fn now_iso8601_local() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::localtime_r(&now, &mut tm) };
    if ok.is_null() {
        return "1970-01-01T00:00:00+00:00".to_string();
    }
    let offset = tm.tm_gmtoff;
    let sign = if offset >= 0 { '+' } else { '-' };
    let abs = offset.unsigned_abs();
    let off_h = abs / 3600;
    let off_m = (abs % 3600) / 60;
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
        sign,
        off_h,
        off_m
    )
}

/// Parse an RFC 3339 timestamp (with optional fractional seconds and Z/±HH:MM)
/// into seconds since the Unix epoch, returning 0 on invalid or pre-1970 input.
pub fn parse_rfc3339_epoch(text: &str) -> u64 {
    let bytes = text.as_bytes();
    if bytes.len() < 20 {
        return 0;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return 0;
    }
    let Some(year) = parse_digits(&bytes[0..4]) else {
        return 0;
    };
    let Some(month) = parse_digits(&bytes[5..7]) else {
        return 0;
    };
    let Some(day) = parse_digits(&bytes[8..10]) else {
        return 0;
    };
    let Some(hour) = parse_digits(&bytes[11..13]) else {
        return 0;
    };
    let Some(min) = parse_digits(&bytes[14..16]) else {
        return 0;
    };
    let Some(sec) = parse_digits(&bytes[17..19]) else {
        return 0;
    };
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || min > 59
        || sec > 59
    {
        return 0;
    }
    let max_day = days_in_month(year, month);
    if day > max_day {
        return 0;
    }

    let mut pos = 19;
    if pos < bytes.len() && bytes[pos] == b'.' {
        pos += 1;
        let frac_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == frac_start {
            return 0;
        }
    }

    let tz = &bytes[pos..];
    let offset_sec: i64 = if tz == b"Z" {
        0
    } else if tz.len() == 6 && (tz[0] == b'+' || tz[0] == b'-') && tz[3] == b':' {
        let Some(oh) = parse_digits(&tz[1..3]) else {
            return 0;
        };
        let Some(om) = parse_digits(&tz[4..6]) else {
            return 0;
        };
        if oh > 23 || om > 59 {
            return 0;
        }
        let mag = (oh as i64) * 3600 + (om as i64) * 60;
        if tz[0] == b'+' { mag } else { -mag }
    } else {
        return 0;
    };

    let days = days_from_civil(year as i64, month, day);
    let total = days * 86_400 + (hour as i64) * 3600 + (min as i64) * 60 + (sec as i64) - offset_sec;
    if total <= 0 { 0 } else { total as u64 }
}

fn parse_digits(slice: &[u8]) -> Option<u32> {
    let mut val = 0u32;
    for &b in slice {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val * 10 + (b - b'0') as u32;
    }
    Some(val)
}

fn is_leap_year(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant's civil-to-days algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Atomically replace `target` using a same-directory temp file created with `O_EXCL`.
pub fn atomic_write(target: &Path, content: &[u8]) -> io::Result<()> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let pid = std::process::id();
    let mut last_err = io::Error::new(io::ErrorKind::AlreadyExists, "temp file collision");
    for _ in 0..32 {
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!("config.{pid}.{seq}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(mut file) => {
                let res = file.write_all(content).and_then(|()| file.sync_data());
                drop(file);
                if let Err(err) = res {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(err);
                }
                if let Err(err) = fs::rename(&tmp_path, target) {
                    let _ = fs::remove_file(&tmp_path);
                    return Err(err);
                }
                return Ok(());
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                last_err = err;
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err)
}

/// Locate an executable on `PATH` (or in `/usr/bin:/bin` if `PATH` is unset).
pub fn which(binary: &str, path_env: Option<&str>) -> Option<PathBuf> {
    if binary.contains('/') {
        let candidate = PathBuf::from(binary);
        return is_executable(&candidate).then_some(candidate);
    }
    let search = path_env.unwrap_or("/usr/bin:/bin");
    for dir in search.split(':').filter(|d| !d.is_empty()) {
        let candidate = Path::new(dir).join(binary);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

/// Limit mode for bounded child execution.
#[derive(Clone, Copy, Debug)]
pub enum OutputCap {
    /// Combined stdout + stderr byte cap (used for `docker` invocations).
    Combined(usize),
    /// Separate stdout and stderr caps (used by the helper wrapper).
    Separate { stdout: usize, stderr: usize },
}

/// Result of running a bounded child process.
#[derive(Debug)]
pub struct BoundedOutput {
    pub status: Option<std::process::ExitStatus>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub failure: Option<BoundedFailure>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundedFailure {
    Spawn,
    Timeout,
    Cap,
}

fn set_nonblocking(fd: libc::c_int) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}

fn kill_group(child: &mut Child) {
    let pid = child.id() as libc::pid_t;
    if pid > 0 {
        unsafe {
            libc::killpg(pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Run `program` with `args` inside its own process group (`setsid`), enforcing
/// an absolute monotonic deadline and output size cap. No shell is ever invoked.
pub fn run_bounded<S: AsRef<OsStr>>(
    program: &OsStr,
    args: &[S],
    env: Option<&BTreeMap<String, String>>,
    timeout: Duration,
    cap: OutputCap,
) -> BoundedOutput {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(vars) = env {
        cmd.env_clear();
        for (k, v) in vars {
            cmd.env(k, v);
        }
    }
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            return BoundedOutput {
                status: None,
                stdout: Vec::new(),
                stderr: err.to_string().into_bytes(),
                failure: Some(BoundedFailure::Spawn),
            };
        }
    };

    let mut out_pipe = child.stdout.take().expect("piped stdout");
    let mut err_pipe = child.stderr.take().expect("piped stderr");
    let out_fd = out_pipe.as_raw_fd();
    let err_fd = err_pipe.as_raw_fd();
    set_nonblocking(out_fd);
    set_nonblocking(err_fd);

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut out_open = true;
    let mut err_open = true;
    let mut buf = [0u8; 65_536];
    let deadline = Instant::now() + timeout;
    let mut failure: Option<BoundedFailure> = None;

    while out_open || err_open {
        let now = Instant::now();
        if now >= deadline {
            failure = Some(BoundedFailure::Timeout);
            break;
        }
        let wait_ms = (deadline - now).as_millis().clamp(1, 200) as libc::c_int;
        let mut fds = [
            libc::pollfd {
                fd: if out_open { out_fd } else { -1 },
                events: libc::POLLIN | libc::POLLHUP,
                revents: 0,
            },
            libc::pollfd {
                fd: if err_open { err_fd } else { -1 },
                events: libc::POLLIN | libc::POLLHUP,
                revents: 0,
            },
        ];
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, wait_ms) };
        if ready < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            failure = Some(BoundedFailure::Timeout);
            break;
        }
        if ready == 0 {
            continue;
        }

        if out_open && fds[0].revents != 0 {
            loop {
                match out_pipe.read(&mut buf) {
                    Ok(0) => {
                        out_open = false;
                        break;
                    }
                    Ok(n) => match cap {
                        OutputCap::Combined(limit) => {
                            if stdout.len() + stderr.len() + n > limit {
                                failure = Some(BoundedFailure::Cap);
                                break;
                            }
                            stdout.extend_from_slice(&buf[..n]);
                        }
                        OutputCap::Separate { stdout: limit, .. } => {
                            if stdout.len() + n > limit {
                                failure = Some(BoundedFailure::Cap);
                                break;
                            }
                            stdout.extend_from_slice(&buf[..n]);
                        }
                    },
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        out_open = false;
                        break;
                    }
                }
            }
        }
        if failure.is_some() {
            break;
        }

        if err_open && fds[1].revents != 0 {
            loop {
                match err_pipe.read(&mut buf) {
                    Ok(0) => {
                        err_open = false;
                        break;
                    }
                    Ok(n) => match cap {
                        OutputCap::Combined(limit) => {
                            if stdout.len() + stderr.len() + n > limit {
                                failure = Some(BoundedFailure::Cap);
                                break;
                            }
                            stderr.extend_from_slice(&buf[..n]);
                        }
                        OutputCap::Separate { stderr: limit, .. } => {
                            let room = limit.saturating_sub(stderr.len());
                            if room > 0 {
                                stderr.extend_from_slice(&buf[..n.min(room)]);
                            }
                        }
                    },
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        err_open = false;
                        break;
                    }
                }
            }
        }
        if failure.is_some() {
            break;
        }
    }

    drop(out_pipe);
    drop(err_pipe);

    if failure.is_some() {
        kill_group(&mut child);
        return BoundedOutput {
            status: None,
            stdout,
            stderr,
            failure,
        };
    }

    // Both pipes hit EOF, but a child may close fds 1/2 and keep running.
    // Enforce the same absolute deadline while reaping it.
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    failure = Some(BoundedFailure::Timeout);
                    kill_group(&mut child);
                    break None;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => {
                kill_group(&mut child);
                break None;
            }
        }
    };

    BoundedOutput {
        status,
        stdout,
        stderr,
        failure,
    }
}

/// Convert a byte slice into an `OsStr` without UTF-8 assumptions.
pub fn os_str_from_bytes(bytes: &[u8]) -> &OsStr {
    OsStr::from_bytes(bytes)
}

/// Race-free reader for user-owned config/credential files.
///
/// Opens with `O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`, verifies via
/// `fstat` on the opened descriptor that the target is a regular file owned by
/// the effective UID (and optionally mode `0600`/`0400`), and enforces a hard
/// byte cap without ever reopening by path.
pub fn read_private_file(
    path: &Path,
    max_bytes: usize,
    require_0600: bool,
) -> Result<Option<String>, String> {
    use std::ffi::CString;

    let display = path.display().to_string();
    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| format!("{display}: cannot open file"))?;
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        let err = io::Error::last_os_error();
        return match err.raw_os_error() {
            Some(libc::ENOENT | libc::ENOTDIR) => Ok(None),
            Some(libc::ELOOP) => Err(format!("{display}: must be a regular file, not a symlink")),
            Some(libc::EISDIR) => Err(format!("{display}: must be a regular file, not a directory")),
            Some(libc::ENXIO) => Err(format!("{display}: must be a regular file, not a fifo")),
            _ => Err(format!("{display}: cannot open file")),
        };
    }

    struct FdGuard(libc::c_int);
    impl Drop for FdGuard {
        fn drop(&mut self) {
            unsafe {
                libc::close(self.0);
            }
        }
    }
    let guard = FdGuard(fd);

    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(guard.0, &mut st) } != 0 {
        return Err(format!("{display}: cannot inspect file"));
    }
    let ftype = st.st_mode & libc::S_IFMT;
    if ftype == libc::S_IFLNK {
        return Err(format!("{display}: must be a regular file, not a symlink"));
    }
    if ftype == libc::S_IFDIR {
        return Err(format!("{display}: must be a regular file, not a directory"));
    }
    if ftype == libc::S_IFIFO {
        return Err(format!("{display}: must be a regular file, not a fifo"));
    }
    if ftype != libc::S_IFREG {
        return Err(format!("{display}: must be a regular file"));
    }
    let euid = unsafe { libc::geteuid() };
    if st.st_uid != euid {
        return Err(format!("{display}: must be owned by you"));
    }
    if require_0600 && (st.st_mode & 0o077 != 0) {
        return Err(format!(
            "{display}: must have no group or other permissions (mode 0600)"
        ));
    }
    if st.st_size > max_bytes as libc::off_t {
        return Err(format!("{display}: exceeds {max_bytes} byte limit"));
    }

    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = unsafe { libc::read(guard.0, chunk.as_mut_ptr().cast(), chunk.len()) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("{display}: cannot read file"));
        }
        if n == 0 {
            break;
        }
        let got = n as usize;
        if out.len().saturating_add(got) > max_bytes {
            return Err(format!("{display}: exceeds {max_bytes} byte limit"));
        }
        out.extend_from_slice(&chunk[..got]);
    }
    Ok(Some(String::from_utf8_lossy(&out).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_counts_chars_and_appends_ellipsis() {
        assert_eq!(truncate("hello", 5), "hello");
        assert_eq!(truncate("hello world", 5), "hell…");
        assert_eq!(truncate("şğüöç", 4), "şğü…");
        assert_eq!(truncate("abc", 1), "…");
        assert_eq!(truncate("abc", 0), "");
    }

    #[test]
    fn rfc3339_parsing_handles_nanos_offsets_and_zero_date() {
        assert_eq!(parse_rfc3339_epoch("2023-11-14T22:13:20Z"), 1_700_000_000);
        assert_eq!(
            parse_rfc3339_epoch("2023-11-14T22:13:20.123456789Z"),
            1_700_000_000
        );
        assert_eq!(
            parse_rfc3339_epoch("2023-11-15T01:13:20+03:00"),
            1_700_000_000
        );
        assert_eq!(parse_rfc3339_epoch("0001-01-01T00:00:00Z"), 0);
        assert_eq!(parse_rfc3339_epoch("not-a-date"), 0);
    }

    #[test]
    fn clean_display_strips_controls_and_caps_length() {
        assert_eq!(clean_display("  XPS\t16\n\x07  ", 63), "XPS16");
        assert_eq!(clean_display("abcdef", 4), "abcd");
    }
}
