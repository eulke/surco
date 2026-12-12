//! The Surco Studio interactive application written directly on [`surco_core::App`].
//!
//! Runs identically across terminal (`surco-tui`), browser (`surco-web`), and
//! desktop (`surco-desktop`) hosts. On `Posture::Terminal`, `Screen.chrome`
//! remains `None` and every control lives in the legend; on `Posture::Web` and
//! `Posture::Desktop`, `Screen.chrome` exposes depth (`Select`), source
//! (`Toggle`), drawer, popover, and notification controls.

use surco_core::components::{
    Code, Heading, Legend, Noted, Overlay, OverlayKind, Prose, Region, Rows, Select, Side,
    SideWidth, Toggle,
};
use surco_core::{
    App, Ask, Asked, Depth, Doc, Dropped, Input, Leaving, Line, Mark, NotifyAction, PartId,
    Posture, Press, Route, Screen, Sight, Step, Stroke, Tone, View,
};

use crate::{ErasedApp, ErasedPrompt, Family, Story, StoryKind, catalog};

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

#[derive(Debug, Clone, PartialEq, Eq)]
enum OpenOverlay {
    None,
    Help,
    Drawer,
    Popover { anchor: PartId },
}

/// Interactive Surco catalog application running identically on terminal,
/// browser, and desktop hosts.
pub struct StudioApp {
    stories: Vec<Story>,
    selected: usize,
    depth: Depth,
    show_source: bool,
    posture: Posture,
    overlay: OpenOverlay,
    mode: ActiveMode,
    notice: Option<Noted>,
    last_drop: Option<String>,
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
            posture: Posture::Terminal,
            overlay: OpenOverlay::None,
            mode: ActiveMode::Browse,
            notice: None,
            last_drop: None,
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

    /// Returns the last received [`Posture`].
    #[must_use]
    pub const fn posture(&self) -> Posture {
        self.posture
    }

    /// Selects a story by index, resetting any active interactive mode.
    pub fn select(&mut self, index: usize) {
        if !self.stories.is_empty() {
            self.selected = index.min(self.stories.len() - 1);
            self.mode = ActiveMode::Browse;
        }
    }

    /// Selects a story by its canonical id (e.g. `"facts/headline"`).
    pub fn select_by_id(&mut self, id: &str) -> bool {
        if let Some(idx) = self.stories.iter().position(|s| s.id == id) {
            self.select(idx);
            true
        } else {
            false
        }
    }

    fn parse_story_part(&self, part: &PartId) -> Option<usize> {
        let s = part.as_str();
        if let Some(idx_str) = s.strip_prefix("story-")
            && let Ok(idx) = idx_str.parse::<usize>()
            && idx < self.stories.len()
        {
            return Some(idx);
        }
        if s.starts_with("side/")
            && let Some(seg) = s.rsplit('/').next()
            && let Some(idx_str) = seg.strip_prefix("row-").or_else(|| seg.strip_prefix('r'))
            && let Ok(idx) = idx_str.parse::<usize>()
            && idx < self.stories.len()
        {
            return Some(idx);
        }
        None
    }

    fn current_route(&self) -> Route {
        let id = self.current_story().map_or("", |s| s.id);
        Route::push(format!("/story/{id}"))
    }

