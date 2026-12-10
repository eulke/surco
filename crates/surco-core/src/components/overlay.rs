//! Overlay model (`Overlay` and `OverlayKind`) opened over a [`Screen`](super::Screen).

use crate::boxes::PartId;
use crate::components::legend::Legend;
use crate::components::scroll::Sight;
use crate::doc::Doc;

/// Presentation semantics of an [`Overlay`]; each host chooses its idiomatic layout.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum OverlayKind {
    /// Standard modal box (help, command palette, details).
    #[default]
    Box,
    /// Compact modal confirmation dialog.
    Confirmation,
    /// Modal on-demand evidence drawer (slide-in on wide screens, full-screen route on narrow).
    Drawer,
    /// Lightweight non-blocking anchored menu; dismisses on outside click or `Stroke::Decline`.
    Popover { anchor: PartId },
}

impl OverlayKind {
    /// True when this overlay blocks keys targeting the underlying screen.
    #[must_use]
    pub const fn is_modal(&self) -> bool {
        !matches!(self, Self::Popover { .. })
    }
}

/// Content and interaction state of an overlay opened over a screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    pub title: String,
    pub kind: OverlayKind,
    pub doc: Doc,
    pub legend: Legend,
    pub sight: Sight,
}

impl Overlay {
    #[must_use]
    pub fn new(title: impl Into<String>, doc: Doc) -> Self {
        Self {
            title: title.into(),
            kind: OverlayKind::Box,
            doc,
            legend: Legend::new(),
            sight: Sight::default(),
        }
    }

    #[must_use]
    pub fn confirmation(title: impl Into<String>, doc: Doc) -> Self {
        Self {
            kind: OverlayKind::Confirmation,
            ..Self::new(title, doc)
        }
    }

    #[must_use]
    pub fn drawer(title: impl Into<String>, doc: Doc) -> Self {
        Self {
            kind: OverlayKind::Drawer,
            ..Self::new(title, doc)
        }
    }

    #[must_use]
    pub fn popover(anchor: PartId, title: impl Into<String>, doc: Doc) -> Self {
        Self {
            kind: OverlayKind::Popover { anchor },
            ..Self::new(title, doc)
        }
    }

    #[must_use]
    pub fn kind(mut self, kind: OverlayKind) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub fn in_sight(mut self, sight: Sight) -> Self {
        self.sight = sight;
        self
    }

    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }
}
