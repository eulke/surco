//! Pure-Rust loopback HTTP static-site verifier (`site_check`).
//!
//! Mounts an exported static site directory on an ephemeral `127.0.0.1` port at
//! **both** `/` and `/surco/`, crawls every relative `href`/`src` asset, and
//! enforces HTTP `200`, zero external resource URLs, valid CSP3 `<meta>`, exact
//! inline `<script>` SHA-256 hash matches, zero `data:` / `file://` leaks, and
//! unique inline SVG `<defs>` IDs across every page.

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use surco_html::script_hash;

const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;

/// Verification metrics returned by [`verify_static_site`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteReport {
    /// Number of unique HTML pages verified per mount prefix.
    pub html_pages: usize,
    /// Total unique assets (HTML, CSS, JSON, TS, etc.) crawled per mount prefix.
    pub assets_checked: usize,
    /// Total inline `<script>` tags verified against their CSP SHA-256 hashes.
    pub scripts_verified: usize,
}

/// Verifies an exported static site at `dir` by serving it on a pure-Rust
/// loopback HTTP server mounted at both `/` and `/surco/`.
pub fn verify_static_site(dir: &Path) -> Result<SiteReport, String> {
    if !dir.join("index.html").is_file() {
        return Err(format!(
            "missing index.html in exported site {}",
            dir.display()
        ));
    }

    let root_report = crawl_mounted(dir, "")?;
    let subpath_report = crawl_mounted(dir, "/surco")?;
    if root_report != subpath_report {
        return Err(format!(
            "root mount report {root_report:?} differed from /surco/ subpath report {subpath_report:?}"
        ));
    }
    Ok(root_report)
}

