//! Whole-interface layout state as pure data: breadcrumb trail, status
//! [`Tally`], primary and side [`Region`]s, resource [`Meter`], [`Attention`]
//! or [`Noted`] status, key [`Legend`]s, and modal [`Overlay`].
//!
//! A [`Screen`] holds [`Doc`]s in semantic regions without any cell width,
//! pixel geometry, or ANSI styling. Each rendering surface lays out the
//! regions according to its medium and hands back a [`ScreenLaid`] scroll
//! snapshot so callers can advance [`Sight`] on subsequent key events.

use super::{Attention, Legend, Meter, Noted, Overlay, Sight, StatusMark, Tally};
use crate::components::Laid;
use crate::doc::{Block, Depth, Doc};

/// Complete layout model for a full-screen view, independent of terminal
/// dimensions, color capabilities, or TUI framework.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Screen {
    /// Breadcrumb trail from outermost context to the current location.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trail: Vec<String>,
    /// Item counts grouped by [`StatusMark`], or [`Tally::Uncounted`].
    #[serde(default)]
    pub tally: Tally,
    /// Optional header document spanning across the top of the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<Doc>,
    /// Primary content region.
    pub main: Region,
    /// Optional companion region beside [`main`](Self::main).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    /// Optional resource usage meter displayed below the regions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meter: Option<Meter>,
    /// Optional banner requesting human action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention: Option<Attention>,
    /// Transient outcome notice shown in place of [`attention`](Self::attention).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noted: Option<Noted>,
    /// Key bindings scoped to what is currently on screen.
    #[serde(default, skip_serializing_if = "Legend::is_empty")]
    pub legend: Legend,
    /// Global key bindings available whenever text input is not active.
    #[serde(default, skip_serializing_if = "Legend::is_empty")]
    pub anywhere: Legend,
    /// Whether text input is active directly on the screen itself (suppressing
    /// global single-key bindings in [`anywhere`](Self::anywhere)).
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub typed: bool,
    /// Modal overlay currently open above the screen; its [`Overlay::legend`]
    /// takes precedence while open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<Overlay>,
    /// Optional window or tab title for surfaces that support host titles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl Screen {
    /// Creates a screen displaying `main` with empty legends and an uncounted
    /// tally.
    #[must_use]
    pub fn new(main: Region) -> Self {
        Self {
            trail: Vec::new(),
            tally: Tally::Uncounted,
            about: None,
            main,
            side: None,
            meter: None,
            attention: None,
            noted: None,
            legend: Legend::new(),
            anywhere: Legend::new(),
            typed: false,
            overlay: None,
            title: None,
        }
    }

    /// Sets the breadcrumb [`trail`](Self::trail) from outermost to innermost.
    #[must_use]
    pub fn trail<S: Into<String>>(mut self, places: impl IntoIterator<Item = S>) -> Self {
        self.trail = places.into_iter().map(Into::into).collect();
        self
    }

    /// Appends a [`Count`](super::Count) of `count` items at `status` to
    /// [`tally`](Self::tally), promoting [`Tally::Uncounted`] to
    /// [`Tally::Counted`].
    #[must_use]
    pub fn tally(mut self, status: StatusMark, count: usize) -> Self {
        self.tally.push(status, count);
        self
    }

    /// Replaces the entire [`tally`](Self::tally) (for example with an explicit
    /// `Tally::Counted(Vec::new())`).
    #[must_use]
    pub fn with_tally(mut self, tally: Tally) -> Self {
        self.tally = tally;
        self
    }

    /// Sets the spanning [`about`](Self::about) header document.
    #[must_use]
    pub fn about(mut self, doc: Doc) -> Self {
        self.about = Some(doc);
        self
    }

    /// Sets the companion [`side`](Self::side) region.
    #[must_use]
    pub fn side(mut self, side: Side) -> Self {
        self.side = Some(side);
        self
    }

    /// Sets the resource usage [`meter`](Self::meter) shown beneath the regions.
    #[must_use]
    pub fn meter(mut self, meter: Meter) -> Self {
        self.meter = Some(meter);
        self
    }

    /// Sets the [`attention`](Self::attention) banner requesting user action.
    #[must_use]
    pub fn attention(mut self, attention: Attention) -> Self {
        self.attention = Some(attention);
        self
    }

    /// Sets the transient [`noted`](Self::noted) outcome notice.
    #[must_use]
    pub fn noted(mut self, noted: Noted) -> Self {
        self.noted = Some(noted);
        self
    }

    /// Sets the screen-local key [`legend`](Self::legend).
    #[must_use]
    pub fn legend(mut self, legend: Legend) -> Self {
        self.legend = legend;
        self
    }

    /// Sets the global [`anywhere`](Self::anywhere) key bindings.
    #[must_use]
    pub fn anywhere(mut self, anywhere: Legend) -> Self {
        self.anywhere = anywhere;
        self
    }

    /// Sets whether direct text input is active on this screen.
    #[must_use]
    pub fn typed(mut self, typed: bool) -> Self {
        self.typed = typed;
        self
    }

    /// Sets the modal [`overlay`](Self::overlay) shown above the screen.
    #[must_use]
    pub fn overlay(mut self, overlay: Overlay) -> Self {
        self.overlay = Some(overlay);
        self
    }

    /// Sets the host window [`title`](Self::title).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Returns `true` when keyboard focus belongs to [`main`](Self::main)
    /// rather than a focused [`side`](Self::side) region.
    #[must_use]
    pub fn main_focused(&self) -> bool {
        !self.side.as_ref().is_some_and(|side| side.focused)
    }
}

