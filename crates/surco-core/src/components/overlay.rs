//! Modal overlay opened above a [`Screen`](super::Screen) (for command
//! palettes, key-binding help, or confirmations).

use super::{Legend, Sight};
use crate::doc::Doc;

/// Content and interaction state of an overlay opened over a screen.
///
/// While an overlay is open, its [`legend`](Self::legend) replaces the
/// underlying screen's key legends and dismissal returns to the screen below.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Overlay {
    /// Title shown at the top of the overlay frame.
    pub title: String,
    /// Document rendered inside the overlay body.
    pub doc: Doc,
    /// Key bindings active while the overlay is open.
    #[serde(default, skip_serializing_if = "Legend::is_empty")]
    pub legend: Legend,
    /// Scroll position requested for [`doc`](Self::doc).
    #[serde(default)]
    pub sight: Sight,
    /// Whether this overlay asks the user to confirm an action before it runs,
    /// allowing narrower sentence wrapping instead of wide tabular rows.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub confirms: bool,
}

impl Overlay {
    /// Creates an overlay with `title` holding `doc` and no key legend yet.
    #[must_use]
    pub fn new(title: impl Into<String>, doc: Doc) -> Self {
        Self {
            title: title.into(),
            doc,
            legend: Legend::new(),
            sight: Sight::default(),
            confirms: false,
        }
    }

    /// Marks this overlay as a confirmation dialog.
    #[must_use]
    pub fn confirming(mut self) -> Self {
        self.confirms = true;
        self
    }

    /// Sets the requested scroll [`Sight`] for the overlay body.
    #[must_use]
    pub fn in_sight(mut self, sight: Sight) -> Self {
        self.sight = sight;
        self
    }

    /// Sets the key [`Legend`] active while the overlay is open.
    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Prose;
    use crate::glyphs::InAscii;

    #[test]
    fn overlay_builders_and_in_ascii_work() {
        let overlay = Overlay::new(
            "keys — help",
            Doc::new().with(Prose::new("diseño — rápido")),
        )
        .confirming()
        .in_sight(Sight::from_line(3))
        .legend(Legend::new().key("esc", "back — close"));

        assert!(overlay.confirms);
        assert_eq!(overlay.sight, Sight::from_line(3));
        assert_eq!(overlay.legend.0.len(), 1);

        let ascii = overlay.in_ascii();
        assert_eq!(ascii.title, "keys -- help");
        assert!(ascii.title.is_ascii());
        assert_eq!(ascii.legend.0[0].does, "back -- close");
        assert_eq!(ascii.doc, Doc::new().with(Prose::new("diseno -- rapido")));
    }
}