fn crawl_mounted(dir: &Path, mount_prefix: &str) -> Result<SiteReport, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("bind loopback listener: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("read listener local_addr: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set listener nonblocking: {e}"))?;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_srv = Arc::clone(&stop);
    let root = dir.to_path_buf();
    let prefix = mount_prefix.to_string();

    let server = thread::spawn(move || {
        while !stop_srv.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => handle_request(stream, &root, &prefix),
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    let result = crawl_http(addr, mount_prefix);

    stop.store(true, Ordering::SeqCst);
    // Wake accept loop promptly.
    let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(200));
    let _ = server.join();

    result
}

fn crawl_http(addr: SocketAddr, mount_prefix: &str) -> Result<SiteReport, String> {
    let start = format!("{mount_prefix}/index.html");
    let mut queue = VecDeque::new();
    let mut visited = BTreeSet::new();
    queue.push_back(start.clone());
    visited.insert(start);

    let mut html_pages = 0usize;
    let mut scripts_verified = 0usize;

    while let Some(path) = queue.pop_front() {
        let (status, body) = http_get(addr, &path)?;
        if status != 200 {
            return Err(format!("GET {path} returned HTTP {status} (expected 200)"));
        }
        if body.is_empty() {
            return Err(format!("GET {path} returned empty body"));
        }

        if path.ends_with(".css") {
            let css = String::from_utf8(body)
                .map_err(|e| format!("GET {path} was not valid UTF-8: {e}"))?;
            check_css_safety(&path, &css)?;
        } else if path.ends_with(".html") {
            html_pages += 1;
            let html = String::from_utf8(body)
                .map_err(|e| format!("GET {path} was not valid UTF-8: {e}"))?;
            scripts_verified += audit_html_page(&path, &html)?;
            for rel in extract_relative_links(&path, &html)? {
                let resolved = resolve_relative(&path, &rel, mount_prefix)?;
                if visited.insert(resolved.clone()) {
                    queue.push_back(resolved);
                }
            }
        }
    }

    Ok(SiteReport {
        html_pages,
        assets_checked: visited.len(),
        scripts_verified,
    })
}

fn check_css_safety(path: &str, css: &str) -> Result<(), String> {
    let lower = css.to_ascii_lowercase();
    if lower.contains("@import") {
        return Err(format!("{path}: CSS contains forbidden @import"));
    }
    if lower.contains("url(http://")
        || lower.contains("url(\"http://")
        || lower.contains("url('http://")
        || lower.contains("url(https://")
        || lower.contains("url(\"https://")
        || lower.contains("url('https://")
        || lower.contains("url(data:")
        || lower.contains("url(\"data:")
        || lower.contains("url('data:")
    {
        return Err(format!("{path}: CSS references external or data: URL"));
    }
    Ok(())
}

fn audit_html_page(path: &str, html: &str) -> Result<usize, String> {
    let lower = html.to_ascii_lowercase();
    let csp = extract_csp_meta(html).ok_or_else(|| {
        format!("{path}: missing CSP3 <meta http-equiv=\"Content-Security-Policy\">")
    })?;

    for required in [
        "default-src 'none'",
        "style-src 'self' 'unsafe-inline'",
        "base-uri 'none'",
        "form-action 'none'",
    ] {
        if !csp.contains(required) {
            return Err(format!("{path}: CSP meta missing `{required}`: {csp:?}"));
        }
    }
    if csp.contains("frame-ancestors") {
        return Err(format!("{path}: CSP <meta> must omit frame-ancestors"));
    }
    if lower.contains("href=\"data:")
        || lower.contains("src=\"data:")
        || lower.contains("url(data:")
        || lower.contains("url(\"data:")
        || lower.contains("url('data:")
    {
        return Err(format!("{path}: HTML contains forbidden data: URI"));
    }
    if lower.contains("href=\"file://") {
        return Err(format!("{path}: HTML leaked file:// href"));
    }

    // Verify unique inline SVG `<defs>` IDs across the entire HTML document.
    let mut seen_ids = BTreeSet::new();
    let mut cursor = html;
    while let Some(pos) = cursor.find("id=\"s-svg-") {
        let rest = &cursor[pos + 4..];
        let Some(end) = rest.find('"') else {
            break;
        };
        let id = &rest[..end];
        if !seen_ids.insert(id.to_string()) {
            return Err(format!("{path}: duplicate inline SVG id `{id}`"));
        }
        cursor = &rest[end + 1..];
    }

    // Verify every inline `<script>...</script>` block matches its exact CSP SHA-256 hash
    // inside the `script-src` directive (never `'unsafe-inline'` or `'unsafe-eval'`),
    // and reject any external `<script src=...>`.
    let scripts = extract_inline_scripts(path, html)?;
    let script_src_tokens: Vec<&str> = csp
        .split(';')
        .map(str::trim)
        .find_map(|dir| {
            dir.strip_prefix("script-src")
                .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
                .map(|rest| rest.split_whitespace().collect())
        })
        .unwrap_or_default();
    if script_src_tokens.contains(&"'unsafe-inline'")
        || script_src_tokens.contains(&"'unsafe-eval'")
    {
        return Err(format!(
            "{path}: CSP script-src must never allow unsafe-inline or unsafe-eval: {csp:?}"
        ));
    }
    if scripts.is_empty() && !script_src_tokens.is_empty() {
        return Err(format!(
            "{path}: CSP permits script-src even though page has zero inline scripts"
        ));
    }
    for script in &scripts {
        let token = script_hash(script);
        if !script_src_tokens.iter().any(|t| *t == token) {
            return Err(format!(
                "{path}: inline <script> hash {token} missing from CSP script-src: {csp:?}"
            ));
        }
    }

    Ok(scripts.len())
}

fn extract_csp_meta(html: &str) -> Option<&str> {
    let marker = "http-equiv=\"Content-Security-Policy\"";
    let pos = html.find(marker)?;
    let after = &html[pos + marker.len()..];
    let tag_end = after.find('>')?;
    let tag_rest = &after[..tag_end];
    let content_key = "content=\"";
    let cpos = tag_rest.find(content_key)?;
    let val_start = cpos + content_key.len();
    let val_end = tag_rest[val_start..].find('"')?;
    Some(&tag_rest[val_start..val_start + val_end])
}

fn extract_inline_scripts<'a>(path: &str, html: &'a str) -> Result<Vec<&'a str>, String> {
    let mut scripts = Vec::new();
    let mut cursor = html;
    while let Some(pos) = cursor.find("<script") {
        let after = &cursor[pos..];
        let Some(open_end) = after.find('>') else {
            return Err(format!("{path}: unclosed <script> tag"));
        };
        let open_tag = &after[..=open_end];
        if open_tag.to_ascii_lowercase().contains("src=") {
            return Err(format!(
                "{path}: external script tag is forbidden: {open_tag}"
            ));
        }
        let body_start = &after[open_end + 1..];
        let Some(close_pos) = body_start.find("</script>") else {
            return Err(format!("{path}: missing </script> closing tag"));
        };
        scripts.push(&body_start[..close_pos]);
        cursor = &body_start[close_pos + "</script>".len()..];
    }
    Ok(scripts)
}

