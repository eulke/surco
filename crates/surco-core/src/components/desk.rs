//! Multi-pane workspace block combining a navigation rail, a scrollable
//! content [`Pane`], and a decision [`DeskFoot`].
//!
//! [`Desk`] implements [`Prompt`] so surfaces recognize it as an interactive
//! block inside a [`Doc`] or [`Region`](super::Region) without coupling [`Doc`]
//! to concrete layout details.

use super::{ChoiceRow, Legend, Sight, TypedRow};
use crate::doc::{Doc, Prompt};

/// Interactive workspace block pairing a header, a grouped navigation rail,
/// a scrollable content [`Pane`], and a decision [`DeskFoot`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Desk {
    /// Header title segments joined by separators on the first row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub title: Vec<String>,
    /// Optional label at the far end of the first row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    /// Optional one-line summary of what this workspace is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gist: Option<String>,
    /// Optional one-line description of what was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
    /// Navigation and summary groups shown in the side rail.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rail: Vec<RailGroup>,
    /// Primary scrollable document pane.
    pub pane: Pane,
    /// Interactive question, options or input row, and key legend at the foot.
    pub foot: DeskFoot,
}

impl Desk {
    /// Creates a workspace desk holding `pane` and `foot`.
    #[must_use]
    pub fn new(pane: Pane, foot: DeskFoot) -> Self {
        Self {
            title: Vec::new(),
            edge: None,
            gist: None,
            asked: None,
            rail: Vec::new(),
            pane,
            foot,
        }
    }

    /// Sets header [`title`](Self::title) segments.
    #[must_use]
    pub fn title<S: Into<String>>(mut self, parts: impl IntoIterator<Item = S>) -> Self {
        self.title = parts.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the far-edge header label.
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Sets the one-line summary gist.
    #[must_use]
    pub fn gist(mut self, gist: impl Into<String>) -> Self {
        self.gist = Some(gist.into());
        self
    }

    /// Sets the one-line description of what was asked.
    #[must_use]
    pub fn asked(mut self, asked: impl Into<String>) -> Self {
        self.asked = Some(asked.into());
        self
    }

    /// Appends a [`RailGroup`] to the navigation rail.
    #[must_use]
    pub fn rail_group(mut self, group: RailGroup) -> Self {
        self.rail.push(group);
        self
    }
}

impl Prompt for Desk {
    fn kind(&self) -> &'static str {
        "desk"
    }
}

/// Group of related [`RailRow`]s inside a [`Desk`]'s navigation rail.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RailGroup {
    /// Optional heading above the group's rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Rows contained in this group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<RailRow>,
}

impl RailGroup {
    /// Creates an untitled rail group holding `rows`.
    #[must_use]
    pub fn new(rows: impl IntoIterator<Item = RailRow>) -> Self {
        Self {
            title: None,
            rows: rows.into_iter().collect(),
        }
    }

    /// Sets the group heading [`title`](Self::title).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Appends a single [`RailRow`] to this group.
    #[must_use]
    pub fn row(mut self, row: RailRow) -> Self {
        self.rows.push(row);
        self
    }
}

/// Single entry in a [`RailGroup`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RailRow {
    /// Selectable stop or step in the rail, with an optional leading `lead`
    /// index/step marker and pointer state.
    Stop {
        lead: String,
        name: String,
        #[serde(default, skip_serializing_if = "super::is_false")]
        pointed: bool,
    },
    /// Summary count of items, optionally bound to a shortcut `key`.
    Tally {
        what: String,
        count: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<char>,
    },
    /// Contextual note or factor weighing on the decision.
    Weighs(String),
}

impl RailRow {
    /// Creates a [`RailRow::Stop`].
    #[must_use]
    pub fn stop(lead: impl Into<String>, name: impl Into<String>, pointed: bool) -> Self {
        Self::Stop {
            lead: lead.into(),
            name: name.into(),
            pointed,
        }
    }

    /// Creates a [`RailRow::Tally`].
    #[must_use]
    pub fn tally(what: impl Into<String>, count: usize, key: Option<char>) -> Self {
        Self::Tally {
            what: what.into(),
            count,
            key,
        }
    }

    /// Creates a [`RailRow::Weighs`].
    #[must_use]
    pub fn weighs(text: impl Into<String>) -> Self {
        Self::Weighs(text.into())
    }
}

