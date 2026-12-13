//! Capability-based [`Env`], generational non-reentrant [`MemoCache`],
//! render-time [`ViewCtx`], and reusable composite [`Component`] trait.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use surco_tokens::v2::{Density, Ground};

use crate::v1::id::NodeId;
use crate::v1::node::Node;
use crate::v1::text::HeadingLevel;

/// Responsive layout breakpoint class (surface-agnostic across Web, Desktop, and Terminal).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ViewportClass {
    /// Narrow single-column layout (e.g. narrow terminal or mobile viewport).
    Compact,
    /// Two-column adaptive layout.
    Medium,
    /// Full multi-pane desktop/wide-terminal layout.
    #[default]
    Expanded,
}

impl ViewportClass {
    /// Classifies a logical graphical width (`< 640` Compact, `< 1024` Medium, `>= 1024` Expanded).
    #[must_use]
    pub fn from_logical_width(width: f32) -> Self {
        if !width.is_finite() || width < 640.0 {
            Self::Compact
        } else if width < 1024.0 {
            Self::Medium
        } else {
            Self::Expanded
        }
    }

    /// Classifies a terminal column width (`< 80` Compact, `< 120` Medium, `>= 120` Expanded).
    #[must_use]
    pub const fn from_columns(cols: u16) -> Self {
        if cols < 80 {
            Self::Compact
        } else if cols < 120 {
            Self::Medium
        } else {
            Self::Expanded
        }
    }
}

/// Active color-scheme polarity preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ColorScheme {
    Light,
    #[default]
    Dark,
}

impl ColorScheme {
    /// Converts into [`surco_tokens::v2::Ground`].
    #[must_use]
    pub const fn ground(self) -> Ground {
        match self {
            Self::Light => Ground::Light,
            Self::Dark => Ground::Dark,
        }
    }
}

/// Active visual contrast preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ContrastPreference {
    #[default]
    Standard,
    High,
}

/// Active animation / motion preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MotionPreference {
    #[default]
    Full,
    Reduced,
}

/// Pure boolean capability flags describing what the active host can do.
///
/// Components and applications branch on capabilities rather than hardcoding
/// host names or device assumptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Capabilities {
    /// Hover/click/drag pointer available.
    pub pointer: bool,
    /// Hardware keyboard shortcuts available.
    pub keyboard: bool,
    /// Touch-first hit-target sizing preferred.
    pub touch: bool,
    /// Native floating Dialog/Sheet/Anchored layers supported.
    pub floating_layers: bool,
    /// Vector SVG/GPU paths supported.
    pub rich_graphics: bool,
    /// Host clipboard write supported.
    pub clipboard: bool,
    /// Host supports windowed scroll virtualization (`false` in static/Markdown export).
    pub virtual_window: bool,
    /// Host supports app-initiated exit (`true` in TUI/Desktop, `false` in browser tab).
    pub can_exit: bool,
}

impl Capabilities {
    /// Interactive browser host capabilities.
    #[must_use]
    pub const fn web() -> Self {
        Self {
            pointer: true,
            keyboard: true,
            touch: false,
            floating_layers: true,
            rich_graphics: true,
            clipboard: true,
            virtual_window: true,
            can_exit: false,
        }
    }

    /// Native desktop host capabilities.
    #[must_use]
    pub const fn desktop() -> Self {
        Self {
            pointer: true,
            keyboard: true,
            touch: false,
            floating_layers: true,
            rich_graphics: true,
            clipboard: true,
            virtual_window: true,
            can_exit: true,
        }
    }

    /// Interactive terminal host capabilities.
    #[must_use]
    pub const fn terminal() -> Self {
        Self {
            pointer: false,
            keyboard: true,
            touch: false,
            floating_layers: false,
            rich_graphics: false,
            clipboard: true,
            virtual_window: true,
            can_exit: true,
        }
    }

    /// Non-interactive static document / Markdown export capabilities.
    #[must_use]
    pub const fn static_document() -> Self {
        Self {
            pointer: false,
            keyboard: false,
            touch: false,
            floating_layers: false,
            rich_graphics: false,
            clipboard: false,
            virtual_window: false,
            can_exit: false,
        }
    }
}

impl Default for Capabilities {
    fn default() -> Self {
        Self::desktop()
    }
}

/// Pure, host-independent environment snapshot passed via [`crate::v1::Input::EnvChanged`]
/// and exposed on [`ViewCtx::env`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Env {
    pub viewport: ViewportClass,
    pub color_scheme: ColorScheme,
    pub contrast: ContrastPreference,
    pub motion: MotionPreference,
    pub density: Density,
    pub capabilities: Capabilities,
}

