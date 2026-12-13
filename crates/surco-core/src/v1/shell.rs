//! Top-level application viewport ([`Shell`]), multi-pane layout
//! ([`ShellPanes`]), stackable [`Layer`]s, and canonical [`Notice`] queue.

use surco_tokens::v2::Tone;

use crate::v1::id::{Location, NodeId};
use crate::v1::node::Node;
use crate::v1::text::Depth;

/// One breadcrumb entry in the [`Shell`] navigation trail.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BreadcrumbItem {
    pub id: NodeId,
    pub label: String,
    pub current: bool,
}

impl BreadcrumbItem {
    #[must_use]
    pub fn new(id: NodeId, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            current: false,
        }
    }

    #[must_use]
    pub const fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

/// Preferred width class for a side [`Pane`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PaneWidth {
    Narrow,
    #[default]
    Standard,
    Wide,
}

/// One structural pane inside [`ShellPanes`].
#[derive(Debug, Clone, PartialEq)]
pub struct Pane {
    pub id: NodeId,
    pub title: Option<String>,
    pub width: PaneWidth,
    pub body: Node,
}

impl Pane {
    #[must_use]
    pub fn new(id: NodeId, body: impl Into<Node>) -> Self {
        Self {
            id,
            title: None,
            width: PaneWidth::Standard,
            body: body.into(),
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub const fn width(mut self, width: PaneWidth) -> Self {
        self.width = width;
        self
    }

    #[must_use]
    pub fn at_depth(&self, limit: Depth) -> Self {
        Self {
            id: self.id.clone(),
            title: self.title.clone(),
            width: self.width,
            body: self.body.at_depth(limit),
        }
    }
}

/// 1-, 2-, or 3-pane application workspace structure (`primary` + optional `left` and `right`).
#[derive(Debug, Clone, PartialEq)]
pub struct ShellPanes {
    pub primary: Pane,
    pub left: Option<Pane>,
    pub right: Option<Pane>,
}

impl ShellPanes {
    #[must_use]
    pub fn single(primary: Pane) -> Self {
        Self {
            primary,
            left: None,
            right: None,
        }
    }

    #[must_use]
    pub fn left(mut self, pane: Pane) -> Self {
        self.left = Some(pane);
        self
    }

    #[must_use]
    pub fn right(mut self, pane: Pane) -> Self {
        self.right = Some(pane);
        self
    }

    #[must_use]
    pub fn at_depth(&self, limit: Depth) -> Self {
        Self {
            primary: self.primary.at_depth(limit),
            left: self.left.as_ref().map(|p| p.at_depth(limit)),
            right: self.right.as_ref().map(|p| p.at_depth(limit)),
        }
    }
}

/// Edge from which a [`LayerKind::Sheet`] slides into view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SheetEdge {
    Left,
    #[default]
    Right,
    Bottom,
}

/// Semantic kind of a stacked [`Layer`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LayerKind {
    /// Centered modal dialog.
    Dialog,
    /// Compact modal confirmation prompt.
    Confirm,
    /// Edge-anchored slide-in sheet (may adapt to bottom/full on compact viewports).
    Sheet { edge: SheetEdge },
    /// Non-modal floating surface positioned relative to `anchor`.
    Anchored { anchor: NodeId },
}

/// Logical size class for a [`Layer`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LayerSize {
    Sm,
    #[default]
    Md,
    Lg,
    Full,
}

/// One entry in [`Shell::layers`] (LIFO Escape and focus-restoration stack).
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub id: NodeId,
    pub kind: LayerKind,
    pub size: LayerSize,
    pub title: Node,
    pub body: Node,
    pub footer: Option<Node>,
    pub dismissible: bool,
}

impl Layer {
    #[must_use]
    pub fn new(id: NodeId, kind: LayerKind, title: impl Into<Node>, body: impl Into<Node>) -> Self {
        Self {
            id,
            kind,
            size: LayerSize::Md,
            title: title.into(),
            body: body.into(),
            footer: None,
            dismissible: true,
        }
    }

    #[must_use]
    pub const fn size(mut self, size: LayerSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn footer(mut self, footer: impl Into<Node>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    #[must_use]
    pub const fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    #[must_use]
    pub fn at_depth(&self, limit: Depth) -> Self {
        Self {
            id: self.id.clone(),
            kind: self.kind.clone(),
            size: self.size,
            title: self.title.at_depth(limit),
            body: self.body.at_depth(limit),
            footer: self.footer.as_ref().map(|f| f.at_depth(limit)),
            dismissible: self.dismissible,
        }
    }
}

/// Optional action button attached to a [`Notice`].
///
/// Activating it emits [`crate::v1::Input::Activate`] with `id`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NoticeAction {
    pub id: NodeId,
    pub label: String,
}

/// Declarative status notification owned by [`Shell::notices`].
///
/// `Shell.notices` is the sole canonical notification source of truth; hosts
/// never maintain competing imperative notification queues.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Notice {
    pub id: NodeId,
    pub tone: Tone,
    pub title: String,
    pub body: Option<String>,
    pub action: Option<NoticeAction>,
    pub dismissible: bool,
}

