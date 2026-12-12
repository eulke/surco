//! Region, Prompt, and Application stories (including the 200-row catalog
//! benchmark screen and interactive Canvas application).

use surco_core::canvas::{Canvas, CanvasInput};
use surco_core::components::{
    ChoiceRow, Feed, FeedRow, Headline, Horizon, KeyList, Legend, Noted, Overlay, OverlayKind,
    Prose, Region, Rows, Select, SelectStyle, Side, SideWidth, Toggle, TypedAnswer, TypedRow,
};
use surco_core::diagram::{Direction, Edge, Flowchart, Node};
use surco_core::{
    App, Asked, ChoiceListPrompt, Doc, Input, Leaving, Line, Mark, PartId, Posture, Screen,
    SelectPrompt, Sight, Step, Stroke, TextField, TogglePrompt, Tone, TypedAnswerPrompt, View,
    WordChoicePrompt,
};

use crate::story::{
    BoxedPrompt, ErasedApp, ErasedPerformer, Family, NoopErasedPerformer, PureApp, Story, StoryKind,
};

pub fn stories() -> Vec<Story> {
    vec![
        // Region stories
        Story {
            id: "regions/feed",
            title: "Feed in constrained heights",
            family: Family::Regions,
            source: "Feed::new() laid via LaysRegion at 4, 8, and 14 rows",
            pieces: &["Feed"],
            exempt_facts: &[],
            kind: StoryKind::Region {
                build: region_feed_doc,
                heights: &[4, 8, 14],
            },
        },
        Story {
            id: "regions/rows",
            title: "Rows in constrained heights",
            family: Family::Regions,
            source: "Rows::new([...]) laid via LaysRegion at 5 and 10 rows",
            pieces: &["Rows"],
            exempt_facts: &[],
            kind: StoryKind::Region {
                build: region_rows_doc,
                heights: &[5, 10],
            },
        },
        Story {
            id: "regions/horizon",
            title: "Horizon filling remaining rows",
            family: Family::Regions,
            source: "Horizon::faint() laid via LaysRegion at 6 and 12 rows",
            pieces: &["Horizon"],
            exempt_facts: &[],
            kind: StoryKind::Region {
                build: region_horizon_doc,
                heights: &[6, 12],
            },
        },
        Story {
            id: "regions/key-list",
            title: "KeyList in constrained heights",
            family: Family::Regions,
            source: "KeyList laid via LaysRegion at 4 and 8 rows",
            pieces: &["KeyList"],
            exempt_facts: &[],
            kind: StoryKind::Region {
                build: region_key_list_doc,
                heights: &[4, 8],
            },
        },
        // Prompt stories
        Story {
            id: "prompts/word-choice",
            title: "WordChoice prompt",
            family: Family::Prompts,
            source: "WordChoicePrompt::new([\"yes\", \"no\"])",
            pieces: &["WordChoice"],
            exempt_facts: &[],
            kind: StoryKind::Prompt {
                build: || {
                    Box::new(BoxedPrompt(WordChoicePrompt::new([
                        "yes".to_string(),
                        "no".to_string(),
                    ])))
                },
                script: || vec![Asked::Key(Stroke::Right), Asked::Key(Stroke::Enter)],
            },
        },
        Story {
            id: "prompts/typed-answer",
            title: "TypedAnswer prompt",
            family: Family::Prompts,
            source: "TypedAnswerPrompt::new(Line::new().plain(\"Release tag\"))",
            pieces: &["TypedAnswer"],
            exempt_facts: &[],
            kind: StoryKind::Prompt {
                build: || {
                    Box::new(BoxedPrompt(
                        TypedAnswerPrompt::new(Line::new().plain("Release tag"))
                            .placeholder("v0.2.0"),
                    ))
                },
                script: || {
                    vec![
                        Asked::Key(Stroke::Char('v')),
                        Asked::Paste("0.2.0".into()),
                        Asked::Key(Stroke::Enter),
                    ]
                },
            },
        },
        Story {
            id: "prompts/select",
            title: "Select prompt",
            family: Family::Prompts,
            source: "SelectPrompt::new(Select::new(\"Channel\", [...]))",
            pieces: &["Select"],
            exempt_facts: &[],
            kind: StoryKind::Prompt {
                build: || {
                    Box::new(BoxedPrompt(SelectPrompt::new(Select::new(
                        "Channel",
                        [
                            ("stable", "Stable"),
                            ("beta", "Beta"),
                            ("nightly", "Nightly"),
                        ],
                    ))))
                },
                script: || vec![Asked::Key(Stroke::Down), Asked::Key(Stroke::Enter)],
            },
        },
        Story {
            id: "prompts/choice-list",
            title: "ChoiceList prompt",
            family: Family::Prompts,
            source: "ChoiceListPrompt with filter and selection",
            pieces: &["ChoiceList"],
            exempt_facts: &[],
            kind: StoryKind::Prompt {
                build: || {
                    Box::new(BoxedPrompt(ChoiceListPrompt::new(vec![
                        ChoiceRow::new("tokens").said("surco-tokens"),
                        ChoiceRow::new("core").said("surco-core"),
                        ChoiceRow::new("tty").said("surco-tty"),
                    ])))
                },
                script: || vec![Asked::Key(Stroke::Down), Asked::Key(Stroke::Enter)],
            },
        },
        Story {
            id: "prompts/toggle",
            title: "Toggle prompt",
            family: Family::Prompts,
            source: "TogglePrompt::new(Toggle::new(\"Dry run\", false))",
            pieces: &["Toggle"],
            exempt_facts: &[],
            kind: StoryKind::Prompt {
                build: || {
                    Box::new(BoxedPrompt(TogglePrompt::new(Toggle::new(
                        "Dry run", false,
                    ))))
                },
                script: || vec![Asked::Key(Stroke::Char(' ')), Asked::Key(Stroke::Enter)],
            },
        },
        // Application stories
        Story {
            id: "applications/catalog-200",
            title: "200-row list application with detail side and modal overlay",
            family: Family::Applications,
            source: "Catalog200App (200 rows, side pane, overlay)",
            pieces: &["Rows", "Legend"],
            exempt_facts: &[],
            kind: StoryKind::Application {
                build: || {
                    (
                        Box::new(PureApp(Catalog200App::new())) as Box<dyn ErasedApp>,
                        Box::new(NoopErasedPerformer) as Box<dyn ErasedPerformer>,
                    )
                },
                script: || {
                    vec![
                        Input::Key(Stroke::Down),
                        Input::Key(Stroke::Down),
                        Input::Key(Stroke::Char('?')),
                        Input::Key(Stroke::Decline),
                    ]
                },
            },
        },
        Story {
            id: "applications/canvas-workbench",
            title: "Interactive Canvas application",
            family: Family::Applications,
            source: "CanvasApp with keyboard navigation and link preview",
            pieces: &["Canvas", "Legend"],
            exempt_facts: &[],
            kind: StoryKind::Application {
                build: || {
                    (
                        Box::new(PureApp(CanvasApp::new())) as Box<dyn ErasedApp>,
                        Box::new(NoopErasedPerformer) as Box<dyn ErasedPerformer>,
                    )
                },
                script: || {
                    vec![
                        Input::Key(Stroke::Tab),
                        Input::Key(Stroke::Right),
                        Input::Key(Stroke::Char('c')),
                    ]
                },
            },
        },
        Story {
            id: "applications/interactive-form",
            title: "Interactive multi-control form application",
            family: Family::Applications,
            source: "InteractiveFormApp with stable PartIds across Select (Chips & Dropdown), Toggle, and TypedAnswer",
            pieces: &["Select", "Toggle", "TypedAnswer", "Legend"],
            exempt_facts: &[],
            kind: StoryKind::Application {
                build: || {
                    (
                        Box::new(PureApp(InteractiveFormApp::new())) as Box<dyn ErasedApp>,
                        Box::new(NoopErasedPerformer) as Box<dyn ErasedPerformer>,
                    )
                },
                script: || {
                    vec![
                        Input::Select {
                            field: PartId::new("main/doc/channel/select"),
                            value: "beta".to_string(),
                        },
                        Input::Select {
                            field: PartId::new("main/doc/target/select"),
                            value: "staging".to_string(),
                        },
                        Input::Toggle {
                            field: PartId::new("main/doc/dry-run/toggle"),
                            checked: true,
                        },
                        Input::Key(Stroke::Tab),
                    ]
                },
            },
        },
    ]
}

