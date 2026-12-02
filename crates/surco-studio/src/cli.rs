//! `clap` derive CLI parser for the `surco` binary.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use surco_cli::{ColorWhen, TerminalEnv, clap_styles};
use surco_core::Depth;

use crate::model::{DEFAULT_WIDTH, PresetKind, SurfaceKind};

fn cli_styles() -> clap::builder::Styles {
    let env = TerminalEnv::detect();
    let look = env.look(true, None, ColorWhen::Auto);
    clap_styles(look.paint)
}

/// Surco design system CLI and visual workbench.
#[derive(Debug, Clone, Parser)]
#[command(
    name = "surco",
    version,
    about = "Surco cross-surface design system workbench",
    styles = cli_styles(),
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// Top-level `surco` subcommands.
#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Launch the interactive TUI workbench, web Storybook (`--web`), or static exporter (`--export`).
    Studio(StudioArgs),
}

/// Arguments for `surco studio`.
#[derive(Debug, Clone, Args)]
pub struct StudioArgs {
    /// Initial virtual preview width in display cells (`40..=140`).
    #[arg(long, default_value_t = DEFAULT_WIDTH, value_parser = clap::value_parser!(u16).range(40..=140))]
    pub width: u16,

    /// Target rendering surface (`dark-24b`, `light-24b`, `16c`, `no-color`, `ascii`, `markdown`, `html`).
    #[arg(long, value_enum, default_value_t = SurfaceKind::Dark24b)]
    pub surface: SurfaceKind,

    /// Detail depth (`glance`, `full`, `dig`).
    #[arg(long, value_enum, default_value_t = Depth::Glance)]
    pub depth: Depth,

    /// Initial document preset (`kndo-fix`, `cycle`, `generic-run`, `elements-gallery`).
    #[arg(long, value_enum, default_value_t = PresetKind::KndoFix)]
    pub preset: PresetKind,

    /// Launch the local HTTP Storybook, Live Composer, and Golden Diff Viewer.
    #[arg(long, conflicts_with = "export")]
    pub web: bool,

    /// Port to bind for `--web` (`0` assigns an ephemeral OS port).
    #[arg(long, requires = "web")]
    pub port: Option<u16>,

    /// Do not open the default browser automatically when starting `--web`.
    #[arg(long, requires = "web")]
    pub no_open: bool,

    /// Export a self-contained offline static HTML/CSS/JS/JSON bundle to `<DIR>`.
    #[arg(long, value_name = "DIR", conflicts_with = "web")]
    pub export: Option<PathBuf>,

    /// Path to golden fixtures directory (defaults to `crates/surco-test/goldens` when present).
    #[arg(long, value_name = "PATH")]
    pub goldens_dir: Option<PathBuf>,
}