/// A titled region on a [`Screen`] holding a [`Doc`], optional progressively
/// abridged fallbacks, scroll [`Sight`], and optional column [`Measure`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Region {
    /// Title segments joined by separators on the region header row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub title: Vec<String>,
    /// Optional label at the far end of the title row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<String>,
    /// Document rendered inside this region.
    pub doc: Doc,
    /// Progressively shorter block lists used when constrained pane height
    /// requires compacting content above a feed, prompt, or full body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abridged: Vec<Vec<Block>>,
    /// Requested scroll position for [`doc`](Self::doc).
    #[serde(default)]
    pub sight: Sight,
    /// Optional column width and alignment constraint within a wider pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<Measure>,
    /// Whether this region displays a navigable item list (with pointer
    /// tracking), even when empty.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub lists_items: bool,
}

impl Region {
    /// Creates an untitled region holding `doc` at default [`Sight`].
    #[must_use]
    pub fn new(doc: Doc) -> Self {
        Self {
            title: Vec::new(),
            edge: None,
            doc,
            abridged: Vec::new(),
            sight: Sight::default(),
            measure: None,
            lists_items: false,
        }
    }

    /// Adapts a standalone page [`Doc`] for presentation as a screen's main
    /// region: strips empty [`SegmentBar`](super::SegmentBar) dividers (where
    /// `segments` is empty and `label` is `None`), converts [`Gist`](super::Gist)
    /// blocks to single-row mode, and preserves each surviving block's [`Depth`].
    #[must_use]
    pub fn of_a_page(page: Doc) -> Self {
        let depths: Vec<Depth> = (0..page.len())
            .map(|i| page.block_depth(i).unwrap_or(Depth::Glance))
            .collect();
        let mut doc = Doc::new();
        for (block, depth) in page.into_blocks().into_iter().zip(depths) {
            if matches!(
                &block,
                Block::SegmentBar(bar) if bar.segments.is_empty() && bar.label.is_none()
            ) {
                continue;
            }
            let block = match block {
                Block::Gist(gist) => Block::Gist(gist.on_one_row()),
                other => other,
            };
            doc.push_at(depth, block);
        }
        Self::new(doc)
    }

    /// Constrains prose and blocks inside this region to `measure`.
    #[must_use]
    pub fn measured(mut self, measure: Measure) -> Self {
        self.measure = Some(measure);
        self
    }

