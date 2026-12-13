//! `surco` CLI binary: design token exporter and WCAG auditor, interactive
//! terminal studio, browser loopback server, native desktop launcher, and
//! static catalog exporter.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitCode};
use std::thread;
use std::time::Duration;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use surco_catalog::catalog;
use surco_cli::{ColorWhen, Terminal, TerminalEnv, clap_styles};
use surco_core::components::{Cell, Column, Headline, Holds, Problem, Prose, Row, Table};
use surco_core::{Doc, Leaving, Mark, NoopPerformer};
use surco_studio::{
    DriftKind, StudioApp, TokenFormat, audit_builtin_themes, check_token_files, export_static,
    export_summary_doc, write_token_files,
};
use surco_tui::{Config, run};
use surco_web::csp::WEB_APP_CSP_HEADER;

#[derive(Debug, Parser)]
#[command(
    name = "surco",
    version,
    about = "Surco design-system token exporter, WCAG auditor, catalog, and static site exporter"
)]
struct Cli {
    /// When to emit ANSI color (`auto`, `always`, `never`).
    #[arg(long, value_enum, default_value_t = ColorWhen::Auto, global = true)]
    color: ColorWhen,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Export the catalog as standalone static HTML pages (and browser app if built) into `<dir>`.
    Export {
        /// Destination directory.
        dir: PathBuf,
    },
    /// Serve the interactive browser catalog bundle on loopback (`127.0.0.1`).
    Web {
        /// Directory containing the built browser bundle (default: `target/surco-web`).
        #[arg(long, default_value = "target/surco-web")]
        dir: PathBuf,
        /// Loopback port (`0` picks an available ephemeral port).
        #[arg(long, default_value_t = 4173)]
        port: u16,
    },
    /// Launch the native GPUI desktop studio window.
    Desktop,
    /// Print every catalog story as a terminal table.
    List,
    /// Export design tokens or verify WCAG contrast invariants.
    Tokens {
        #[command(subcommand)]
        command: TokensCommand,
    },
}

#[derive(Debug, Subcommand)]
enum TokensCommand {
    /// Export perceptual design tokens as CSS, W3C DTCG JSON, and/or TypeScript.
    Export {
        /// Output format (`css`, `json`, `ts`, or `all`).
        #[arg(long, value_enum)]
        format: TokenFormat,
        /// Destination directory.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Include a Tailwind CSS v4 `@theme inline` block in `surco.css`.
        #[arg(long, default_value_t = false)]
        tailwind: bool,
        /// Check existing files byte-for-byte without writing to disk.
        #[arg(long, default_value_t = false)]
        check: bool,
    },
    /// Verify all WCAG contrast, lightness-separation, and distinctness invariants.
    Check,
}

fn main() -> ExitCode {
    let env = TerminalEnv::detect();
    let help_paint = env.paint(env.is_stdout_tty(), ColorWhen::Auto);
    let matches = Cli::command().styles(clap_styles(help_paint)).get_matches();
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(err) => err.exit(),
    };

    let paint = env.paint(env.is_stdout_tty(), cli.color);
    let term = Terminal::new(env.cells(None), paint);

    match cli.command {
        None => {
            let config = Config::new(env.glyphs(), paint, env.motion());
            match run(StudioApp::new(), NoopPerformer, config) {
                Ok(Leaving::Done) => ExitCode::SUCCESS,
                Ok(Leaving::Interrupted) => ExitCode::from(130),
                Err(err) => {
                    let doc = Doc::new().with(Problem::error(err.to_string(), None));
                    eprint!("{}", term.draw(&doc));
                    ExitCode::FAILURE
                }
            }
        }
        Some(Command::Export { dir }) => match export_static(&dir) {
            Ok(summary) => {
                let doc = Doc::new()
                    .with(Headline::done("export").edge(format!("{} files", summary.pages_written)))
                    .with(Prose::new(format!(
                        "Wrote static catalog to {}",
                        summary.out_dir.display()
                    )));
                let _ = export_summary_doc(&summary);
                print!("{}", term.draw(&doc));
                ExitCode::SUCCESS
            }
            Err(err) => {
                let doc = Doc::new().with(Problem::error(err.to_string(), None));
                eprint!("{}", term.draw(&doc));
                ExitCode::FAILURE
            }
        },
        Some(Command::Web { dir, port }) => serve_web(&dir, port, &term),
        Some(Command::Desktop) => launch_desktop(&term),
        Some(Command::List) => {
            let mut table = Table::new(vec![
                Column::new("ID", Holds::Words),
                Column::new("Family", Holds::Words),
                Column::new("Title", Holds::Words),
            ]);
            for story in catalog() {
                table.rows.push(Row::new(vec![
                    Cell::plain(story.id),
                    Cell::plain(story.family.label()),
                    Cell::plain(story.title),
                ]));
            }
            let doc = Doc::new()
                .with(Headline::new(Mark::Done, "surco catalog", "stories"))
                .with(table);
            print!("{}", term.draw(&doc));
            ExitCode::SUCCESS
        }
        Some(Command::Tokens { command }) => run_tokens_command(command, &term),
    }
}

