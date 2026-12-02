//! Core state, surface, preset, and render-output models for `surco-studio`.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use surco_core::{Depth, Glyphs, Ground, Layer, Look, Motion, Paint, Width};
use surco_tokens::Theme;

/// Minimum preview width supported by Surco Studio.
pub const MIN_WIDTH: u16 = 40;
/// Default preview width supported by Surco Studio.
pub const DEFAULT_WIDTH: u16 = 72;
/// Maximum preview width supported by Surco Studio.
pub const MAX_WIDTH: u16 = 140;

/// Target rendering surface selectable in the Studio workbench and CLI.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceKind {
    /// 24-bit truecolor Unicode terminal on Surco's dark ground (`#15131a`).
    #[default]
    #[value(name = "dark-24b")]
    #[serde(rename = "dark-24b")]
    Dark24b,
    /// 24-bit truecolor Unicode terminal on Surco's light ground (`#fbfaf6`).
    #[value(name = "light-24b")]
    #[serde(rename = "light-24b")]
    Light24b,
    /// 16-color ANSI Unicode terminal.
    #[value(name = "16c")]
    #[serde(rename = "16c")]
    Ansi16,
    /// Plain Unicode terminal (`NO_COLOR`).
    #[value(name = "no-color")]
    NoColor,
    /// Plain ASCII terminal (`ascii-80` style glyph folding).
    #[value(name = "ascii")]
    Ascii,
    /// Pure GitHub-flavored Markdown surface (`surco-markdown`).
    #[value(name = "markdown")]
    Markdown,
    /// Self-contained HTML/CSS surface (`surco-web`).
    #[value(name = "html")]
    Html,
}

impl SurfaceKind {
    /// Ordered list of all 7 supported surfaces.
    pub const ALL: [Self; 7] = [
        Self::Dark24b,
        Self::Light24b,
        Self::Ansi16,
        Self::NoColor,
        Self::Ascii,
        Self::Markdown,
        Self::Html,
    ];

    /// Stable machine identifier matching CLI `--surface` and JSON APIs.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Dark24b => "dark-24b",
            Self::Light24b => "light-24b",
            Self::Ansi16 => "16c",
            Self::NoColor => "no-color",
            Self::Ascii => "ascii",
            Self::Markdown => "markdown",
            Self::Html => "html",
        }
    }

    /// Human-readable label shown in toolbar tabs and metadata bars.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dark24b => "Terminal · dark-24b",
            Self::Light24b => "Terminal · light-24b",
            Self::Ansi16 => "Terminal · 16c",
            Self::NoColor => "Terminal · NO_COLOR",
            Self::Ascii => "Terminal · ascii",
            Self::Markdown => "Surface · Markdown",
            Self::Html => "Surface · HTML",
        }
    }

    /// Next surface in cyclic order.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Dark24b => Self::Light24b,
            Self::Light24b => Self::Ansi16,
            Self::Ansi16 => Self::NoColor,
            Self::NoColor => Self::Ascii,
            Self::Ascii => Self::Markdown,
            Self::Markdown => Self::Html,
            Self::Html => Self::Dark24b,
        }
    }

    /// Previous surface in cyclic order.
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Dark24b => Self::Html,
            Self::Light24b => Self::Dark24b,
            Self::Ansi16 => Self::Light24b,
            Self::NoColor => Self::Ansi16,
            Self::Ascii => Self::NoColor,
            Self::Markdown => Self::Ascii,
            Self::Html => Self::Markdown,
        }
    }

    /// Whether this surface renders through `surco-cli::Terminal`.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Dark24b | Self::Light24b | Self::Ansi16 | Self::NoColor | Self::Ascii
        )
    }

    /// Whether this surface uses ASCII glyph and text folding.
    #[must_use]
    pub const fn is_ascii(self) -> bool {
        matches!(self, Self::Ascii)
    }

    /// Returns the [`Theme`] appropriate for this surface.
    #[must_use]
    pub fn theme(self) -> Theme {
        match self {
            Self::Light24b => Theme::light(),
            _ => Theme::dark(),
        }
    }

    /// Builds a [`Look`] for terminal rendering at exact `width` cells.
    #[must_use]
    pub fn look(self, width: u16) -> Look {
        let clamped = clamp_width(width) as usize;
        let (glyphs, paint) = match self {
            Self::Dark24b => (
                Glyphs::Unicode,
                Paint::Color {
                    layer: Layer::Truecolor(Ground::Dark),
                    links: true,
                },
            ),
            Self::Light24b => (
                Glyphs::Unicode,
                Paint::Color {
                    layer: Layer::Truecolor(Ground::Light),
                    links: true,
                },
            ),
            Self::Ansi16 => (Glyphs::Unicode, Paint::ANSI16),
            Self::NoColor => (Glyphs::Unicode, Paint::Plain),
            Self::Ascii | Self::Markdown | Self::Html => (Glyphs::Ascii, Paint::Plain),
        };
        Look {
            glyphs,
            paint,
            width: Width::exact(clamped),
            motion: Motion::Still,
        }
    }
}

