//! Surface-agnostic application runtime contracts: [`Input`], [`HostEffect`],
//! [`Transition`], [`App`], [`EffectHandler`], [`Mailbox`], [`Session`], and
//! inline [`Prompt`].

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use surco_tokens::v2::Density;

pub use crate::app::Timestamp;

use crate::v1::env::{ColorScheme, ContrastPreference, Env, MemoCache, ViewCtx};
use crate::v1::flow::FlowEvent;
use crate::v1::id::{Location, NodeId};
use crate::v1::node::{Node, SortDirection};
use crate::v1::shell::Shell;
use crate::v1::shortcut::Shortcut;
use crate::v1::text::{Link, Target, TextSelection};

/// Host-supplied timing snapshot delivered inside [`Input::Tick`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct InstantTick {
    /// Monotonic time elapsed since session start.
    pub elapsed: Duration,
    /// Wall-clock milliseconds since the Unix epoch.
    pub now: Timestamp,
}

/// Payload item delivered inside [`Input::Drop`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DroppedItem {
    /// Local filesystem path dropped from the OS shell.
    Path(PathBuf),
    /// Plain text dropped onto the target.
    Text(String),
    /// In-memory file bytes read safely within host size caps.
    File { name: String, bytes: Vec<u8> },
    /// File rejected by the host because it exceeded the host byte limit.
    FileTooLarge { name: String, size_bytes: u64 },
    /// Internal drag-and-drop referencing an existing Surco node.
    Node(NodeId),
}

/// Reason a host is closing the active application session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClosingReason {
    /// Explicit user close request.
    Requested,
    /// Host container/window/stream closed externally.
    HostClosed,
    /// Session interrupted (e.g. `SIGINT` / `Ctrl+C`).
    Interrupted,
}

/// Reason an application requests exit via [`HostEffect::Leave`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExitReason {
    Completed,
    Interrupted,
}

/// Complete surface-agnostic input event enum delivered to [`App::update`].
#[derive(Debug, Clone, PartialEq)]
pub enum Input<M> {
    // Semantic user interactions
    /// Primary invoke (click, tap, Enter, or Space on an interactive node).
    Activate(NodeId),
    /// Secondary drill-down (double-click or Enter on a row/tree/flow node).
    Inspect(NodeId),
    /// Contextual action trigger (right-click, Shift+F10, long-press, or `.`).
    SecondaryAction(NodeId),
    /// Pointer hover or keyboard cursor highlight target.
    Highlight(Option<NodeId>),
    /// Focus gained by a node.
    Focus(NodeId),
    /// Focus lost by a node.
    Blur(NodeId),

    // Control state updates
    /// Updated text and selection inside a [`Node::TextInput`].
    TextChanged {
        id: NodeId,
        value: String,
        selection: TextSelection,
    },
    /// Updated selected option values inside a [`Node::Select`] (single or multi).
    SelectChanged { id: NodeId, values: Vec<String> },
    /// Controlled search filter update for `SelectMode::Searchable`.
    SelectFilterChanged { id: NodeId, filter: String },
    /// Updated checked state inside a [`Node::Toggle`].
    ToggleChanged { id: NodeId, checked: bool },
    /// Controlled expansion state change for [`Node::Disclosure`].
    DisclosureChanged { id: NodeId, open: bool },
    /// Updated split ratio from dragging a resizable [`Node::Split`] handle.
    SplitResized { id: NodeId, ratio_percent: u8 },
    /// Requested sort order change on a sortable [`Node::DataTable`] column.
    SortChanged {
        id: NodeId,
        column: String,
        direction: SortDirection,
    },
    /// Visible window update from a virtualized container (`List`, `DataTable`, `CodeBlock`).
    ViewportScrolled {
        id: NodeId,
        first_index: usize,
        visible_count: usize,
    },
    /// Dismissal of a stacked [`crate::v1::Layer`] (backdrop click, close button, Escape).
    LayerDismissed(NodeId),
    /// Dismissal of a [`crate::v1::Notice`] entry.
    NoticeDismissed(NodeId),
    /// Interactive [`FlowEvent`] from a [`Node::FlowCanvas`].
    Flow(NodeId, FlowEvent),

    // Raw & host lifecycle
    /// Unhandled or global keyboard [`Shortcut`].
    Key(Shortcut),
    /// Bracketed or clipboard paste outside a focused text input.
    Paste(String),
    /// External file/text/path or internal node drop onto `target`.
    Drop {
        target: NodeId,
        items: Vec<DroppedItem>,
    },
    /// In-app navigation location change initiated by the host.
    LocationChanged(Location),
    /// Environment change (viewport class, color scheme, contrast, motion, density, capabilities).
    EnvChanged(Env),
    /// Periodic timer tick requested by [`App::tick_interval`].
    Tick(InstantTick),
    /// Asynchronous message pushed via [`Mailbox`].
    Message(M),
    /// Host shutdown notification.
    Closing(ClosingReason),
}