fn extract_relative_links(path: &str, html: &str) -> Result<Vec<String>, String> {
    let mut rels = Vec::new();
    let mut cursor = html;
    while let Some(lt) = cursor.find('<') {
        let rest = &cursor[lt + 1..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag = &rest[..gt];
        cursor = &rest[gt + 1..];

        let tag_name = tag
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_resource_tag = matches!(
            tag_name.as_str(),
            "link" | "script" | "img" | "source" | "iframe" | "embed" | "object"
        );
        let is_anchor = tag_name == "a";
        if !is_resource_tag && !is_anchor {
            continue;
        }

        for attr in ["href", "src"] {
            if let Some(val) = extract_attr(tag, attr) {
                let trimmed = val.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let lower = trimmed.to_ascii_lowercase();
                if lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("//")
                {
                    if is_resource_tag {
                        return Err(format!(
                            "{path}: external resource URL forbidden in <{tag_name} {attr}=\"{trimmed}\">"
                        ));
                    }
                    // Anchor links to external docs must carry rel="noopener noreferrer".
                    if !tag.to_ascii_lowercase().contains("noopener") {
                        return Err(format!(
                            "{path}: external anchor <a href=\"{trimmed}\"> missing rel=\"noopener noreferrer\""
                        ));
                    }
                    continue;
                }
                if lower.starts_with("mailto:") {
                    continue;
                }
                if trimmed.starts_with('/') {
                    return Err(format!(
                        "{path}: root-absolute path `{trimmed}` breaks subpath (/surco/) hosting"
                    ));
                }
                if trimmed.contains("..") {
                    return Err(format!(
                        "{path}: parent traversal `..` forbidden in relative link `{trimmed}`"
                    ));
                }
                rels.push(trimmed.to_string());
            }
        }
    }
    Ok(rels)
}

fn extract_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let mut search = tag;
    while let Some(pos) = search.find(&needle) {
        let boundary_ok = pos == 0 || search.as_bytes()[pos - 1].is_ascii_whitespace();
        let val_start = pos + needle.len();
        if boundary_ok {
            let end = search[val_start..].find('"')?;
            return Some(&search[val_start..val_start + end]);
        }
        search = &search[val_start..];
    }
    None
}

fn resolve_relative(current_path: &str, rel: &str, mount_prefix: &str) -> Result<String, String> {
    let clean_rel = rel
        .split(['#', '?'])
        .next()
        .unwrap_or(rel)
        .trim_start_matches("./");
    let dir = match current_path.rsplit_once('/') {
        Some((parent, _)) => parent,
        None => mount_prefix,
    };
    let resolved = if dir.is_empty() {
        format!("/{clean_rel}")
    } else {
        format!("{dir}/{clean_rel}")
    };
    if !mount_prefix.is_empty() && !resolved.starts_with(&format!("{mount_prefix}/")) {
        return Err(format!(
            "resolved path `{resolved}` escaped mount prefix `{mount_prefix}`"
        ));
    }
    Ok(resolved)
}

fn http_get(addr: SocketAddr, path: &str) -> Result<(u16, Vec<u8>), String> {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("write GET {path}: {e}"))?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("read response {path}: {e}"))?;

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("malformed HTTP response for {path}"))?;
    let head = std::str::from_utf8(&raw[..split])
        .map_err(|e| format!("invalid UTF-8 headers for {path}: {e}"))?;
    let status_line = head
        .lines()
        .next()
        .ok_or_else(|| format!("empty HTTP status line for {path}"))?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| format!("unparseable HTTP status line `{status_line}`"))?;
    Ok((status, raw[split + 4..].to_vec()))
}

