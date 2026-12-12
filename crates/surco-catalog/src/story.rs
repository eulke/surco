//! Reusable story types shared by `surco-catalog`, `surco-test`,
//! `surco-studio`, and downstream products.

use std::any::Any;
use std::time::Duration;

use surco_core::{App, Asked, Asks, Doc, Input, Mailbox, Performs, Press, Screen, Step, View};

/// Family grouping in the catalog and studio sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    Facts,
    Document,
    State,
    Keys,
    Composition,
    Asked,
    Drawing,
    Regions,
    Prompts,
    Applications,
}

impl Family {
    /// All families in canonical display order.
    pub const ALL: [Self; 10] = [
        Self::Facts,
        Self::Document,
        Self::State,
        Self::Keys,
        Self::Composition,
        Self::Asked,
        Self::Drawing,
        Self::Regions,
        Self::Prompts,
        Self::Applications,
    ];

    /// Human-readable label shown in the studio sidebar and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Facts => "Facts",
            Self::Document => "Document",
            Self::State => "State",
            Self::Keys => "Keys",
            Self::Composition => "Composition",
            Self::Asked => "Asked",
            Self::Drawing => "Drawing",
            Self::Regions => "Regions",
            Self::Prompts => "Prompts",
            Self::Applications => "Applications",
        }
    }

    /// Lowercase path segment used for golden subdirectories.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Facts => "facts",
            Self::Document => "document",
            Self::State => "state",
            Self::Keys => "keys",
            Self::Composition => "composition",
            Self::Asked => "asked",
            Self::Drawing => "drawing",
            Self::Regions => "regions",
            Self::Prompts => "prompts",
            Self::Applications => "applications",
        }
    }
}

/// Type-erased interactive prompt so prompts with different `Answer` types sit
/// in one catalog list.
pub trait ErasedPrompt {
    fn take(&mut self, input: Asked) -> Press<String>;
    fn doc(&self) -> Doc;
}

/// Wrapper implementing [`ErasedPrompt`] for any `Asks` whose `Answer: Debug`.
pub struct BoxedPrompt<P>(pub P);

impl<P> ErasedPrompt for BoxedPrompt<P>
where
    P: Asks,
    P::Answer: std::fmt::Debug,
{
    fn take(&mut self, input: Asked) -> Press<String> {
        match self.0.take(input) {
            Press::Stay => Press::Stay,
            Press::Moved => Press::Moved,
            Press::Answer(a) => Press::Answer(format!("{a:?}")),
            Press::Decline => Press::Decline,
            Press::Interrupt => Press::Interrupt,
        }
    }

    fn doc(&self) -> Doc {
        self.0.doc()
    }
}

/// Type-erased news payload for heterogeneous catalog [`App`] stories.
pub type StoryNews = Box<dyn Any + Send>;

/// Type-erased effect payload for heterogeneous catalog [`App`] stories.
pub type StoryEffect = Box<dyn Any + Send>;

/// Object-safe wrapper around an [`App`] so applications with distinct `News`
/// and `Effect` types share one catalog list and run live in `surco-studio`.
pub trait ErasedApp: Send {
    fn update(&mut self, input: Input<StoryNews>) -> Step<StoryEffect>;
    fn view(&self, on: &View) -> Screen;
    fn pulse(&self) -> Option<Duration> {
        None
    }
    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc;
}

/// Object-safe performer paired with an [`ErasedApp`].
pub trait ErasedPerformer: Send {
    fn perform(&mut self, effect: StoryEffect, news: &Mailbox<StoryNews>);
}

/// No-op erased performer for pure catalog applications.
#[derive(Debug, Default)]
pub struct NoopErasedPerformer;

impl ErasedPerformer for NoopErasedPerformer {
    fn perform(&mut self, _effect: StoryEffect, _news: &Mailbox<StoryNews>) {}
}

/// Adapts any `App<News = (), Effect = ()>` into an [`ErasedApp`].
pub struct PureApp<A>(pub A);

