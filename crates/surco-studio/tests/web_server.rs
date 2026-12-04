use std::error::Error;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use surco_studio::goldens::GoldenIndex;
use surco_studio::model::ComposerConfig;
use surco_studio::server::{ServerConfig, ServerHandle, start_server};

fn goldens_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../surco-test/goldens")
}

fn spawn_test_server() -> std::io::Result<ServerHandle> {
    start_server(ServerConfig {
        port: 0,
        initial_config: ComposerConfig::default(),
        goldens: GoldenIndex::discover(Some(&goldens_path())),
    })
}

fn send_raw_http(port: u16, raw: &[u8]) -> std::io::Result<(u16, String, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(raw)?;
    stream.flush()?;

    let mut buf = Vec::new();
    stream.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, head.to_string(), body.to_string()))
}

#[test]
fn web_server_serves_studio_assets_and_api_with_ephemeral_port() -> Result<(), Box<dyn Error>> {
    let mut handle = spawn_test_server()?;
    let port = handle.port();
    assert_ne!(port, 0);

    let (status, head, body) = send_raw_http(
        port,
        format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes(),
    )?;
    assert_eq!(status, 200);
    assert!(head.contains("X-Content-Type-Options: nosniff"));
    assert!(head.contains("X-Frame-Options: DENY"));
    let csp_line = head
        .lines()
        .find(|l| l.starts_with("Content-Security-Policy:"))
        .ok_or("missing Content-Security-Policy header")?;
    assert!(csp_line.contains("default-src 'none'"), "{csp_line}");
    assert!(csp_line.contains("style-src 'self'"), "{csp_line}");
    assert!(csp_line.contains("script-src 'self'"), "{csp_line}");
    assert!(body.contains("lang=\"en\""));
    assert!(body.contains("surco studio"));
    assert!(!body.contains("http://cdn"));
    assert!(!body.contains("https://cdn"));
    assert!(!body.contains("yunta"));

    let (css_status, _, css_body) = send_raw_http(
        port,
        format!("GET /studio.css HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )?;
    assert_eq!(css_status, 200);
    assert!(css_body.contains(".term{color-scheme:dark;--s-ground:#15131a"));
    assert!(css_body.contains(".term.light{color-scheme:light;--s-ground:#fbfaf6"));
    assert!(css_body.contains("body.studio-light{color-scheme:light;--s-ground:#fbfaf6"));

    let (state_status, _, state_body) = send_raw_http(
        port,
        format!("GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )?;
    assert_eq!(state_status, 200);
    let state_json: Value = serde_json::from_str(&state_body)?;
    assert_eq!(state_json["surfaces"].as_array().map(Vec::len), Some(7));
    assert_eq!(state_json["depths"].as_array().map(Vec::len), Some(3));
    assert_eq!(state_json["presets"].as_array().map(Vec::len), Some(4));
    assert_eq!(state_json["wcag_dark_ok"].as_bool(), Some(true));
    assert_eq!(state_json["wcag_light_ok"].as_bool(), Some(true));
    assert!(!state_json["storybook"].as_array().is_none_or(Vec::is_empty));

    handle.shutdown();
    Ok(())
}

#[test]
fn web_server_render_api_escapes_xss_and_rejects_unsafe_osc8() -> Result<(), Box<dyn Error>> {
    let mut handle = spawn_test_server()?;
    let port = handle.port();

    let payload = serde_json::json!({
        "preset": "kndo-fix",
        "surface": "dark-24b",
        "depth": "dig",
        "width": 64,
        "blocks": ["headline", "problem", "card", "next"],
        "sample_text": "<script>alert(1)</script>",
        "sample_link": "javascript:alert(1)"
    })
    .to_string();

    let req = format!(
        "POST /api/render HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let (status, _, body) = send_raw_http(port, req.as_bytes())?;
    assert_eq!(status, 200);
    let out: Value = serde_json::from_str(&body)?;
    let preview_html = out["preview_html"]
        .as_str()
        .ok_or("missing preview_html string")?;
    assert!(!preview_html.contains("<script>"));
    assert!(preview_html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!preview_html.contains("javascript:alert(1)"));
    assert!(!preview_html.contains("href=\"javascript:"));
    let rust_code = out["rust_code"]
        .as_str()
        .ok_or("missing rust_code string")?;
    assert!(rust_code.contains("Doc::new()"));
    assert!(rust_code.contains(".at_depth(Depth::Dig)"));

    let md_payload = serde_json::json!({
        "preset": "kndo-fix",
        "surface": "markdown",
        "depth": "dig",
        "width": 64,
        "blocks": ["headline", "problem", "card", "next"],
        "sample_text": "<script>alert(1)</script>",
        "sample_link": "javascript:alert(1)"
    })
    .to_string();
    let md_req = format!(
        "POST /api/render HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{md_payload}",
        md_payload.len()
    );
    let (md_status, _, md_body) = send_raw_http(port, md_req.as_bytes())?;
    assert_eq!(md_status, 200);
    let md_out: Value = serde_json::from_str(&md_body)?;
    let md_plain = md_out["plain_text"]
        .as_str()
        .ok_or("missing markdown plain_text")?;
    let md_preview = md_out["preview_html"]
        .as_str()
        .ok_or("missing markdown preview_html")?;
    assert!(
        !md_plain.to_ascii_lowercase().contains("javascript:"),
        "markdown plain_text leaked javascript: {md_plain:?}"
    );
    assert!(
        !md_preview.to_ascii_lowercase().contains("javascript:"),
        "markdown preview_html leaked javascript: {md_preview:?}"
    );
    assert!(
        md_plain.contains("`<script>alert(1)</script>`"),
        "{md_plain:?}"
    );

    handle.shutdown();
    Ok(())
}

#[test]
fn web_server_goldens_api_and_security_guards_reject_traversal_and_bad_requests()
-> Result<(), Box<dyn Error>> {
    let mut handle = spawn_test_server()?;
    let port = handle.port();

    let (list_status, _, list_body) = send_raw_http(
        port,
        format!("GET /api/goldens HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )?;
    assert_eq!(list_status, 200);
    let list_json: Value = serde_json::from_str(&list_body)?;
    assert!(!list_json["items"].as_array().is_none_or(Vec::is_empty));

    let (detail_status, _, detail_body) = send_raw_http(
        port,
        format!(
            "GET /api/golden?id=problem/evolved.truecolor-dark-100.txt HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    )?;
    assert_eq!(detail_status, 200);
    let detail_json: Value = serde_json::from_str(&detail_body)?;
    assert_eq!(detail_json["status"].as_str(), Some("match"));
    assert!(
        detail_json["expected_html"]
            .as_str()
            .is_some_and(|h| h.contains("s-line-fill"))
    );

    for attack in [
        "/api/golden?id=../../Cargo.toml",
        "/api/golden?id=%2e%2e%2fCargo.toml",
        "/api/golden?id=problem%2f..%2fCargo.toml",
        "/api/golden?id=foo%00bar",
        "/%2e%2e/Cargo.toml",
        "/../Cargo.toml",
    ] {
        let (st, _, _) = send_raw_http(
            port,
            format!("GET {attack} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )?;
        assert_eq!(st, 400, "expected 400 for {attack}");
    }

    let (not_found, _, _) = send_raw_http(
        port,
        format!(
            "GET /api/golden?id=problem/does-not-exist.txt HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    )?;
    assert_eq!(not_found, 404);

    let (method_na, _, _) = send_raw_http(
        port,
        format!("DELETE / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )?;
    assert_eq!(method_na, 405);

    let (too_large, _, _) = send_raw_http(
        port,
        format!(
            "POST /api/render HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 70000\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    )?;
    assert_eq!(too_large, 413);

    // Duplicate Content-Length headers (both conflicting and identical) must be rejected with 400.
    for dup_req in [
        format!(
            "POST /api/render HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 10\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        ),
        format!(
            "POST /api/render HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: 2\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        ),
    ] {
        let (dup_status, _, dup_body) = send_raw_http(port, dup_req.as_bytes())?;
        assert_eq!(dup_status, 400);
        assert!(dup_body.contains("duplicate Content-Length"), "{dup_body}");
    }

    // An unbounded single line (>16 KiB without newline) must be bounded and rejected with 431.
    let huge_header = "X-Huge: ".to_string() + &"a".repeat(20_000);
    let (huge_status, _, huge_body) = send_raw_http(
        port,
        format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{huge_header}\r\n\r\n").as_bytes(),
    )?;
    assert_eq!(huge_status, 431);
    assert!(huge_body.contains("headers too large"), "{huge_body}");

    handle.shutdown();
    Ok(())
}