/// Host-executed side effect requested inside [`Transition::host_effects`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEffect {
    /// Subtle audible or visual attention cue.
    AlertCue,
    /// Writes plain UTF-8 text to the host clipboard.
    CopyText(String),
    /// Navigates to an in-app [`Location`].
    OpenLocation(Location),
    /// Opens a validated safe external [`Link`] (`https://` or `mailto:` only).
    OpenExternal(Link),
    /// Live user appearance override (color scheme, contrast, or density).
    SetAppearance {
        color_scheme: Option<ColorScheme>,
        contrast: Option<ContrastPreference>,
        density: Option<Density>,
    },
    /// Moves keyboard focus programmatically to `NodeId`.
    FocusNode(NodeId),
    /// Scrolls the viewport or container to bring `NodeId` into view.
    ScrollTo(NodeId),
    /// Requests orderly host termination with [`ExitReason`].
    Leave(ExitReason),
}

/// Returns `true` when `link` is a validated safe external destination (`https://` or `mailto:`).
#[must_use]
pub fn is_safe_external_link(link: &Link) -> bool {
    match link.target() {
        Target::Web(u) => {
            let trimmed = u.trim();
            if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return false;
            }
            let Some(prefix) = trimmed.get(.."https://".len()) else {
                return false;
            };
            if !prefix.eq_ignore_ascii_case("https://") {
                return false;
            }
            let rest = &trimmed["https://".len()..];
            let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
            !authority.is_empty()
        }
        Target::Mail(u) => {
            let trimmed = u.trim();
            if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return false;
            }
            let Some(prefix) = trimmed.get(.."mailto:".len()) else {
                return false;
            };
            prefix.eq_ignore_ascii_case("mailto:") && !trimmed["mailto:".len()..].is_empty()
        }
        Target::File(_) | Target::Within(_) | Target::Relative(_) => false,
    }
}

impl HostEffect {
    /// Constructs [`HostEffect::OpenExternal`] only when `link` passes
    /// [`is_safe_external_link`] (`https://` or `mailto:` with no whitespace/control bytes).
    #[must_use]
    pub fn open_external(link: Link) -> Option<Self> {
        is_safe_external_link(&link).then_some(Self::OpenExternal(link))
    }
}

/// State transition returned by [`App::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition<E> {
    pub handled: bool,
    pub effects: Vec<E>,
    pub host_effects: Vec<HostEffect>,
}

impl<E> Default for Transition<E> {
    fn default() -> Self {
        Self::ignored()
    }
}

impl<E> Transition<E> {
    /// Marks the input as handled with no side effects.
    #[must_use]
    pub const fn handled() -> Self {
        Self {
            handled: true,
            effects: Vec::new(),
            host_effects: Vec::new(),
        }
    }

    /// Marks the input as unhandled so the host may apply native fallback behavior.
    #[must_use]
    pub const fn ignored() -> Self {
        Self {
            handled: false,
            effects: Vec::new(),
            host_effects: Vec::new(),
        }
    }

    /// Appends one application-defined domain effect.
    #[must_use]
    pub fn with_effect(mut self, effect: E) -> Self {
        self.effects.push(effect);
        self
    }

    /// Appends one host-executed [`HostEffect`].
    #[must_use]
    pub fn with_host_effect(mut self, effect: HostEffect) -> Self {
        self.host_effects.push(effect);
        self
    }

    /// Requests orderly session termination.
    #[must_use]
    pub fn leave(reason: ExitReason) -> Self {
        Self::handled().with_host_effect(HostEffect::Leave(reason))
    }
}

/// Pure, surface-agnostic interactive application contract.
pub trait App {
    type Message: Send + 'static;
    type Effect;

    /// Applies one [`Input`] to application state and returns effects to run.
    fn update(&mut self, input: Input<Self::Message>) -> Transition<Self::Effect>;

    /// Renders the complete viewport [`Shell`] using capability-based `cx`.
    fn view(&self, cx: &ViewCtx<'_>) -> Shell;

    /// Optional timer interval for [`Input::Tick`]; returning `None` allows zero-wakeup idle.
    fn tick_interval(&self) -> Option<Duration> {
        None
    }
}

/// Side-effect runner paired with an [`App`] inside [`Session`].
pub trait EffectHandler<A: App> {
    fn handle(&mut self, effect: A::Effect, mailbox: &Mailbox<A::Message>);
}

/// No-op [`EffectHandler`] for pure applications with `Effect = ()` or tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopEffectHandler;

impl<A: App> EffectHandler<A> for NoopEffectHandler {
    fn handle(&mut self, _effect: A::Effect, _mailbox: &Mailbox<A::Message>) {}
}

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

struct MailboxInner<M> {
    queue: VecDeque<M>,
    wake: Option<WakeCallback>,
}

/// Thread-safe asynchronous message queue bridging background effects to the host event loop.
pub struct Mailbox<M> {
    inner: Arc<Mutex<MailboxInner<M>>>,
}

impl<M> Clone for Mailbox<M> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<M> Default for Mailbox<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> Mailbox<M> {
    /// Creates an empty mailbox with no wake hook attached.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(MailboxInner {
                queue: VecDeque::new(),
                wake: None,
            })),
        }
    }

    /// Registers a host wake callback invoked whenever a message is pushed.
    pub fn on_wake(&self, wake: impl Fn() + Send + Sync + 'static) {
        let cb: WakeCallback = Arc::new(wake);
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.wake = Some(cb);
    }

    /// Enqueues `message` and immediately triggers the host wake callback, if any.
    pub fn send(&self, message: M) {
        let wake = {
            let mut guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.queue.push_back(message);
            guard.wake.clone()
        };
        if let Some(cb) = wake {
            cb();
        }
    }

    /// Drains all currently queued messages in FIFO order.
    pub fn drain(&self) -> Vec<M> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.queue.drain(..).collect()
    }

    /// Returns `true` when no messages are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .queue
            .is_empty()
    }
}