impl<A> ErasedApp for PureApp<A>
where
    A: App<News = (), Effect = ()> + Send,
{
    fn update(&mut self, input: Input<StoryNews>) -> Step<StoryEffect> {
        let mapped = match input {
            Input::Key(s) => Input::Key(s),
            Input::Paste(p) => Input::Paste(p),
            Input::Pick(id) => Input::Pick(id),
            Input::Context(id) => Input::Context(id),
            Input::Edit {
                field,
                value,
                selection,
            } => Input::Edit {
                field,
                value,
                selection,
            },
            Input::Select { field, value } => Input::Select { field, value },
            Input::Toggle { field, checked } => Input::Toggle { field, checked },
            Input::Focus(id) => Input::Focus(id),
            Input::Canvas(id, c) => Input::Canvas(id, c),
            Input::Drop { target, items } => Input::Drop { target, items },
            Input::Navigate(r) => Input::Navigate(r),
            Input::Laid(l) => Input::Laid(l),
            Input::Fits(f) => Input::Fits(f),
            Input::Posture(p) => Input::Posture(p),
            Input::Pulse(t) => Input::Pulse(t),
            Input::News(_) => Input::News(()),
            Input::Closing(c) => Input::Closing(c),
        };
        let step = self.0.update(mapped);
        Step {
            effects: step
                .effects
                .into_iter()
                .map(|()| Box::new(()) as StoryEffect)
                .collect(),
            asks: step.asks,
            handled: step.handled,
        }
    }

    fn view(&self, on: &View) -> Screen {
        self.0.view(on)
    }

    fn pulse(&self) -> Option<Duration> {
        self.0.pulse()
    }

    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        self.0.room_needed(least, has)
    }
}

/// Wrapper implementing [`App`] for a boxed [`ErasedApp`] so any application
/// story runs directly on `surco-tui`, `surco-web`, or `surco-desktop`.
pub struct RunningStoryApp(pub Box<dyn ErasedApp>);

impl App for RunningStoryApp {
    type News = StoryNews;
    type Effect = StoryEffect;

    fn update(&mut self, input: Input<Self::News>) -> Step<Self::Effect> {
        self.0.update(input)
    }

    fn view(&self, on: &View) -> Screen {
        self.0.view(on)
    }

    fn pulse(&self) -> Option<Duration> {
        self.0.pulse()
    }

    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        self.0.room_needed(least, has)
    }
}

/// Wrapper implementing [`Performs<RunningStoryApp>`] for a boxed [`ErasedPerformer`].
pub struct RunningStoryPerformer(pub Box<dyn ErasedPerformer>);

impl Performs<RunningStoryApp> for RunningStoryPerformer {
    fn perform(&mut self, effect: StoryEffect, news: &Mailbox<StoryNews>) {
        self.0.perform(effect, news);
    }
}

/// Constructor function for an application story.
pub type AppFactory = fn() -> (Box<dyn ErasedApp>, Box<dyn ErasedPerformer>);

/// Executable body of a catalog [`Story`].
pub enum StoryKind {
    /// Static document built by a pure function.
    Document(fn() -> Doc),
    /// Region-laying document tested at each named viewport height.
    Region {
        build: fn() -> Doc,
        heights: &'static [usize],
    },
    /// Interactive prompt driven by a deterministic script of [`Asked`] inputs.
    Prompt {
        build: fn() -> Box<dyn ErasedPrompt>,
        script: fn() -> Vec<Asked>,
    },
    /// Interactive application driven by a deterministic script of [`Input`]s.
    Application {
        build: AppFactory,
        script: fn() -> Vec<Input<StoryNews>>,
    },
}

/// One canonical catalog entry shared by tests, guards, and `surco-studio`.
pub struct Story {
    /// Stable slash-delimited identifier (e.g. `facts/headline`).
    pub id: &'static str,
    /// Display title shown in the studio and HTML exports.
    pub title: &'static str,
    /// Family grouping.
    pub family: Family,
    /// Concise source snippet shown in the studio.
    pub source: &'static str,
    /// Stock piece names covered by this story (checked by `cargo xtask catalog`).
    pub pieces: &'static [&'static str],
    /// Words intentionally exempted from cross-medium `Facts` guard (e.g. ASCII art).
    pub exempt_facts: &'static [&'static str],
    /// Executable story body.
    pub kind: StoryKind,
}
