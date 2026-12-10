//! Host-independent desktop window, menu, tray, and frame-timing types.
//!
//! Consumer crates configure a native window through [`Window`], [`Menu`], and
//! [`Tray`] without ever naming GPUI types.

use std::sync::Arc;
use std::time::Duration;

use surco_core::{Mark, Route, Stroke};
use surco_tokens::Theme;

/// Initial or updated window geometry in logical points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowGeometry {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: f32,
    pub height: f32,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: 1280.0,
            height: 820.0,
        }
    }
}

/// One entry in a desktop application menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub stroke: Stroke,
}

impl MenuItem {
    #[must_use]
    pub fn new(label: impl Into<String>, stroke: Stroke) -> Self {
        Self {
            label: label.into(),
            stroke,
        }
    }
}

/// Named top-level menu in the desktop menu bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub items: Vec<MenuItem>,
}

impl Menu {
    #[must_use]
    pub fn new(title: impl Into<String>, items: impl IntoIterator<Item = MenuItem>) -> Self {
        Self {
            title: title.into(),
            items: items.into_iter().collect(),
        }
    }
}

/// Action triggered by clicking an optional system-tray item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// Sends a [`Stroke`] to the running application.
    Stroke(Stroke),
    /// Activates the window and navigates to `Route`.
    Navigate(Route),
}

/// One entry in an optional desktop tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub label: String,
    pub action: TrayAction,
}

impl TrayItem {
    #[must_use]
    pub fn new(label: impl Into<String>, action: TrayAction) -> Self {
        Self {
            label: label.into(),
            action,
        }
    }
}

/// Optional desktop system-tray status and menu specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tray {
    pub mark: Mark,
    pub tooltip: String,
    pub items: Vec<TrayItem>,
}

impl Tray {
    #[must_use]
    pub fn new(mark: Mark, tooltip: impl Into<String>) -> Self {
        Self {
            mark,
            tooltip: tooltip.into(),
            items: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_item(mut self, item: TrayItem) -> Self {
        self.items.push(item);
        self
    }
}

/// Summary percentiles computed over the host's last 1,000 painted frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameStats {
    pub count: usize,
    pub median: Duration,
    pub p95: Duration,
    pub max: Duration,
}

impl FrameStats {
    #[must_use]
    pub fn from_samples(samples: &[Duration]) -> Self {
        if samples.is_empty() {
            return Self::default();
        }
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        let at = |q: f64| {
            let idx = ((sorted.len().saturating_sub(1) as f64) * q).round() as usize;
            sorted.get(idx).copied().unwrap_or_default()
        };
        Self {
            count: sorted.len(),
            median: at(0.50),
            p95: at(0.95),
            max: sorted.last().copied().unwrap_or_default(),
        }
    }
}

/// Complete desktop window configuration supplied by a product to [`crate::run`].
pub struct Window {
    pub title: String,
    pub dark: Theme,
    pub light: Theme,
    pub geometry: WindowGeometry,
    pub on_geometry: Option<Arc<dyn Fn(WindowGeometry) + Send + Sync>>,
    pub menus: Vec<Menu>,
    pub tray: Option<Tray>,
}

impl Window {
    /// Creates a window with Surco's built-in themes and default 1280x820 geometry.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            dark: Theme::dark(),
            light: Theme::light(),
            geometry: WindowGeometry::default(),
            on_geometry: None,
            menus: Vec::new(),
            tray: None,
        }
    }

    #[must_use]
    pub fn themes(mut self, dark: Theme, light: Theme) -> Self {
        self.dark = dark;
        self.light = light;
        self
    }

    #[must_use]
    pub fn geometry(mut self, geometry: WindowGeometry) -> Self {
        self.geometry = geometry;
        self
    }

    #[must_use]
    pub fn on_geometry(mut self, cb: impl Fn(WindowGeometry) + Send + Sync + 'static) -> Self {
        self.on_geometry = Some(Arc::new(cb));
        self
    }

    #[must_use]
    pub fn menu(mut self, menu: Menu) -> Self {
        self.menus.push(menu);
        self
    }

    #[must_use]
    pub fn tray(mut self, tray: Tray) -> Self {
        self.tray = Some(tray);
        self
    }
}
