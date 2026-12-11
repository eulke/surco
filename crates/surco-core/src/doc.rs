//! [`Doc`] and [`Depth`]: ordered, depth-filtered, equality-comparable collections of open [`Piece`]s.

use core::any::Any;
use core::fmt;
use core::str::FromStr;
use std::sync::Arc;

use surco_tokens::Space;

use crate::boxes::{Boxes, Element};
use crate::cells::Cells;
use crate::line::Line;
use crate::markup::Markup;
use crate::piece::{LaysRegion, Piece, Stands};

/// Progressive disclosure level for a [`Doc`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Depth {
    /// Headline and essential facts.
    Glance,
    /// Standard full output.
    #[default]
    Full,
    /// Deep diagnostics and full context.
    Dig,
}

impl Depth {
    /// All canonical names accepted by [`FromStr`].
    pub const ALL: [(&'static str, Self); 3] = [
        ("glance", Self::Glance),
        ("full", Self::Full),
        ("dig", Self::Dig),
    ];

    /// Whether a piece attached at `self` is visible when rendering at `asked`.
    #[must_use]
    pub const fn shown_at(self, asked: Self) -> bool {
        (self as u8) <= (asked as u8)
    }
}

impl fmt::Display for Depth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Glance => f.write_str("glance"),
            Self::Full => f.write_str("full"),
            Self::Dig => f.write_str("dig"),
        }
    }
}

/// Error returned when parsing a [`Depth`] fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDepthError(pub String);

impl fmt::Display for ParseDepthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown depth `{}` (expected `glance`, `full`, or `dig`)",
            self.0
        )
    }
}

impl std::error::Error for ParseDepthError {}

impl FromStr for Depth {
    type Err = ParseDepthError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "glance" => Ok(Self::Glance),
            "full" => Ok(Self::Full),
            "dig" => Ok(Self::Dig),
            _ => Err(ParseDepthError(value.to_string())),
        }
    }
}

/// Private trait enabling `PartialEq` over erased [`Piece`] trait objects via `Any`.
trait Held: Piece {
    fn as_any(&self) -> &dyn Any;
    fn eq_held(&self, other: &dyn Held) -> bool;
}

impl<P: Piece + PartialEq> Held for P {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn eq_held(&self, other: &dyn Held) -> bool {
        other
            .as_any()
            .downcast_ref::<P>()
            .is_some_and(|rhs| self == rhs)
    }
}

/// Internal memoization piece created by [`Doc::memo`].
#[derive(Debug, Clone, PartialEq)]
struct MemoPiece {
    id: String,
    revision: u64,
    inner: Doc,
}

impl Piece for MemoPiece {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.inner.cells(to)
    }

    fn markup(&self, to: &Markup) -> String {
        self.inner.markup(to)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        to.memoized(&self.id, self.revision, |child| self.inner.boxes(child))
    }

    fn stands(&self) -> Stands {
        self.inner
            .entries
            .first()
            .map_or(Stands::Apart, |e| e.piece.stands())
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        self.inner.region_layer().map(|(_, layer)| layer)
    }
}

/// Internal scope-naming piece created by [`Doc::with_named`].
#[derive(Clone)]
struct NamedPiece {
    id: String,
    inner: Arc<dyn Held>,
}

impl fmt::Debug for NamedPiece {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NamedPiece")
            .field("id", &self.id)
            .field("inner", &self.inner)
            .finish()
    }
}

impl PartialEq for NamedPiece {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && (Arc::ptr_eq(&self.inner, &other.inner) || self.inner.eq_held(&*other.inner))
    }
}

impl Piece for NamedPiece {
    fn cells(&self, to: &Cells) -> Vec<Line> {
        self.inner.cells(to)
    }

    fn markup(&self, to: &Markup) -> String {
        self.inner.markup(to)
    }

    fn boxes(&self, to: &Boxes) -> Element {
        self.inner.boxes(&to.within(&self.id))
    }

    fn stands(&self) -> Stands {
        self.inner.stands()
    }

    fn cuts_without_wrapping(&self) -> bool {
        self.inner.cuts_without_wrapping()
    }

    fn lays_region(&self) -> Option<&dyn LaysRegion> {
        self.inner.lays_region()
    }
}

#[derive(Clone)]
struct Entry {
    piece: Arc<dyn Held>,
    depth: Depth,
}

