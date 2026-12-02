//! Pure `std::net::TcpListener` HTTP/1.1 server for `surco studio --web`.
//!
//! Enforces bounded header/body limits, strict path-traversal rejection,
//! read/write socket timeouts, and defensive HTTP response security headers.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Deserialize;
use surco_core::Depth;

use crate::goldens::{GoldenIndex, is_valid_golden_id};
use crate::model::{BlockToggle, ComposerConfig, PresetKind, SurfaceKind, clamp_width};
use crate::render::render_composer;
use crate::web_assets::{
    StudioStatePayload, build_state_payload, studio_css, studio_js, web_index_html,
};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 64 * 1024;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_POLL: Duration = Duration::from_millis(50);

/// Configuration for starting the `surco studio --web` server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub port: u16,
    pub initial_config: ComposerConfig,
    pub goldens: GoldenIndex,
}

/// Handle to a running background HTTP server supporting clean shutdown.
pub struct ServerHandle {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl ServerHandle {
    /// Bound local socket address (`127.0.0.1:<port>`).
    #[must_use]
    pub const fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Assigned TCP port (resolves OS ephemeral port when started with `--port 0`).
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Local HTTP URL (`http://127.0.0.1:<port>/`).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port())
    }

    /// Signals the accept loop to stop and joins the server thread cleanly.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Clone)]
struct SharedServerState {
    initial: Arc<StudioStatePayload>,
    goldens: Arc<GoldenIndex>,
    css: Arc<String>,
    js: &'static str,
    index_html: Arc<String>,
}

#[derive(Debug, Deserialize)]
struct RenderRequest {
    preset: Option<PresetKind>,
    surface: Option<SurfaceKind>,
    depth: Option<String>,
    width: Option<u16>,
    blocks: Option<Vec<BlockToggle>>,
    sample_text: Option<String>,
    sample_link: Option<String>,
}

fn parse_depth(raw: &str) -> Option<Depth> {
    match raw.to_ascii_lowercase().as_str() {
        "glance" => Some(Depth::Glance),
        "full" => Some(Depth::Full),
        "dig" => Some(Depth::Dig),
        _ => None,
    }
}

/// Starts the `std::net::TcpListener` HTTP server on `127.0.0.1:<config.port>`.
///
/// # Errors
/// Returns `io::Error` if binding `127.0.0.1:<port>` or configuring non-blocking mode fails.
pub fn start_server(config: ServerConfig) -> io::Result<ServerHandle> {
    let listener = TcpListener::bind(("127.0.0.1", config.port))?;
    let addr = listener.local_addr()?;
    listener.set_nonblocking(true)?;

    let initial = build_state_payload(&config.initial_config, &config.goldens);
    let index_html = web_index_html(&initial);
    let shared = SharedServerState {
        initial: Arc::new(initial),
        goldens: Arc::new(config.goldens),
        css: Arc::new(studio_css()),
        js: studio_js(),
        index_html: Arc::new(index_html),
    };

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);

    let join = thread::spawn(move || {
        while !stop_flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let state = shared.clone();
                    thread::spawn(move || handle_connection(stream, &state));
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(ACCEPT_POLL);
                }
                Err(_) => break,
            }
        }
    });

    Ok(ServerHandle {
        addr,
        stop,
        join: Some(join),
    })
}

/// Opens the validated local Studio URL in the user's default browser.
pub fn open_browser(url: &str) {
    if !url.starts_with("http://127.0.0.1:") {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
}

fn handle_connection(mut stream: TcpStream, state: &SharedServerState) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));

    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);

    let req = match read_http_request(&mut reader) {
        Ok(req) => req,
        Err(err_resp) => {
            let _ = write_response(
                &mut stream,
                err_resp.status,
                err_resp.reason,
                "text/plain; charset=utf-8",
                err_resp.body.as_bytes(),
                false,
            );
            return;
        }
    };

    let head_only = req.method == "HEAD";
    let resp = dispatch_request(&req, state);
    let _ = write_response(
        &mut stream,
        resp.status,
        resp.reason,
        resp.content_type,
        &resp.body,
        head_only,
    );
}

