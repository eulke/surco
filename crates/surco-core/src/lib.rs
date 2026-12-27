//! Pure, `wasm32`-clean portable document IR, static charts, meters and bars,
//! Sugiyama layered graph layout, semantic iconography, strict link validation, and linear-time
//! CommonMark/GFM Markdown parser.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod bars;
pub mod chart;
pub mod doc;
pub mod graph;
pub mod icon;
mod lengths;
pub mod link;
pub mod markdown;
pub mod meter;
pub mod text;

pub use bars::{Bars, BarsLegendEntry, BarsPart, BarsRow, PartMark};
pub use chart::{
    AxisSpec, BarMode, ChartHeight, ChartKind, ChartPoint, ChartSeries, ChartSpec, CurveStyle,
    SeriesTone, format_chart_number, nice_ticks, sanitize_value,
};
pub use doc::{
    Axis, BLOCK_VARIANT_COUNT, Badge, BadgeVariant, BarSegment, Block, CodeLine, ColumnAlign,
    ColumnWidth, Document, KeyValueRow, ListItem, ProgressKind, TableColumn, TableRow,
};
pub use graph::{
    DefaultProportionalMetrics, EdgeKind, EdgeRole, EdgeRouting, GraphDirection, GraphEdge,
    GraphGroup, GraphLane, GraphLayout, GraphNode, GraphShape, GraphSpec, LayoutRect, PlacedEdge,
    PlacedGroup, PlacedNode, TextMetrics, layout_graph,
};
pub use icon::IconKind;
pub use link::{Link, Target};
pub use meter::{Certainty, Meter, MeterBar, MeterCell, MeterLevel, MeterPart};
pub use text::{
    CodeLineRole, Depth, DiffMark, HeadingLevel, ParseDepthError, RichText, TextFill, TextRun,
    WrapMode,
};

#[cfg(test)]
mod doc_tests;
