//! The Surco Studio interactive application written directly on [`surco_core::App`].

use surco_catalog::{ErasedApp, ErasedPrompt, Family, Story, StoryKind, catalog};
use surco_core::components::{
    Code, Heading, Legend, Noted, Overlay, OverlayKind, Prose, Region, Rows, Side, SideWidth,
};
use surco_core::{
    App, Asked, Depth, Doc, Input, Leaving, Line, Mark, Press, Screen, Sight, Step, Stroke, Tone,
    View,
};

enum ActiveMode {
    Browse,
    Prompt {
        prompt: Box<dyn ErasedPrompt>,
        last_answer: Option<String>,
    },
    App {
        app: Box<dyn ErasedApp>,
    },
}

/// Interactive Surco catalog application running identically on terminal,
/// browser, and desktop hosts.
pub struct StudioApp {
    stories: Vec<Story>,
    selected: usize,
    depth: Depth,
    show_source: bool,
    help_open: bool,
    mode: ActiveMode,
    notice: Option<Noted>,
}

impl Default for StudioApp {
    fn default() -> Self {
        Self::new()
    }
}

impl StudioApp {
    /// Creates a [`StudioApp`] loaded with the full canonical [`catalog`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            stories: catalog(),
            selected: 0,
            depth: Depth::Full,
            show_source: false,
            help_open: false,
            mode: ActiveMode::Browse,
            notice: None,
        }
    }

    /// Returns the currently highlighted [`Story`].
    #[must_use]
    pub fn current_story(&self) -> Option<&Story> {
        self.stories.get(self.selected)
    }

    /// Returns `true` when an interactive prompt or application story is active.
    #[must_use]
    pub fn is_acting(&self) -> bool {
        !matches!(self.mode, ActiveMode::Browse)
    }

    /// Selects a story by index, resetting any active interactive mode.
    pub fn select(&mut self, index: usize) {
        if !self.stories.is_empty() {
            self.selected = index.min(self.stories.len() - 1);
            self.mode = ActiveMode::Browse;
        }
    }

    fn cycle_depth(&mut self) {
        self.depth = match self.depth {
            Depth::Glance => Depth::Full,
            Depth::Full => Depth::Dig,
            Depth::Dig => Depth::Glance,
        };
    }

    fn enter_selected(&mut self) {
        let Some(story) = self.stories.get(self.selected) else {
            return;
        };
        match story.kind {
            StoryKind::Prompt { build, .. } => {
                self.mode = ActiveMode::Prompt {
                    prompt: build(),
                    last_answer: None,
                };
                self.notice = None;
            }
            StoryKind::Application { build, .. } => {
                let (mut app, _) = build();
                let _ = app.update(Input::Posture(surco_core::Posture::Terminal));
                self.mode = ActiveMode::App { app };
                self.notice = None;
            }
            StoryKind::Document(_) | StoryKind::Region { .. } => {
                self.show_source = !self.show_source;
            }
        }
    }

    fn jump_family(&mut self, forward: bool) {
        if self.stories.is_empty() {
            return;
        }
        let current_fam = self.stories[self.selected].family;
        let len = self.stories.len();
        for step in 1..=len {
            let idx = if forward {
                (self.selected + step) % len
            } else {
                (self.selected + len - step) % len
            };
            if self.stories[idx].family != current_fam {
                self.selected = idx;
                self.mode = ActiveMode::Browse;
                break;
            }
        }
    }
}

impl App for StudioApp {
    type News = ();
    type Effect = ();

    fn update(&mut self, input: Input<()>) -> Step<()> {
        if self.help_open {
            return match input {
                Input::Key(Stroke::Decline) | Input::Key(Stroke::Char('?')) => {
                    self.help_open = false;
                    Step::handled()
                }
                Input::Key(Stroke::Interrupt) => Step::leave(Leaving::Interrupted),
                Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
                    Step::handled()
                }
                _ => Step::ignored(),
            };
        }

