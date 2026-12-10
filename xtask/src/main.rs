//! Workspace automation and invariant checks for Surco.
//!
//! Subcommands:
//! - `quick`: fast diff-aware test + clippy + static checks (never runs `cargo clean`)
//! - `ci`: full local lint, static guards, docs, and test suite
//! - `deps [--check]`: enforces crate dependency DAG and ownership rules
//! - `words [--check]`: enforces domain neutrality and centralized wording
//! - `pure-core [--check]`: forbids IO/env/clock/process imports in pure crates
//! - `one-device [--check]`: confines raw terminal escapes to `surco-tty` and `unsafe` to `surco-web`'s WASM entry
//! - `catalog [--check]`: verifies story and golden completeness
//! - `palette`: solves minimum lightness adjustments for WCAG AA contrast floors
//! - `web [--check] [--out <dir>]`: builds and audits the Studio WebAssembly bundle
//! - `release <version> [--dry-run]`: validates green `main`, bumps version, updates `CHANGELOG.md`, and opens a release PR
//! - `bench [--check]`: runs performance budget checks

#![deny(unsafe_code)]

mod checks;
mod palette;
mod release;
mod web;

use std::env;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map_or_else(|| manifest_dir.clone(), PathBuf::from)
}

fn run_cmd(program: &str, args: &[&str], env_remove: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(workspace_root());
    for key in env_remove {
        cmd.env_remove(key);
    }
    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch `{program} {}`: {e}", args.join(" ")))?;
    if !status.success() {
        return Err(format!(
            "`{program} {}` exited with {status}",
            args.join(" ")
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = workspace_root();
    let cmd = args.first().map(String::as_str).unwrap_or("help");

    let res = match cmd {
        "deps" => checks::check_deps(&root),
        "words" => checks::check_words(&root),
        "pure-core" => checks::check_pure_core(&root),
        "one-device" => checks::check_one_device(&root),
        "catalog" => checks::check_catalog(&root),
        "palette" => {
            palette::print_solution();
            Ok(())
        }
        "quick" => run_quick(&root),
        "ci" => run_ci(&root),
        "bench" => run_bench(&root),
        "web" => {
            let check = args.iter().any(|a| a == "--check");
            let out_dir = args
                .windows(2)
                .find(|w| w[0] == "--out")
                .map_or_else(|| root.join("target/surco-web"), |w| PathBuf::from(&w[1]));
            web::run_web(&root, &out_dir, check)
        }
        "release" => {
            let dry_run = args.iter().any(|a| a == "--dry-run");
            let Some(version) = args.iter().skip(1).find(|a| !a.starts_with('-')) else {
                return ExitCode::FAILURE;
            };
            release::run_release(&root, version, dry_run)
        }
        _ => {
            eprintln!(
                "Usage: cargo xtask <quick|ci|web|release|deps|words|pure-core|one-device|catalog|palette|bench> [--check]"
            );
            Ok(())
        }
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask {cmd} failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run_quick(root: &std::path::Path) -> Result<(), String> {
    checks::check_deps(root)?;
    checks::check_pure_core(root)?;
    checks::check_one_device(root)?;
    checks::check_words(root)?;
    run_cmd(
        "cargo",
        &["clippy", "--all-targets", "--", "-D", "warnings"],
        &[],
    )?;
    if Command::new("cargo-nextest")
        .arg("--version")
        .output()
        .is_ok()
    {
        run_cmd("cargo", &["nextest", "run"], &["SURCO_BLESS"])?;
    } else {
        run_cmd("cargo", &["test"], &["SURCO_BLESS"])?;
    }
    Ok(())
}

fn run_ci(root: &std::path::Path) -> Result<(), String> {
    run_cmd("cargo", &["fmt", "--all", "--", "--check"], &[])?;
    checks::check_deps(root)?;
    checks::check_pure_core(root)?;
    checks::check_one_device(root)?;
    checks::check_words(root)?;
    checks::check_catalog(root)?;
    run_cmd(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &[],
    )?;
    let mut doc = Command::new("cargo");
    doc.args(["doc", "--workspace", "--no-deps"])
        .env("RUSTDOCFLAGS", "-D warnings")
        .current_dir(root);
    let doc_status = doc
        .status()
        .map_err(|e| format!("failed to run cargo doc: {e}"))?;
    if !doc_status.success() {
        return Err(format!("cargo doc exited with {doc_status}"));
    }
    run_cmd("cargo", &["test", "--workspace"], &["SURCO_BLESS"])?;
    Ok(())
}

fn run_bench(_root: &std::path::Path) -> Result<(), String> {
    run_cmd(
        "cargo",
        &[
            "test",
            "--release",
            "-p",
            "surco-test",
            "--test",
            "budgets",
            "--",
            "--nocapture",
        ],
        &["SURCO_BLESS"],
    )
}
