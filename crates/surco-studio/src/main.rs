//! `surco` CLI binary: design token exporter and WCAG auditor, portable
//! document specimen inspector, and zero-WASM static HTML5 + SVG site exporter.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use surco_catalog::{catalog, find};
use surco_cli::{ColorDepth, ColorWhen, GlyphSet, Terminal, TerminalEnv, clap_styles};
use surco_core::doc::{Block, ColumnAlign, ColumnWidth, Document, TableColumn, TableRow};
use surco_core::icon::IconKind;
use surco_core::text::RichText;
use surco_studio::{
    DriftKind, TokenFormat, audit_builtin_themes, check_token_files, export_static,
    export_summary_doc, write_token_files,
};
use surco_tokens::Tone;

#[derive(Debug, Parser)]
#[command(
    name = "surco",
    version,
    arg_required_else_help = true,
    about = "Surco perceptual design token exporter, WCAG auditor, specimen inspector, and static site generator"
)]
struct Cli {
    /// When to emit ANSI color (`auto`, `always`, `never`).
    #[arg(long, value_enum, default_value_t = ColorWhen::Auto, global = true)]
    color: ColorWhen,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ShowFormat {
    /// Styled terminal output (honors `--color` and detected terminal width).
    Ansi,
    /// Escape-free plain ASCII text.
    Ascii,
    /// GitHub-Flavored Markdown.
    Markdown,
    /// Standalone static HTML5 + inline SVG document.
    Html,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Export the static HTML5 + inline SVG design system showcase into `<dir>`.
    Export {
        /// Destination directory.
        dir: PathBuf,
    },
    /// Print every catalog specimen as a terminal table.
    List,
    /// Render a single catalog specimen to stdout.
    Show {
        /// Specimen identifier (e.g. `documents/receipt`).
        id: String,
        /// Output format (`ansi`, `ascii`, `markdown`, or `html`).
        #[arg(long, value_enum, default_value_t = ShowFormat::Ansi)]
        format: ShowFormat,
        /// Override column width for terminal formats (unclamped).
        #[arg(long)]
        width: Option<u16>,
    },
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
    /// Verify all nine WCAG contrast, lightness-separation, and distinctness invariants.
    Check,
}

fn main() -> ExitCode {
    let env = TerminalEnv::detect();
    let help_depth = env.color_depth(env.is_stdout_tty(), ColorWhen::Auto);
    let matches = Cli::command()
        .styles(clap_styles(&env.theme(), help_depth))
        .get_matches();
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(err) => err.exit(),
    };

    let term = Terminal::from_env(&env, env.is_stdout_tty(), cli.color);
    let err_term = Terminal::from_env(&env, env.is_stderr_tty(), cli.color);

    match cli.command {
        Command::Export { dir } => match export_static(&dir) {
            Ok(summary) => {
                print!("{}", term.draw(&export_summary_doc(&summary)));
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprint!(
                    "{}",
                    err_term.draw(&error_doc("export failed", &err.to_string()))
                );
                ExitCode::FAILURE
            }
        },
        Command::List => {
            let rows = catalog()
                .into_iter()
                .map(|s| {
                    TableRow::new(vec![
                        RichText::plain(s.id),
                        RichText::plain(s.section.label()),
                        RichText::plain(s.title),
                    ])
                })
                .collect();
            let doc = Document::new().title("Surco Catalog").with(Block::Table {
                caption: None,
                columns: vec![
                    TableColumn::new("ID").width(ColumnWidth::Grow(2)),
                    TableColumn::new("Section"),
                    TableColumn::new("Title").width(ColumnWidth::Grow(3)),
                ],
                rows,
                empty: None,
            });
            print!("{}", term.draw(&doc));
            ExitCode::SUCCESS
        }
        Command::Show { id, format, width } => run_show(&id, format, width, &term, &err_term),
        Command::Tokens { command } => run_tokens_command(command, &term, &err_term),
    }
}