fn run_tokens_command(command: TokensCommand, term: &Terminal) -> ExitCode {
    match command {
        TokensCommand::Export {
            format,
            out,
            tailwind,
            check,
        } => {
            if check {
                let drifts = check_token_files(&out, format, tailwind);
                if drifts.is_empty() {
                    let doc = Doc::new()
                        .with(Headline::done("tokens export").edge("up to date"))
                        .with(Prose::new(format!(
                            "Token exports in {} match generated output byte-for-byte.",
                            out.display()
                        )));
                    print!("{}", term.draw(&doc));
                    return ExitCode::SUCCESS;
                }
                for drift in &drifts {
                    match &drift.kind {
                        DriftKind::Missing => {
                            eprintln!("missing: {}", drift.path.display());
                        }
                        DriftKind::Mismatch => {
                            eprintln!("drift: {}", drift.path.display());
                        }
                        DriftKind::ReadError(reason) => {
                            eprintln!("error reading {}: {reason}", drift.path.display());
                        }
                    }
                }
                return ExitCode::FAILURE;
            }

            match write_token_files(&out, format, tailwind) {
                Ok(outcome) => {
                    let count = outcome.files_written.len();
                    let unit = if count == 1 { "file" } else { "files" };
                    let doc = Doc::new()
                        .with(Headline::done("tokens export").edge(format!("{count} {unit}")))
                        .with(Prose::new(format!(
                            "Wrote token exports to {}",
                            out.display()
                        )));
                    print!("{}", term.draw(&doc));
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    let doc = Doc::new().with(Problem::error(err.to_string(), None));
                    eprint!("{}", term.draw(&doc));
                    ExitCode::FAILURE
                }
            }
        }
        TokensCommand::Check => {
            let rows = audit_builtin_themes();
            let mut table = Table::new(vec![
                Column::new("Preset", Holds::Words),
                Column::new("Primary", Holds::Figure),
                Column::new("Body", Holds::Figure),
                Column::new("Muted", Holds::Figure),
                Column::new("Viz", Holds::Figure),
                Column::new("Focus", Holds::Figure),
                Column::new("Sel dL", Holds::Figure),
                Column::new("OK", Holds::Words),
            ]);
            let mut failed = Vec::new();
            for row in &rows {
                let status = if row.violations.is_empty() {
                    "pass"
                } else {
                    failed.push(row);
                    "fail"
                };
                table.rows.push(Row::new(vec![
                    Cell::plain(row.name),
                    Cell::plain(format!("{:.2}:1", row.primary_min)),
                    Cell::plain(format!("{:.2}:1", row.body_min)),
                    Cell::plain(format!("{:.2}:1", row.muted_min)),
                    Cell::plain(format!("{:.2}:1", row.dataviz_min)),
                    Cell::plain(format!("{:.2}:1", row.focus_min)),
                    Cell::plain(format!("{:.4}", row.selection_dl_min)),
                    Cell::plain(status),
                ]));
            }
            let mark = if failed.is_empty() {
                Mark::Done
            } else {
                Mark::Failed
            };
            let doc = Doc::new()
                .with(Headline::new(mark, "surco tokens", "WCAG audit"))
                .with(table);
            print!("{}", term.draw(&doc));
            if failed.is_empty() {
                ExitCode::SUCCESS
            } else {
                for row in failed {
                    for violation in &row.violations {
                        eprintln!("{}: {violation}", row.name);
                    }
                }
                ExitCode::FAILURE
            }
        }
    }
}

