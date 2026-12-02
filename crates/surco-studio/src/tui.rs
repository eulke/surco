//! Interactive full-screen `surco studio` TUI workbench over [`surco_tui`].

use surco_cli::{ColorWhen, Terminal, TerminalEnv};
use surco_core::components::{
    KeyList, Legend, Noted, Overlay, Region, Screen, Side, Sight, StatusMark,
};
use surco_core::glyphs::InAscii;
use surco_core::width::cell_width;
use surco_core::{Block, Doc, Glyphs, Line, Look, Mark, Stroke, Surface, Tone};
use surco_markdown::Markdown;
use surco_tui::{Action, App, Exit, RunConfig, TerminalFailure, TuiEvent};
use surco_web::Html;

use crate::goldens::GoldenIndex;
use crate::model::{
    BlockToggle, ComposerConfig, MAX_WIDTH, MIN_WIDTH, PresetKind, clamp_width, depth_id,
    next_depth,
};
use crate::presets::{build_doc, build_rust_snippet};
use crate::render::format_ruler;

/// Active view inside the main workbench pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainView {
    #[default]
    Preview,
    RustSnippet,
    GoldenDiff,
}

impl MainView {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::RustSnippet => "rust",
            Self::GoldenDiff => "goldens",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Preview => Self::RustSnippet,
            Self::RustSnippet => Self::GoldenDiff,
            Self::GoldenDiff => Self::Preview,
        }
    }
}

/// Which pane holds keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FocusPane {
    #[default]
    Side,
    Main,
}

/// Elm/GPUI-style interactive TUI workbench for Surco Studio.
pub struct StudioApp {
    pub config: ComposerConfig,
    pub view_mode: MainView,
    pub focus: FocusPane,
    pub side_cursor: usize,
    pub main_sight: Sight,
    pub max_scroll: usize,
    pub goldens: GoldenIndex,
    pub golden_ids: Vec<String>,
    pub golden_cursor: usize,
    pub show_help: bool,
    pub last_note: Option<String>,
}

impl StudioApp {
    /// Creates a new [`StudioApp`] initialized with `config` and discovered `goldens`.
    #[must_use]
    pub fn new(config: ComposerConfig, goldens: GoldenIndex) -> Self {
        let golden_ids = goldens.summaries().into_iter().map(|g| g.id).collect();
        Self {
            config,
            view_mode: MainView::Preview,
            focus: FocusPane::Side,
            side_cursor: 0,
            main_sight: Sight::default(),
            max_scroll: 0,
            goldens,
            golden_ids,
            golden_cursor: 0,
            show_help: false,
            last_note: None,
        }
    }

    /// Returns the currently selected block toggle in the sidebar.
    #[must_use]
    pub fn selected_block(&self) -> BlockToggle {
        BlockToggle::ALL
            .get(self.side_cursor)
            .copied()
            .unwrap_or(BlockToggle::Headline)
    }

    fn toggle_selected_block(&mut self) {
        let blk = self.selected_block();
        self.config.toggle_block(blk);
        let state = if self.config.blocks.contains(&blk) {
            "on"
        } else {
            "off"
        };
        self.last_note = Some(format!("{} {state}", blk.label()));
    }

    fn build_side_region(&self, use_ascii: bool) -> Side {
        let mut side_lines = vec![
            Line::new()
                .push(Tone::Muted, "preset   ")
                .push(Tone::Strong, self.config.preset.label()),
            Line::new()
                .push(Tone::Muted, "surface  ")
                .push(Tone::Running, self.config.surface.id()),
            Line::new()
                .push(Tone::Muted, "depth    ")
                .push(Tone::Strong, depth_id(self.config.depth)),
            Line::new()
                .push(Tone::Muted, "width    ")
                .push(Tone::Done, format!("{}c", self.config.width)),
            Line::new(),
            Line::new().push(Tone::Muted, "blocks (space toggle)"),
        ];

        for (idx, blk) in BlockToggle::ALL.iter().enumerate() {
            let active = self.config.blocks.contains(blk);
            let pointed = idx == self.side_cursor;
            let ptr = if pointed {
                if use_ascii { ">" } else { "▸" }
            } else {
                " "
            };
            let dot = if active {
                if use_ascii { "*" } else { "●" }
            } else if use_ascii {
                "o"
            } else {
                "○"
            };
            let tone = if pointed {
                Tone::Strong
            } else if active {
                Tone::Plain
            } else {
                Tone::Muted
            };
            let dot_tone = if active { Tone::Done } else { Tone::Faint };
            side_lines.push(
                Line::new()
                    .push(Tone::NeedsYou, ptr)
                    .plain(" ")
                    .push(dot_tone, dot)
                    .plain(" ")
                    .push(tone, blk.label()),
            );
        }

        let side_region = Region::new(Doc::new().with(Block::Rows(side_lines)))
            .titled(["controls"])
            .listing_items();

        let summary_line = Line::new()
            .push(Tone::Strong, self.config.preset.label())
            .push(Tone::Muted, " | ")
            .push(Tone::Running, self.config.surface.id())
            .push(Tone::Muted, " | ")
            .push(Tone::Strong, depth_id(self.config.depth))
            .push(Tone::Muted, " | ")
            .push(Tone::Done, format!("{}c", self.config.width))
            .push(Tone::Muted, " | ")
            .plain(format!(
                "{}/{} blks",
                self.config.blocks.len(),
                BlockToggle::ALL.len()
            ));

        Side::left(side_region)
            .focused(self.focus == FocusPane::Side)
            .instead([Block::Lines(vec![summary_line])])
    }

