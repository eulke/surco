use super::*;

#[test]
fn a_line_wrapped_breaks_between_words_and_keeps_their_tones() {
    let line = Line::new()
        .push(Tone::Strong, "lint")
        .plain(": ")
        .push(Tone::Failed, "exit 101 after the suite ran");
    let wrapped = line.wrap(14);
    let said: Vec<String> = wrapped.iter().map(Line::text).collect();
    assert_eq!(said, ["lint: exit 101", "after the", "suite ran"]);
    assert_eq!(wrapped[0].spans()[0].tone, Tone::Strong);
    assert_eq!(wrapped[0].spans()[1].text, ":");
    assert_eq!(wrapped[2].spans()[0].tone, Tone::Failed);
    assert_eq!(line.wrap(80), vec![line.clone()]);
}

#[test]
fn a_line_cut_to_fit_keeps_the_tone_of_every_span_it_keeps() {
    let line = Line::new()
        .push(Tone::NeedsYou, "needs you")
        .plain(": ")
        .push(Tone::Strong, "surco review-gate T1Y0P5 <option>");
    let cut = line.cut(20, Glyphs::Ascii);
    assert_eq!(cut.text(), "needs you: surco...");
    assert_eq!(cut.spans()[0], line.spans()[0]);
    assert_eq!(cut.spans().last().map(|span| span.tone), Some(Tone::Strong));
    assert_eq!(line.cut(80, Glyphs::Ascii), line);
}

#[test]
fn a_line_sliced_keeps_the_tone_of_every_span_it_cuts() {
    let line = Line::new()
        .plain("fn a(")
        .push(Tone::Added, "{+b: u8+}")
        .plain(");");
    let tones = |line: &Line| -> Vec<(String, Tone)> {
        line.spans()
            .iter()
            .map(|span| (span.text.clone(), span.tone))
            .collect()
    };
    assert_eq!(
        tones(&line.slice(3..9)),
        [
            ("a(".to_string(), Tone::Plain),
            ("{+b:".to_string(), Tone::Added)
        ]
    );
    assert_eq!(
        tones(&line.slice(10..16)),
        [
            ("u8+}".to_string(), Tone::Added),
            (");".to_string(), Tone::Plain)
        ]
    );
    assert_eq!(tones(&line.slice(6..8)), [("+b".to_string(), Tone::Added)]);
    assert_eq!(line.slice(0..16), line, "the whole line is the line");
    assert_eq!(line.slice(5..5), Line::new(), "nothing cut is no span");
}

#[test]
fn a_line_moved_under_a_margin_keeps_its_tones() {
    let line = Line::new().push(Tone::Failed, "exit 1").plain(" — lint");
    let moved = line.clone().under("  ");
    assert_eq!(moved.text(), "  exit 1 — lint");
    assert_eq!(&moved.spans()[1..], line.spans());
}

/// Each span's text and fill, in order: what the fill tests compare.
fn fills(line: &Line) -> Vec<(&str, Option<Fill>)> {
    line.spans()
        .iter()
        .map(|span| (span.text.as_str(), span.fill))
        .collect()
}

/// A wrapped line keeps the fill of each span on both of its pieces.
#[test]
fn a_wrapped_line_keeps_the_fill_of_each_span_on_both_pieces() {
    let line = Line::new()
        .plain("see ")
        .push_filled(Tone::Plain, Fill::Code, "cargo ")
        .push_filled(Tone::Plain, Fill::Code, "test --all");
    let wrapped = line.wrap(12);
    assert_eq!(
        wrapped.iter().map(fills).collect::<Vec<_>>(),
        [
            vec![("see", None), (" ", None), ("cargo", Some(Fill::Code))],
            vec![
                ("test", Some(Fill::Code)),
                (" ", Some(Fill::Code)),
                ("--all", Some(Fill::Code)),
            ],
        ]
    );
}

/// A space put back between two words keeps the fill of the space it replaces.
#[test]
fn a_space_put_back_keeps_the_fill_of_the_space_it_replaces() {
    let line = Line::new()
        .push_filled(Tone::Plain, Fill::Code, "cargo ")
        .plain("test much longer words here");
    assert_eq!(fills(&line.wrap(12)[0])[1], (" ", Some(Fill::Code)));
}

