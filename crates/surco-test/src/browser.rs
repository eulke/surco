//! Native Rust W3C WebDriver client and loopback bundle server (`browser` feature).
//!
//! Drives headless Chrome (`chromedriver`), headless Firefox (`geckodriver`),
//! and Safari (`safaridriver`) directly over TCP/HTTP with zero Node or external
//! scripting runtimes. Supports Chrome DevTools Protocol (`executeCdpCommand`)
//! for driving real IME compositions on Chrome.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use surco_web::csp::WEB_APP_CSP_HEADER;

/// Browser backend supported by [`BrowserDriver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Firefox,
    Safari,
}

impl Browser {
    /// Parses a browser name (`chrome`, `firefox`, `safari`).
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "chrome" => Some(Self::Chrome),
            "firefox" => Some(Self::Firefox),
            "safari" => Some(Self::Safari),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Firefox => "firefox",
            Self::Safari => "safari",
        }
    }
}

/// Minimal loopback HTTP/1.1 static server for browser bundles (`127.0.0.1:0`).
pub struct LocalServer {
    port: u16,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<(String, u16)>>>,
    thread: Option<JoinHandle<()>>,
}

impl LocalServer {
    /// Starts serving `root_dir` on an ephemeral loopback port with Surco's
    /// browser CSP header and SPA fallback to `index.html`.
    pub fn start(root_dir: PathBuf) -> Result<Self, String> {
        Self::start_inner(root_dir, None)
    }

    /// Starts serving `root_dir` strictly under a URL path prefix (e.g. `"/surco"`)
    /// with NO root SPA fallback and NO override HTTP CSP header — faithfully
    /// simulating a subpath static host such as GitHub Pages (`https://host/surco/...`).
    pub fn start_under_prefix(
        root_dir: PathBuf,
        prefix: impl Into<String>,
    ) -> Result<Self, String> {
        let cleaned = prefix.into().trim_matches('/').to_string();
        Self::start_inner(root_dir, (!cleaned.is_empty()).then_some(cleaned))
    }