/// Scrollable document pane inside a [`Desk`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pane {
    /// Pane title displayed above the document.
    pub title: String,
    /// Optional label at the far end of the pane title row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    /// Optional location label shown when no navigation rail is visible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    /// Document rendered inside the pane.
    pub doc: Doc,
    /// Requested scroll position for [`doc`](Self::doc).
    #[serde(default)]
    pub sight: Sight,
}

impl Pane {
    /// Creates a pane titled `title` displaying `doc`.
    #[must_use]
    pub fn new(title: impl Into<String>, doc: Doc) -> Self {
        Self {
            title: title.into(),
            edge: None,
            place: None,
            doc,
            sight: Sight::default(),
        }
    }

    /// Sets the far-edge label on the pane title row.
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Sets the fallback location label used when the rail is hidden.
    #[must_use]
    pub fn place(mut self, place: impl Into<String>) -> Self {
        self.place = Some(place.into());
        self
    }

    /// Sets the requested scroll [`Sight`] for [`doc`](Self::doc).
    #[must_use]
    pub fn in_sight(mut self, sight: Sight) -> Self {
        self.sight = sight;
        self
    }
}

/// Interactive decision footer displayed beneath a [`Desk`]'s [`Pane`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DeskFoot {
    /// Prompt question asked of the user.
    pub question: String,
    /// Current interaction mode (numbered options, confirmation, or text input).
    pub row: FootRow,
    /// Key bindings shown beneath the footer.
    #[serde(default, skip_serializing_if = "Legend::is_empty")]
    pub legend: Legend,
}

impl DeskFoot {
    /// Creates a desk footer with `question`, `row`, and an empty [`Legend`].
    #[must_use]
    pub fn new(question: impl Into<String>, row: FootRow) -> Self {
        Self {
            question: question.into(),
            row,
            legend: Legend::new(),
        }
    }

    /// Sets the key [`Legend`] displayed in the footer.
    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }
}

/// Active interaction state of a [`DeskFoot`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FootRow {
    /// Open choice list with numbered option names and overflow count.
    Options { named: Vec<String>, more: usize },
    /// Confirming a chosen option before submitting.
    Confirming(ChoiceRow),
    /// Typing additional text for a selected option.
    Saying {
        chosen: ChoiceRow,
        asks: String,
        typed: TypedRow,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refused: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Prose;
    use crate::glyphs::InAscii;

    #[test]
    fn desk_builders_prompt_contract_and_in_ascii_work() {
        let pane = Pane::new(
            "proof — step",
            Doc::new().with(Prose::new("diseño — verified")),
        )
        .edge("1 of 2")
        .place("step 1")
        .in_sight(Sight::from_line(2));

        let foot = DeskFoot::new(
            "Apply changes?",
            FootRow::Saying {
                chosen: ChoiceRow::new("adjust").said("send — edit"),
                asks: "what should change?".into(),
                typed: TypedRow::new("> ").before("keep — lock"),
                refused: Some("empty — refused".into()),
            },
        )
        .legend(Legend::new().key("esc", "back — cancel"));

        let desk = Desk::new(pane, foot)
            .title(["workspace — 1", "2 tasks"])
            .edge("needs you")
            .gist("Review — edits")
            .asked("target — file")
            .rail_group(
                RailGroup::new([
                    RailRow::stop("1", "check — ñ", true),
                    RailRow::tally("warnings — ñ", 2, Some('é')),
                    RailRow::weighs("red — baseline"),
                ])
                .title("context — ñ"),
            )
            .rail_group(RailGroup::default().row(RailRow::Weighs("note".into())));

        assert_eq!(desk.kind(), "desk");
        assert!(desk.is_interactive());
        assert_eq!(desk.rail.len(), 2);

        let ascii = desk.in_ascii();
        assert_eq!(ascii.title, vec!["workspace -- 1", "2 tasks"]);
        assert_eq!(ascii.gist.as_deref(), Some("Review -- edits"));
        assert_eq!(ascii.asked.as_deref(), Some("target -- file"));
        assert_eq!(ascii.pane.title, "proof -- step");
        assert_eq!(ascii.rail[0].title.as_deref(), Some("context -- n"));
        assert_eq!(
            ascii.rail[0].rows[1],
            RailRow::Tally {
                what: "warnings -- n".into(),
                count: 2,
                key: Some('e'),
            }
        );
    }
}