/// Generational subtree memoization cache owned by each host or [`crate::v1::Session`]
/// across frames.
///
/// Entries untouched during the latest frame generation are evicted automatically
/// when [`MemoCache::sweep`] runs after `App::view`, keeping memory bounded to
/// live subtrees.
#[derive(Debug, Default)]
pub struct MemoCache {
    generation: Cell<u64>,
    entries: RefCell<HashMap<NodeId, MemoEntry>>,
    active_builds: RefCell<Vec<Vec<NodeId>>>,
}

#[derive(Debug, Clone)]
struct MemoEntry {
    revision: u64,
    env: Env,
    heading_level: u8,
    last_gen: u64,
    deps: Vec<NodeId>,
    node: Arc<Node>,
}

/// Panic-safe RAII frame tracking nested `cx.memo(...)` dependencies while a
/// parent memo closure executes with zero active `RefCell` borrows.
struct BuildFrameGuard<'a> {
    cache: &'a MemoCache,
    active: bool,
}

impl<'a> BuildFrameGuard<'a> {
    fn enter(cache: &'a MemoCache) -> Self {
        cache.active_builds.borrow_mut().push(Vec::new());
        Self {
            cache,
            active: true,
        }
    }

    fn finish(mut self) -> Vec<NodeId> {
        self.active = false;
        let mut deps = self
            .cache
            .active_builds
            .borrow_mut()
            .pop()
            .unwrap_or_default();
        if deps.len() > 1 {
            let mut seen = HashSet::with_capacity(deps.len());
            deps.retain(|id| seen.insert(id.clone()));
        }
        deps
    }
}

impl Drop for BuildFrameGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            let _ = self.cache.active_builds.borrow_mut().pop();
        }
    }
}

impl MemoCache {
    /// Creates an empty memo cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Advances the frame generation counter before invoking `App::view`.
    pub fn begin_frame(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
    }

    /// Evicts any cached entry that was not read or written during the current frame.
    pub fn sweep(&self) {
        let cur = self.generation.get();
        self.entries.borrow_mut().retain(|_, e| e.last_gen == cur);
    }

    /// Returns the number of currently cached memo entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.borrow().len()
    }

    /// Returns `true` when the cache holds zero entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    /// Clears all cached entries immediately.
    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
    }

    /// Records `child_id` as a dependency of the currently building parent memo, if any.
    fn record_dep(&self, child_id: &NodeId) {
        if let Some(top) = self.active_builds.borrow_mut().last_mut() {
            top.push(child_id.clone());
        }
    }

    /// Looks up `(id, revision, env, heading_level)` and touches its generation
    /// plus all transitive nested memo dependencies, returning a cloned `Arc<Node>`
    /// on hit. Drops the internal `RefMut` immediately before returning.
    fn lookup_and_touch(
        &self,
        id: &NodeId,
        revision: u64,
        env: Env,
        heading_level: u8,
    ) -> Option<Arc<Node>> {
        let cur = self.generation.get();
        let mut map = self.entries.borrow_mut();
        let (node, mut worklist) = {
            let entry = map.get_mut(id)?;
            if entry.revision != revision
                || entry.env != env
                || entry.heading_level != heading_level
            {
                return None;
            }
            entry.last_gen = cur;
            (Arc::clone(&entry.node), entry.deps.clone())
        };
        while let Some(dep_id) = worklist.pop() {
            if let Some(dep_entry) = map.get_mut(&dep_id)
                && dep_entry.last_gen != cur
            {
                dep_entry.last_gen = cur;
                worklist.extend(dep_entry.deps.iter().cloned());
            }
        }
        Some(node)
    }

    /// Inserts or replaces `(id, revision, env, heading_level, deps, node)`
    /// stamped with the current generation.
    fn insert(
        &self,
        id: NodeId,
        revision: u64,
        env: Env,
        heading_level: u8,
        deps: Vec<NodeId>,
        node: Arc<Node>,
    ) {
        let cur = self.generation.get();
        self.entries.borrow_mut().insert(
            id,
            MemoEntry {
                revision,
                env,
                heading_level,
                last_gen: cur,
                deps,
                node,
            },
        );
    }
}