    fn start_inner(root_dir: PathBuf, prefix: Option<String>) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("bind loopback HTTP server: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("server local_addr: {e}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("set_nonblocking: {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let req_log = Arc::clone(&requests);
        let handle = thread::Builder::new()
            .name("surco-web-server".to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let dir = root_dir.clone();
                            let pref = prefix.clone();
                            let log = Arc::clone(&req_log);
                            let _ = thread::spawn(move || {
                                serve_connection(stream, &dir, pref.as_deref(), &log)
                            });
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("spawn server thread: {e}"))?;
        Ok(Self {
            port,
            stop,
            requests,
            thread: Some(handle),
        })
    }

    /// Base URL (`http://127.0.0.1:<port>/`).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    /// Port bound on `127.0.0.1`.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Returns a snapshot of every `(path, status_code)` served so far.
    #[must_use]
    pub fn requests(&self) -> Vec<(String, u16)> {
        self.requests.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

fn record_request(log: &Mutex<Vec<(String, u16)>>, path: &str, status: u16) {
    if let Ok(mut guard) = log.lock() {
        guard.push((path.to_string(), status));
    }
}

const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;

fn read_http_request_path(stream: &mut TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream).take(MAX_HTTP_HEADER_BYTES as u64);
    let mut req_bytes = Vec::new();
    let n = reader.read_until(b'\n', &mut req_bytes).ok()?;
    if n == 0 || !req_bytes.ends_with(b"\n") {
        return None;
    }
    let req_line = std::str::from_utf8(&req_bytes).ok()?;
    let raw_path = req_line.split_whitespace().nth(1)?;
    let path = raw_path.to_string();
    let mut hdr = Vec::new();
    loop {
        hdr.clear();
        let read = reader.read_until(b'\n', &mut hdr).ok()?;
        if read == 0 || !hdr.ends_with(b"\n") {
            return None;
        }
        if hdr == b"\r\n" || hdr == b"\n" {
            return Some(path);
        }
    }
}

fn write_http_response(stream: &mut TcpStream, header: &str, body: &[u8]) {
    let _ = stream.write_all(header.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn serve_connection(
    mut stream: TcpStream,
    root_dir: &Path,
    prefix: Option<&str>,
    log: &Mutex<Vec<(String, u16)>>,
) {
    // On BSD/macOS, accepted sockets inherit `O_NONBLOCK` from a nonblocking
    // listener. Reset to blocking mode so large `.wasm` writes never abort on
    // `WouldBlock`, and drain request headers before closing to avoid TCP RST.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let Some(raw_path) = read_http_request_path(&mut stream) else {
        return;
    };
    let clean = raw_path.split('?').next().unwrap_or("/");
    let stripped = clean.trim_start_matches('/');
    let rel = if let Some(pref) = prefix {
        if stripped == pref {
            ""
        } else if let Some(rest) = stripped.strip_prefix(&format!("{pref}/")) {
            rest
        } else {
            record_request(log, clean, 404);
            write_http_response(
                &mut stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                &[],
            );
            return;
        }
    } else {
        stripped
    };
    // Prevent directory traversal outside root_dir before touching the filesystem.
    if rel.contains("..") {
        record_request(log, clean, 403);
        write_http_response(
            &mut stream,
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            &[],
        );
        return;
    }
    let mut target = if rel.is_empty() {
        root_dir.join("index.html")
    } else {
        root_dir.join(rel)
    };
    if target.is_dir() {
        target = target.join("index.html");
    }
    if !target.is_file() && prefix.is_none() {
        // SPA route fallback (e.g. /story/...) serves index.html in History mode only.
        if !rel.contains('.') {
            target = root_dir.join("index.html");
        }
    }
    let Ok(mut body) = fs::read(&target) else {
        record_request(log, clean, 404);
        write_http_response(
            &mut stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            &[],
        );
        return;
    };
    // Root-mounted History SPA servers serve `index.html` at arbitrary route
    // depths (e.g. `/story/applications/interactive-form`), so anchor relative
    // `./surco.css` and `./boot.js` to `/` while keeping subpath simulations
    // (`prefix.is_some()`) strictly unmodified.
    if prefix.is_none()
        && target.extension().and_then(|e| e.to_str()) == Some("html")
        && let Ok(html) = String::from_utf8(body.clone())
    {
        body = html
            .replace(r#"href="./surco.css""#, r#"href="/surco.css""#)
            .replace(r#"src="./boot.js""#, r#"src="/boot.js""#)
            .into_bytes();
    }
    let mime = match target.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    };
    let csp_line = if prefix.is_none() {
        format!("Content-Security-Policy: {WEB_APP_CSP_HEADER}\r\n")
    } else {
        String::new()
    };
    record_request(log, clean, 200);
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n{csp_line}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    write_http_response(&mut stream, &header, &body);
}

/// Live W3C WebDriver session driving a real browser.
pub struct BrowserDriver {
    browser: Browser,
    port: u16,
    session_id: String,
    child: Child,
}

impl BrowserDriver {
    /// Launches the requested browser's WebDriver server and creates a session.
    pub fn launch(browser: Browser) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("allocate webdriver port: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("webdriver local_addr: {e}"))?
            .port();
        drop(listener);

        let mut cmd = match browser {
            Browser::Chrome => {
                let mut c = Command::new("chromedriver");
                c.arg(format!("--port={port}"));
                c
            }
            Browser::Firefox => {
                let mut c = Command::new("geckodriver");
                c.arg("--port").arg(port.to_string());
                c
            }
            Browser::Safari => {
                let mut c = Command::new("safaridriver");
                c.arg("-p").arg(port.to_string());
                c
            }
        };
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("spawn {} driver: {e}", browser.as_str()))?;

        let deadline = Instant::now() + Duration::from_secs(15);
        let mut ready = false;
        while Instant::now() < deadline {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                ready = true;
                break;
            }
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!(
                    "{} driver exited early ({status}) before listening on port {port}",
                    browser.as_str()
                ));
            }
            thread::sleep(Duration::from_millis(80));
        }
        if !ready {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "{} driver did not listen on port {port}",
                browser.as_str()
            ));
        }

        let caps = match browser {
            Browser::Chrome => {
                r#"{"capabilities":{"alwaysMatch":{"browserName":"chrome","goog:chromeOptions":{"args":["--headless=new","--no-sandbox","--disable-gpu","--window-size=1280,820"]}}}}"#
            }
            Browser::Firefox => {
                r#"{"capabilities":{"alwaysMatch":{"browserName":"firefox","moz:firefoxOptions":{"args":["-headless","--width=1280","--height=820"]}}}}"#
            }
            Browser::Safari => r#"{"capabilities":{"alwaysMatch":{"browserName":"safari"}}}"#,
        };

        let (status, resp) = match http_json(port, "POST", "/session", Some(caps)) {
            Ok(pair) => pair,
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err);
            }
        };
        if status != 200 {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "create {} session failed (HTTP {status}): {resp}",
                browser.as_str()
            ));
        }
        let session_id = extract_json_string(&resp, "sessionId").ok_or_else(|| {
            let _ = child.kill();
            let _ = child.wait();
            format!("missing sessionId in webdriver response: {resp}")
        })?;

        let _ = http_json(
            port,
            "POST",
            &format!("/session/{session_id}/timeouts"),
            Some(r#"{"script":60000}"#),
        );

        Ok(Self {
            browser,
            port,
            session_id,
            child,
        })
    }

    /// Navigates the active browser window to `url`.
    pub fn goto(&self, url: &str) -> Result<(), String> {
        let body = format!(r#"{{"url":{}}}"#, json_quote(url));
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/url", self.session_id),
            Some(&body),
        )?;
        if status != 200 {
            return Err(format!("goto {url} failed ({status}): {resp}"));
        }
        Ok(())
    }

    /// Sets the browser window size in pixels.
    pub fn set_viewport(&self, width: u32, height: u32) -> Result<(), String> {
        let body = format!(r#"{{"width":{width},"height":{height}}}"#);
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/window/rect", self.session_id),
            Some(&body),
        )?;
        if status != 200 {
            return Err(format!("set_viewport failed ({status}): {resp}"));
        }
        Ok(())
    }

    /// Executes synchronous JavaScript and returns the raw JSON response body.
    pub fn eval(&self, script: &str) -> Result<String, String> {
        let body = format!(r#"{{"script":{},"args":[]}}"#, json_quote(script));
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/execute/sync", self.session_id),
            Some(&body),
        )?;
        if status != 200 {
            return Err(format!("eval failed ({status}): {resp}"));
        }
        Ok(resp)
    }

    /// Executes asynchronous JavaScript (calls trailing `arguments[arguments.length - 1](val)`)
    /// and returns the raw JSON response body.
    pub fn eval_async(&self, script: &str) -> Result<String, String> {
        let body = format!(r#"{{"script":{},"args":[]}}"#, json_quote(script));
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/execute/async", self.session_id),
            Some(&body),
        )?;
        if status != 200 {
            return Err(format!("eval_async failed ({status}): {resp}"));
        }
        Ok(resp)
    }

    /// Sends a real W3C WebDriver keyboard press+release action (e.g. `"\u{E015}"` for ArrowDown).
    pub fn send_key(&self, key_value: &str) -> Result<(), String> {
        let q = json_quote(key_value);
        let body = format!(
            r#"{{"actions":[{{"type":"key","id":"kb","actions":[{{"type":"keyDown","value":{q}}},{{"type":"keyUp","value":{q}}}]}}]}}"#
        );
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/actions", self.session_id),
            Some(&body),
        )?;
        if status != 200 {
            return Err(format!("send_key failed ({status}): {resp}"));
        }
        Ok(())
    }

    /// Finds an element by CSS selector and clicks it via W3C WebDriver.
    pub fn click_selector(&self, selector: &str) -> Result<(), String> {
        let find_body = format!(
            r#"{{"using":"css selector","value":{}}}"#,
            json_quote(selector)
        );
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/element", self.session_id),
            Some(&find_body),
        )?;
        if status != 200 {
            return Err(format!(
                "find element `{selector}` failed ({status}): {resp}"
            ));
        }
        let el_id = extract_json_string(&resp, "element-6066-11e4-a52e-4f735466cecf")
            .ok_or_else(|| format!("missing element id in webdriver response: {resp}"))?;
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/element/{el_id}/click", self.session_id),
            Some("{}"),
        )?;
        if status != 200 {
            return Err(format!("click `{selector}` failed ({status}): {resp}"));
        }
        Ok(())
    }

    /// Navigates browser history back.
    pub fn back(&self) -> Result<(), String> {
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/back", self.session_id),
            Some("{}"),
        )?;
        if status != 200 {
            return Err(format!("back failed ({status}): {resp}"));
        }
        Ok(())
    }

    /// Navigates browser history forward.
    pub fn forward(&self) -> Result<(), String> {
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/forward", self.session_id),
            Some("{}"),
        )?;
        if status != 200 {
            return Err(format!("forward failed ({status}): {resp}"));
        }
        Ok(())
    }

    /// Invokes a Chrome DevTools Protocol command (Chrome only, e.g. `Input.imeSetComposition`).
    pub fn cdp(&self, cmd: &str, params_json: &str) -> Result<String, String> {
        if self.browser != Browser::Chrome {
            return Err("CDP is only supported on Chrome".to_string());
        }
        let body = format!(r#"{{"cmd":{},"params":{params_json}}}"#, json_quote(cmd));
        let (status, resp) = http_json(
            self.port,
            "POST",
            &format!("/session/{}/goog/cdp/execute", self.session_id),
            Some(&body),
        )?;
        if status != 200 {
            return Err(format!("cdp {cmd} failed ({status}): {resp}"));
        }
        Ok(resp)
    }

    /// Polls `js_predicate` until it evaluates to JSON `"value":true` or `timeout` elapses.
    pub fn wait_for(&self, js_predicate: &str, timeout: Duration) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        let script = format!("return Boolean({js_predicate});");
        while Instant::now() < deadline {
            if let Ok(resp) = self.eval(&script)
                && (resp.contains("\"value\":true") || resp.contains("\"value\": true"))
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(format!("timed out waiting for predicate: {js_predicate}"))
    }

    /// Which browser this driver controls.
    #[must_use]
    pub const fn browser(&self) -> Browser {
        self.browser
    }
}

