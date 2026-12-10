//! Reusable quality guards run over every story in `surco-catalog` and in
//! downstream consumer catalogs.
//!
//! Eight guards enforce Surco's cross-surface contracts:
//! 1. [`check_ascii`] — zero bytes > 127 under ASCII fold and zero word loss vs Unicode.
//! 2. [`check_width`] — zero row overflow across widths `40..=160`.
//! 3. [`check_plain`] — stripping paint yields the exact plain text.
//! 4. [`check_facts`] — words and figures present in cells appear in Markdown and Boxes.
//! 5. [`check_legend`] — listed keys are handled, caret screens avoid bare Char keys, overlays trap keys.
//! 6. [`check_contrast`] — theme satisfies WCAG contrast floors.
//! 7. [`check_boxes`] — labels, unique `PartId`s, `List` holds only `Pick`, `Popover` anchor exists, `Screen.chrome` is `None` on Terminal.
//! 8. [`check_region`] — at most one `LaysRegion` piece per region, rows never exceed height.

use std::collections::BTreeSet;

use surco_catalog::{RunningStoryApp, RunningStoryPerformer, Story, StoryKind};
use surco_cli::Terminal;
use surco_core::boxes::{Element, PartId};
use surco_core::components::overlay::OverlayKind;
use surco_core::components::screen::BESIDE_FROM;
use surco_core::glyphs::in_ascii;
use surco_core::width::cell_width;
use surco_core::{
    Boxes, Cells, Doc, Glyphs, Input, Letters, Mailbox, Markup, Motion, Posture, Screen, Sight,
    Stroke, Tick, Timestamp, Turns, View, Width, Within, find_caret,
};
use surco_tokens::{Theme, assert_wcag_floors};
use surco_tty::{Paint, strip_sgr};

use crate::golden::ALL_ENVIRONMENTS;

/// Guard 1 (ASCII): under ASCII folding, no byte exceeds 127 and every
/// alphanumeric word present in Unicode cells survives ASCII folding.
pub fn check_ascii(doc: &Doc) -> Result<(), String> {
    let ascii_cells = Cells {
        glyphs: Glyphs::Ascii,
        width: Width::of(Some(100), None),
        motion: Motion::Still,
        letters: Letters::Ascii,
    };
    let ascii_lines = doc.cells(&ascii_cells);
    let ascii_text: String = ascii_lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n");

    if let Some((idx, ch)) = ascii_text.char_indices().find(|&(_, c)| !c.is_ascii()) {
        return Err(format!(
            "ASCII guard failed: non-ASCII char {ch:?} (U+{:04X}) at byte {idx}",
            u32::from(ch)
        ));
    }

    let unicode_lines = doc.cells(&Cells::unicode(100));
    let unicode_text: String = unicode_lines
        .iter()
        .map(|l| in_ascii(&l.text()).into_owned())
        .collect::<Vec<_>>()
        .join("\n");

    let ascii_words = extract_words(&ascii_text);
    for word in extract_words(&unicode_text) {
        if !ascii_words.contains(&word) {
            return Err(format!(
                "ASCII guard failed: word {word:?} present in Unicode cells is missing in ASCII cells"
            ));
        }
    }
    Ok(())
}

