//! Minimal, dependency-free HTTP/1.1 client over local Unix domain sockets.
//!
//! Used by Docker, Podman, Distrobox, and Tailscale LocalAPI without spawning
//! CLI subprocesses or pulling in an HTTP/async runtime.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub const DEFAULT_MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_LINE_BYTES: usize = 16 * 1024;

#[derive(Debug)]
pub struct UnixHttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

fn contains_ctl_or_crlf(text: &str) -> bool {
    text.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

/// Read one line up to `max_bytes` from `reader` without unbounded allocation.
fn read_line_capped<R: BufRead>(reader: &mut R, max_bytes: usize) -> io::Result<String> {
    let mut out = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            break;
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if out.len().saturating_add(take) > max_bytes {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "HTTP line exceeded length cap",
                ));
            }
            out.extend_from_slice(&available[..take]);
            reader.consume(take);
            break;
        }
        let take = available.len();
        if out.len().saturating_add(take) > max_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP line exceeded length cap",
            ));
        }
        out.extend_from_slice(available);
        reader.consume(take);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Perform a bounded HTTP/1.1 request over a local Unix socket.
///
/// Rejects CRLF/NUL in request parameters and enforces read/write timeouts,
/// per-line header byte caps, and a strict response body byte cap.
pub fn request(
    socket_path: &Path,
    method: &str,
    path_and_query: &str,
    host_header: &str,
    timeout: Duration,
    max_body: usize,
) -> io::Result<UnixHttpResponse> {
    if method.is_empty()
        || !path_and_query.starts_with('/')
        || host_header.is_empty()
        || contains_ctl_or_crlf(method)
        || contains_ctl_or_crlf(path_and_query)
        || contains_ctl_or_crlf(host_header)
        || method.bytes().any(|b| b.is_ascii_whitespace())
        || path_and_query.bytes().any(|b| b.is_ascii_whitespace())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid HTTP request parameters",
        ));
    }

    let mut stream = UnixStream::connect(socket_path)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    let req = format!(
        "{method} {path_and_query} HTTP/1.1\r\nHost: {host_header}\r\nUser-Agent: cachy-ports\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let status_line = read_line_capped(&mut reader, MAX_LINE_BYTES)?;
    if status_line.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "empty HTTP response",
        ));
    }
    let status = parse_status_code(&status_line).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "malformed HTTP status line")
    })?;

    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    let mut header_count = 0usize;
    loop {
        let line = read_line_capped(&mut reader, MAX_LINE_BYTES)?;
        if line.is_empty() || line == "\r\n" || line == "\n" {
            break;
        }
        header_count += 1;
        if header_count > 128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "too many HTTP response headers",
            ));
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            } else if key == "content-length" {
                content_length = val.parse::<usize>().ok();
            }
        }
    }

    if status == 204 || status == 304 || method == "HEAD" {
        return Ok(UnixHttpResponse {
            status,
            body: Vec::new(),
        });
    }

    let body = if chunked {
        read_chunked(&mut reader, max_body)?
    } else if let Some(len) = content_length {
        if len > max_body {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP response body exceeded cap",
            ));
        }
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf)?;
        buf
    } else {
        let mut buf = Vec::new();
        let mut limited = reader.take((max_body + 1) as u64);
        limited.read_to_end(&mut buf)?;
        if buf.len() > max_body {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP response body exceeded cap",
            ));
        }
        buf
    };

    Ok(UnixHttpResponse { status, body })
}

fn parse_status_code(line: &str) -> Option<u16> {
    let mut parts = line.split_whitespace();
    let proto = parts.next()?;
    if !proto.starts_with("HTTP/1.") {
        return None;
    }
    parts.next()?.parse::<u16>().ok()
}

fn read_chunked<R: BufRead>(reader: &mut R, max_body: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let size_line = read_line_capped(reader, MAX_LINE_BYTES)?;
        if size_line.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated chunked HTTP response",
            ));
        }
        let hex = size_line
            .trim()
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let chunk_size = usize::from_str_radix(hex, 16)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid chunk size"))?;
        if chunk_size == 0 {
            let mut terminated = false;
            for _ in 0..64 {
                let trailer = read_line_capped(reader, MAX_LINE_BYTES)?;
                if trailer == "\r\n" || trailer == "\n" {
                    terminated = true;
                    break;
                }
                if trailer.is_empty() {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "unterminated chunked HTTP trailer",
                    ));
                }
            }
            if !terminated {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "too many chunked HTTP trailers",
                ));
            }
            break;
        }
        if out.len().saturating_add(chunk_size) > max_body {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "chunked HTTP body exceeded cap",
            ));
        }
        let start = out.len();
        out.resize(start + chunk_size, 0);
        reader.read_exact(&mut out[start..])?;
        let mut crlf = [0u8; 2];
        reader.read_exact(&mut crlf)?;
        if crlf != *b"\r\n" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "malformed chunked HTTP terminator",
            ));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn unix_http_handles_chunked_and_content_length() {
        let dir = std::env::temp_dir().join(format!("cachy-uhttp-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sock = dir.join("test.sock");
        let _ = std::fs::remove_file(&sock);

        let listener = UnixListener::bind(&sock).unwrap();
        let server = thread::spawn(move || {
            for i in 0..5 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut req = [0u8; 512];
                let _ = conn.read(&mut req);
                if i == 0 {
                    let body = b"{\"ok\":true}";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                    conn.write_all(resp.as_bytes()).unwrap();
                    conn.write_all(body).unwrap();
                } else if i == 1 {
                    conn.write_all(
                        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
                    )
                    .unwrap();
                } else if i == 2 {
                    let big = format!("HTTP/1.1 200 OK\r\nX-Big: {}\r\n\r\n", "A".repeat(MAX_LINE_BYTES + 128));
                    let _ = conn.write_all(big.as_bytes());
                } else if i == 3 {
                    // Truncated chunked body (closes before 0\r\n\r\n terminator).
                    conn.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n")
                        .unwrap();
                } else {
                    // Malformed chunk terminator (not \r\n).
                    conn.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhelloXX0\r\n\r\n")
                        .unwrap();
                }
            }
        });

        let r1 = request(&sock, "GET", "/v1/test", "localhost", Duration::from_secs(2), 1024).unwrap();
        assert_eq!(r1.status, 200);
        assert_eq!(r1.body, b"{\"ok\":true}");

        let r2 = request(&sock, "GET", "/v1/chunked", "localhost", Duration::from_secs(2), 1024).unwrap();
        assert_eq!(r2.status, 200);
        assert_eq!(r2.body, b"hello world");

        let r3 = request(&sock, "GET", "/v1/big-hdr", "localhost", Duration::from_secs(2), 1024);
        assert!(r3.is_err(), "oversized HTTP header line must be rejected");

        let r4 = request(&sock, "GET", "/v1/trunc", "localhost", Duration::from_secs(2), 1024);
        assert_eq!(
            r4.unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof,
            "truncated chunked response must return UnexpectedEof"
        );

        let r5 = request(&sock, "GET", "/v1/bad-crlf", "localhost", Duration::from_secs(2), 1024);
        assert_eq!(
            r5.unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "malformed chunk CRLF must be rejected"
        );

        // CRLF injection rejected before even connecting.
        assert!(request(&sock, "GET", "/a\r\nInjected: 1", "localhost", Duration::from_secs(1), 1024).is_err());
        assert!(request(&sock, "GET\r\n", "/a", "localhost", Duration::from_secs(1), 1024).is_err());

        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