/// Where whitespace from two spans meets, the space put back takes the fill of the first.
#[test]
fn a_space_put_back_takes_the_fill_of_the_first_whitespace_it_replaces() {
    let line = Line::new()
        .push_filled(Tone::Plain, Fill::Code, "cargo ")
        .plain(" test much longer words here");
    assert_eq!(
        fills(&line.wrap(12)[0]),
        [
            ("cargo", Some(Fill::Code)),
            (" ", Some(Fill::Code)),
            ("test", None),
        ]
    );
}

/// A line's fill reaches every piece wrapped, cut or sliced from it.
#[test]
fn a_line_filled_as_a_whole_keeps_its_fill_in_every_piece() {
    let line = Line::new()
        .filled(Fill::Tint)
        .push_filled(Tone::Strong, Fill::Pill, "lint: exit 101")
        .plain(" after the suite ran");
    let pieces = line.wrap(14);
    assert_eq!(pieces.len(), 3);
    assert!(pieces.iter().all(|piece| piece.fill() == Some(Fill::Tint)));
    assert_eq!(line.cut(12, Glyphs::Ascii).fill(), Some(Fill::Tint));
    assert_eq!(line.slice(2..9).fill(), Some(Fill::Tint));
}

/// A line moved under a margin keeps its fill and its spans.
#[test]
fn a_line_moved_under_a_margin_keeps_its_fill() {
    let line = Line::new()
        .filled(Fill::Tint)
        .push_filled(Tone::Strong, Fill::Pill, "lint: exit 101")
        .plain(" after the suite ran");
    let moved = line.clone().under("  ");
    assert_eq!(moved.fill(), Some(Fill::Tint));
    assert_eq!(&moved.spans()[1..], line.spans());
}

/// The text of a line does not change when its fills are added.
#[test]
fn text_reads_the_same_with_and_without_fills() {
    let plain = Line::new().push(Tone::Failed, "exit 1").plain(": lint");
    let filled = Line::new()
        .filled(Fill::Tint)
        .push_filled(Tone::Failed, Fill::Pill, "exit 1")
        .plain(": lint");
    assert_eq!(filled.text(), plain.text());
    assert_eq!(filled.text(), "exit 1: lint");
}

/// A cut or sliced line keeps the fill of each span it keeps.
#[test]
fn a_cut_or_sliced_line_keeps_the_fill_of_each_span_it_keeps() {
    let line = Line::new()
        .push(Tone::NeedsYou, "needs you")
        .plain(": ")
        .push_filled(Tone::Strong, Fill::Pill, "surco review-gate T1Y0P5");
    let cut = line.cut(20, Glyphs::Ascii);
    assert_eq!(
        fills(&cut),
        [
            ("needs you", None),
            (": ", None),
            ("surco", Some(Fill::Pill)),
            ("...", Some(Fill::Pill)),
        ]
    );
    let sliced = line.slice(8..14);
    assert_eq!(
        fills(&sliced),
        [("u", None), (": ", None), ("sur", Some(Fill::Pill))]
    );
}

/// A cut that ends a span marks the ellipsis in that span, not the next one.
#[test]
fn a_cut_that_ends_a_span_marks_it_in_that_span() {
    let line =
        Line::new()
            .push(Tone::Strong, "abcde")
            .push_filled(Tone::Plain, Fill::Code, "fghij");
    let cut = line.cut(8, Glyphs::Ascii);
    let spans: Vec<_> = cut
        .spans()
        .iter()
        .map(|span| (span.text.as_str(), span.tone, span.fill))
        .collect();
    assert_eq!(
        spans,
        [("abcde", Tone::Strong, None), ("...", Tone::Strong, None)]
    );
}