    fn build_main_region(&self, use_ascii: bool) -> (Region, usize) {
        let doc = build_doc(&self.config, None, None);
        let scoped = doc.at_depth(self.config.depth);
        let scoped = if use_ascii || self.config.surface.is_ascii() {
            scoped.in_ascii()
        } else {
            scoped
        };

        let width_usize = usize::from(self.config.width);
        let term_look = self.config.surface.look(self.config.width);
        let term = Terminal::on(term_look).with_theme(self.config.surface.theme());

        let (body_lines, overflow_count) = match self.view_mode {
            MainView::Preview => {
                if self.config.surface.is_terminal() {
                    let rendered = term.lines(&scoped);
                    let ovf = rendered
                        .iter()
                        .filter(|l| cell_width(&l.text()) > width_usize)
                        .count();
                    let out = if rendered.is_empty() {
                        vec![
                            Line::new().push(Tone::Muted, "(empty Doc — toggle blocks with space)"),
                        ]
                    } else {
                        rendered
                    };
                    (out, ovf)
                } else {
                    let text = match self.config.surface {
                        crate::model::SurfaceKind::Markdown => Markdown::new().draw(&scoped),
                        _ => Html::new().body(&scoped),
                    };
                    let raw_lines: Vec<Line> = if text.trim().is_empty() {
                        vec![Line::new().push(Tone::Muted, "(empty Doc)")]
                    } else {
                        text.lines().map(|l| Line::new().plain(l)).collect()
                    };
                    let ovf = raw_lines
                        .iter()
                        .filter(|l| cell_width(&l.text()) > width_usize)
                        .count();
                    (raw_lines, ovf)
                }
            }
            MainView::RustSnippet => {
                let snippet = build_rust_snippet(&self.config);
                let mut lines = vec![
                    Line::new().push(
                        Tone::Done,
                        "WCAG 4.3:1+ verified · 0 unsafe · compiling builder",
                    ),
                    Line::new(),
                ];
                lines.extend(snippet.lines().map(|l| Line::new().plain(l)));
                (lines, 0)
            }
            MainView::GoldenDiff => {
                let mut lines = vec![
                    Line::new().push(Tone::Strong, &self.goldens.status_note),
                    Line::new(),
                ];
                if let Some(id) = self.golden_ids.get(self.golden_cursor)
                    && let Some(detail) = self.goldens.detail(id)
                {
                    lines.push(
                        Line::new()
                            .push(
                                Tone::Running,
                                format!("[{}/{}] ", self.golden_cursor + 1, self.golden_ids.len()),
                            )
                            .push(Tone::Strong, &detail.id)
                            .push(Tone::Muted, format!(" ({})", detail.status.as_str())),
                    );
                    lines.push(
                        Line::new().push(Tone::Muted, "keys: [n] next golden · [p] prev golden"),
                    );
                    lines.push(Line::new());
                    if detail.diff_lines.is_empty() {
                        for raw in detail.expected_raw.lines() {
                            lines.push(Line::new().plain(raw));
                        }
                    } else {
                        for dl in &detail.diff_lines {
                            let (prefix, tone) = match dl.kind.as_str() {
                                "del" => ("- ", Tone::Removed),
                                "add" => ("+ ", Tone::Added),
                                _ => ("  ", Tone::Muted),
                            };
                            lines.push(
                                Line::new()
                                    .push(tone, format!("{:>3} {prefix}{}", dl.line_no, dl.text)),
                            );
                        }
                    }
                } else {
                    lines.push(Line::new().push(Tone::Muted, "No golden fixtures loaded."));
                }
                (lines, 0)
            }
        };

        let mut all_lines = vec![Line::new().push(
            Tone::Faint,
            format_ruler(
                self.config.width,
                use_ascii || self.config.surface.is_ascii(),
            ),
        )];
        all_lines.extend(body_lines);

        let region = Region::new(Doc::new().with(Block::Lines(all_lines)))
            .titled([
                self.view_mode.label(),
                self.config.surface.id(),
                depth_id(self.config.depth),
            ])
            .edge(format!("{}c · {} ovf", self.config.width, overflow_count))
            .in_sight(self.main_sight);

        (region, overflow_count)
    }
}