fn region_feed_doc() -> Doc {
    let mut feed = Feed::new();
    for i in 1..=12 {
        feed = feed.row(FeedRow::about(
            format!("step-{i:02}"),
            Line::new().plain(format!("completed task {i}")),
        ));
    }
    Doc::new().with(feed)
}

fn region_rows_doc() -> Doc {
    let rows: Vec<Line> = (1..=12)
        .map(|i| {
            Line::pointed(i == 7, surco_core::Glyphs::Unicode)
                .push(Tone::Strong, format!("item-{i:02}"))
                .plain("  ready")
        })
        .collect();
    Doc::new().with(Rows::new(rows).pointing(Some(6)))
}

fn region_horizon_doc() -> Doc {
    Doc::new()
        .with(Headline::new(Mark::Done, "workspace", "all clear"))
        .with(Horizon::faint())
}

fn region_key_list_doc() -> Doc {
    Doc::new().with(
        KeyList::new()
            .said("Shortcuts")
            .arrows("move")
            .key(Stroke::Enter, "open")
            .key(Stroke::Decline, "back")
            .key(Stroke::Char('q'), "quit"),
    )
}

/// Reference 200-row list application used by catalog stories and performance
/// benchmarks.
#[derive(Debug, Clone)]
pub struct Catalog200App {
    pub selected: usize,
    pub total: usize,
    pub overlay_open: bool,
}