        // Delegate inputs when a prompt or nested application story is active.
        match &mut self.mode {
            ActiveMode::Prompt { prompt, .. } => {
                let asked = match input {
                    Input::Key(s) => Some(Asked::Key(s)),
                    Input::Paste(p) => Some(Asked::Paste(p)),
                    Input::Pick(id) => Some(Asked::Pick(id)),
                    Input::Edit {
                        field,
                        value,
                        selection,
                    } => Some(Asked::Edit {
                        field,
                        value,
                        selection,
                    }),
                    Input::Select { field, value } => Some(Asked::Select { field, value }),
                    Input::Toggle { field, checked } => Some(Asked::Toggle { field, checked }),
                    Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
                        return Step::handled();
                    }
                    _ => None,
                };
                if let Some(a) = asked {
                    match prompt.take(a) {
                        Press::Stay | Press::Moved => return Step::handled(),
                        Press::Answer(ans) => {
                            self.notice = Some(Noted::new(Mark::Done, format!("answered: {ans}")));
                            self.mode = ActiveMode::Browse;
                            return Step::handled();
                        }
                        Press::Decline => {
                            self.notice = Some(Noted::new(Mark::Stopped, "prompt declined"));
                            self.mode = ActiveMode::Browse;
                            return Step::handled();
                        }
                        Press::Interrupt => {
                            self.notice = Some(Noted::new(Mark::Stopped, "prompt cancelled"));
                            self.mode = ActiveMode::Browse;
                            return Step::handled();
                        }
                    }
                }
                return Step::ignored();
            }
            ActiveMode::App { app } => match input {
                Input::Key(Stroke::Decline) => {
                    self.mode = ActiveMode::Browse;
                    self.notice = Some(Noted::new(Mark::Done, "returned to catalog"));
                    return Step::handled();
                }
                Input::Key(Stroke::Interrupt) => return Step::leave(Leaving::Interrupted),
                Input::Key(stroke) => {
                    let step = app.update(Input::Key(stroke));
                    if step
                        .asks
                        .iter()
                        .any(|a| matches!(a, surco_core::Ask::Leave(_)))
                    {
                        self.mode = ActiveMode::Browse;
                        self.notice = Some(Noted::new(Mark::Done, "story application exited"));
                    }
                    return Step {
                        effects: Vec::new(),
                        asks: Vec::new(),
                        handled: step.handled,
                    };
                }
                Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
                    return Step::handled();
                }
                _ => return Step::ignored(),
            },
            ActiveMode::Browse => {}
        }

        match input {
            Input::Key(Stroke::Down) | Input::Key(Stroke::Char('j')) => {
                if !self.stories.is_empty() {
                    self.selected = (self.selected + 1).min(self.stories.len() - 1);
                }
                Step::handled()
            }
            Input::Key(Stroke::Up) | Input::Key(Stroke::Char('k')) => {
                self.selected = self.selected.saturating_sub(1);
                Step::handled()
            }
            Input::Key(Stroke::Tab) => {
                self.jump_family(true);
                Step::handled()
            }
            Input::Key(Stroke::BackTab) => {
                self.jump_family(false);
                Step::handled()
            }
            Input::Key(Stroke::Enter) => {
                self.enter_selected();
                Step::handled()
            }
            Input::Key(Stroke::Char('s')) => {
                self.show_source = !self.show_source;
                Step::handled()
            }
            Input::Key(Stroke::Char('d')) => {
                self.cycle_depth();
                Step::handled()
            }
            Input::Key(Stroke::Char('?')) => {
                self.help_open = true;
                Step::handled()
            }
            Input::Key(Stroke::Char('q')) => Step::leave(Leaving::Done),
            Input::Key(Stroke::Interrupt) => Step::leave(Leaving::Interrupted),
            Input::Pick(part) => {
                if let Some(idx_str) = part.as_str().strip_prefix("story-")
                    && let Ok(idx) = idx_str.parse::<usize>()
                {
                    self.select(idx);
                    return Step::handled();
                }
                Step::ignored()
            }
            Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
                Step::handled()
            }
            _ => Step::ignored(),
        }
    }

    fn view(&self, on: &View) -> Screen {
        // When an embedded application story is running live, show its screen directly.
        if let ActiveMode::App { app } = &self.mode {
            let mut inner = app.view(on);
            inner.legend = inner.legend.key(Stroke::Decline, "catalog");
            return inner;
        }

        let story = self.current_story();
        let story_title = story.map_or("Catalog", |s| s.title);
        let family_label = story.map_or("Catalog", |s| s.family.label());

        let main_doc = match &self.mode {
            ActiveMode::Prompt {
                prompt,
                last_answer,
            } => {
                let mut doc = prompt.doc();
                if let Some(ans) = last_answer {
                    doc = doc.with(Noted::new(Mark::Done, ans.as_str()));
                }
                doc
            }
            ActiveMode::Browse | ActiveMode::App { .. } => {
                let mut doc = match story {
                    Some(s) => match s.kind {
                        StoryKind::Document(build) => build().at_depth(self.depth),
                        StoryKind::Region { build, .. } => build().at_depth(self.depth),
                        StoryKind::Prompt { build, .. } => build().doc().at_depth(self.depth),
                        StoryKind::Application { build, .. } => {
                            let (mut app, _) = build();
                            let _ = app.update(Input::Posture(on.posture));
                            let scr = app.view(on);
                            scr.main.doc.at_depth(self.depth)
                        }
                    },
                    None => Doc::new().with(Prose::new("No catalog stories registered.")),
                };
                if self.show_source
                    && let Some(s) = story
                {
                    doc = doc.with(Heading::new("Source")).with(Code::whole(
                        s.id,
                        Some(format!("{} · depth: {}", s.family.label(), self.depth)),
                        s.source,
                    ));
                }
                doc
            }
        };

        let main_region = Region::new(main_doc).titled([story_title]);

        let list_rows: Vec<Line> = self
            .stories
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let pointed = idx == self.selected;
                let tag = match s.kind {
                    StoryKind::Document(_) => "",
                    StoryKind::Region { .. } => " [region]",
                    StoryKind::Prompt { .. } => " [prompt]",
                    StoryKind::Application { .. } => " [app]",
                };
                Line::pointed(pointed, on.glyphs)
                    .push(if pointed { Tone::Strong } else { Tone::Plain }, s.id)
                    .push(Tone::Muted, tag)
            })
            .collect();

        let sidebar =
            Region::new(Doc::new().with(Rows::new(list_rows).pointing(Some(self.selected))))
                .titled(["Catalog", &format!("{} stories", self.stories.len())])
                .in_sight(Sight::FollowingPointer);

        let legend = match &self.mode {
            ActiveMode::Prompt { .. } => Legend::new()
                .key(Stroke::Enter, "submit")
                .key(Stroke::Decline, "cancel"),
            _ => Legend::new()
                .arrows("story")
                .key(Stroke::Tab, "family")
                .key(Stroke::Enter, "act/source")
                .key(Stroke::Char('d'), format!("depth:{}", self.depth))
                .key(Stroke::Char('s'), "source")
                .key(Stroke::Char('?'), "help")
                .key(Stroke::Char('q'), "quit"),
        };

        let mut screen = Screen::new(main_region)
            .title(format!("Surco Studio — {story_title}"))
            .trail(["surco", family_label, story_title])
            .legend(legend);

        if on.beside && matches!(self.mode, ActiveMode::Browse) {
            screen = screen.side(Side::left(sidebar).width(SideWidth::Standard));
        }

        if let Some(noted) = &self.notice {
            screen = screen.noted(noted.clone());
        }

        if self.help_open {
            let fam_list = Family::ALL
                .iter()
                .map(|f| f.label())
                .collect::<Vec<_>>()
                .join(", ");
            screen = screen.overlay(
                Overlay::new(
                    "Surco Studio Help",
                    Doc::new()
                        .with(Prose::new(format!("Families: {fam_list}.")))
                        .with(Prose::new(
                            "Press Enter on a Prompt or Application story to interact live; Esc returns to the catalog.",
                        )),
                )
                .kind(OverlayKind::Box)
                .legend(Legend::new().key(Stroke::Decline, "close")),
            );
        }

        screen
    }
}