impl fmt::Display for SurfaceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Built-in Studio presets demonstrating realistic Surco compositions.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
pub enum PresetKind {
    /// Diagnostic check + safe autofix decision card.
    #[default]
    #[value(name = "kndo-fix")]
    KndoFix,
    /// Dependency cycle diagnostic with flowchart diagram.
    #[value(name = "cycle")]
    Cycle,
    /// Generic multi-stage workflow run with checklist, table, and decision card.
    #[value(name = "generic-run")]
    GenericRun,
    /// Composable `Element` primitives and syntax-highlighted `Code` diff gallery.
    #[value(name = "elements-gallery")]
    ElementsGallery,
}

impl PresetKind {
    /// All 4 built-in presets.
    pub const ALL: [Self; 4] = [
        Self::KndoFix,
        Self::Cycle,
        Self::GenericRun,
        Self::ElementsGallery,
    ];

    /// Stable machine identifier matching CLI `--preset` and JSON APIs.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::KndoFix => "kndo-fix",
            Self::Cycle => "cycle",
            Self::GenericRun => "generic-run",
            Self::ElementsGallery => "elements-gallery",
        }
    }

    /// Human-readable button label shown in Studio.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::KndoFix => "kndo fix",
            Self::Cycle => "cycle",
            Self::GenericRun => "generic run",
            Self::ElementsGallery => "elements gallery",
        }
    }

    /// Default set of toggled blocks activated by this preset.
    #[must_use]
    pub fn default_blocks(self) -> BTreeSet<BlockToggle> {
        let slice: &[BlockToggle] = match self {
            Self::KndoFix => &[
                BlockToggle::Headline,
                BlockToggle::SegmentBar,
                BlockToggle::Problem,
                BlockToggle::Card,
                BlockToggle::Next,
            ],
            Self::Cycle => &[
                BlockToggle::Headline,
                BlockToggle::Problem,
                BlockToggle::Diagram,
                BlockToggle::Next,
            ],
            Self::GenericRun => &[
                BlockToggle::Headline,
                BlockToggle::SegmentBar,
                BlockToggle::Card,
                BlockToggle::Diagram,
                BlockToggle::Table,
                BlockToggle::Checklist,
            ],
            Self::ElementsGallery => &[
                BlockToggle::Headline,
                BlockToggle::Elements,
                BlockToggle::Code,
                BlockToggle::Next,
            ],
        };
        slice.iter().copied().collect()
    }
}

impl fmt::Display for PresetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Individual blocks that can be toggled on/off in the Live Composer & TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockToggle {
    Headline,
    #[serde(alias = "bar")]
    SegmentBar,
    Problem,
    Card,
    Diagram,
    Next,
    Elements,
    Table,
    Code,
    Checklist,
}

impl BlockToggle {
    /// Ordered list of all composer block toggles.
    pub const ALL: [Self; 10] = [
        Self::Headline,
        Self::SegmentBar,
        Self::Problem,
        Self::Card,
        Self::Diagram,
        Self::Next,
        Self::Elements,
        Self::Table,
        Self::Code,
        Self::Checklist,
    ];