fn run_show(
    id: &str,
    format: ShowFormat,
    width: Option<u16>,
    term: &Terminal,
    err_term: &Terminal,
) -> ExitCode {
    let Some(specimen) = find(id) else {
        eprint!(
            "{}",
            err_term.draw(&error_doc(
                "unknown specimen",
                &format!(
                    "No specimen with id `{id}`. Run `surco list` to see available specimens."
                )
            ))
        );
        return ExitCode::FAILURE;
    };
    let doc = (specimen.build)();
    match format {
        ShowFormat::Ansi => {
            let t = width.map_or_else(|| term.clone(), |w| term.clone().with_width(w));
            print!("{}", t.draw(&doc));
        }
        ShowFormat::Ascii => {
            let w = width.unwrap_or_else(|| term.width());
            let ascii_term =
                Terminal::new(w, *term.theme(), ColorDepth::Plain, GlyphSet::Ascii, false);
            print!("{}", ascii_term.draw(&doc));
        }
        ShowFormat::Markdown => {
            println!("{}", surco_markdown::page(&doc));
        }
        ShowFormat::Html => {
            print!(
                "{}",
                surco_html::Page::new(&doc).title(specimen.title).render()
            );
        }
    }
    ExitCode::SUCCESS
}

fn run_tokens_command(command: TokensCommand, term: &Terminal, err_term: &Terminal) -> ExitCode {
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
                    let doc =
                        Document::new()
                            .title("tokens export — up to date")
                            .with(Block::paragraph(RichText::plain(format!(
                                "Token exports in {} match generated output byte-for-byte.",
                                out.display()
                            ))));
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
                    let doc = Document::new()
                        .title(format!("tokens export — {count} {unit}"))
                        .with(Block::paragraph(RichText::plain(format!(
                            "Wrote token exports to {}",
                            out.display()
                        ))));
                    print!("{}", term.draw(&doc));
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprint!(
                        "{}",
                        err_term.draw(&error_doc("tokens export failed", &err.to_string()))
                    );
                    ExitCode::FAILURE
                }
            }
        }
        TokensCommand::Check => {
            let rows = audit_builtin_themes();
            let mut table_rows = Vec::with_capacity(rows.len());
            let mut failed = Vec::new();
            for row in &rows {
                let status = if row.violations.is_empty() {
                    "pass"
                } else {
                    failed.push(row);
                    "fail"
                };
                table_rows.push(TableRow::new(vec![
                    RichText::plain(row.name),
                    RichText::plain(format!("{:.2}:1", row.primary_min)),
                    RichText::plain(format!("{:.2}:1", row.body_min)),
                    RichText::plain(format!("{:.2}:1", row.muted_min)),
                    RichText::plain(format!("{:.2}:1", row.dataviz_min)),
                    RichText::plain(format!("{:.2}:1", row.focus_min)),
                    RichText::plain(format!("{:.4}", row.selection_dl_min)),
                    RichText::plain(status),
                ]));
            }
            let doc = Document::new()
                .title("surco tokens — WCAG audit")
                .with(Block::Table {
                    caption: None,
                    columns: vec![
                        TableColumn::new("Preset").width(ColumnWidth::Grow(2)),
                        TableColumn::new("Primary").align(ColumnAlign::Right),
                        TableColumn::new("Body").align(ColumnAlign::Right),
                        TableColumn::new("Muted").align(ColumnAlign::Right),
                        TableColumn::new("Viz").align(ColumnAlign::Right),
                        TableColumn::new("Focus").align(ColumnAlign::Right),
                        TableColumn::new("Sel dL").align(ColumnAlign::Right),
                        TableColumn::new("OK").align(ColumnAlign::Center),
                    ],
                    rows: table_rows,
                    empty: None,
                });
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

fn error_doc(title: &str, detail: &str) -> Document {
    Document::new().with(Block::Callout {
        tone: Tone::Danger,
        icon: Some(IconKind::Danger),
        title: Some(RichText::plain(title)),
        body: vec![Block::paragraph(RichText::plain(detail))],
    })
}