impl Default for Catalog200App {
    fn default() -> Self {
        Self::new()
    }
}

impl Catalog200App {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            selected: 0,
            total: 200,
            overlay_open: false,
        }
    }
}

impl App for Catalog200App {
    type News = ();
    type Effect = ();

    fn update(&mut self, input: Input<()>) -> Step<()> {
        match input {
            Input::Key(Stroke::Decline) if self.overlay_open => {
                self.overlay_open = false;
                Step::handled()
            }
            Input::Key(_) if self.overlay_open => Step::ignored(),
            Input::Key(Stroke::Down) => {
                self.selected = (self.selected + 1).min(self.total.saturating_sub(1));
                Step::handled()
            }
            Input::Key(Stroke::Up) => {
                self.selected = self.selected.saturating_sub(1);
                Step::handled()
            }
            Input::Key(Stroke::Char('?')) => {
                self.overlay_open = true;
                Step::handled()
            }
            Input::Pick(part) => {
                if let Some(seg) = part.as_str().rsplit('/').next()
                    && let Some(idx_str) = seg.strip_prefix("row-")
                    && let Ok(idx) = idx_str.parse::<usize>()
                    && idx < self.total
                {
                    self.selected = idx;
                    Step::handled()
                } else {
                    Step::ignored()
                }
            }
            Input::Key(Stroke::Char('q')) | Input::Key(Stroke::Interrupt) => {
                Step::leave(Leaving::Done)
            }
            Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
                Step::handled()
            }
            _ => Step::ignored(),
        }
    }

    fn view(&self, on: &View) -> Screen {
        let rows: Vec<Line> = (0..self.total)
            .map(|i| {
                let pointed = i == self.selected;
                Line::pointed(pointed, on.glyphs)
                    .push(
                        if pointed { Tone::Strong } else { Tone::Plain },
                        format!("row-{i:03}"),
                    )
                    .push(Tone::Muted, format!("  item {i} of {}", self.total))
            })
            .collect();
        let main = Region::new(Doc::new().with(Rows::new(rows).pointing(Some(self.selected))))
            .titled(["Catalog"])
            .in_sight(Sight::FollowingPointer);
        let detail = Doc::new()
            .with(Headline::new(
                Mark::Done,
                format!("row-{:03}", self.selected),
                "selected",
            ))
            .with(Prose::new(
                "Detail view tracks the highlighted catalog row.",
            ));
        let mut screen = Screen::new(main)
            .title("Catalog 200")
            .trail(["surco", "catalog"])
            .legend(
                Legend::new()
                    .arrows("move")
                    .key(Stroke::Char('?'), "help")
                    .key(Stroke::Char('q'), "quit"),
            );
        if on.beside {
            screen = screen.side(
                Side::right(Region::new(detail).titled(["Detail"])).width(SideWidth::Standard),
            );
        }
        if self.overlay_open {
            screen = screen.overlay(
                Overlay::new(
                    "Help",
                    Doc::new().with(Prose::new("Use arrow keys to navigate, q to quit.")),
                )
                .kind(OverlayKind::Box)
                .legend(Legend::new().key(Stroke::Decline, "close")),
            );
        }
        screen
    }
}