fn handle_request(mut stream: TcpStream, root: &Path, mount_prefix: &str) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let Some(raw_path) = read_request_path(&mut stream) else {
        return;
    };
    let clean = raw_path.split(['?', '#']).next().unwrap_or("/");
    let stripped = if mount_prefix.is_empty() {
        clean.strip_prefix('/').unwrap_or(clean)
    } else if let Some(rest) = clean.strip_prefix(mount_prefix) {
        if rest.is_empty() || rest == "/" {
            "index.html"
        } else if let Some(sub) = rest.strip_prefix('/') {
            sub
        } else {
            write_response(&mut stream, 404, "text/plain", &[]);
            return;
        }
    } else {
        write_response(&mut stream, 404, "text/plain", &[]);
        return;
    };

    if stripped.contains("..") {
        write_response(&mut stream, 403, "text/plain", &[]);
        return;
    }

    let rel = if stripped.is_empty() {
        "index.html"
    } else {
        stripped
    };
    let target: PathBuf = root.join(rel);
    let Ok(body) = fs::read(&target) else {
        write_response(&mut stream, 404, "text/plain", &[]);
        return;
    };
    let mime = match target.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("ts" | "js") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    };
    write_response(&mut stream, 200, mime, &body);
}

fn read_request_path(stream: &mut TcpStream) -> Option<String> {
    let mut reader = BufReader::new(stream).take(MAX_HTTP_HEADER_BYTES as u64);
    let mut line = Vec::new();
    let n = reader.read_until(b'\n', &mut line).ok()?;
    if n == 0 || !line.ends_with(b"\n") {
        return None;
    }
    let req_line = std::str::from_utf8(&line).ok()?;
    let path = req_line.split_whitespace().nth(1)?.to_string();
    let mut hdr = Vec::new();
    loop {
        hdr.clear();
        let m = reader.read_until(b'\n', &mut hdr).ok()?;
        if m == 0 || !hdr.ends_with(b"\n") {
            return None;
        }
        if hdr == b"\r\n" || hdr == b"\n" {
            return Some(path);
        }
    }
}

fn write_response(stream: &mut TcpStream, status: u16, mime: &str, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        _ => "Not Found",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_html::static_page_csp_meta;

    #[test]
    fn site_verifier_passes_valid_site_and_rejects_broken_link_bad_hash_and_root_abs_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let js = "console.log('ok');";
        let csp = static_page_csp_meta(Some(js));
        fs::write(dir.path().join("surco.css"), "body { color: inherit; }").expect("css");
        fs::write(
            dir.path().join("index.html"),
            format!(
                "<!DOCTYPE html><html><head><meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\"><link rel=\"stylesheet\" href=\"./surco.css\"></head><body><script>{js}</script></body></html>"
            ),
        )
        .expect("index");

        let report = verify_static_site(dir.path()).expect("valid site passes both / and /surco/");
        assert_eq!(report.html_pages, 1);
        assert_eq!(report.assets_checked, 2);
        assert_eq!(report.scripts_verified, 1);

        // Mutate script without updating CSP hash -> must fail.
        fs::write(
            dir.path().join("index.html"),
            format!(
                "<!DOCTYPE html><html><head><meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\"><link rel=\"stylesheet\" href=\"./surco.css\"></head><body><script>tampered();</script></body></html>"
            ),
        )
        .expect("tampered index");
        let err = verify_static_site(dir.path()).unwrap_err();
        assert!(err.contains("sha256-"), "{err}");

        // Root-absolute stylesheet path `/surco.css` breaks subpath hosting -> must fail.
        let no_js_csp = static_page_csp_meta(None);
        fs::write(
            dir.path().join("index.html"),
            format!(
                "<!DOCTYPE html><html><head><meta http-equiv=\"Content-Security-Policy\" content=\"{no_js_csp}\"><link rel=\"stylesheet\" href=\"/surco.css\"></head><body></body></html>"
            ),
        )
        .expect("root-abs index");
        let err = verify_static_site(dir.path()).unwrap_err();
        assert!(err.contains("root-absolute"), "{err}");
    }
}