impl fmt::Debug for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("depth", &self.depth)
            .field("piece", &self.piece)
            .finish()
    }
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.depth == other.depth
            && (Arc::ptr_eq(&self.piece, &other.piece) || self.piece.eq_held(&*other.piece))
    }
}

/// What a surface says: an ordered list of open [`Piece`]s, each visible from a [`Depth`] on.
///
/// Cloning a [`Doc`] clones reference-counted pointers and copies no text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    entries: Vec<Entry>,
}

impl Doc {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends `piece` visible at [`Depth::Glance`] (always shown).
    #[must_use]
    pub fn with<P: Piece + PartialEq>(mut self, piece: P) -> Self {
        self.push(piece);
        self
    }

    /// Appends `piece` visible at [`Depth::Glance`] under an explicit stable
    /// [`crate::PartId`] scope segment (`id`), independent of sibling order.
    #[must_use]
    pub fn with_named<P: Piece + PartialEq>(mut self, id: impl Into<String>, piece: P) -> Self {
        self.push_named_at(id, piece, Depth::Glance);
        self
    }

    /// Appends `piece` visible from `depth` onward under an explicit stable
    /// [`crate::PartId`] scope segment (`id`).
    #[must_use]
    pub fn with_named_at<P: Piece + PartialEq>(
        mut self,
        id: impl Into<String>,
        piece: P,
        depth: Depth,
    ) -> Self {
        self.push_named_at(id, piece, depth);
        self
    }

    /// Appends `piece` visible from `depth` onward.
    #[must_use]
    pub fn with_at<P: Piece + PartialEq>(mut self, piece: P, depth: Depth) -> Self {
        self.push_at(piece, depth);
        self
    }

    /// Appends a memoized piece boundary keyed by `(id, revision)`.
    ///
    /// Graphical hosts skip rebuilding and diffing the subtree in `O(1)` when
    /// `(PartId, revision)` matches the previous frame.
    #[must_use]
    pub fn memo<P, F>(self, id: impl Into<String>, revision: u64, build: F) -> Self
    where
        P: Piece + PartialEq,
        F: FnOnce() -> P,
    {
        let inner = Doc::new().with(build());
        self.with(MemoPiece {
            id: id.into(),
            revision,
            inner,
        })
    }

    /// Appends a collection of pieces of the same type.
    #[must_use]
    pub fn with_all<P: Piece + PartialEq>(mut self, pieces: impl IntoIterator<Item = P>) -> Self {
        for piece in pieces {
            self.push(piece);
        }
        self
    }

    /// Pushes `piece` visible at [`Depth::Glance`].
    pub fn push<P: Piece + PartialEq>(&mut self, piece: P) {
        self.push_at(piece, Depth::Glance);
    }

    /// Pushes `piece` visible at [`Depth::Glance`] under stable scope `id`.
    pub fn push_named<P: Piece + PartialEq>(&mut self, id: impl Into<String>, piece: P) {
        self.push_named_at(id, piece, Depth::Glance);
    }

    /// Pushes `piece` visible from `depth` onward under stable scope `id`.
    pub fn push_named_at<P: Piece + PartialEq>(
        &mut self,
        id: impl Into<String>,
        piece: P,
        depth: Depth,
    ) {
        self.push_at(
            NamedPiece {
                id: id.into(),
                inner: Arc::new(piece),
            },
            depth,
        );
    }

    /// Pushes `piece` visible from `depth` onward.
    pub fn push_at<P: Piece + PartialEq>(&mut self, piece: P, depth: Depth) {
        self.entries.push(Entry {
            piece: Arc::new(piece),
            depth,
        });
    }