/// Interactive Canvas story application.
#[derive(Debug, Clone)]
pub struct CanvasApp {
    pub canvas: Canvas,
}

impl Default for CanvasApp {
    fn default() -> Self {
        Self::new()
    }
}

impl CanvasApp {
    #[must_use]
    pub fn new() -> Self {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("plan", "Plan").with_mark(Mark::Done))
            .with_node(Node::new("build", "Build").with_mark(Mark::Running))
            .with_node(Node::new("ship", "Ship"))
            .with_edge(Edge::new(0, 1).with_label("ok"))
            .with_edge(Edge::new(1, 2));
        Self {
            canvas: Canvas::new(chart),
        }
    }
}

impl App for CanvasApp {
    type News = ();
    type Effect = ();

    fn update(&mut self, input: Input<()>) -> Step<()> {
        match input {
            Input::Key(Stroke::Char('q')) | Input::Key(Stroke::Interrupt) => {
                Step::leave(Leaving::Done)
            }
            Input::Key(Stroke::Decline) => {
                if self.canvas.connecting_from().is_some() || self.canvas.chosen().is_some() {
                    let _ = self.canvas.take(CanvasInput::Key(Stroke::Decline));
                    Step::handled()
                } else {
                    Step::ignored()
                }
            }
            Input::Key(stroke)
                if matches!(
                    stroke,
                    Stroke::Tab
                        | Stroke::BackTab
                        | Stroke::Left
                        | Stroke::Right
                        | Stroke::Up
                        | Stroke::Down
                        | Stroke::Enter
                        | Stroke::Char('c' | 'a')
                        | Stroke::Delete
                        | Stroke::Backspace
                ) =>
            {
                let _ = self.canvas.take(CanvasInput::Key(stroke));
                Step::handled()
            }
            Input::Canvas(_, ci) => {
                let _ = self.canvas.take(ci);
                Step::handled()
            }
            Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
                Step::handled()
            }
            _ => Step::ignored(),
        }
    }

    fn view(&self, _on: &View) -> Screen {
        Screen::new(Region::new(Doc::new().with(self.canvas.clone())).titled(["Canvas"]))
            .title("Canvas")
            .trail(["surco", "canvas"])
            .legend(
                Legend::new()
                    .key(Stroke::Tab, "next")
                    .key(Stroke::Char('c'), "connect")
                    .key(Stroke::Char('q'), "quit"),
            )
    }

    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        Doc::new().with(Prose::new(surco_core::words::room_needed(least, has)))
    }
}

/// Interactive multi-control form application demonstrating stable `PartId`
/// scoping (`Doc::with_named`) across `Select` (`Chips` and `Dropdown`),
/// `Toggle`, and inline `TypedAnswer` fields on terminal, web, and desktop.
#[derive(Debug, Clone)]
pub struct InteractiveFormApp {
    pub channel: String,
    pub target: String,
    pub dry_run: bool,
    pub tag: TextField,
    pub summary: TextField,
    pub active: usize,
    pub posture: Posture,
    pub reset_count: usize,
    pub confirmed: bool,
    pub last_focused: Option<PartId>,
}

impl Default for InteractiveFormApp {
    fn default() -> Self {
        Self::new()
    }
}