fn serve_web(dir: &Path, port: u16, term: &Terminal) -> ExitCode {
    if !dir.join("index.html").is_file() {
        let doc = Doc::new()
            .with(Problem::error(
                format!("missing browser bundle at {}", dir.display()),
                None,
            ))
            .with(Prose::new(
                "Run `cargo xtask web` first to build the Studio browser module.",
            ));
        eprint!("{}", term.draw(&doc));
        return ExitCode::FAILURE;
    }
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(err) => {
            let doc = Doc::new().with(Problem::error(err.to_string(), None));
            eprint!("{}", term.draw(&doc));
            return ExitCode::FAILURE;
        }
    };
    let bound_port = listener.local_addr().map_or(port, |a| a.port());
    let doc = Doc::new()
        .with(Headline::done("surco web").edge(format!("http://127.0.0.1:{bound_port}/")))
        .with(Prose::new(format!(
            "Serving browser Studio from {} on loopback (Ctrl+C to stop).",
            dir.display()
        )));
    print!("{}", term.draw(&doc));

    for stream in listener.incoming().flatten() {
        let root = dir.to_path_buf();
        let _ = thread::spawn(move || handle_http(stream, &root));
    }
    ExitCode::SUCCESS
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
    let _ = stream.shutdown(Shutdown::Write);
}

fn handle_http(mut stream: TcpStream, root: &Path) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let Some(raw) = read_http_request_path(&mut stream) else {
        return;
    };
    let clean = raw.split('?').next().unwrap_or("/");
    let rel = clean.trim_start_matches('/');
    if rel.contains("..") {
        write_http_response(
            &mut stream,
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            &[],
        );
        return;
    }
    let mut target = if rel.is_empty() {
        root.join("index.html")
    } else {
        root.join(rel)
    };
    if !target.is_file() && !rel.contains('.') {
        target = root.join("index.html");
    }
    let Ok(mut body) = fs::read(&target) else {
        write_http_response(
            &mut stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            &[],
        );
        return;
    };
    // Root-mounted History SPA servers serve `index.html` at arbitrary route
    // depths (e.g. `/story/foo`), so anchor relative `./surco.css` and `./boot.js`
    // to `/` while leaving the on-disk bundle relative for subpath exports.
    if target.extension().and_then(|e| e.to_str()) == Some("html")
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
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nContent-Security-Policy: {WEB_APP_CSP_HEADER}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    write_http_response(&mut stream, &header, &body);
}

fn launch_desktop(term: &Terminal) -> ExitCode {
    if let Ok(exe) = std::env::current_exe()
        && let Some(sibling) = exe.parent().map(|p| p.join("surco-desktop-studio"))
        && sibling.is_file()
    {
        return run_child(ProcessCommand::new(sibling), term);
    }
    let manifest = PathBuf::from("crates/surco-desktop/Cargo.toml");
    if manifest.is_file() {
        let mut cmd = ProcessCommand::new("cargo");
        cmd.args([
            "run",
            "--manifest-path",
            "crates/surco-desktop/Cargo.toml",
            "--bin",
            "surco-desktop-studio",
        ]);
        return run_child(cmd, term);
    }
    let doc = Doc::new()
        .with(Problem::error("surco-desktop-studio binary not found", None))
        .with(Prose::new(
            "Build it with `cargo run --manifest-path crates/surco-desktop/Cargo.toml --bin surco-desktop-studio`.",
        ));
    eprint!("{}", term.draw(&doc));
    ExitCode::FAILURE
}

fn run_child(mut cmd: ProcessCommand, term: &Terminal) -> ExitCode {
    match cmd.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(err) => {
            let doc = Doc::new().with(Problem::error(err.to_string(), None));
            eprint!("{}", term.draw(&doc));
            ExitCode::FAILURE
        }
    }
}