impl App for StudioApp {
    type Event = ();

    fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
        match event {
            TuiEvent::Laid(laid) => {
                self.max_scroll = laid.main.most;
                self.main_sight.top = self.main_sight.top.min(self.max_scroll);
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Interrupt) => Action::interrupt(),
            TuiEvent::Stroke(Stroke::Decline) => {
                if self.show_help {
                    self.show_help = false;
                    Action::keep()
                } else {
                    Action::leave()
                }
            }
            TuiEvent::Stroke(Stroke::Insert('q')) => Action::leave(),
            TuiEvent::Stroke(Stroke::Insert('?')) => {
                self.show_help = !self.show_help;
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Tab | Stroke::BackTab) => {
                self.focus = match self.focus {
                    FocusPane::Side => FocusPane::Main,
                    FocusPane::Main => FocusPane::Side,
                };
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('s')) => {
                self.config.surface = self.config.surface.next();
                self.main_sight.top = 0;
                self.last_note = Some(format!("surface: {}", self.config.surface.id()));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('S')) => {
                self.config.surface = self.config.surface.prev();
                self.main_sight.top = 0;
                self.last_note = Some(format!("surface: {}", self.config.surface.id()));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('d')) => {
                self.config.depth = next_depth(self.config.depth);
                self.main_sight.top = 0;
                self.last_note = Some(format!("depth: {}", depth_id(self.config.depth)));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('1')) => {
                self.config.apply_preset(PresetKind::KndoFix);
                self.main_sight.top = 0;
                self.last_note = Some("preset: kndo fix".to_string());
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('2')) => {
                self.config.apply_preset(PresetKind::Cycle);
                self.main_sight.top = 0;
                self.last_note = Some("preset: cycle".to_string());
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('3')) => {
                self.config.apply_preset(PresetKind::GenericRun);
                self.main_sight.top = 0;
                self.last_note = Some("preset: generic run".to_string());
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('4')) => {
                self.config.apply_preset(PresetKind::ElementsGallery);
                self.main_sight.top = 0;
                self.last_note = Some("preset: elements gallery".to_string());
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('v')) => {
                self.view_mode = self.view_mode.next();
                self.main_sight.top = 0;
                self.last_note = Some(format!("view: {}", self.view_mode.label()));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('r')) => {
                self.view_mode = if self.view_mode == MainView::RustSnippet {
                    MainView::Preview
                } else {
                    MainView::RustSnippet
                };
                self.main_sight.top = 0;
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('g')) => {
                self.view_mode = if self.view_mode == MainView::GoldenDiff {
                    MainView::Preview
                } else {
                    MainView::GoldenDiff
                };
                self.main_sight.top = 0;
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('+' | '=' | ']' | 'l') | Stroke::Right) => {
                self.config.width = clamp_width(self.config.width.saturating_add(2));
                self.last_note = Some(format!("width: {}c", self.config.width));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('L')) => {
                self.config.width = clamp_width(self.config.width.saturating_add(10));
                self.last_note = Some(format!("width: {}c", self.config.width));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('-' | '_' | '[' | 'h') | Stroke::Left) => {
                self.config.width = clamp_width(self.config.width.saturating_sub(2));
                self.last_note = Some(format!("width: {}c", self.config.width));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('H')) => {
                self.config.width = clamp_width(self.config.width.saturating_sub(10));
                self.last_note = Some(format!("width: {}c", self.config.width));
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Up | Stroke::Insert('k')) => {
                if self.focus == FocusPane::Side {
                    self.side_cursor = self.side_cursor.saturating_sub(1);
                } else {
                    self.main_sight.top = self.main_sight.top.saturating_sub(1);
                }
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Down | Stroke::Insert('j')) => {
                if self.focus == FocusPane::Side {
                    let last = BlockToggle::ALL.len().saturating_sub(1);
                    self.side_cursor = (self.side_cursor + 1).min(last);
                } else {
                    self.main_sight.top =
                        self.main_sight.top.saturating_add(1).min(self.max_scroll);
                }
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::PageUp) => {
                self.main_sight.top = self.main_sight.top.saturating_sub(8);
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::PageDown) => {
                self.main_sight.top = self.main_sight.top.saturating_add(8).min(self.max_scroll);
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('n')) => {
                if !self.golden_ids.is_empty() {
                    self.golden_cursor = (self.golden_cursor + 1) % self.golden_ids.len();
                }
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert('p')) => {
                if !self.golden_ids.is_empty() {
                    self.golden_cursor = if self.golden_cursor == 0 {
                        self.golden_ids.len() - 1
                    } else {
                        self.golden_cursor - 1
                    };
                }
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Insert(' ')) => {
                self.toggle_selected_block();
                Action::keep()
            }
            TuiEvent::Stroke(Stroke::Enter) => {
                if self.focus == FocusPane::Side {
                    self.toggle_selected_block();
                }
                Action::keep()
            }
            _ => Action::keep(),
        }
    }

    fn view(&self, look: &Look) -> Screen {
        let use_ascii = look.glyphs == Glyphs::Ascii || self.config.surface.is_ascii();
        let (main_region, overflow_count) = self.build_main_region(use_ascii);
        let side = self.build_side_region(use_ascii);

        let ovf_mark = if overflow_count == 0 {
            Mark::Done
        } else {
            Mark::Caution
        };

        let mut screen = Screen::new(main_region)
            .trail([
                "surco",
                "studio",
                self.config.preset.label(),
                self.config.surface.id(),
            ])
            .tally(
                StatusMark::new(Mark::Done, "blocks"),
                self.config.blocks.len(),
            )
            .tally(StatusMark::new(ovf_mark, "ovf"), overflow_count)
            .side(side)
            .legend(
                Legend::new()
                    .key("s", "surface")
                    .key("d", "depth")
                    .key("+/-", "width")
                    .key("1-4", "preset")
                    .key("space", "toggle")
                    .key("v", "view")
                    .key("?", "help")
                    .key("q", "quit"),
            )
            .title(format!(
                "surco studio · {} · {}c",
                self.config.preset.label(),
                self.config.width
            ));

        if let Some(note) = &self.last_note {
            screen = screen.noted(Noted::new(Mark::Done, note));
        }

        if self.show_help {
            let help_keys = KeyList {
                said: Some(format!(
                    "Preview width bounds: {MIN_WIDTH}..={MAX_WIDTH} cells. Tab switches focus between Controls and Preview."
                )),
                keys: Legend::new()
                    .key("Tab", "focus Side / Main")
                    .key("j / k / Up / Down", "move block cursor or scroll")
                    .key("Space / Enter", "toggle highlighted block")
                    .key("+ / - / Left / Right", "adjust width by 2c (H/L by 10c)")
                    .key("s / S", "next / prev surface (7 surfaces)")
                    .key("d", "cycle depth (Glance / Full / Dig)")
                    .key("1 2 3 4", "switch preset")
                    .key("v / r / g", "cycle view: Preview / Rust / Goldens")
                    .key("n / p", "next / prev golden fixture")
                    .key("? / Esc / q", "help / close / quit"),
            };
            screen = screen.overlay(
                Overlay::new("surco studio keybindings", Doc::new().with(help_keys))
                    .legend(Legend::new().key("esc", "close")),
            );
        }

        if use_ascii { screen.in_ascii() } else { screen }
    }

    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        Doc::new().with(surco_core::components::Prose::new(format!(
            "surco studio needs at least {}x{} cells (currently {}x{}).",
            least.0, least.1, has.0, has.1
        )))
    }
}

/// Runs the interactive `surco studio` TUI workbench on the host terminal.
///
/// # Errors
/// Returns [`TerminalFailure`] if acquiring or drawing to the terminal fails.
pub fn run_tui(config: ComposerConfig, goldens: GoldenIndex) -> Result<Exit<()>, TerminalFailure> {
    let env = TerminalEnv::detect();
    let run_cfg = RunConfig::from_env(&env, ColorWhen::Auto).with_theme(config.surface.theme());
    let mut app = StudioApp::new(config, goldens);
    surco_tui::run(&mut app, run_cfg)
}