struct ParsedRequest {
    method: String,
    path: String,
    query: String,
    body: Vec<u8>,
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

struct ErrorReply {
    status: u16,
    reason: &'static str,
    body: String,
}

fn read_bounded_line(
    reader: &mut BufReader<TcpStream>,
    remaining_budget: usize,
    read_err_body: &str,
) -> Result<String, ErrorReply> {
    let limit = remaining_budget.saturating_add(1) as u64;
    let mut line = String::new();
    let n = reader
        .by_ref()
        .take(limit)
        .read_line(&mut line)
        .map_err(|_| ErrorReply {
            status: 400,
            reason: "Bad Request",
            body: read_err_body.to_string(),
        })?;
    if n > remaining_budget {
        return Err(ErrorReply {
            status: 431,
            reason: "Request Header Fields Too Large",
            body: "headers too large".to_string(),
        });
    }
    Ok(line)
}

fn read_http_request(reader: &mut BufReader<TcpStream>) -> Result<ParsedRequest, ErrorReply> {
    let mut header_bytes = 0usize;
    let request_line = read_bounded_line(reader, MAX_HEADER_BYTES, "malformed request")?;
    if request_line.is_empty() {
        return Err(ErrorReply {
            status: 400,
            reason: "Bad Request",
            body: "empty request".to_string(),
        });
    }
    header_bytes += request_line.len();

    let mut parts = request_line.trim_end_matches(['\r', '\n']).split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let version = parts.next().unwrap_or("");
    if parts.next().is_some() || target.is_empty() || !version.starts_with("HTTP/1.") {
        return Err(ErrorReply {
            status: 400,
            reason: "Bad Request",
            body: "invalid request line".to_string(),
        });
    }

    if !matches!(method.as_str(), "GET" | "HEAD" | "POST") {
        return Err(ErrorReply {
            status: 405,
            reason: "Method Not Allowed",
            body: "method not allowed".to_string(),
        });
    }

    let mut content_length: Option<usize> = None;
    loop {
        let remaining_budget = MAX_HEADER_BYTES.saturating_sub(header_bytes);
        let line = read_bounded_line(reader, remaining_budget, "header read error")?;
        header_bytes += line.len();
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            let lower_name = name.trim().to_ascii_lowercase();
            let val = val.trim();
            if lower_name == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                return Err(ErrorReply {
                    status: 400,
                    reason: "Bad Request",
                    body: "chunked transfer encoding not supported".to_string(),
                });
            }
            if lower_name == "content-length" {
                if content_length.is_some() {
                    return Err(ErrorReply {
                        status: 400,
                        reason: "Bad Request",
                        body: "duplicate Content-Length".to_string(),
                    });
                }
                let parsed = val.parse::<usize>().map_err(|_| ErrorReply {
                    status: 400,
                    reason: "Bad Request",
                    body: "invalid Content-Length".to_string(),
                })?;
                if parsed > MAX_BODY_BYTES {
                    return Err(ErrorReply {
                        status: 413,
                        reason: "Payload Too Large",
                        body: "payload exceeds 64 KiB limit".to_string(),
                    });
                }
                content_length = Some(parsed);
            }
        }
    }

    let (raw_path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target, String::new()),
    };

    if has_path_traversal_or_bad_chars(&raw_path) {
        return Err(ErrorReply {
            status: 400,
            reason: "Bad Request",
            body: "invalid path".to_string(),
        });
    }

    let body = if let Some(len) = content_length {
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).map_err(|_| ErrorReply {
            status: 400,
            reason: "Bad Request",
            body: "incomplete body".to_string(),
        })?;
        buf
    } else {
        Vec::new()
    };

    Ok(ParsedRequest {
        method,
        path: raw_path,
        query,
        body,
    })
}