impl Drop for BrowserDriver {
    fn drop(&mut self) {
        let _ = http_json(
            self.port,
            "DELETE",
            &format!("/session/{}", self.session_id),
            None,
        );
        if self.browser == Browser::Safari {
            // Allow Safari's automation service to finish closing the controlled window
            // cleanly before terminating `safaridriver`, avoiding orphaned Safari processes.
            thread::sleep(Duration::from_millis(750));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn http_json(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let payload = body.unwrap_or("");
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("connect webdriver :{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write webdriver req: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| format!("read webdriver status: {e}"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);

    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("read webdriver header: {e}"))?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().ok();
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
        }
    }

    let raw = if chunked {
        let mut out = Vec::new();
        loop {
            let mut sz_line = String::new();
            if reader.read_line(&mut sz_line).unwrap_or(0) == 0 {
                break;
            }
            let sz = usize::from_str_radix(sz_line.trim().split(';').next().unwrap_or("0"), 16)
                .unwrap_or(0);
            if sz == 0 {
                break;
            }
            let mut buf = vec![0u8; sz];
            reader
                .read_exact(&mut buf)
                .map_err(|e| format!("read chunk: {e}"))?;
            out.extend_from_slice(&buf);
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
        out
    } else if let Some(len) = content_length {
        let mut buf = vec![0u8; len];
        reader
            .read_exact(&mut buf)
            .map_err(|e| format!("read body: {e}"))?;
        buf
    } else {
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        buf
    };

    Ok((status, String::from_utf8_lossy(&raw).into_owned()))
}

fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Extracts the string value for `"key":"..."` from a flat/nested JSON string.
#[must_use]
pub fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(esc) = chars.next() {
                out.push(esc);
            }
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_get(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let req =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        stream.write_all(req.as_bytes()).expect("write req");
        let mut out = String::new();
        stream.read_to_string(&mut out).expect("read resp");
        out
    }

    #[test]
    fn local_server_anchors_history_html_and_preserves_subpath_relative_html() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("app")).expect("app dir");
        let raw_html =
            r#"<!doctype html><link href="./surco.css"><script src="./boot.js"></script>"#;
        fs::write(dir.path().join("index.html"), raw_html).expect("root index");
        fs::write(dir.path().join("app/index.html"), raw_html).expect("app index");
        fs::write(dir.path().join("surco.css"), "body{}").expect("css");