/// Joining lines keeps this line's fill and moves the other's onto its spans.
#[test]
fn a_joined_line_keeps_its_fill_and_moves_the_other_fill_onto_its_spans() {
    let joined = Line::new()
        .push_filled(Tone::Added, Fill::Added, "+b")
        .then(Line::new().filled(Fill::Tint).plain("x"));
    assert_eq!(
        fills(&joined),
        [("+b", Some(Fill::Added)), ("x", Some(Fill::Tint))]
    );
    assert_eq!(joined.fill(), None);
    let filled = Line::new()
        .filled(Fill::Code)
        .plain("a")
        .then(Line::new().plain("b"));
    assert_eq!(filled.fill(), Some(Fill::Code));
    assert_eq!(fills(&filled), [("a", None), ("b", None)]);
}

/// `fill_tone` fills only the unfilled spans of its tone; the rest stay as they were.
#[test]
fn fill_tone_fills_only_the_spans_in_its_tone_that_have_none() {
    let line = Line::new()
        .push(Tone::Added, "{+a+}")
        .push_filled(Tone::Added, Fill::Pill, "{+b+}")
        .plain(" c")
        .filled(Fill::Tint)
        .fill_tone(Tone::Added, Fill::Added);
    assert_eq!(
        fills(&line),
        [
            ("{+a+}", Some(Fill::Added)),
            ("{+b+}", Some(Fill::Pill)),
            (" c", None),
        ]
    );
    assert_eq!(line.fill(), Some(Fill::Tint));
}

/// A path links to its file with every byte an address cannot hold written as
/// `%` and two hex digits: a space, a `#` or a `%` would end the address
/// early, and a control character would end the link. The name shown stays
/// as it is.
#[test]
fn a_path_links_to_its_file_with_what_an_address_cannot_hold_escaped() {
    let target = std::path::Path::new("/w/ñ a b#c%d\u{7}.rs");
    let line = Line::new().path("ñ a b#c%d.rs", target);
    let span = &line.spans()[0];
    assert_eq!(span.text, "ñ a b#c%d.rs");
    let url = span.link.as_ref().map(|l| match l.target() {
        crate::link::Target::File(p) => crate::link::Link::file_url(p),
        _ => String::new(),
    });
    assert_eq!(
        url.as_deref(),
        Some("file:///w/%C3%B1%20a%20b%23c%25d%07.rs")
    );
}

/// A line past a pane's edge goes on in the row under it, broken at its last
/// space before the edge and hung under where its text starts, each part in
/// its span's tone.
#[test]
fn a_line_past_a_panes_edge_goes_on_under_where_its_text_starts() {
    let line = Line::new().push(Tone::Faint, "▎").plain("   ").push(
        Tone::Strong,
        r#"surco resolve-gate 7E5PH4 adjust --text "<answer>""#,
    );

    let rows = line.rows_within(53);

    let said: Vec<String> = rows.iter().map(Line::text).collect();
    assert_eq!(
        said,
        [
            "▎   surco resolve-gate 7E5PH4 adjust --text",
            r#"    "<answer>""#
        ]
    );
    assert_eq!(rows[0].spans()[0].tone, Tone::Faint);
    assert_eq!(
        rows[1].spans().last().map(|span| span.tone),
        Some(Tone::Strong)
    );
    assert_eq!(line.rows_within(54), vec![line.clone()]);
}

/// A word that ends on a pane's last cell stays on its row, the space after it
/// the row's end, as a paragraph wraps its words at the same width.
#[test]
fn a_word_that_ends_on_the_last_cell_stays_on_its_row() {
    let line = Line::new().plain("one two three four fives six");

    let said: Vec<String> = line.rows_within(24).iter().map(Line::text).collect();

    assert_eq!(said, ["one two three four fives", "six"]);
    assert_eq!(said, crate::width::wrap_unbroken(&line.text(), 24));
}

/// A word wider than what a row has left is broken at the edge, so no row
/// passes it and no character is lost.
#[test]
fn a_word_wider_than_its_row_breaks_at_the_edge() {
    let line = Line::new()
        .plain("  ")
        .push(Tone::Command, "limits.max_tokens_per_run");

    let said: Vec<String> = line.rows_within(12).iter().map(Line::text).collect();

    assert_eq!(said, ["  limits.max", "  _tokens_pe", "  r_run"]);
}

