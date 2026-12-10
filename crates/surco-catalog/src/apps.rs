//! Region, Prompt, and Application stories (including the 200-row catalog
//! benchmark screen and interactive Canvas application).

use surco_core::canvas::{Canvas, CanvasInput};
use surco_core::components::{
    ChoiceRow, Feed, FeedRow, Headline, Horizon, KeyList, Legend, Overlay, OverlayKind, Prose,
    Region, Rows, Select, Side, SideWidth, Toggle,
};
use surco_core::diagram::{Direction, Edge, Flowchart, Node};
use surco_core::{
    App, Asked, ChoiceListPrompt, Doc, Input, Leaving, Line, Mark, Screen, SelectPrompt, Sight,
    Step, Stroke, TogglePrompt, Tone, TypedAnswerPrompt, View, WordChoicePrompt,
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
            Input::Key(stroke) => {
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
