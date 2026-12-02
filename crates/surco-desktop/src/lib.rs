//! Reserved native/GPUI desktop design contract for Surco.
//!
//! `surco-desktop` defines the pure, window-runtime-free contract types and
//! traits (`DesktopSurface`, `Theme`, `Style`, `Viewport`, `Element`, `Screen`)
//! over [`surco_tokens`] and [`surco_core`], resolving semantic roles into
//! 24-bit [`Rgb`] colors and logical-pixel metrics without any ANSI, terminal,
//! TUI, HTML, or `gpui` dependencies.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod element;
pub mod screen;
pub mod style;
pub mod surface;
pub mod theme;
pub mod viewport;

pub use element::{DesktopBarKind, DesktopSegment, DesktopTreeNode, Element};
pub use screen::{DesktopOverlay, DesktopRegion, Screen, SidePlacement};
pub use style::{Style, StyledLine, TextRun};
pub use surco_core::{
    Align, Block, Component, Depth, Doc, Fill, Ground, Mark, Page, PanelBorder, PanelStyle, Rgb,
    SplitRatio, Surface, Syntax, Tone,
};
pub use surco_tokens::{
    MotionToken, Radius, Spacing, WcagError, WcagViolation, assert_wcag_floors,
};
pub use surface::{ContractSurface, DesktopSurface, SurfaceBridge};
pub use theme::{Corner, ResolvedPanelStyle, Space, Theme};
pub use viewport::{Bounds, Insets, Size, Viewport};