/// A row a pointer moves along: the one pointed at leads with the pointer in the needs-you
/// tone and a space, and stands on the selection to its region's edge; one not pointed at
/// keeps the pointer's cells blank, so no row moves when the pointer does, and has no fill.
#[test]
fn a_pointed_row_leads_with_the_pointer_and_is_filled_with_the_selection() {
    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        let pointer = glyphs.pointer().to_string();
        let pointed = Line::pointed(true, glyphs).push(Tone::Strong, "adjust");
        assert_eq!(pointed.text(), format!("{pointer} adjust"));
        assert_eq!(pointed.spans()[0].text, pointer);
        assert_eq!(pointed.spans()[0].tone, Tone::NeedsYou);
        assert_eq!(pointed.fill(), Some(Fill::Selection));

        let other = Line::pointed(false, glyphs).plain("abort");
        assert_eq!(other.text(), "  abort");
        assert_eq!(other.fill(), None);
        assert!(
            other
                .spans()
                .iter()
                .all(|span| span.tone == Tone::Plain && span.fill.is_none())
        );
    }
}

#[test]
fn hidden_rows_banner_and_read_along_and_empty_pushes_work() {
    assert_eq!(Line::hidden(0, Hidden::Above, Glyphs::Unicode), None);
    let above = Line::hidden(3, Hidden::Above, Glyphs::Unicode);
    assert_eq!(above.as_ref().map(Line::text).as_deref(), Some("… 3 above"));
    assert_eq!(above.as_ref().map(|l| l.spans()[0].tone), Some(Tone::Muted));
    let under = Line::hidden(2, Hidden::Under, Glyphs::Ascii);
    assert_eq!(
        under.as_ref().map(Line::text).as_deref(),
        Some("... 2 under")
    );

    let read = Line::read_along(true, Glyphs::Unicode).plain("check");
    assert_eq!(read.text(), "▸ check");
    assert_eq!(read.spans()[0].tone, Tone::Strong);
    assert_eq!(read.fill(), None);

    let unread = Line::read_along(false, Glyphs::Ascii).plain("check");
    assert_eq!(unread.text(), "  check");
    assert_eq!(unread.fill(), None);

    let empty_push = Line::new().push(Tone::Done, "").plain("");
    assert!(empty_push.spans().is_empty());
}

#[test]
fn line_in_ascii_and_mark_tones_preserve_semantics() {
    use crate::glyphs::Mark;
    let line = Line::new()
        .filled(Fill::Tint)
        .push(Tone::Done, "✓ diseño — más");
    let ascii = line.folded_ascii();
    assert_eq!(ascii.text(), "+ diseno -- mas");
    assert_eq!(ascii.fill(), Some(Fill::Tint));
    assert_eq!(ascii.spans()[0].tone, Tone::Done);

    assert_eq!(Mark::Done.tone(), Tone::Done);
    assert_eq!(Mark::Failed.tone(), Tone::Failed);
    assert_eq!(Mark::Running.tone(), Tone::Running);
    assert_eq!(Mark::NeedsYou.tone(), Tone::NeedsYou);
    assert_eq!(Mark::Caution.tone(), Tone::Caution);
    assert_eq!(Mark::Reroute.tone(), Tone::Caution);
    assert_eq!(Mark::Stopped.tone(), Tone::Muted);
    assert_eq!(Mark::Skipped.tone(), Tone::Muted);
    assert_eq!(Mark::Absent.tone(), Tone::Muted);
}

#[test]
fn rows_within_never_splits_grapheme_clusters_and_advances_whole_cluster_at_room_one() {
    for sample in ["a🇯🇵b", "a👩🏽\u{200d}🚀b", "a👍🏽b"] {
        let line = Line::new().push(Tone::Strong, sample);
        let middle = sample.trim_start_matches('a').trim_end_matches('b');

        // At width 1, a 2-cell cluster advances as one whole cluster without splitting.
        let at_1: Vec<String> = line.rows_within(1).iter().map(Line::text).collect();
        assert_eq!(at_1, vec!["a", middle, "b"]);

        // At width 2, "a" + 2-cell cluster = 3 > 2, so each gets its own row.
        let at_2: Vec<String> = line.rows_within(2).iter().map(Line::text).collect();
        assert_eq!(at_2, vec!["a", middle, "b"]);

        // At width 3, "a" + 2-cell cluster = 3 <= 3, so they share the first row.
        let at_3: Vec<String> = line.rows_within(3).iter().map(Line::text).collect();
        assert_eq!(at_3, vec![format!("a{middle}"), "b".to_string()]);
    }
}