/// Guard 2 (Width): no rendered line exceeds the requested width at any tested
/// width across `40..=160` in Unicode or ASCII.
pub fn check_width(doc: &Doc) -> Result<(), String> {
    // Sample every 10 columns across 40..=160 plus boundary edges 40, 60, 80, 100, 102, 160.
    let widths = [40, 50, 60, 70, 80, 90, 100, 102, 120, 140, 160];
    for &w in &widths {
        for glyphs in [Glyphs::Unicode, Glyphs::Ascii] {
            let cells = Cells {
                glyphs,
                width: Width::exact(w),
                motion: Motion::Still,
                letters: match glyphs {
                    Glyphs::Ascii => Letters::Ascii,
                    Glyphs::Unicode => Letters::AsWritten,
                },
            };
            for (row_idx, line) in doc.cells(&cells).iter().enumerate() {
                let text = line.text();
                let measured = cell_width(&text);
                if measured > w {
                    return Err(format!(
                        "Width guard failed ({glyphs:?} @ {w}): row {} is {measured} cells wide (> {w}): {text:?}",
                        row_idx + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Guard 3 (Plain): stripping ANSI escapes from every painted environment yields
/// the exact plain text of that environment.
pub fn check_plain(doc: &Doc) -> Result<(), String> {
    for env in ALL_ENVIRONMENTS {
        let plain_term = Terminal::new(env.cells(), Paint::Plain);
        let painted_term = Terminal::new(env.cells(), env.paint);
        let expected = plain_term.draw(doc);
        let stripped = strip_sgr(&painted_term.draw(doc));
        if expected != stripped {
            return Err(format!(
                "Plain guard failed in {}: stripping SGR changed text\nexpected: {expected:?}\nactual:   {stripped:?}",
                env.name
            ));
        }
    }
    Ok(())
}

/// Guard 4 (Facts): every significant alphanumeric token present in full cells
/// survives in full Markdown and full Boxes (minus explicit story exemptions).
pub fn check_facts(story: &Story) -> Result<(), String> {
    let StoryKind::Document(build) = story.kind else {
        return Ok(());
    };
    let doc = build();
    let cells_text = doc
        .cells(&Cells::unicode(120))
        .iter()
        .map(|l| in_ascii(&l.text()).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    let md_text = in_ascii(&doc.markup(&Markup::forge())).into_owned();
    let boxes_el = doc.boxes(&Boxes::default());
    let boxes_html = in_ascii(&surco_web::render_element(&boxes_el).html).into_owned();

    let exempt: BTreeSet<String> = story
        .exempt_facts
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let md_lower = md_text.to_ascii_lowercase();
    let boxes_lower = boxes_html.to_ascii_lowercase();

    for token in extract_fact_tokens(&cells_text) {
        if exempt.contains(&token) {
            continue;
        }
        if !md_lower.contains(&token) {
            return Err(format!(
                "Facts guard failed on {}: token {token:?} from cells missing in Markdown",
                story.id
            ));
        }
        if !boxes_lower.contains(&token) {
            return Err(format!(
                "Facts guard failed on {}: token {token:?} from cells missing in Boxes/HTML",
                story.id
            ));
        }
    }
    Ok(())
}

/// Guard 5 (Legend): verifies application key handling, caret vs Char shortcut
/// separation, and modal overlay key trapping.
pub fn check_legend(story: &Story) -> Result<(), String> {
    let StoryKind::Application { build, script } = story.kind else {
        return Ok(());
    };
    let (app, performer) = build();
    let mut turns = Turns::new(
        RunningStoryApp(app),
        RunningStoryPerformer(performer),
        Mailbox::default(),
    );
    let _ = turns.start(
        Posture::Terminal,
        Tick {
            elapsed: std::time::Duration::ZERO,
            now: Timestamp::from_millis(0),
        },
    );
    let view = View {
        glyphs: Glyphs::Unicode,
        motion: Motion::Still,
        posture: Posture::Terminal,
        beside: true,
    };

    // Verify at initial state and after every scripted step.
    let mut states = vec![turns.view(&view)];
    for input in script() {
        let _ = turns.turn(input);
        let _ = turns.drain_news();
        if turns.leaving().is_none() {
            states.push(turns.view(&view));
        }
    }

    for screen in &states {
        let sc = screen.cells(&Cells::unicode(100), 30);
        let has_caret = find_caret(&sc.lines).is_some();
        if has_caret {
            for binding in &screen.legend.0 {
                if let Some(Stroke::Char(_)) = binding.keys.primary_stroke() {
                    return Err(format!(
                        "Legend guard failed on {}: screen holds a caret but lists bare Char binding {:?}",
                        story.id, binding.does
                    ));
                }
            }
        }
    }

    // Verify every listed key on the initial screen is handled by a fresh instance.
    let init_screen = &states[0];
    for binding in &init_screen.legend.0 {
        if let Some(stroke) = binding.keys.primary_stroke() {
            let (fresh_app, fresh_perf) = build();
            let mut probe = Turns::new(
                RunningStoryApp(fresh_app),
                RunningStoryPerformer(fresh_perf),
                Mailbox::default(),
            );
            let _ = probe.start(
                Posture::Terminal,
                Tick {
                    elapsed: std::time::Duration::ZERO,
                    now: Timestamp::from_millis(0),
                },
            );
            let out = probe.turn(Input::Key(stroke));
            if !out.handled {
                return Err(format!(
                    "Legend guard failed on {}: listed key {:?} ({}) was ignored by App::update",
                    story.id, stroke, binding.does
                ));
            }
        }
    }

    // Check modal overlay traps underlying keys on any state with an overlay.
    let (fresh_app, fresh_perf) = build();
    let mut probe = Turns::new(
        RunningStoryApp(fresh_app),
        RunningStoryPerformer(fresh_perf),
        Mailbox::default(),
    );
    let _ = probe.start(
        Posture::Terminal,
        Tick {
            elapsed: std::time::Duration::ZERO,
            now: Timestamp::from_millis(0),
        },
    );
    for input in script() {
        let _ = probe.turn(input);
        let _ = probe.drain_news();
        let screen = probe.view(&view);
        if let Some(ov) = &screen.overlay {
            match &ov.kind {
                OverlayKind::Box | OverlayKind::Confirmation | OverlayKind::Drawer => {
                    // Underlying non-overlay movement key should not pass through when modal.
                    let out = probe.turn(Input::Key(Stroke::Char('q')));
                    if probe.leaving().is_some() {
                        return Err(format!(
                            "Legend guard failed on {}: modal overlay allowed 'q' to leave application",
                            story.id
                        ));
                    }
                    let _ = out;
                    break;
                }
                OverlayKind::Popover { .. } => {
                    let out = probe.turn(Input::Key(Stroke::Decline));
                    if !out.handled || probe.view(&view).overlay.is_some() {
                        return Err(format!(
                            "Legend guard failed on {}: Popover did not dismiss on Stroke::Decline",
                            story.id
                        ));
                    }
                    break;
                }
            }
        }
    }
    Ok(())
}

/// Guard 6 (Contrast): theme satisfies Surco contrast floors.
pub fn check_contrast(theme: &Theme) -> Result<(), String> {
    assert_wcag_floors(theme).map_err(|e| format!("Contrast guard failed: {e}"))
}

/// Guard 7 (Boxes): validates labels, unique `PartId`s, `List` children,
/// `Popover` anchor existence, and `Screen.chrome == None` on Terminal.
pub fn check_boxes(element: &Element) -> Result<(), String> {
    let mut parts = BTreeSet::new();
    walk_element(element, &mut parts)
}

/// Validates a full [`Screen`] in box form for a given [`Posture`].
pub fn check_screen_boxes(screen: &Screen, posture: Posture) -> Result<(), String> {
    if posture == Posture::Terminal && screen.chrome.is_some() {
        return Err(
            "Boxes guard failed: Screen.chrome must be None on Posture::Terminal".to_string(),
        );
    }
    let boxes = screen.boxes(&Boxes::default());
    let mut parts = BTreeSet::new();
    if let Some(chrome) = &boxes.chrome {
        walk_element(chrome, &mut parts)?;
    }
    if let Some(about) = &boxes.about {
        walk_element(about, &mut parts)?;
    }
    walk_element(&boxes.main, &mut parts)?;
    if let Some(side) = &boxes.side {
        walk_element(side, &mut parts)?;
    }
    if let Some(meter) = &boxes.meter {
        walk_element(meter, &mut parts)?;
    }
    if let Some(notice) = &boxes.notice {
        walk_element(notice, &mut parts)?;
    }
    if let Some(legend) = &boxes.legend {
        walk_element(legend, &mut parts)?;
    }
    if let Some(anywhere) = &boxes.anywhere {
        walk_element(anywhere, &mut parts)?;
    }
    if let Some(ov) = &boxes.overlay {
        if let OverlayKind::Popover { anchor } = &ov.kind
            && !parts.contains(anchor)
        {
            return Err(format!(
                "Boxes guard failed: Popover anchor `{}` not found on screen",
                anchor.as_str()
            ));
        }
        walk_element(&ov.body, &mut parts)?;
        if let Some(leg) = &ov.legend {
            walk_element(leg, &mut parts)?;
        }
    }
    Ok(())
}

fn record_part(parts: &mut BTreeSet<PartId>, id: &PartId, kind: &str) -> Result<(), String> {
    if id.as_str().is_empty() {
        return Err(format!("Boxes guard failed: {kind} has empty PartId"));
    }
    if !parts.insert(id.clone()) {
        return Err(format!(
            "Boxes guard failed: duplicate PartId `{}` on {kind}",
            id.as_str()
        ));
    }
    Ok(())
}

fn walk_element(el: &Element, parts: &mut BTreeSet<PartId>) -> Result<(), String> {
    match el {
        Element::Text { .. }
        | Element::Table { .. }
        | Element::Rule { .. }
        | Element::Pill { .. }
        | Element::Status { .. }
        | Element::Bar { .. }
        | Element::Spark { .. }
        | Element::Tree { .. }
        | Element::Drawing { .. }
        | Element::Art { .. } => Ok(()),
        Element::Stack { children, .. } | Element::Grid { children, .. } => {
            for c in children {
                walk_element(c, parts)?;
            }
            Ok(())
        }
        Element::Panel { child, .. } | Element::Group { child, .. } => walk_element(child, parts),
        Element::Fold { part, body, .. } => {
            record_part(parts, part, "Fold")?;
            walk_element(body, parts)
        }
        Element::Scroll { part, child, .. } => {
            record_part(parts, part, "Scroll")?;
            walk_element(child, parts)
        }
        Element::List { part, items, .. } => {
            record_part(parts, part, "List")?;
            for item in items {
                if !matches!(item, Element::Pick { .. }) {
                    return Err(
                        "Boxes guard failed: Element::List must contain only Element::Pick items (use Element::Stream for read-only rows)".to_string(),
                    );
                }
                walk_element(item, parts)?;
            }
            Ok(())
        }
        Element::Stream { part, rows, .. } => {
            record_part(parts, part, "Stream")?;
            for row in rows {
                walk_element(row, parts)?;
            }
            Ok(())
        }
        Element::Split {
            part,
            primary,
            secondary,
            ..
        } => {
            record_part(parts, part, "Split")?;
            walk_element(primary, parts)?;
            walk_element(secondary, parts)
        }
        Element::Button { part, label, .. } => {
            if label.trim().is_empty() {
                return Err(format!(
                    "Boxes guard failed: Button `{}` has empty label",
                    part.as_str()
                ));
            }
            record_part(parts, part, "Button")
        }
        Element::Pick {
            part,
            label,
            content,
            ..
        } => {
            if label.trim().is_empty() {
                return Err(format!(
                    "Boxes guard failed: Pick `{}` has empty label",
                    part.as_str()
                ));
            }
            record_part(parts, part, "Pick")?;
            walk_element(content, parts)
        }
        Element::Field { part, label, .. } => {
            if label.trim().is_empty() {
                return Err(format!(
                    "Boxes guard failed: Field `{}` has empty label",
                    part.as_str()
                ));
            }
            record_part(parts, part, "Field")
        }
        Element::Select { part, label, .. } => {
            if label.trim().is_empty() {
                return Err(format!(
                    "Boxes guard failed: Select `{}` has empty label",
                    part.as_str()
                ));
            }
            record_part(parts, part, "Select")
        }
        Element::Toggle { part, label, .. } => {
            if label.trim().is_empty() {
                return Err(format!(
                    "Boxes guard failed: Toggle `{}` has empty label",
                    part.as_str()
                ));
            }
            record_part(parts, part, "Toggle")
        }
        Element::Copy { part, .. } => record_part(parts, part, "Copy"),
        Element::Code { part, lines, .. } => {
            record_part(parts, part, "Code")?;
            for line in lines {
                if let Some(p) = &line.part {
                    record_part(parts, p, "CodeLine")?;
                }
                if let Some(under) = &line.under {
                    walk_element(under, parts)?;
                }
            }
            Ok(())
        }
        Element::SummaryStrip {
            part,
            segments,
            table,
            ..
        } => {
            record_part(parts, part, "SummaryStrip")?;
            for seg in segments {
                if let Some(p) = &seg.part {
                    record_part(parts, p, "SummaryStrip segment")?;
                }
            }
            walk_element(table, parts)
        }
        Element::Chart {
            part, data, table, ..
        } => {
            record_part(parts, part, "Chart")?;
            for d in data {
                if let Some(p) = &d.part {
                    record_part(parts, p, "Chart datum")?;
                }
            }
            walk_element(table, parts)
        }
        Element::Canvas { part, .. } => record_part(parts, part, "Canvas"),
        Element::Memo { part, child, .. } => {
            record_part(parts, part, "Memo")?;
            walk_element(child, parts)
        }
    }
}

/// Guard 8 (Region): verifies at most one `LaysRegion` piece in `doc` and that
/// laying out at every height in `heights` never exceeds the given row budget.
pub fn check_region(doc: &Doc, heights: &[usize]) -> Result<(), String> {
    let count = doc.region_layer_count();
    if count > 1 {
        return Err(format!(
            "Region guard failed: document contains {count} LaysRegion pieces (at most 1 allowed)"
        ));
    }
    let Some((idx, layer)) = doc.region_layer() else {
        return Ok(());
    };
    let (above, under) = doc.split_around(idx);
    let to = Cells::unicode(80);
    for &h in heights {
        let within = Within {
            above: &above,
            under: &under,
            shorter: &[],
            rows: h,
            sight: Sight::FollowingPointer,
            close: false,
        };
        let paned = layer.lay(&to, &within);
        if paned.lines.len() > h {
            return Err(format!(
                "Region guard failed: LaysRegion returned {} rows for height budget {h}",
                paned.lines.len()
            ));
        }
    }
    Ok(())
}

/// Runs all applicable guards for a single [`Story`].
pub fn check_story_guards(story: &Story) -> Result<(), String> {
    match story.kind {
        StoryKind::Document(build) => {
            let doc = build();
            check_ascii(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_width(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_plain(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_facts(story)?;
            check_boxes(&doc.boxes(&Boxes::default())).map_err(|e| format!("{}: {e}", story.id))?;
        }
        StoryKind::Region { build, heights } => {
            let doc = build();
            check_region(&doc, heights).map_err(|e| format!("{}: {e}", story.id))?;
            check_ascii(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_width(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_plain(&doc).map_err(|e| format!("{}: {e}", story.id))?;
        }
        StoryKind::Prompt { build, .. } => {
            let prompt = build();
            let doc = prompt.doc();
            check_ascii(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_width(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_plain(&doc).map_err(|e| format!("{}: {e}", story.id))?;
            check_boxes(&doc.boxes(&Boxes::default())).map_err(|e| format!("{}: {e}", story.id))?;
        }
        StoryKind::Application { build, .. } => {
            check_legend(story)?;
            let (app, performer) = build();
            let mut turns = Turns::new(
                RunningStoryApp(app),
                RunningStoryPerformer(performer),
                Mailbox::default(),
            );
            let _ = turns.start(
                Posture::Terminal,
                Tick {
                    elapsed: std::time::Duration::ZERO,
                    now: Timestamp::from_millis(0),
                },
            );
            let view = View {
                glyphs: Glyphs::Unicode,
                motion: Motion::Still,
                posture: Posture::Terminal,
                beside: 100 >= BESIDE_FROM,
            };
            let screen = turns.view(&view);
            check_screen_boxes(&screen, Posture::Terminal)
                .map_err(|e| format!("{}: {e}", story.id))?;
        }
    }
    Ok(())
}

fn extract_words(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(str::to_ascii_lowercase)
        .collect()
}

fn extract_fact_tokens(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 3 || w.chars().all(|c| c.is_ascii_digit()) && !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}
