//! Host-independent application contract (`App`, `Input`, `Step`, `Performs`,
//! `Mailbox`, and `Turns`).
//!
//! Every interactive host (`surco-tui`, `surco-web`, `surco-desktop`, and
//! headless test drivers) drives the same [`App`] through [`Turns`].

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::boxes::PartId;
use crate::components::screen::{Screen, ScreenLaid};
use crate::doc::Doc;
use crate::glyphs::Glyphs;
use crate::motion::Motion;
use crate::prompt::{Selection, Stroke};
use crate::words;

/// Host wall-clock timestamp in milliseconds since the Unix epoch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(pub i64);

impl Timestamp {
    #[must_use]
    pub const fn from_millis(ms: i64) -> Self {
        Self(ms)
    }

    #[must_use]
    pub const fn as_millis(self) -> i64 {
        self.0
    }
}

/// Time delivered by the host on [`Input::Pulse`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Tick {
    /// Monotonic time elapsed since application startup, for motion.
    pub elapsed: Duration,
    /// Host wall clock, for dates and timestamps.
    pub now: Timestamp,
}

/// Shell posture of the running host.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Posture {
    #[default]
    Terminal,
    Web,
    Desktop,
}

/// Read-only host context supplied to [`App::view`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct View {
    pub glyphs: Glyphs,
    pub motion: Motion,
    pub posture: Posture,
    /// True when the host arranges a side region beside the main region.
    pub beside: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            glyphs: Glyphs::Unicode,
            motion: Motion::Moves,
            posture: Posture::Terminal,
            beside: true,
        }
    }
}

/// Addressable application route (URL path, deep link, or history state).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Route {
    pub path: String,
    pub replace: bool,
}

impl Route {
    #[must_use]
    pub fn push(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            replace: false,
        }
    }

    #[must_use]
    pub fn replace(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            replace: true,
        }
    }
}

/// Action dispatched when the user activates a host notification.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotifyAction {
    Pick(PartId),
    Navigate(Route),
}

/// Payload dropped onto a screen part by drag-and-drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    Path(PathBuf),
    Text(String),
    File { name: String, bytes: Vec<u8> },
}

/// How an application asks its host to exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Leaving {
    Done,
    Interrupted,
}

/// Reason a host is closing from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Closing {
    Signal,
    TerminalEnded,
    WindowClosed,
    TabClosed,
}

/// What an application asks its host to carry out after running effects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Bell,
    Copy(String),
    Navigate(Route),
    Notify {
        id: String,
        title: String,
        body: String,
        action: Option<NotifyAction>,
    },
    Leave(Leaving),
}

/// Input event delivered by any host to [`App::update`].
#[derive(Debug, Clone, PartialEq)]
pub enum Input<N> {
    Key(Stroke),
    Paste(String),
    Pick(PartId),
    /// Emitted when the user invokes a secondary click / context menu on a named
    /// part on graphical hosts (for example, right-click on web or desktop).
    ///
    /// Applications return [`Step::ignored`] when a part has no context menu so
    /// hosts preserve default platform behavior (such as native browser copy,
    /// paste, spellcheck, or inspect menus).
    Context(PartId),
    Edit {
        field: PartId,
        value: String,
        selection: Selection,
    },
    Select {
        field: PartId,
        value: String,
    },
    Toggle {
        field: PartId,
        checked: bool,
    },
    Focus(PartId),
    Canvas(PartId, crate::canvas::CanvasInput),
    Drop {
        target: PartId,
        items: Vec<Dropped>,
    },
    Navigate(Route),
    Laid(ScreenLaid),
    Fits(bool),
    Posture(Posture),
    Pulse(Tick),
    News(N),
    Closing(Closing),
}

/// Result of one [`App::update`] turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step<E> {
    pub effects: Vec<E>,
    pub asks: Vec<Ask>,
    /// False when the input meant nothing to the application.
    pub handled: bool,
}

impl<E> Default for Step<E> {
    fn default() -> Self {
        Self::handled()
    }
}

impl<E> Step<E> {
    #[must_use]
    pub fn handled() -> Self {
        Self {
            effects: Vec::new(),
            asks: Vec::new(),
            handled: true,
        }
    }

    #[must_use]
    pub fn ignored() -> Self {
        Self {
            effects: Vec::new(),
            asks: Vec::new(),
            handled: false,
        }
    }

    #[must_use]
    pub fn with_effect(mut self, effect: E) -> Self {
        self.effects.push(effect);
        self
    }

    #[must_use]
    pub fn with_ask(mut self, ask: Ask) -> Self {
        self.asks.push(ask);
        self
    }

    #[must_use]
    pub fn leave(leaving: Leaving) -> Self {
        Self::handled().with_ask(Ask::Leave(leaving))
    }
}

/// Pure, host-independent interactive application contract.
pub trait App {
    /// Asynchronous updates arriving from performers or external subscriptions.
    type News;
    /// Side-effect descriptions dispatched to [`Performs`].
    type Effect;

    /// Handles one input and returns effects + host asks.
    fn update(&mut self, input: Input<Self::News>) -> Step<Self::Effect>;

    /// Builds the current screen from state and host view facts.
    fn view(&self, on: &View) -> Screen;

    /// Desired periodic pulse interval, or `None` when idle.
    fn pulse(&self) -> Option<Duration> {
        None
    }

    /// Fallback document shown when a terminal viewport is smaller than the screen's minimum.
    fn room_needed(&self, least: (usize, usize), has: (usize, usize)) -> Doc {
        Doc::new().with(crate::components::Prose::new(words::room_needed(
            least, has,
        )))
    }
}

/// Product-owned effect runner paired with an [`App`].
pub trait Performs<A: App> {
    fn perform(&mut self, effect: A::Effect, news: &Mailbox<A::News>);
}