/// Result of driving one input or message burst through [`Session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOutcome {
    pub handled: bool,
    pub host_effects: Vec<HostEffect>,
}

/// Stateful host driver owning an [`App`], its [`EffectHandler`], its
/// [`Mailbox`], and its cross-frame generational [`MemoCache`].
pub struct Session<A: App, H: EffectHandler<A>> {
    app: A,
    handler: H,
    mailbox: Mailbox<A::Message>,
    memo: MemoCache,
    exit_reason: Option<ExitReason>,
}

impl<A: App, H: EffectHandler<A>> Session<A, H> {
    /// Creates a new [`Session`] wrapping `app` and `handler`.
    #[must_use]
    pub fn new(app: A, handler: H) -> Self {
        Self {
            app,
            handler,
            mailbox: Mailbox::new(),
            memo: MemoCache::new(),
            exit_reason: None,
        }
    }

    /// Returns a cloneable [`Mailbox`] handle for background tasks and host wake hooks.
    #[must_use]
    pub fn mailbox(&self) -> Mailbox<A::Message> {
        self.mailbox.clone()
    }

    /// Shared reference to the underlying [`App`].
    #[must_use]
    pub const fn app(&self) -> &A {
        &self.app
    }

    /// Mutable reference to the underlying [`App`].
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    /// Shared reference to the underlying [`EffectHandler`].
    #[must_use]
    pub const fn handler(&self) -> &H {
        &self.handler
    }

    /// Shared reference to the cross-frame [`MemoCache`].
    #[must_use]
    pub const fn memo_cache(&self) -> &MemoCache {
        &self.memo
    }

    /// Returns the requested [`ExitReason`] once [`HostEffect::Leave`] has been emitted.
    #[must_use]
    pub const fn exit_reason(&self) -> Option<ExitReason> {
        self.exit_reason
    }

    /// Current periodic timer interval requested by the application.
    #[must_use]
    pub fn tick_interval(&self) -> Option<Duration> {
        self.app.tick_interval()
    }

    /// Delivers `input` to `App::update`, executes returned domain effects via
    /// `EffectHandler`, and returns whether the input was handled alongside
    /// host effects for the host to execute.
    pub fn step(&mut self, input: Input<A::Message>) -> StepOutcome {
        let transition = self.app.update(input);
        for effect in transition.effects {
            self.handler.handle(effect, &self.mailbox);
        }
        for host_effect in &transition.host_effects {
            if let HostEffect::Leave(reason) = host_effect {
                self.exit_reason = Some(*reason);
            }
        }
        StepOutcome {
            handled: transition.handled,
            host_effects: transition.host_effects,
        }
    }

    /// Drains all queued asynchronous messages from the [`Mailbox`] (bounded
    /// against runaway synchronous feedback loops) and returns accumulated host effects.
    pub fn drain_messages(&mut self) -> Vec<HostEffect> {
        const MAX_DRAIN_ROUNDS: usize = 32;
        let mut all_host_effects = Vec::new();
        for _ in 0..MAX_DRAIN_ROUNDS {
            if self.exit_reason.is_some() {
                break;
            }
            let batch = self.mailbox.drain();
            if batch.is_empty() {
                break;
            }
            for msg in batch {
                let outcome = self.step(Input::Message(msg));
                all_host_effects.extend(outcome.host_effects);
                if self.exit_reason.is_some() {
                    return all_host_effects;
                }
            }
        }
        all_host_effects
    }

    /// Renders the current [`Shell`] under `env`, advancing the generational
    /// [`MemoCache`] before rendering and sweeping untouched entries afterward.
    #[must_use]
    pub fn view(&self, env: &Env) -> Shell {
        self.memo.begin_frame();
        let cx = ViewCtx::new(*env, &self.memo);
        let shell = self.app.view(&cx);
        self.memo.sweep();
        shell
    }
}

/// Result of one turn inside an inline CLI [`Prompt`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptStep<T> {
    Continue,
    Answered(T),
    Cancelled,
}

/// Inline interactive CLI prompt state machine (driven by `surco-cli::hold_prompt`).
pub trait Prompt {
    type Output;

    fn update(&mut self, input: Input<()>) -> PromptStep<Self::Output>;
    fn view(&self, cx: &ViewCtx<'_>) -> Node;
    fn initial_focus(&self) -> Option<NodeId> {
        None
    }
}