    /// Stable machine identifier used in JSON requests and HTML `data-blk`.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Headline => "headline",
            Self::SegmentBar => "bar",
            Self::Problem => "problem",
            Self::Card => "card",
            Self::Diagram => "diagram",
            Self::Next => "next",
            Self::Elements => "elements",
            Self::Table => "table",
            Self::Code => "code",
            Self::Checklist => "checklist",
        }
    }

    /// Display label in sidebar toggle buttons.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Headline => "Headline",
            Self::SegmentBar => "SegmentBar",
            Self::Problem => "Problem",
            Self::Card => "Card (▎)",
            Self::Diagram => "Diagram",
            Self::Next => "Next",
            Self::Elements => "Elements",
            Self::Table => "Table",
            Self::Code => "Code Diff",
            Self::Checklist => "Checklist",
        }
    }

    /// Short description shown in inspector/help views.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Headline => "Status mark, subject, facts, and edge",
            Self::SegmentBar => "Weighted/stepped progress ratio track",
            Self::Problem => "Diagnostic with place, source wash, and fix",
            Self::Card => "Interactive decision card with verification badge",
            Self::Diagram => "Flowchart diagram rendered from Mermaid AST",
            Self::Next => "Follow-up shell commands with glosses",
            Self::Elements => "Composable panel/split/tree/badge primitives",
            Self::Table => "Typed column table with state marks",
            Self::Code => "Syntax-highlighted code block with word-diff",
            Self::Checklist => "Verification checks with folded passing rows",
        }
    }
}

/// Clamps preview width into `40..=140`.
#[must_use]
pub const fn clamp_width(width: u16) -> u16 {
    if width < MIN_WIDTH {
        MIN_WIDTH
    } else if width > MAX_WIDTH {
        MAX_WIDTH
    } else {
        width
    }
}

/// Active Studio composer configuration shared across CLI, TUI, Web, and Export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerConfig {
    pub preset: PresetKind,
    pub surface: SurfaceKind,
    pub depth: Depth,
    pub width: u16,
    pub blocks: BTreeSet<BlockToggle>,
}

impl Default for ComposerConfig {
    fn default() -> Self {
        Self {
            preset: PresetKind::KndoFix,
            surface: SurfaceKind::Dark24b,
            depth: Depth::Glance,
            width: DEFAULT_WIDTH,
            blocks: PresetKind::KndoFix.default_blocks(),
        }
    }
}

impl ComposerConfig {
    /// Creates a configuration from CLI-selected preset, surface, depth, and width.
    #[must_use]
    pub fn from_parts(preset: PresetKind, surface: SurfaceKind, depth: Depth, width: u16) -> Self {
        Self {
            preset,
            surface,
            depth,
            width: clamp_width(width),
            blocks: preset.default_blocks(),
        }
    }

    /// Switches to `preset` and updates active blocks to that preset's defaults.
    pub fn apply_preset(&mut self, preset: PresetKind) {
        self.preset = preset;
        self.blocks = preset.default_blocks();
    }

    /// Toggles `block` on or off.
    pub fn toggle_block(&mut self, block: BlockToggle) {
        if !self.blocks.remove(&block) {
            self.blocks.insert(block);
        }
    }
}

/// Output kind for a rendered composer preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PreviewKind {
    Terminal,
    Markdown,
    Html,
}

/// Complete rendered output returned by [`crate::render::render_composer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderOutput {
    pub meta: String,
    pub ruler: String,
    pub preview_kind: PreviewKind,
    pub preview_html: String,
    pub plain_text: String,
    pub overflow_count: usize,
    pub max_line_width: usize,
    pub line_count: usize,
    pub rust_code: String,
    pub wcag_dark_ok: bool,
    pub wcag_light_ok: bool,
}

/// Returns the lowercase string name of a [`Depth`].
#[must_use]
pub const fn depth_id(depth: Depth) -> &'static str {
    match depth {
        Depth::Glance => "glance",
        Depth::Full => "full",
        Depth::Dig => "dig",
    }
}

/// Cycles to the next [`Depth`].
#[must_use]
pub const fn next_depth(depth: Depth) -> Depth {
    match depth {
        Depth::Glance => Depth::Full,
        Depth::Full => Depth::Dig,
        Depth::Dig => Depth::Glance,
    }
}