    /// Appends all entries from `other`, preserving their depths.
    pub fn extend(&mut self, other: Doc) {
        self.entries.extend(other.entries);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns a view of this document filtered to pieces visible at `depth`.
    #[must_use]
    pub fn at_depth(&self, depth: Depth) -> Self {
        Self {
            entries: self
                .entries
                .iter()
                .filter(|e| e.depth.shown_at(depth))
                .cloned()
                .collect(),
        }
    }

    /// Splits this document around index `idx` into `(above, under)`.
    #[must_use]
    pub fn split_around(&self, idx: usize) -> (Doc, Doc) {
        let above = Doc {
            entries: self.entries[..idx.min(self.entries.len())].to_vec(),
        };
        let under = Doc {
            entries: if idx + 1 < self.entries.len() {
                self.entries[idx + 1..].to_vec()
            } else {
                Vec::new()
            },
        };
        (above, under)
    }

    /// Finds the piece that implements [`LaysRegion`], if any, together with its index.
    #[must_use]
    pub fn region_layer(&self) -> Option<(usize, &dyn LaysRegion)> {
        self.entries
            .iter()
            .enumerate()
            .find_map(|(i, e)| e.piece.lays_region().map(|layer| (i, layer)))
    }

    /// Counts how many pieces in this document implement [`LaysRegion`].
    /// More than one in a single region is an application fault caught by the Region guard.
    #[must_use]
    pub fn region_layer_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.piece.lays_region().is_some())
            .count()
    }

    /// Draws this document in cells with standard Surco inter-piece rhythm.
    #[must_use]
    pub fn cells(&self, to: &Cells) -> Vec<Line> {
        self.cells_with_rhythm(to, false)
    }

    /// Draws this document in cells; when `close` is true, omits blank separator rows.
    #[must_use]
    pub fn cells_with_rhythm(&self, to: &Cells, close: bool) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut headed = false;
        for entry in &self.entries {
            let mut drawn = entry.piece.cells(to);
            if to.width.cuts() && !entry.piece.cuts_without_wrapping() {
                drawn = drawn
                    .into_iter()
                    .flat_map(|line| to.rows_within(&line))
                    .collect();
            } else {
                drawn = drawn.into_iter().map(|line| to.normalize(line)).collect();
            }
            if headed && drawn.first().is_some_and(|line| line.text().is_empty()) {
                drawn.remove(0);
            }
            let Some(first) = drawn.first() else {
                continue;
            };
            let stands = entry.piece.stands();
            let hangs = close || headed || matches!(stands, Stands::Under);
            let spaced =
                first.text().is_empty() || lines.last().is_none_or(|line| line.text().is_empty());
            if !hangs && !spaced {
                lines.push(Line::new());
            }
            lines.extend(drawn);
            headed = matches!(stands, Stands::Heads);
        }
        let opens = lines
            .iter()
            .position(|line| !line.text().is_empty())
            .unwrap_or(lines.len());
        lines.drain(..opens);
        lines
    }

    /// Draws this document as GitHub-Flavored Markdown.
    #[must_use]
    pub fn markup(&self, to: &Markup) -> String {
        let mut parts: Vec<String> = Vec::new();
        for (idx, entry) in self.entries.iter().enumerate() {
            let ctx = if idx == 0 { *to } else { to.following() };
            let rendered = entry.piece.markup(&ctx);
            let trimmed = rendered.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        if parts.is_empty() {
            String::new()
        } else {
            parts.join("\n\n")
        }
    }

    /// Draws each piece separately as Markdown (used by `surco-markdown::chat` packing).
    #[must_use]
    pub fn markup_pieces(&self, to: &Markup) -> Vec<String> {
        self.entries
            .iter()
            .enumerate()
            .map(|(idx, e)| {
                let ctx = if idx == 0 { *to } else { to.following() };
                e.piece.markup(&ctx)
            })
            .filter(|s| !s.trim().is_empty())
            .collect()
    }

    /// Draws this document as a unitless [`Element`] box tree.
    #[must_use]
    pub fn boxes(&self, to: &Boxes) -> Element {
        let mut children = Vec::with_capacity(self.entries.len());
        for (idx, entry) in self.entries.iter().enumerate() {
            if entry.piece.as_any().is::<MemoPiece>() || entry.piece.as_any().is::<NamedPiece>() {
                children.push(entry.piece.boxes(to));
            } else {
                let seg = format!("p{idx}");
                let child_ctx = to.within(&seg);
                children.push(entry.piece.boxes(&child_ctx));
            }
        }
        if children.len() == 1 {
            children.remove(0)
        } else {
            Element::column(Space::Md, children)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_tokens::TypeRole;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct DummyA(String);
    impl Piece for DummyA {
        fn cells(&self, to: &Cells) -> Vec<Line> {
            vec![to.span(&self.0, surco_tokens::Tone::Plain)]
        }
        fn markup(&self, _: &Markup) -> String {
            self.0.clone()
        }
        fn boxes(&self, _: &Boxes) -> Element {
            Element::text(TypeRole::Body, &self.0)
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct DummyB(String);
    impl Piece for DummyB {
        fn cells(&self, to: &Cells) -> Vec<Line> {
            vec![to.span(&self.0, surco_tokens::Tone::Strong)]
        }
        fn markup(&self, _: &Markup) -> String {
            self.0.clone()
        }
        fn boxes(&self, _: &Boxes) -> Element {
            Element::text(TypeRole::Body, &self.0)
        }
        fn stands(&self) -> Stands {
            Stands::Under
        }
    }

    #[test]
    fn doc_equality_compares_values_across_types_and_depths() {
        let d1 = Doc::new()
            .with(DummyA("hi".into()))
            .with(DummyB("sub".into()));
        let d2 = Doc::new()
            .with(DummyA("hi".into()))
            .with(DummyB("sub".into()));
        let d3 = Doc::new()
            .with(DummyB("hi".into()))
            .with(DummyB("sub".into()));
        let d4 = Doc::new()
            .with_at(DummyA("hi".into()), Depth::Dig)
            .with(DummyB("sub".into()));
        assert_eq!(d1, d2);
        assert_ne!(d1, d3);
        assert_ne!(d1, d4);
    }

    #[test]
    fn doc_rhythm_hangs_under_and_spaces_apart() {
        let doc = Doc::new()
            .with(DummyA("first".into()))
            .with(DummyB("hangs".into()))
            .with(DummyA("third".into()));
        let lines = doc.cells(&Cells::plain());
        let texts: Vec<String> = lines.iter().map(Line::text).collect();
        assert_eq!(texts, vec!["first", "hangs", "", "third"]);
    }

    #[test]
    fn depth_parsing_and_filtering() {
        assert_eq!("glance".parse::<Depth>(), Ok(Depth::Glance));
        assert_eq!("FULL".parse::<Depth>(), Ok(Depth::Full));
        assert_eq!("dig".parse::<Depth>(), Ok(Depth::Dig));
        assert!("bad".parse::<Depth>().is_err());

        let doc = Doc::new()
            .with_at(DummyA("g".into()), Depth::Glance)
            .with_at(DummyA("f".into()), Depth::Full)
            .with_at(DummyA("d".into()), Depth::Dig);
        assert_eq!(doc.at_depth(Depth::Glance).len(), 1);
        assert_eq!(doc.at_depth(Depth::Full).len(), 2);
        assert_eq!(doc.at_depth(Depth::Dig).len(), 3);
    }

    #[test]
    fn with_named_produces_stable_part_ids_independent_of_sibling_order() {
        use crate::components::{Section, Select, Toggle};

        let ctx = Boxes::default();
        let before = Doc::new()
            .with_named("target", Select::new("Target", [("a", "A"), ("b", "B")]))
            .with_named("dry-run", Toggle::new("Dry run", false));
        let after = Doc::new()
            .with(DummyA("inserted header".into()))
            .with(DummyB("inserted subtitle".into()))
            .with_named("dry-run", Toggle::new("Dry run", false))
            .with_named("target", Select::new("Target", [("a", "A"), ("b", "B")]));

        let before_outline = before.boxes(&ctx).outline();
        let after_outline = after.boxes(&ctx).outline();
        assert!(
            before_outline.contains(r#"part="target/select""#),
            "{before_outline}"
        );
        assert!(
            after_outline.contains(r#"part="target/select""#),
            "{after_outline}"
        );
        assert!(
            before_outline.contains(r#"part="dry-run/toggle""#),
            "{before_outline}"
        );
        assert!(
            after_outline.contains(r#"part="dry-run/toggle""#),
            "{after_outline}"
        );

        // cells(), markup(), and stands() delegate identically to unnamed pieces.
        let unnamed = Doc::new()
            .with(DummyA("first".into()))
            .with(DummyB("hangs".into()));
        let named = Doc::new()
            .with_named("a", DummyA("first".into()))
            .with_named("b", DummyB("hangs".into()));
        assert_eq!(unnamed.cells(&Cells::plain()), named.cells(&Cells::plain()));
        assert_eq!(
            unnamed.markup(&Markup::forge()),
            named.markup(&Markup::forge())
        );

        // Section::with_named scopes child pieces stably under `body/<id>`.
        let sec = Section::new(Line::new().plain("Settings"))
            .with_named("mode", Toggle::new("Strict", true).part("sw"));
        let sec_outline = sec.boxes(&ctx).outline();
        assert!(
            sec_outline.contains(r#"part="body/mode/sw""#),
            "{sec_outline}"
        );
    }
}