        // History SPA mode: deep route falls back to index.html with root-anchored assets and HTTP CSP.
        let spa = LocalServer::start(dir.path().to_path_buf()).expect("start spa");
        let deep = http_get(spa.port(), "/story/applications/interactive-form");
        assert!(deep.starts_with("HTTP/1.1 200 OK"));
        assert!(deep.contains("Content-Security-Policy:"));
        assert!(deep.contains(r#"href="/surco.css""#));
        assert!(deep.contains(r#"src="/boot.js""#));

        // Subpath Pages mode: serves unmodified relative assets, no override HTTP CSP, 404 outside prefix.
        let pages = LocalServer::start_under_prefix(dir.path().to_path_buf(), "/surco")
            .expect("start pages");
        let app_resp = http_get(pages.port(), "/surco/app/index.html");
        assert!(app_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(!app_resp.contains("Content-Security-Policy:"));
        assert!(app_resp.contains(r#"href="./surco.css""#));
        assert!(app_resp.contains(r#"src="./boot.js""#));

        let root_miss = http_get(pages.port(), "/surco.css");
        assert!(root_miss.starts_with("HTTP/1.1 404 Not Found"));

        let reqs = pages.requests();
        assert!(reqs.contains(&("/surco/app/index.html".to_string(), 200)));
        assert!(reqs.contains(&("/surco.css".to_string(), 404)));

        // Large (~1 MiB) binary transfer (mirrors `.wasm` payload) must deliver
        // every byte intact without truncating on BSD/macOS inherited O_NONBLOCK.
        let big = vec![0xA5u8; 1024 * 1024];
        fs::write(dir.path().join("big.wasm"), &big).expect("write big.wasm");
        let mut s = TcpStream::connect(("127.0.0.1", spa.port())).expect("connect");
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let req = format!(
            "GET /big.wasm HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUser-Agent: surco-test\r\nAccept: */*\r\nConnection: close\r\n\r\n",
            spa.port()
        );
        s.write_all(req.as_bytes()).expect("write big req");
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).expect("read big resp");
        assert!(raw.starts_with(b"HTTP/1.1 200 OK\r\n"));
        let sep = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("header separator");
        assert_eq!(&raw[sep + 4..], big.as_slice());
    }
}
