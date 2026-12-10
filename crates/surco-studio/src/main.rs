//! `surco` CLI binary: interactive terminal studio and static catalog exporter.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use surco_catalog::catalog;
use surco_cli::{ColorWhen, Terminal, TerminalEnv, clap_styles};
use surco_core::components::{Cell, Column, Headline, Holds, Problem, Row, Table};
use surco_core::{Doc, Leaving, Mark, NoopPerformer};
use surco_studio::{StudioApp, export_static, export_summary_doc};
use surco_tui::{Config, run};

#[derive(Debug, Parser)]
#[command(
    name = "surco",
    version,
    about = "Interactive Surco design-system catalog and static site exporter"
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
    /// Export the catalog as standalone static HTML pages into `<dir>`.
    Export {
        /// Destination directory.
        dir: PathBuf,
    },
    /// Print every catalog story as a terminal table.
    List,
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
                    .with(surco_core::components::Prose::new(format!(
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
    }
}
