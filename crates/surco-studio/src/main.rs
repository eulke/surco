//! Entry point for the `surco` CLI binary.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use clap::Parser;

use surco_studio::cli::{Cli, Command, StudioArgs};
use surco_studio::export::write_bundle;
use surco_studio::goldens::GoldenIndex;
use surco_studio::model::ComposerConfig;
use surco_studio::server::{ServerConfig, open_browser, start_server};
use surco_studio::tui::run_tui;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Studio(args) => match run_studio(args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                let _ = writeln!(io::stderr(), "surco studio error: {err}");
                ExitCode::FAILURE
            }
        },
    }
}

fn run_studio(args: StudioArgs) -> Result<(), String> {
    let config = ComposerConfig::from_parts(args.preset, args.surface, args.depth, args.width);
    let goldens = GoldenIndex::discover(args.goldens_dir.as_deref());

    if let Some(export_dir) = args.export {
        let summary = write_bundle(&export_dir, &config, &goldens).map_err(|e| e.to_string())?;
        println!(
            "Exported Surco Studio bundle to {} ({} storybook entries, {} golden fixtures)",
            summary.index_path.display(),
            summary.storybook_count,
            summary.golden_count
        );
        return Ok(());
    }

    if args.web {
        let port = args.port.unwrap_or(3737);
        let mut handle = start_server(ServerConfig {
            port,
            initial_config: config,
            goldens,
        })
        .map_err(|e| format!("failed to start web server: {e}"))?;

        let url = handle.url();
        println!("surco studio listening on {url}");
        if !args.no_open {
            open_browser(&url);
        }

        let interrupted = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&interrupted);
        let stdin_wait = std::thread::spawn(move || {
            let mut line = String::new();
            if let Ok(n) = io::stdin().read_line(&mut line)
                && n > 0
            {
                stop_flag.store(true, Ordering::SeqCst);
            }
        });

        while !interrupted.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        drop(stdin_wait);
        handle.shutdown();
        return Ok(());
    }

    run_tui(config, goldens).map_err(|e| e.to_string())?;
    Ok(())
}