fn has_path_traversal_or_bad_chars(path: &str) -> bool {
    if !path.starts_with('/') || path.contains("..") || path.contains('\\') || path.contains('\0') {
        return true;
    }
    if path.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return true;
    }
    let lower = path.to_ascii_lowercase();
    lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") || lower.contains("%00")
}

fn dispatch_request(req: &ParsedRequest, state: &SharedServerState) -> HttpResponse {
    match (req.method.as_str(), req.path.as_str()) {
        ("GET" | "HEAD", "/") => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: "text/html; charset=utf-8",
            body: state.index_html.as_bytes().to_vec(),
        },
        ("GET" | "HEAD", "/studio.css") => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: "text/css; charset=utf-8",
            body: state.css.as_bytes().to_vec(),
        },
        ("GET" | "HEAD", "/studio.js") => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: "application/javascript; charset=utf-8",
            body: state.js.as_bytes().to_vec(),
        },
        ("GET" | "HEAD", "/api/state") => json_response(200, "OK", state.initial.as_ref()),
        ("GET" | "HEAD", "/api/goldens") => {
            let payload = serde_json::json!({
                "root": state.goldens.root_display,
                "note": state.goldens.status_note,
                "items": state.goldens.summaries(),
            });
            json_response(200, "OK", &payload)
        }
        ("GET" | "HEAD", "/api/golden") => {
            let Some(raw_id) = extract_query_param(&req.query, "id") else {
                return text_response(400, "Bad Request", "missing id query parameter");
            };
            let Some(decoded) = url_decode_strict(&raw_id) else {
                return text_response(400, "Bad Request", "invalid golden id encoding");
            };
            if !is_valid_golden_id(&decoded) {
                return text_response(400, "Bad Request", "invalid golden id");
            }
            match state.goldens.detail(&decoded) {
                Some(detail) => json_response(200, "OK", &detail),
                None => text_response(404, "Not Found", "golden fixture not found"),
            }
        }
        ("POST", "/api/render") => {
            let Ok(parsed) = serde_json::from_slice::<RenderRequest>(&req.body) else {
                return text_response(400, "Bad Request", "invalid JSON render request");
            };
            let depth = match parsed.depth.as_deref() {
                Some(raw) => match parse_depth(raw) {
                    Some(d) => d,
                    None => return text_response(400, "Bad Request", "invalid depth value"),
                },
                None => Depth::Glance,
            };
            let preset = parsed.preset.unwrap_or(PresetKind::KndoFix);
            let mut config = ComposerConfig::from_parts(
                preset,
                parsed.surface.unwrap_or(SurfaceKind::Dark24b),
                depth,
                clamp_width(parsed.width.unwrap_or(72)),
            );
            if let Some(blocks) = parsed.blocks {
                config.blocks = blocks.into_iter().collect();
            }
            let output = render_composer(
                &config,
                parsed.sample_text.as_deref(),
                parsed.sample_link.as_deref(),
            );
            json_response(200, "OK", &output)
        }
        _ => text_response(404, "Not Found", "not found"),
    }
}

fn json_response<T: serde::Serialize>(
    status: u16,
    reason: &'static str,
    value: &T,
) -> HttpResponse {
    match serde_json::to_vec(value) {
        Ok(body) => HttpResponse {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            body,
        },
        Err(_) => text_response(500, "Internal Server Error", "serialization error"),
    }
}

fn text_response(status: u16, reason: &'static str, msg: &str) -> HttpResponse {
    HttpResponse {
        status,
        reason,
        content_type: "text/plain; charset=utf-8",
        body: msg.as_bytes().to_vec(),
    }
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k == key
        {
            return Some(v.to_string());
        }
    }
    None
}

fn url_decode_strict(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
                let val = u8::from_str_radix(hex, 16).ok()?;
                if val == 0 {
                    return None;
                }
                out.push(val);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: &[u8],
    head_only: bool,
) -> io::Result<()> {
    let headers = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         X-Content-Type-Options: nosniff\r\n\
         X-Frame-Options: DENY\r\n\
         Referrer-Policy: no-referrer\r\n\
         Cache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; img-src 'self' data:\r\n\
         \r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}