    /// Attaches progressively shorter fallback block sequences.
    #[must_use]
    pub fn abridged(mut self, abridged: Vec<Vec<Block>>) -> Self {
        self.abridged = abridged;
        self
    }

    /// Sets the region header [`title`](Self::title) segments.
    #[must_use]
    pub fn titled<S: Into<String>>(mut self, parts: impl IntoIterator<Item = S>) -> Self {
        self.title = parts.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the far-edge label on the region title row.
    #[must_use]
    pub fn edge(mut self, edge: impl Into<String>) -> Self {
        self.edge = Some(edge.into());
        self
    }

    /// Sets the requested scroll [`Sight`] for this region.
    #[must_use]
    pub fn in_sight(mut self, sight: Sight) -> Self {
        self.sight = sight;
        self
    }

    /// Marks this region as a navigable item list following the active pointer.
    #[must_use]
    pub fn listing_items(mut self) -> Self {
        self.lists_items = true;
        self.sight = Sight::following_pointer();
        self
    }
}

/// Column width and placement rules for a [`Region`] inside a wider pane.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Measure {
    /// Maximum column width in terminal cells.
    pub cells: usize,
    /// Whether content above a trailing [`Horizon`](super::Horizon) sits lower
    /// when the viewport has ample vertical space.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub lowered: bool,
    /// Whether the column is horizontally centered (`true`) or flush left (`false`).
    pub centred: bool,
}

impl Measure {
    /// Creates a centered column measure of `cells` width.
    #[must_use]
    pub const fn of(cells: usize) -> Self {
        Self {
            cells,
            lowered: false,
            centred: true,
        }
    }

    /// Aligns the measured column to the pane's left edge instead of centering.
    #[must_use]
    pub const fn from_the_left(mut self) -> Self {
        self.centred = false;
        self
    }

    /// Lowers sparse content vertically on tall panes.
    #[must_use]
    pub const fn lowered(mut self) -> Self {
        self.lowered = true;
        self
    }
}

/// Scroll metrics laid out by a rendering surface for a [`Screen`]'s regions.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct ScreenLaid {
    /// Layout metrics for [`Screen::main`].
    pub main: Laid,
    /// Layout metrics for [`Screen::side`], if rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Laid>,
    /// Layout metrics for [`Screen::overlay`], if open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<Laid>,
}

/// Companion region beside [`Screen::main`], its placement edge, focus state,
/// and fallback blocks used when a narrow surface hides the side pane.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Side {
    /// Content held in the side region.
    pub region: Region,
    /// Edge where side-by-side surfaces place this region.
    pub at: SideAt,
    /// Whether keyboard navigation currently targets this side region.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub focused: bool,
    /// Fallback blocks appended to the main region when the viewport is too
    /// narrow to display the side region beside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instead: Vec<Block>,
}

impl Side {
    /// Places `region` on the left edge, unfocused.
    #[must_use]
    pub fn left(region: Region) -> Self {
        Self {
            region,
            at: SideAt::Left,
            focused: false,
            instead: Vec::new(),
        }
    }

    /// Places `region` on the right edge, unfocused.
    #[must_use]
    pub fn right(region: Region) -> Self {
        Self {
            region,
            at: SideAt::Right,
            focused: false,
            instead: Vec::new(),
        }
    }

    /// Sets whether this side region currently holds keyboard focus.
    #[must_use]
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Sets fallback blocks shown in [`Screen::main`] when the side region is
    /// hidden at narrow widths.
    #[must_use]
    pub fn instead(mut self, blocks: impl IntoIterator<Item = Block>) -> Self {
        self.instead = blocks.into_iter().collect();
        self
    }
}