impl InteractiveFormApp {
    pub const CHANNELS: [(&'static str, &'static str); 3] = [
        ("stable", "Stable"),
        ("beta", "Beta"),
        ("nightly", "Nightly"),
    ];
    pub const TARGETS: [(&'static str, &'static str); 3] = [
        ("dev", "Development"),
        ("staging", "Staging"),
        ("prod", "Production"),
    ];

    #[must_use]
    pub fn new() -> Self {
        Self {
            channel: String::new(),
            target: String::new(),
            dry_run: false,
            tag: TextField::default(),
            summary: TextField::default(),
            active: 0,
            posture: Posture::Terminal,
            reset_count: 0,
            confirmed: false,
            last_focused: None,
        }
    }

    fn cycle_option(current: &str, opts: &[(&str, &str)], forward: bool) -> String {
        let len = opts.len();
        if len == 0 {
            return String::new();
        }
        let next = match opts.iter().position(|(v, _)| *v == current) {
            Some(i) if forward => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None if forward => 0,
            None => len - 1,
        };
        opts[next].0.to_string()
    }

    fn active_part(&self) -> PartId {
        match self.active {
            0 => PartId::new("main/doc/channel/select"),
            1 => PartId::new("main/doc/target/select"),
            2 => PartId::new("main/doc/dry-run/toggle"),
            3 => PartId::new("main/doc/tag/input"),
            _ => PartId::new("main/doc/summary/input"),
        }
    }
}

impl App for InteractiveFormApp {
    type News = ();
    type Effect = ();

    fn update(&mut self, input: Input<()>) -> Step<()> {
        match input {
            Input::Posture(posture) => {
                self.posture = posture;
                Step::handled()
            }
            Input::Select { field, value } => match field.as_str() {
                "main/doc/channel/select" if Self::CHANNELS.iter().any(|(v, _)| *v == value) => {
                    self.channel = value;
                    self.active = 0;
                    Step::handled()
                }
                "main/doc/target/select" if Self::TARGETS.iter().any(|(v, _)| *v == value) => {
                    self.target = value;
                    self.active = 1;
                    Step::handled()
                }
                _ => Step::ignored(),
            },
            Input::Toggle { field, checked } => {
                if field.as_str() == "main/doc/dry-run/toggle" {
                    self.dry_run = checked;
                    self.active = 2;
                    Step::handled()
                } else {
                    Step::ignored()
                }
            }
            Input::Edit {
                field,
                value,
                selection,
            } => match field.as_str() {
                "main/doc/tag/input" => {
                    self.tag.set(value, selection);
                    self.active = 3;
                    Step::handled()
                }
                "main/doc/summary/input" => {
                    self.summary.set(value, selection);
                    self.active = 4;
                    Step::handled()
                }
                _ => Step::ignored(),
            },
            Input::Focus(part) => {
                self.last_focused = Some(part.clone());
                match part.as_str() {
                    "main/doc/channel/select" => self.active = 0,
                    "main/doc/target/select" => self.active = 1,
                    "main/doc/dry-run/toggle" => self.active = 2,
                    "main/doc/tag/input" => self.active = 3,
                    "main/doc/summary/input" => self.active = 4,
                    _ => {}
                }
                Step::handled()
            }
            Input::Key(Stroke::Tab) => {
                self.active = (self.active + 1) % 5;
                Step::handled()
            }
            Input::Key(Stroke::BackTab) => {
                self.active = (self.active + 4) % 5;
                Step::handled()
            }
            Input::Key(Stroke::Enter) => {
                self.confirmed = true;
                Step::handled()
            }
            Input::Key(Stroke::Decline) => {
                if self.active >= 3 {
                    self.active = 0;
                    Step::handled()
                } else {
                    Step::leave(Leaving::Done)
                }
            }
            Input::Key(Stroke::Interrupt) => Step::leave(Leaving::Interrupted),
            Input::Key(Stroke::Char('q'))
                if self.posture != Posture::Terminal || self.active < 3 =>
            {
                Step::leave(Leaving::Done)
            }
            Input::Key(Stroke::Char('r'))
                if self.posture != Posture::Terminal || self.active < 3 =>
            {
                self.channel.clear();
                self.target.clear();
                self.dry_run = false;
                self.tag = TextField::default();
                self.summary = TextField::default();
                self.confirmed = false;
                self.reset_count += 1;
                Step::handled()
            }
            Input::Key(Stroke::Left | Stroke::Right) if self.active == 0 => {
                let fwd = matches!(input, Input::Key(Stroke::Right));
                self.channel = Self::cycle_option(&self.channel, &Self::CHANNELS, fwd);
                Step::handled()
            }
            Input::Key(Stroke::Left | Stroke::Right) if self.active == 1 => {
                let fwd = matches!(input, Input::Key(Stroke::Right));
                self.target = Self::cycle_option(&self.target, &Self::TARGETS, fwd);
                Step::handled()
            }
            Input::Key(Stroke::Char(' ')) if self.active == 2 => {
                self.dry_run = !self.dry_run;
                Step::handled()
            }
            Input::Key(stroke) if self.posture == Posture::Terminal && self.active == 3 => {
                let _ = self.tag.press(stroke);
                Step::handled()
            }
            Input::Key(stroke) if self.posture == Posture::Terminal && self.active == 4 => {
                let _ = self.summary.press(stroke);
                Step::handled()
            }
            Input::Paste(text) if self.posture == Posture::Terminal && self.active == 3 => {
                self.tag.paste(&text);
                Step::handled()
            }
            Input::Paste(text) if self.posture == Posture::Terminal && self.active == 4 => {
                self.summary.paste(&text);
                Step::handled()
            }
            Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => Step::handled(),
            _ => Step::ignored(),
        }
    }

