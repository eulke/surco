//! Unified surface-agnostic semantic model for Surco (`Node`, `Component`,
//! `ViewCtx`, `Env`, `Shell`, `App`, `Session`, `Prompt`, `ChartSpec`,
//! `FlowSpec`, `IconKind`, and unified `markdown::parse`).
//!
//! Pure Rust, zero IO, zero platform/CSS/ANSI/terminal assumptions, and
//! `wasm32`-clean.

pub mod app;
pub mod chart;
pub mod components;
pub mod doc;
pub mod env;
pub mod flow;
pub mod graph;
pub mod icon;
pub mod id;
pub mod link;
pub mod markdown;
pub mod node;
pub mod shell;
pub mod shortcut;
pub mod text;

pub use app::{
    App, ClosingReason, DroppedItem, EffectHandler, ExitReason, HostEffect, Input, InstantTick,
    Mailbox, NoopEffectHandler, Prompt, PromptStep, Session, StepOutcome, Timestamp, Transition,
    is_safe_external_link,
};
pub use chart::{
    AxisSpec, BarMode, ChartHeight, ChartKind, ChartPoint, ChartSeries, ChartSpec, CurveStyle,
    SeriesTone,
};
pub use components::{
    ActionBar, Avatar, Copyable, EmptyState, Form, FormField, KeyValue, KeyValueLayout,
    KeyValueRow, ShortcutItem, ShortcutList, StatCard, propagate_disabled,
};
pub use env::{
    Capabilities, ColorScheme, Component, ContrastPreference, Env, MemoCache, MotionPreference,
    ViewCtx, ViewportClass,
};
pub use flow::{
    DefaultProportionalMetrics, EdgeRouting, FlowChosen, FlowDirection, FlowEdge, FlowEdgeKind,
    FlowEdgeRole, FlowEvent, FlowGroup, FlowNode, FlowShape, FlowSpec, TextMetrics,
};
pub use icon::IconKind;
pub use id::{Location, NodeId, Strings};
pub use node::{
    Align, Axis, BadgeVariant, BarSegment, ButtonVariant, CardSurface, CheckState, CodeLine,
    ColumnAlign, ColumnWidth, ControlSize, DropTargetSpec, FieldMeta, Flex, GridColumns, GridItem,
    InputKind, Justify, ListItem, Measure, MenuEntry, NODE_VARIANT_COUNT, Node, ProgressKind,
    ScrollAnchor, SelectMode, SelectOption, SkeletonShape, SortDirection, StackItem, TabItem,
    TabStyle, TableColumn, TableRow, ToggleKind, TrackSize, TreeNode, VirtualWindow,
};
pub use shell::{
    BreadcrumbItem, Layer, LayerKind, LayerSize, Notice, NoticeAction, Pane, PaneWidth, SheetEdge,
    Shell, ShellPanes,
};
pub use shortcut::{KeyCode, KeyLabelStyle, Modifiers, Shortcut};
pub use text::{
    CodeLineRole, Depth, DiffMark, HeadingLevel, Link, ParseDepthError, RichText, Target, TextFill,
    TextRun, TextSelection, WrapMode,
};

#[cfg(test)]
mod doc_tests;
#[cfg(test)]
mod tests;