/// Edge where a [`Side`] region sits relative to [`Screen::main`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SideAt {
    Left,
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Gist, Headline, Prose, Segment, SegmentBar, Wordmark};
    use crate::glyphs::{InAscii, Mark};

    #[test]
    fn screen_tally_focus_and_builders_work() {
        let needs = StatusMark::new(Mark::NeedsYou, "needs you").with_plural("need you");
        let done = StatusMark::new(Mark::Done, "done");

        let main = Region::new(Doc::new().with(Prose::new("diseño — main")))
            .titled(["findings", "list"])
            .edge("184 files")
            .measured(Measure::of(72).from_the_left().lowered());
        assert_eq!(
            main.measure,
            Some(Measure {
                cells: 72,
                lowered: true,
                centred: false,
            })
        );

        let side = Side::left(
            Region::new(Doc::new().with(Prose::new("items — ñ")))
                .titled(["files"])
                .listing_items(),
        )
        .focused(true)
        .instead([Block::Prose(Prose::new("fallback — item"))]);
        assert!(side.region.lists_items);
        assert_eq!(side.region.sight, Sight::following_pointer());

        let screen = Screen::new(main)
            .trail(["surco", "repo — ñ", "findings"])
            .tally(needs, 3)
            .tally(done, 1)
            .about(Doc::new().with(Wordmark::new(["█▄▀", "█ █"], "kndo")))
            .side(side)
            .meter(Meter::new("100 — tokens"))
            .attention(Attention::key("review?", "enter", "open"))
            .noted(Noted::new(Mark::Done, "saved — ok"))
            .legend(Legend::new().arrows("move — list"))
            .anywhere(Legend::new().key("?", "help — all"))
            .typed(true)
            .overlay(Overlay::new("help — overlay", Doc::new()))
            .title("kndo — explore");

        assert!(!screen.main_focused());
        assert!(screen.typed);
        assert_eq!(screen.title.as_deref(), Some("kndo — explore"));

        let Tally::Counted(counts) = &screen.tally else {
            assert!(matches!(screen.tally, Tally::Counted(_)));
            return;
        };
        assert_eq!(counts.len(), 2);
        assert_eq!(counts[0].said(), "3 need you");
        assert_eq!(counts[1].said(), "1 done");

        let empty_tally_screen =
            Screen::new(Region::new(Doc::new())).with_tally(Tally::Counted(Vec::new()));
        assert_eq!(empty_tally_screen.tally, Tally::Counted(Vec::new()));
        assert!(empty_tally_screen.main_focused());
    }

    #[test]
    fn region_of_a_page_strips_empty_segment_bar_converts_gist_and_preserves_depths() {
        let non_empty_bar =
            SegmentBar::weighted([Segment::new(StatusMark::new(Mark::Done, "done"), 1)]);
        let labeled_empty_bar = SegmentBar::new([]).label("0%");
        let empty_bar = SegmentBar::new([]);

        let page = Doc::new()
            .with(Headline::done("acme/web"))
            .with(empty_bar)
            .with_at(Depth::Full, Gist::new("All checks passed."))
            .with_at(Depth::Dig, non_empty_bar.clone())
            .with_at(Depth::Full, labeled_empty_bar.clone());

        let region = Region::of_a_page(page);
        assert_eq!(region.doc.len(), 4);
        assert_eq!(region.doc.block_depth(0), Some(Depth::Glance));
        assert_eq!(region.doc.block_depth(1), Some(Depth::Full));
        assert_eq!(region.doc.block_depth(2), Some(Depth::Dig));
        assert_eq!(region.doc.block_depth(3), Some(Depth::Full));

        assert_eq!(
            region.doc.blocks()[1],
            Block::Gist(Gist::new("All checks passed.").on_one_row())
        );
        assert_eq!(region.doc.blocks()[2], Block::SegmentBar(non_empty_bar));
        assert_eq!(region.doc.blocks()[3], Block::SegmentBar(labeled_empty_bar));
    }

    #[test]
    fn screen_in_ascii_makes_all_strings_pure_ascii() {
        let screen = Screen::new(
            Region::new(Doc::new().with(Prose::new("diseño — café")))
                .titled(["módulo — 1"])
                .edge("edge — ñ")
                .abridged(vec![vec![Block::Prose(Prose::new("abridged — ñ"))]]),
        )
        .trail(["root — ñ"])
        .tally(
            StatusMark::new(Mark::NeedsYou, "necesita — tú").with_plural("necesitan — tú"),
            2,
        )
        .about(
            Doc::new().with(
                Wordmark::new(["█▄▀ — 1", "█ █ — 2"], "kndo")
                    .version("0.1.0 — β")
                    .tagline("ñ — tag"),
            ),
        )
        .side(
            Side::right(Region::new(Doc::new().with(Prose::new("side — ñ"))))
                .instead([Block::Heading("head — ñ".into())]),
        )
        .meter(Meter::new("100 — tokens").timed("5 ms — ñ", "análisis — ñ"))
        .attention(Attention::key("revisar — ñ", "enter", "abrir — ñ").of("archivo — ñ"))
        .noted(Noted::new(Mark::Done, "done — ñ"))
        .legend(Legend::new().key("q", "quit — ñ"))
        .anywhere(Legend::new().key("?", "help — ñ"))
        .overlay(
            Overlay::new("title — ñ", Doc::new().with(Prose::new("body — ñ")))
                .legend(Legend::new().key("esc", "volver — ñ")),
        )
        .title("win — ñ");

        let ascii = screen.in_ascii();
        assert!(ascii.trail.iter().all(|s| s.is_ascii()));
        assert!(ascii.main.title.iter().all(|s| s.is_ascii()));
        assert!(ascii.main.edge.as_deref().is_some_and(str::is_ascii));
        assert_eq!(
            ascii.main.doc,
            Doc::new().with(Prose::new("diseno -- cafe"))
        );
        assert_eq!(
            ascii.main.abridged,
            vec![vec![Block::Prose(Prose::new("abridged -- n"))]]
        );
        assert!(ascii.title.as_deref().is_some_and(str::is_ascii));
        assert!(ascii.noted.as_ref().is_some_and(|n| n.said.is_ascii()));
        assert!(ascii.legend.0.iter().all(|b| b.does.is_ascii()));
        assert!(ascii.anywhere.0.iter().all(|b| b.does.is_ascii()));
        assert!(ascii.meter.as_ref().is_some_and(|m| m.count.is_ascii()));
        assert!(
            ascii.attention.as_ref().is_some_and(
                |a| a.asks.is_ascii() && a.subject.as_deref().is_some_and(str::is_ascii)
            )
        );
        if let Tally::Counted(counts) = &ascii.tally {
            assert!(counts.iter().all(|c| c.status.label.is_ascii()
                && c.status.plural.as_deref().is_some_and(str::is_ascii)));
        } else {
            assert!(matches!(ascii.tally, Tally::Counted(_)));
        }
        if let Some(side) = &ascii.side {
            assert_eq!(side.region.doc, Doc::new().with(Prose::new("side -- n")));
            assert_eq!(side.instead, vec![Block::Heading("head -- n".into())]);
        } else {
            assert!(ascii.side.is_some());
        }
        if let Some(overlay) = &ascii.overlay {
            assert!(overlay.title.is_ascii());
            assert_eq!(overlay.doc, Doc::new().with(Prose::new("body -- n")));
            assert!(overlay.legend.0.iter().all(|b| b.does.is_ascii()));
        } else {
            assert!(ascii.overlay.is_some());
        }
        if let Some(about) = &ascii.about
            && let Some(Block::Wordmark(wm)) = about.blocks().first()
        {
            assert!(wm.rows.iter().all(|r| r.is_ascii()));
            assert!(wm.ascii.is_ascii());
            assert!(wm.version.as_deref().is_some_and(str::is_ascii));
            assert!(wm.tagline.as_deref().is_some_and(str::is_ascii));
        } else {
            assert!(ascii.about.is_some());
        }
    }

    #[test]
    fn screen_laid_default_and_ascii_work() {
        let laid = ScreenLaid {
            main: Laid {
                top: 2,
                page: 20,
                most: 10,
            },
            side: Some(Laid::default()),
            overlay: None,
        };
        assert_eq!(laid.in_ascii(), laid);
        assert!(laid.main.scrolls());
    }
}