/// Render-time context passed to [`crate::v1::App::view`] and [`Component::render`].
///
/// Carries the active [`Env`], hierarchical [`NodeId`] scope, automatic heading
/// rank, and generational [`MemoCache`] reference.
pub struct ViewCtx<'a> {
    env: Env,
    memo: &'a MemoCache,
    scope: NodeId,
    heading_level: u8,
}

impl<'a> ViewCtx<'a> {
    /// Creates a root render context bound to `env` and `memo`.
    #[must_use]
    pub fn new(env: Env, memo: &'a MemoCache) -> Self {
        Self {
            env,
            memo,
            scope: NodeId::root(),
            heading_level: 1,
        }
    }

    /// Returns the active capability-based [`Env`].
    #[must_use]
    pub const fn env(&self) -> Env {
        self.env
    }

    /// Returns the current scope [`NodeId`].
    #[must_use]
    pub fn scope(&self) -> &NodeId {
        &self.scope
    }

    /// Returns the current automatic [`HeadingLevel`] (`H1`..`H6`).
    #[must_use]
    pub const fn heading_level(&self) -> HeadingLevel {
        HeadingLevel::from_u8(self.heading_level)
    }

    /// Derives a child [`NodeId`] under the current scope.
    #[must_use]
    pub fn id(&self, segment: &str) -> NodeId {
        self.scope.child(segment)
    }

    /// Returns a child [`ViewCtx`] scoped beneath `segment`.
    #[must_use]
    pub fn scoped(&self, segment: &str) -> ViewCtx<'a> {
        ViewCtx {
            env: self.env,
            memo: self.memo,
            scope: self.scope.child(segment),
            heading_level: self.heading_level,
        }
    }

    /// Returns a child [`ViewCtx`] with heading level advanced by one (clamped to `H6`).
    #[must_use]
    pub fn deeper_heading(&self) -> ViewCtx<'a> {
        ViewCtx {
            env: self.env,
            memo: self.memo,
            scope: self.scope.clone(),
            heading_level: self.heading_level.saturating_add(1).min(6),
        }
    }

    /// Returns a child [`ViewCtx`] pinned to an explicit [`HeadingLevel`].
    #[must_use]
    pub fn with_heading_level(&self, level: HeadingLevel) -> ViewCtx<'a> {
        ViewCtx {
            env: self.env,
            memo: self.memo,
            scope: self.scope.clone(),
            heading_level: level.as_u8(),
        }
    }

    /// Renders a composite [`Component`] within this context.
    #[must_use]
    pub fn render<C: Component + ?Sized>(&self, component: &C) -> Node {
        component.render(self)
    }

    /// Evaluates `build` synchronously ONLY on `(scope/segment, revision, env, heading_level)`
    /// cache miss.
    ///
    /// Uses strictly non-overlapping `RefCell` borrows — lookup/touch drops
    /// `RefMut` before invoking `build(&child_cx)` so nested `cx.memo(...)` calls
    /// never panic with `BorrowMutError`. On an outer cache hit, transitive nested
    /// dependencies are touched to the active generation so inner entries survive
    /// [`MemoCache::sweep`].
    #[must_use]
    pub fn memo(
        &self,
        segment: &str,
        revision: u64,
        build: impl FnOnce(&ViewCtx<'a>) -> Node,
    ) -> Node {
        let id = self.id(segment);
        self.memo.record_dep(&id);

        // Borrow 1: lookup + transitive touch, then drop RefMut immediately.
        if let Some(child) = self
            .memo
            .lookup_and_touch(&id, revision, self.env, self.heading_level)
        {
            return Node::Memo {
                id,
                revision,
                child,
            };
        }

        // Borrow 2 (none held during `build`): push panic-safe dependency frame,
        // build subtree freely allowing arbitrarily nested `cx.memo(...)`, then pop.
        let guard = BuildFrameGuard::enter(self.memo);
        let child_cx = ViewCtx {
            env: self.env,
            memo: self.memo,
            scope: id.clone(),
            heading_level: self.heading_level,
        };
        let built = Arc::new(build(&child_cx));
        let deps = guard.finish();

        // Borrow 3: store built subtree in generational cache, then drop RefMut.
        self.memo.insert(
            id.clone(),
            revision,
            self.env,
            self.heading_level,
            deps,
            Arc::clone(&built),
        );
        Node::Memo {
            id,
            revision,
            child: built,
        }
    }
}

/// Author-facing trait for reusable composite components built purely on top of [`Node`].
///
/// One method, zero per-host boilerplate.
pub trait Component {
    fn render(&self, cx: &ViewCtx<'_>) -> Node;
}