#[test]
fn rows_within_disables_hanging_indent_when_remainder_cannot_fit_wide_cluster() {
    for (sample, cluster) in [(" a 👩🏽\u{200d}🚀", "👩🏽\u{200d}🚀"), (" a 🇯🇵", "🇯🇵")]
    {
        let line = Line::new().plain(sample);
        let at_2: Vec<String> = line.rows_within(2).iter().map(Line::text).collect();
        assert_eq!(at_2, vec![" a", cluster]);
        for row in &at_2 {
            assert!(
                crate::width::cell_width(row) <= 2,
                "row {row:?} exceeded width 2"
            );
        }

        // At width 3, hang=1 leaves 2 cells on the continuation row, fitting the 2-cell cluster.
        let at_3: Vec<String> = line.rows_within(3).iter().map(Line::text).collect();
        assert_eq!(at_3, vec![" a".to_string(), format!(" {cluster}")]);
        for row in &at_3 {
            assert!(
                crate::width::cell_width(row) <= 3,
                "row {row:?} exceeded width 3"
            );
        }
    }
}

#[test]
fn line_cut_at_tiny_widths_never_exceeds_cells_and_keeps_fills() {
    let line = Line::new()
        .filled(Fill::Tint)
        .push_filled(Tone::Strong, Fill::Pill, "abcdef")
        .plain("ghij");

    for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
        let at_zero = line.cut(0, glyphs);
        assert_eq!(at_zero.text(), "");
        assert_eq!(cell_width(&at_zero.text()), 0);
        assert_eq!(at_zero.fill(), Some(Fill::Tint));
    }

    let at_one_unicode = line.cut(1, Glyphs::Unicode);
    assert_eq!(at_one_unicode.text(), "…");
    assert_eq!(cell_width(&at_one_unicode.text()), 1);
    assert_eq!(at_one_unicode.fill(), Some(Fill::Tint));
    assert_eq!(at_one_unicode.spans()[0].tone, Tone::Strong);
    assert_eq!(at_one_unicode.spans()[0].fill, Some(Fill::Pill));

    let at_one_ascii = line.cut(1, Glyphs::Ascii);
    assert_eq!(at_one_ascii.text(), ".");
    assert_eq!(cell_width(&at_one_ascii.text()), 1);
    assert_eq!(at_one_ascii.fill(), Some(Fill::Tint));
    assert_eq!(at_one_ascii.spans()[0].tone, Tone::Strong);
    assert_eq!(at_one_ascii.spans()[0].fill, Some(Fill::Pill));

    let at_two_ascii = line.cut(2, Glyphs::Ascii);
    assert_eq!(at_two_ascii.text(), "..");
    assert_eq!(cell_width(&at_two_ascii.text()), 2);
    assert_eq!(at_two_ascii.fill(), Some(Fill::Tint));
    assert_eq!(at_two_ascii.spans()[0].tone, Tone::Strong);
    assert_eq!(at_two_ascii.spans()[0].fill, Some(Fill::Pill));

    let at_three_ascii = line.cut(3, Glyphs::Ascii);
    assert_eq!(at_three_ascii.text(), "...");
    assert_eq!(cell_width(&at_three_ascii.text()), 3);
    assert_eq!(at_three_ascii.fill(), Some(Fill::Tint));
}

#[test]
fn rows_within_zero_width_returns_empty() {
    let filled = Line::new()
        .filled(Fill::Tint)
        .push_filled(Tone::Strong, Fill::Pill, "hello")
        .plain(" world");
    assert!(filled.rows_within(0).is_empty());
    assert!(Line::new().rows_within(0).is_empty());
}