    fn view(&self, _on: &View) -> Screen {
        let mut channel_sel = Select::new("Channel", Self::CHANNELS)
            .style(SelectStyle::Chips)
            .placeholder("Choose channel")
            .hint("Release cadence")
            .focused(self.active == 0);
        if self.channel.is_empty() {
            channel_sel = channel_sel.unselected();
        } else {
            channel_sel = channel_sel.selected(&self.channel);
        }

        let mut target_sel = Select::new("Target", Self::TARGETS)
            .style(SelectStyle::Dropdown)
            .placeholder("Select target")
            .hint("Deployment environment")
            .focused(self.active == 1);
        if self.target.is_empty() {
            target_sel = target_sel.unselected();
        } else {
            target_sel = target_sel.selected(&self.target);
        }

        let toggle = Toggle::new("Dry run", self.dry_run)
            .hint("Preview changes without writing")
            .focused(self.active == 2);

        let tag_field = TypedAnswer::new(
            Line::new().push(Tone::Strong, "Release tag"),
            TypedRow::from_field("> ", &self.tag),
        )
        .placeholder("v0.3.0")
        .focused(self.active == 3)
        .part("input");

        let summary_field = TypedAnswer::new(
            Line::new().push(Tone::Strong, "Summary"),
            TypedRow::from_field("> ", &self.summary),
        )
        .placeholder("Short release summary")
        .focused(self.active == 4)
        .part("input");

        let doc = Doc::new()
            .with_named("channel", channel_sel)
            .with_named("target", target_sel)
            .with_named("dry-run", toggle)
            .with_named("tag", tag_field)
            .with_named("summary", summary_field);

        let legend = if self.active >= 3 {
            Legend::new()
                .key(Stroke::Tab, "next")
                .key(Stroke::Enter, "confirm")
                .key(Stroke::Decline, "blur")
        } else {
            Legend::new()
                .key(Stroke::Tab, "next")
                .key(Stroke::Enter, "confirm")
                .key(Stroke::Char('r'), "reset")
                .key(Stroke::Char('q'), "quit")
        };

        let mut screen = Screen::new(
            Region::new(doc)
                .titled(["Interactive Form"])
                .in_sight(Sight::FollowingPointer),
        )
        .title("Interactive Form")
        .trail(["surco", "forms"])
        .legend(legend)
        .focus(Some(self.active_part()));

        if self.confirmed {
            screen = screen.noted(Noted::new(
                Mark::Done,
                format!(
                    "confirmed: channel={} target={} dry_run={} tag={}",
                    self.channel,
                    self.target,
                    self.dry_run,
                    self.tag.value()
                ),
            ));
        }

        screen
    }
}