impl Notice {
    #[must_use]
    pub fn new(id: NodeId, tone: Tone, title: impl Into<String>) -> Self {
        Self {
            id,
            tone,
            title: title.into(),
            body: None,
            action: None,
            dismissible: true,
        }
    }

    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    #[must_use]
    pub fn action(mut self, id: NodeId, label: impl Into<String>) -> Self {
        self.action = Some(NoticeAction {
            id,
            label: label.into(),
        });
        self
    }

    #[must_use]
    pub const fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }
}

/// Top-level application viewport returned by [`crate::v1::App::view`].
#[derive(Debug, Clone, PartialEq)]
pub struct Shell {
    pub title: String,
    pub location: Option<Location>,
    pub breadcrumbs: Vec<BreadcrumbItem>,
    pub header: Option<Node>,
    pub panes: ShellPanes,
    pub footer: Option<Node>,
    /// Stackable layers evaluated LIFO for `Escape` dismissal and focus restoration.
    pub layers: Vec<Layer>,
    /// Single canonical declarative notification queue.
    pub notices: Vec<Notice>,
    /// Optional programmatic focus target.
    pub focus: Option<NodeId>,
}

impl Shell {
    /// Creates a single-pane [`Shell`] with `title` and primary pane `body`.
    #[must_use]
    pub fn new(title: impl Into<String>, primary_body: impl Into<Node>) -> Self {
        Self {
            title: title.into(),
            location: None,
            breadcrumbs: Vec::new(),
            header: None,
            panes: ShellPanes::single(Pane::new(NodeId::new("primary"), primary_body)),
            footer: None,
            layers: Vec::new(),
            notices: Vec::new(),
            focus: None,
        }
    }

    /// Creates a [`Shell`] with an explicit [`ShellPanes`] configuration.
    #[must_use]
    pub fn with_panes(title: impl Into<String>, panes: ShellPanes) -> Self {
        Self {
            title: title.into(),
            location: None,
            breadcrumbs: Vec::new(),
            header: None,
            panes,
            footer: None,
            layers: Vec::new(),
            notices: Vec::new(),
            focus: None,
        }
    }

    #[must_use]
    pub fn location(mut self, location: Location) -> Self {
        self.location = Some(location);
        self
    }

    #[must_use]
    pub fn breadcrumbs(mut self, breadcrumbs: Vec<BreadcrumbItem>) -> Self {
        self.breadcrumbs = breadcrumbs;
        self
    }

    #[must_use]
    pub fn header(mut self, header: impl Into<Node>) -> Self {
        self.header = Some(header.into());
        self
    }

    #[must_use]
    pub fn footer(mut self, footer: impl Into<Node>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    #[must_use]
    pub fn left_pane(mut self, pane: Pane) -> Self {
        self.panes.left = Some(pane);
        self
    }

    #[must_use]
    pub fn right_pane(mut self, pane: Pane) -> Self {
        self.panes.right = Some(pane);
        self
    }

    #[must_use]
    pub fn push_layer(mut self, layer: Layer) -> Self {
        self.layers.push(layer);
        self
    }

    #[must_use]
    pub fn push_notice(mut self, notice: Notice) -> Self {
        self.notices.push(notice);
        self
    }

    #[must_use]
    pub fn focus(mut self, id: NodeId) -> Self {
        self.focus = Some(id);
        self
    }

    /// Applies [`Node::at_depth`] across all shell panes, chrome, and stacked layers.
    #[must_use]
    pub fn at_depth(&self, limit: Depth) -> Self {
        Self {
            title: self.title.clone(),
            location: self.location.clone(),
            breadcrumbs: self.breadcrumbs.clone(),
            header: self.header.as_ref().map(|h| h.at_depth(limit)),
            panes: self.panes.at_depth(limit),
            footer: self.footer.as_ref().map(|f| f.at_depth(limit)),
            layers: self.layers.iter().map(|l| l.at_depth(limit)).collect(),
            notices: self.notices.clone(),
            focus: self.focus.clone(),
        }
    }
}