    fn navigate_step(&self) -> Step<()> {
        if self.posture == Posture::Terminal {
            Step::handled()
        } else {
            Step::handled().with_ask(Ask::Navigate(self.current_route()))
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
                let _ = app.update(Input::Posture(self.posture));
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
        if let Input::Posture(posture) = input {
            self.posture = posture;
            if let ActiveMode::App { app } = &mut self.mode {
                let _ = app.update(Input::Posture(posture));
            }
            return Step::handled();
        }

        if self.overlay != OpenOverlay::None {
            return match input {
                Input::Key(Stroke::Decline) => {
                    self.overlay = OpenOverlay::None;
                    Step::handled()
                }
                Input::Key(Stroke::Char('?')) if self.overlay == OpenOverlay::Help => {
                    self.overlay = OpenOverlay::None;
                    Step::handled()
                }
                Input::Key(Stroke::Char('i')) if self.overlay == OpenOverlay::Drawer => {
                    self.overlay = OpenOverlay::None;
                    Step::handled()
                }
                Input::Key(Stroke::Char('i'))
                    if matches!(self.overlay, OpenOverlay::Popover { .. })
                        && self.posture != Posture::Terminal =>
                {
                    self.overlay = OpenOverlay::Drawer;
                    Step::handled()
                }
                Input::Key(Stroke::Char('s'))
                    if matches!(self.overlay, OpenOverlay::Popover { .. }) =>
                {
                    self.show_source = !self.show_source;
                    self.overlay = OpenOverlay::None;
                    Step::handled()
                }
                Input::Key(Stroke::Char('o'))
                    if matches!(self.overlay, OpenOverlay::Popover { .. }) =>
                {
                    self.overlay = OpenOverlay::None;
                    Step::handled()
                }
                Input::Context(part) if matches!(self.overlay, OpenOverlay::Popover { .. }) => {
                    if let Some(idx) = self.parse_story_part(&part) {
                        self.select(idx);
                        self.overlay = OpenOverlay::Popover { anchor: part };
                        self.navigate_step()
                    } else {
                        Step::ignored()
                    }
                }
                Input::Key(Stroke::Interrupt) => Step::leave(Leaving::Interrupted),
                Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => Step::handled(),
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
                    Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => {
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
                Input::Key(Stroke::Interrupt) => return Step::leave(Leaving::Interrupted),
                Input::Key(Stroke::Decline) => {
                    let step = app.update(Input::Key(Stroke::Decline));
                    let left = step.asks.iter().any(|a| matches!(a, Ask::Leave(_)));
                    if left || !step.handled {
                        self.mode = ActiveMode::Browse;
                        self.notice = Some(Noted::new(Mark::Done, "returned to catalog"));
                    }
                    return Step::handled();
                }
                other => {
                    let step = match other {
                        Input::Key(stroke) => app.update(Input::Key(stroke)),
                        Input::Paste(p) => app.update(Input::Paste(p)),
                        Input::Pick(id) => app.update(Input::Pick(id)),
                        Input::Context(id) => app.update(Input::Context(id)),
                        Input::Edit {
                            field,
                            value,
                            selection,
                        } => app.update(Input::Edit {
                            field,
                            value,
                            selection,
                        }),
                        Input::Select { field, value } => {
                            app.update(Input::Select { field, value })
                        }
                        Input::Toggle { field, checked } => {
                            app.update(Input::Toggle { field, checked })
                        }
                        Input::Canvas(part, event) => app.update(Input::Canvas(part, event)),
                        Input::Drop { target, items } => app.update(Input::Drop { target, items }),
                        Input::Focus(part) => app.update(Input::Focus(part)),
                        Input::Closing(c) => app.update(Input::Closing(c)),
                        Input::Pulse(t) => app.update(Input::Pulse(t)),
                        Input::Laid(l) => app.update(Input::Laid(l)),
                        Input::Fits(b) => app.update(Input::Fits(b)),
                        Input::Navigate(r) => app.update(Input::Navigate(r)),
                        Input::Posture(p) => app.update(Input::Posture(p)),
                        Input::News(()) => return Step::ignored(),
                    };
                    if step.asks.iter().any(|a| matches!(a, Ask::Leave(_))) {
                        self.mode = ActiveMode::Browse;
                        self.notice = Some(Noted::new(Mark::Done, "story application exited"));
                    }
                    return Step {
                        effects: Vec::new(),
                        asks: Vec::new(),
                        handled: step.handled,
                    };
                }
            },
            ActiveMode::Browse => {}
        }

        match input {
            Input::Key(Stroke::Down) | Input::Key(Stroke::Char('j')) => {
                if !self.stories.is_empty() {
                    self.selected = (self.selected + 1).min(self.stories.len() - 1);
                }
                self.navigate_step()
            }
            Input::Key(Stroke::Up) | Input::Key(Stroke::Char('k')) => {
                self.selected = self.selected.saturating_sub(1);
                self.navigate_step()
            }
            Input::Key(Stroke::Tab) => {
                self.jump_family(true);
                self.navigate_step()
            }
            Input::Key(Stroke::BackTab) => {
                self.jump_family(false);
                self.navigate_step()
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
                self.overlay = OpenOverlay::Help;
                Step::handled()
            }
            Input::Key(Stroke::Char('i')) if self.posture != Posture::Terminal => {
                self.overlay = OpenOverlay::Drawer;
                Step::handled()
            }
            Input::Key(Stroke::Char('o')) if self.posture != Posture::Terminal => {
                self.overlay = OpenOverlay::Popover {
                    anchor: PartId::new("chrome/p0/select"),
                };
                Step::handled()
            }
            Input::Key(Stroke::Char('n')) if self.posture != Posture::Terminal => {
                let story_id = self.current_story().map_or("catalog", |s| s.id);
                self.notice = Some(Noted::new(Mark::Done, format!("notified: {story_id}")));
                Step::handled().with_ask(Ask::Notify {
                    id: format!("studio-{story_id}"),
                    title: "Surco Studio".to_string(),
                    body: format!("Inspecting {story_id}"),
                    action: Some(NotifyAction::Navigate(self.current_route())),
                })
            }
            Input::Key(Stroke::Char('q')) => Step::leave(Leaving::Done),
            Input::Key(Stroke::Interrupt) => Step::leave(Leaving::Interrupted),
            Input::Pick(part) => {
                if let Some(idx) = self.parse_story_part(&part) {
                    self.select(idx);
                    return self.navigate_step();
                }
                self.notice = Some(Noted::new(Mark::Done, format!("picked: {}", part.as_str())));
                Step::handled()
            }
            Input::Context(part) => {
                if let Some(idx) = self.parse_story_part(&part) {
                    self.select(idx);
                    self.overlay = OpenOverlay::Popover { anchor: part };
                    return self.navigate_step();
                }
                Step::ignored()
            }
            Input::Select { field, value } => {
                if field.as_str().contains("chrome")
                    && let Ok(depth) = value.parse::<Depth>()
                {
                    self.depth = depth;
                    return Step::handled();
                }
                self.notice = Some(Noted::new(Mark::Done, format!("selected: {value}")));
                Step::handled()
            }
            Input::Toggle { field, checked } => {
                if field.as_str().contains("chrome") {
                    self.show_source = checked;
                    return Step::handled();
                }
                self.notice = Some(Noted::new(Mark::Done, format!("toggled: {checked}")));
                Step::handled()
            }
            Input::Navigate(route) => {
                if let Some(id) = route.path.strip_prefix("/story/")
                    && self.select_by_id(id)
                {
                    return Step::handled();
                }
                Step::handled()
            }
            Input::Drop { target, items } => {
                let desc = match items.first() {
                    Some(Dropped::Text(text)) => {
                        format!("dropped text on {}: {text}", target.as_str())
                    }
                    Some(Dropped::Path(path)) => {
                        format!("dropped path on {}: {}", target.as_str(), path.display())
                    }
                    Some(Dropped::File { name, bytes }) => {
                        format!(
                            "dropped file on {}: {name} ({} bytes)",
                            target.as_str(),
                            bytes.len()
                        )
                    }
                    None => format!("dropped empty payload on {}", target.as_str()),
                };
                self.last_drop = Some(desc.clone());
                self.notice = Some(Noted::new(Mark::Done, desc));
                Step::handled()
            }
            Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => Step::handled(),
            _ => Step::ignored(),
        }
    }

    fn view(&self, on: &View) -> Screen {
        // When an embedded application story is running live, show its screen directly.
        if let ActiveMode::App { app } = &self.mode {
            let mut inner = app.view(on);
            if !inner
                .legend
                .0
                .iter()
                .any(|b| b.keys.primary_stroke() == Some(Stroke::Decline))
            {
                inner.legend = inner.legend.key(Stroke::Decline, "catalog");
            }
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
            _ => {
                let mut leg = Legend::new()
                    .arrows("story")
                    .key(Stroke::Tab, "family")
                    .key(Stroke::Enter, "act/source")
                    .key(Stroke::Char('d'), format!("depth:{}", self.depth))
                    .key(Stroke::Char('s'), "source");
                if on.posture != Posture::Terminal {
                    leg = leg
                        .key(Stroke::Char('i'), "inspector")
                        .key(Stroke::Char('o'), "options")
                        .key(Stroke::Char('n'), "notify");
                }
                leg.key(Stroke::Char('?'), "help")
                    .key(Stroke::Char('q'), "quit")
            }
        };

        let mut screen = Screen::new(main_region)
            .title(format!("Surco Studio — {story_title}"))
            .trail(["surco", family_label, story_title])
            .legend(legend);

        if on.posture != Posture::Terminal && matches!(self.mode, ActiveMode::Browse) {
            let depth_val = self.depth.to_string();
            let chrome = Doc::new()
                .with(
                    Select::new(
                        "depth",
                        [("glance", "Glance"), ("full", "Full"), ("dig", "Dig")],
                    )
                    .selected(depth_val),
                )
                .with(Toggle::new("source", self.show_source));
            screen = screen.chrome(chrome);
        }

        if on.beside && matches!(self.mode, ActiveMode::Browse) {
            screen = screen.side(Side::left(sidebar).width(SideWidth::Standard));
        }

        if let Some(noted) = &self.notice {
            screen = screen.noted(noted.clone());
        }

        match &self.overlay {
            OpenOverlay::None => {}
            OpenOverlay::Help => {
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
            OpenOverlay::Drawer => {
                let detail = story.map_or_else(
                    || "No story selected.".to_string(),
                    |s| {
                        format!(
                            "Story {} in family {} at depth {}.",
                            s.id,
                            s.family.label(),
                            self.depth
                        )
                    },
                );
                screen = screen.overlay(
                    Overlay::new(
                        "Story Inspector",
                        Doc::new().with(Prose::new(detail)).with(Prose::new(
                            self.last_drop.clone().unwrap_or_else(|| {
                                "Drop files or text onto any region.".to_string()
                            }),
                        )),
                    )
                    .kind(OverlayKind::Drawer)
                    .legend(Legend::new().key(Stroke::Decline, "close")),
                );
            }
            OpenOverlay::Popover { anchor } => {
                let effective_anchor = if anchor.as_str().starts_with("side/") && !on.beside {
                    PartId::new("chrome/p0/select")
                } else {
                    anchor.clone()
                };
                let is_story_context =
                    anchor.as_str().starts_with("side/") || anchor.as_str().starts_with("story-");
                let (pop_title, pop_body, pop_legend) = if is_story_context {
                    let story_id = story.map_or("catalog", |s| s.id);
                    let mut leg = Legend::new().key(Stroke::Char('s'), "source");
                    if on.posture != Posture::Terminal {
                        leg = leg.key(Stroke::Char('i'), "inspector");
                    }
                    leg = leg.key(Stroke::Decline, "close");
                    (
                        format!("Actions — {story_title}"),
                        format!("Secondary actions for {story_id}."),
                        leg,
                    )
                } else {
                    (
                        "Quick Actions".to_string(),
                        "Use depth and source controls in the top chrome bar, or press Esc to close."
                            .to_string(),
                        Legend::new().key(Stroke::Decline, "close"),
                    )
                };
                screen = screen.overlay(
                    Overlay::new(pop_title, Doc::new().with(Prose::new(pop_body)))
                        .kind(OverlayKind::Popover {
                            anchor: effective_anchor,
                        })
                        .legend(pop_legend),
                );
            }
        }

        screen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_input_opens_anchored_popover_for_story_row_and_ignores_other_parts() {
        let mut app = StudioApp::new();
        let _ = app.update(Input::Posture(Posture::Web));

        // Unhandled part must return Step::ignored() so graphical hosts keep native menus.
        let ignored = app.update(Input::Context(PartId::new("chrome-bar")));
        assert!(!ignored.handled);
        let view = View {
            posture: Posture::Web,
            beside: true,
            ..View::default()
        };
        assert!(app.view(&view).overlay.is_none());

        // Secondary click on sidebar story row 1 opens an anchored Popover on that row.
        let row_part = PartId::new("side/doc/p0/row-1");
        let handled = app.update(Input::Context(row_part.clone()));
        assert!(handled.handled);
        assert_eq!(app.current_story().map(|s| s.id), Some(app.stories[1].id));
        let screen = app.view(&view);
        let overlay = screen.overlay.expect("popover opened");
        assert_eq!(overlay.kind, OverlayKind::Popover { anchor: row_part });

        // Pressing Escape dismisses cleanly.
        let closed = app.update(Input::Key(Stroke::Decline));
        assert!(closed.handled);
        assert!(app.view(&view).overlay.is_none());
    }

    #[test]
    fn embedded_app_receives_escape_before_studio_exits_to_catalog() {
        let view = View {
            posture: Posture::Web,
            beside: true,
            ..View::default()
        };

        // 1. Catalog200App: `?` opens Help overlay; first Esc closes overlay (stays in app),
        //    second Esc returns to catalog. Also Pick(".../row-150") selects row 150.
        let mut studio = StudioApp::new();
        let _ = studio.update(Input::Posture(Posture::Web));
        assert!(studio.select_by_id("applications/catalog-200"));
        let _ = studio.update(Input::Key(Stroke::Enter));
        assert!(studio.is_acting());

        let _ = studio.update(Input::Pick(PartId::new("main/doc/p0/row-150")));
        let _ = studio.update(Input::Key(Stroke::Char('?')));
        assert!(studio.view(&view).overlay.is_some());

        let _ = studio.update(Input::Key(Stroke::Decline));
        assert!(
            studio.is_acting(),
            "first Esc must dismiss Catalog200App overlay instead of leaving app"
        );
        assert!(studio.view(&view).overlay.is_none());

        let _ = studio.update(Input::Key(Stroke::Decline));
        assert!(
            !studio.is_acting(),
            "second Esc when inner app ignores Decline must return to catalog"
        );

        // 2. InteractiveFormApp: focused text field blurs on first Esc, exits on second Esc.
        assert!(studio.select_by_id("applications/interactive-form"));
        let _ = studio.update(Input::Key(Stroke::Enter));
        assert!(studio.is_acting());
        let _ = studio.update(Input::Focus(PartId::new("main/doc/tag/input")));
        let _ = studio.update(Input::Key(Stroke::Decline));
        assert!(
            studio.is_acting(),
            "first Esc must blur text field in InteractiveFormApp"
        );
        let _ = studio.update(Input::Key(Stroke::Decline));
        assert!(
            !studio.is_acting(),
            "second Esc must leave InteractiveFormApp back to catalog"
        );

        // 3. CanvasApp: unhandled browser chords (Cmd+R / Cmd+C) return handled == false.
        let mut canvas = crate::CanvasApp::new();
        let cmd_r = canvas.update(Input::Key(Stroke::Chord(
            surco_core::prompt::Mods::CMD,
            surco_core::prompt::Key::Char('r'),
        )));
        assert!(
            !cmd_r.handled,
            "CanvasApp must ignore unhandled modifier chords so native browser shortcuts work"
        );
    }
}
