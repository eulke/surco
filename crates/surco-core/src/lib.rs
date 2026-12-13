//! Pure, host-independent design model for Surco.
//!
//! `surco-core` defines the open [`Piece`] trait, [`Doc`], the three closed
//! media contexts ([`Cells`], [`Markup`], [`Boxes`]), the unitless [`Element`]
//! box tree, the host-independent [`App`] contract, stock pieces across all
//! seven families, flowcharts and interactive [`Canvas`], and prompt state
//! machines. It has zero IO, platform, ANSI escape, HTML, or TUI dependencies.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod app;
pub mod bars;
pub mod boxes;
pub mod canvas;
pub mod cells;
pub mod code;
pub mod components;
pub mod diagram;
pub mod doc;
pub mod figures;
pub mod glyphs;
pub mod line;
pub mod link;
pub mod markup;
pub mod motion;
pub mod paths;
pub mod piece;
pub mod prompt;
pub mod prose;
pub mod text;
pub mod v1;
pub mod width;
pub mod words;

pub use app::{
    App, Ask, Closing, Dropped, Input, Leaving, Mailbox, NoopPerformer, NotifyAction, Performs,
    Posture, Route, Step, Tick, Timestamp, TurnOutcome, Turns, View,
};
pub use boxes::{
    Align, Axis, BarSegment, BoxCodeLine, BoxSight, Boxes, ChartDatum, ChartKind, CodeLineRole,
    ColumnAlign, Element, GroupRole, MemoCache, PanelFrame, PartId, PlacedBox, PlacedDrawing,
    PlacedEdge, SelectOption, SelectStyle, TableColumn, TreeBranch,
};
pub use canvas::{Canvas, CanvasAsk, CanvasInput};
pub use cells::{Cells, Letters, Width};
pub use components::{
    Answer, Attention, Badge, Bar, Binding, Card, CardBadge, CardBody, Cell, Chart, ChartEntry,
    Check, Checklist, ChecklistFold, ChoiceList, ChoiceRow, Choices, Code, CodeAnnotation, Cohort,
    Column, Columns, Concern, Count, Diffstat, Divider, Excerpt, Feed, FeedRow, Field, Fields,
    FileRow, Fix, Fold, Form, FormFoot, FormRow, FormStep, FormValue, Found, Furrow, FurrowStep,
    Gist, Grid, Heading, Headline, Holds, Horizon, KeyList, Labelled, LabelledRow, Laid, Lead,
    Legend, Lines, Markdown, Marked, Measure, Meter, MoreFiles, Next, Note, Noted, Overlay,
    OverlayBoxes, OverlayKind, Panel, PathNote, Paths, Pill, Place, Problem, Prose, Reads, Refusal,
    Region, RoundRow, RoundState, Row, Rows, Said, SameAtAShell, Screen, ScreenBoxes, ScreenCells,
    ScreenLaid, Section, Segment, SegmentBar, Select, Severity, Side, SideEdge, SideWidth, Sight,
    Sparkline, Split, StatusMark, SummaryStrip, Survey, SurveyList, SurveyRow, SurveyValue, Table,
    Tally, TextArea, Time, Title, Toggle, Tree, TreeNode, TypedAnswer, TypedInPlace, TypedRow,
    Whole, WordChoice, Wordmark,
};
pub use diagram::{
    ChartFault, Chosen, Diagram, Direction, Edge, EdgeKind, EdgeRole, FaultKind, Flowchart, Group,
    Lane, Node, Shape,
};
pub use doc::{Depth, Doc, ParseDepthError};
pub use glyphs::{Glyphs, Mark, ParseGlyphsError, Plow, in_ascii};
pub use line::{Hidden, Line, Span};
pub use link::{Link, Target};
pub use markup::{Diagrams, Folds, Leaves, Markup};
pub use motion::{Motion, ParseMotionError};
pub use piece::{LaysRegion, Paned, Piece, Stands, Within, find_caret, window_rows};
pub use prompt::{
    Asked, Asks, CardAnswer, CardPrompt, ChoiceListPrompt, Edit, Key, Keys, Mods, Press,
    SelectPrompt, Selection, Stroke, TextAreaPrompt, TextAreaState, TextField, TogglePrompt, Typed,
    TypedAnswerPrompt, WordChoicePrompt,
};
pub use surco_tokens::{
    Ansi, ColoredFill, ColoredTone, Face, Fill, Ground, Layer, MotionToken, Page, Radius,
    RadiusStep, Rgb, Space, Spacing, Syntax, Theme, Tone, TypeRole, TypeScale, TypeStyle,
    TypeWeight,
};