/// Performer that ignores effects, for pure applications with `Effect = ()` or `!`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopPerformer;

impl<A: App> Performs<A> for NoopPerformer {
    fn perform(&mut self, _effect: A::Effect, _news: &Mailbox<A::News>) {}
}

type WakeFn = Arc<dyn Fn() + Send + Sync>;

struct MailboxInner<N> {
    queue: VecDeque<N>,
    closed: bool,
    wake: Option<WakeFn>,
}

/// Ordered, cloneable, thread-safe channel through which performers deliver [`Input::News`].
pub struct Mailbox<N> {
    inner: Arc<Mutex<MailboxInner<N>>>,
}

impl<N> Clone for Mailbox<N> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<N> std::fmt::Debug for Mailbox<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mailbox").finish_non_exhaustive()
    }
}

impl<N> Default for Mailbox<N> {
    fn default() -> Self {
        Self::new(None)
    }
}

impl<N> Mailbox<N> {
    /// Creates a new mailbox with an optional host wake callback.
    #[must_use]
    pub fn new(wake: Option<WakeFn>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(MailboxInner {
                queue: VecDeque::new(),
                closed: false,
                wake,
            })),
        }
    }

    /// Enqueues news in FIFO order and wakes the host. Returns `Err(news)` if closed.
    pub fn send(&self, news: N) -> Result<(), N> {
        let wake = {
            let Ok(mut guard) = self.inner.lock() else {
                return Err(news);
            };
            if guard.closed {
                return Err(news);
            }
            guard.queue.push_back(news);
            guard.wake.clone()
        };
        if let Some(wake) = wake {
            wake();
        }
        Ok(())
    }

    /// Drains all currently queued news items in FIFO order.
    #[must_use]
    pub fn drain(&self) -> Vec<N> {
        let Ok(mut guard) = self.inner.lock() else {
            return Vec::new();
        };
        guard.queue.drain(..).collect()
    }

    /// Marks the mailbox closed so subsequent sends fail with the unsent news.
    pub fn close(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.closed = true;
        }
    }
}

/// Shared turn driver that every host runs around an [`App`] and its [`Performs`].
///
/// Guarantees the canonical order:
/// 1. Deliver `Input::Posture` once before the first `Input::Pulse`.
/// 2. Run every `Step::effects` through `Performs` before returning `Step::asks`.
/// 3. Drain queued [`Mailbox`] news in order and deliver them as `Input::News`.
pub struct Turns<A: App, P: Performs<A>> {
    app: A,
    performer: P,
    mailbox: Mailbox<A::News>,
    started: bool,
    leaving: Option<Leaving>,
}

impl<A: App, P: Performs<A>> Turns<A, P> {
    #[must_use]
    pub fn new(app: A, performer: P, mailbox: Mailbox<A::News>) -> Self {
        Self {
            app,
            performer,
            mailbox,
            started: false,
            leaving: None,
        }
    }

    #[must_use]
    pub fn app(&self) -> &A {
        &self.app
    }

    #[must_use]
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    #[must_use]
    pub fn mailbox(&self) -> Mailbox<A::News> {
        self.mailbox.clone()
    }

    #[must_use]
    pub const fn leaving(&self) -> Option<Leaving> {
        self.leaving
    }

    #[must_use]
    pub fn pulse(&self) -> Option<Duration> {
        self.app.pulse()
    }

    /// Emits `Input::Posture` followed by the initial `Input::Pulse`, returning
    /// any host asks raised during startup.
    pub fn start(&mut self, posture: Posture, first_tick: Tick) -> Vec<Ask> {
        if self.started {
            return Vec::new();
        }
        self.started = true;
        let mut asks = self.turn(Input::Posture(posture)).asks;
        if self.leaving.is_none() {
            asks.extend(self.turn(Input::Pulse(first_tick)).asks);
        }
        asks
    }

    /// Runs one input turn: executes effects before recording `Ask::Leave`.
    pub fn turn(&mut self, input: Input<A::News>) -> TurnOutcome {
        let step = self.app.update(input);
        for effect in step.effects {
            self.performer.perform(effect, &self.mailbox);
        }
        for ask in &step.asks {
            if let Ask::Leave(leaving) = ask {
                self.leaving = Some(*leaving);
                self.mailbox.close();
            }
        }
        TurnOutcome {
            asks: step.asks,
            handled: step.handled,
        }
    }

    /// Drains queued news from the mailbox and runs one turn per item until empty or leaving.
    pub fn drain_news(&mut self) -> Vec<Ask> {
        let mut all_asks = Vec::new();
        while self.leaving.is_none() {
            let batch = self.mailbox.drain();
            if batch.is_empty() {
                break;
            }
            for news in batch {
                let outcome = self.turn(Input::News(news));
                all_asks.extend(outcome.asks);
                if self.leaving.is_some() {
                    break;
                }
            }
        }
        all_asks
    }

    /// Delivers `Input::Closing`, executes its effects, closes the mailbox, and marks done.
    pub fn close(&mut self, reason: Closing) -> Vec<Ask> {
        let outcome = self.turn(Input::Closing(reason));
        self.mailbox.close();
        if self.leaving.is_none() {
            self.leaving = Some(Leaving::Interrupted);
        }
        outcome.asks
    }

    /// Renders the current screen view.
    #[must_use]
    pub fn view(&self, on: &View) -> Screen {
        self.app.view(on)
    }

    /// Consumes `Turns` and returns the inner application.
    #[must_use]
    pub fn into_app(self) -> A {
        self.app
    }
}

/// Summary returned by [`Turns::turn`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnOutcome {
    pub asks: Vec<Ask>,
    pub handled: bool,
}
