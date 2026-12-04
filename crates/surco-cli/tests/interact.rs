#![cfg(feature = "interact")]

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use surco_cli::interact::place::{dropped, physical, rows_above, rows_of};
use surco_cli::interact::{
    CardAction, CardPrompt, ChoiceItem, ChoiceListPrompt, DecidingPrompt, DeskExit, DeskPrompt,
    DeskStop, DiffAction, DiffFix, DiffReviewer, EscapeAction, FormField, FormPrompt, HostEvent,
    LiveRegion, MockHost, MultiSelectPrompt, NoAnswer, Place, PromptHost, RoundPrompt, RoundStep,
    ScrollState, SurveyItem, SurveyPrompt, TypedInput, ask_line, hold, key_to_stroke,
    pasted_strokes, prompt_card, prompt_choice, prompt_deciding, prompt_desk, prompt_diff_review,
    prompt_form, prompt_input, prompt_multi_select, prompt_round, prompt_survey, restore_terminal,
    to_stroke,
};
use surco_cli::paint::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, BELL, CLEAR_DOWN, HIDE_CURSOR, PASTE_OFF, PASTE_ON, SHOW_CURSOR,
    SYNC_BEGIN, SYNC_END, TITLE_RESTORED,
};
use surco_cli::{
    ColorWhen, Doc, Glyphs, Layer, Look, Motion, Paint, Placed, Surface, Terminal, TerminalEnv,
    strip_sgr,
};
use surco_core::components::{Noted, Prose, WordChoice};
use surco_core::{Answerable, Line, Mark, Stroke};

fn unicode_truecolor_look(columns: usize) -> Look {
    Look {
        glyphs: Glyphs::Unicode,
        paint: Paint::Color {
            layer: Layer::Truecolor(surco_cli::Ground::Dark),
            links: false,
        },
        width: surco_core::Width::row(columns, None),
        motion: Motion::Moves,
    }
}

fn ascii_plain_look(columns: usize) -> Look {
    Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        width: surco_core::Width::row(columns, None),
        motion: Motion::Still,
    }
}

#[test]
fn place_math_handles_wrapping_tail_preservation_and_resize_climb() {
    assert_eq!(physical(0, 80), 1);
    assert_eq!(physical(80, 80), 1);
    assert_eq!(physical(81, 80), 2);
    assert_eq!(rows_of(&[10, 81, 5], 80), 4);
    assert_eq!(rows_above(&[10, 81, 5], 80, 2), 3);

    // Budget = 3 physical rows: keeps the bottom 2 lines [10, 81] -> drops first 2.
    assert_eq!(dropped(&[20, 20, 10, 81], 80, 3), 2);
    assert_eq!(dropped(&[20, 20, 10, 81], 80, 0), 4);

    let mut host = MockHost::new(40, 5);
    let look = Look::plain();
    let mut place = Place::default();
    let placed = Placed {
        lines: vec![
            Line::new().plain("header 1"),
            Line::new().plain("header 2"),
            Line::new().plain("header 3"),
            Line::new().plain("input row"),
            Line::new().plain("legend row"),
        ],
        cursor: Some((3, 4)),
        laid: None,
    };

    place.draw(&mut host, &placed, &look).expect("draw place");
    assert!(place.is_drawn());
    let out = host.output_str();
    assert!(out.contains(SYNC_BEGIN));
    assert!(out.contains(CLEAR_DOWN));
    assert!(out.contains(SYNC_END));
    // With rows=5, budget=4, first line ("header 1") is dropped, tail kept.
    assert!(!out.contains("header 1"));
    assert!(out.contains("input row\r\nlegend row"));
    assert!(!host.cursor_hidden());

    // When columns change without wrapping, climb stays at row 2; when columns
    // shrink enough to wrap lines above the cursor (cols=6 -> header 2 & 3 take
    // 2 rows each), climb accounts for the rewrap without overshooting into scrollback.
    assert_eq!(place.climb(40), 2);
    assert_eq!(place.climb(81), 2);
    assert_eq!(place.climb(10), 2);
    assert_eq!(place.climb(6), 4);

    host.clear_output();
    place.erase(&mut host).expect("erase place");
    assert!(!place.is_drawn());
    assert!(host.output_str().contains(CLEAR_DOWN));
}

#[test]
fn keys_translation_filters_release_preserves_altgr_and_folds_paste() {
    let release = KeyEvent {
        code: KeyCode::Char('a'),
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Release,
        state: crossterm::event::KeyEventState::NONE,
    };
    assert_eq!(key_to_stroke(release), None);

    let repeat = KeyEvent {
        code: KeyCode::Down,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Repeat,
        state: crossterm::event::KeyEventState::NONE,
    };
    assert_eq!(key_to_stroke(repeat), Some(Stroke::Down));

    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(key_to_stroke(ctrl_c), Some(Stroke::Interrupt));

    let ctrl_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL);
    assert_eq!(key_to_stroke(ctrl_x), Some(Stroke::Ignored));

    let alt_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT);
    assert_eq!(key_to_stroke(alt_x), Some(Stroke::Ignored));

    // Windows AltGr delivers CONTROL | ALT for printable characters.
    let alt_gr = KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert_eq!(key_to_stroke(alt_gr), Some(Stroke::Insert('@')));

    let shift_tab = KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT);
    assert_eq!(key_to_stroke(shift_tab), Some(Stroke::BackTab));

    assert_eq!(
        to_stroke(&Event::Resize(100, 30)),
        Some(HostEvent::Resize {
            columns: 100,
            rows: 30
        })
    );
    assert_eq!(to_stroke(&Event::FocusGained), None);

    assert_eq!(
        pasted_strokes("a\r\nb\tc\n", true),
        vec![
            Stroke::Insert('a'),
            Stroke::PastedBreak,
            Stroke::Insert('b'),
            Stroke::Insert(' '),
            Stroke::Insert('c'),
            Stroke::PastedBreak,
        ]
    );
    assert!(pasted_strokes("hello\nworld", false).is_empty());
}

#[test]
fn host_lifecycle_unattended_stop_and_restore_idempotency() {
    restore_terminal();
    restore_terminal();

    let mut unattended = MockHost::new(80, 24).with_attended(false);
    let mut input = TypedInput::asking("Name?");
    let err = hold(&mut unattended, &mut input).expect_err("unattended must fail");
    assert!(matches!(err, NoAnswer::Unreadable(_)));
    assert_eq!(unattended.enter_raw_count(), 0);

    let stop = Arc::new(AtomicBool::new(false));
    let mut stopped_host = MockHost::new(80, 24).with_stop(Arc::clone(&stop));
    stop.store(true, std::sync::atomic::Ordering::Release);
    let err = hold(&mut stopped_host, &mut input).expect_err("stop flag interrupts");
    assert!(err.is_interrupted());
    assert!(!stopped_host.raw_active());
    assert_eq!(stopped_host.enter_raw_count(), 1);
    assert_eq!(stopped_host.leave_raw_count(), 1);
    assert!(stopped_host.output_str().contains(PASTE_ON));
    assert!(stopped_host.output_str().contains(PASTE_OFF));

    // Cursor escape deduplication.
    assert_eq!(stopped_host.cursor_escape(false), HIDE_CURSOR);
    assert_eq!(stopped_host.cursor_escape(false), "");
    assert_eq!(stopped_host.cursor_escape(true), SHOW_CURSOR);
    assert_eq!(stopped_host.cursor_escape(true), "");
}

#[test]
fn typed_input_handles_paste_validation_default_and_ask_line() {
    let mut host = MockHost::new(80, 24);
    host.push_strokes([Stroke::Enter]); // empty -> refused
    host.push_event(HostEvent::Paste("hello\nworld".to_string()));
    host.push_strokes([Stroke::Enter]);

    let prompt = TypedInput::asking("Commit message")
        .placeholder("short summary")
        .validator(|s| {
            if s.trim().is_empty() {
                Err("cannot be empty".to_string())
            } else {
                Ok(())
            }
        });
    let answer = prompt_input(&mut host, prompt).expect("validated paste answer");
    assert_eq!(answer.value, "hello world");
    assert!(answer.folded);
    assert!(!host.raw_active());
    assert!(
        host.scrollback()
            .iter()
            .any(|l| l.contains("folded into spaces"))
    );

    // ask_line falls back to kept on Decline, returns None on Interrupt.
    let mut host2 = MockHost::new(80, 24);
    host2.push_stroke(Stroke::Decline);
    let kept = ask_line(&mut host2, Line::new().plain("Branch"), Some("main"));
    assert_eq!(kept.as_deref(), Some("main"));

    host2.push_stroke(Stroke::Interrupt);
    assert_eq!(
        ask_line(&mut host2, Line::new().plain("Branch"), Some("main")),
        None
    );
}

#[test]
fn choice_list_and_multi_select_filter_toggle_and_validate() {
    let mut host = MockHost::new(80, 24);
    // Paste is ignored because typing() == false; then filter "alp", pick alpha_beta.
    host.push_event(HostEvent::Paste("ignored".to_string()));
    host.push_strokes([
        Stroke::Insert('b'),
        Stroke::Insert('e'),
        Stroke::Insert('t'),
        Stroke::Down,
        Stroke::Backspace,
        Stroke::Backspace,
        Stroke::Backspace,
        Stroke::Insert('a'),
        Stroke::Insert('l'),
        Stroke::Insert('p'),
        Stroke::Enter,
    ]);

    let items = vec![
        ChoiceItem::new("gamma", 3).said("third"),
        ChoiceItem::new("alpha_beta", 1).said("first"),
        ChoiceItem::new("alpine", 2).said("second"),
    ];
    let choice = prompt_choice(
        &mut host,
        ChoiceListPrompt::new(items.clone()).escape(EscapeAction::Custom("keep waiting")),
    )
    .expect("choice picked");
    assert_eq!(choice, 1);
    assert!(host.scrollback()[0].contains("alpha_beta"));

    // MultiSelect with min=1 and max=2.
    let mut multi_host = MockHost::new(80, 24);
    multi_host.push_strokes([
        Stroke::Enter,       // 0 selected -> refused (<1)
        Stroke::Insert(' '), // select gamma (idx 0)
        Stroke::Down,
        Stroke::Insert(' '), // select alpha_beta (idx 1)
        Stroke::Down,
        Stroke::Insert(' '), // attempt 3rd -> refused (>2)
        Stroke::Enter,
    ]);
    let picked = prompt_multi_select(
        &mut multi_host,
        MultiSelectPrompt::new(items)
            .min_selected(1)
            .max_selected(2),
    )
    .expect("multi select");
    assert_eq!(picked, vec![3, 1]);
    assert!(multi_host.output_str().contains("select at most 2"));
}

#[test]
fn card_prompt_supports_shortcuts_saying_box_and_escape_recovery() {
    let mut host = MockHost::new(80, 24);
    // Press 'n' -> type nothing + Enter (optional note allowed? No, asks on 'r' requires input).
    // Let's test shortcut 'r' which has asks(), Esc back out of saying, then 'a' to confirm.
    host.push_strokes([
        Stroke::Insert('r'), // opens saying box for "revise"
        Stroke::Enter,       // empty -> refused
        Stroke::Decline,     // Esc closes saying box, stays on card!
        Stroke::Insert('2'), // jumps to 2nd option
        Stroke::Enter,       // confirms 2nd option
    ]);

    let card = CardPrompt::new(
        "Proceed with plan?",
        [
            CardAction::new("revise", "revise")
                .said("request changes")
                .shortcut('r')
                .asks("what should change?"),
            CardAction::new("approve", "approve")
                .said("continue")
                .shortcut('a'),
        ],
    )
    .edge("1 of 1")
    .allow_note(true);

    let outcome = prompt_card(&mut host, card).expect("card answered");
    assert_eq!(outcome.value, "approve");
    assert_eq!(outcome.words, None);
    assert!(host.output_str().contains("please enter a note"));
}

#[test]
fn diff_reviewer_matches_ux_design_and_shortcuts() {
    let fix1 = DiffFix::new(
        "Remove unused export keyword from `roundCents`",
        "src/orders/calc.ts",
        "function roundCents(n: number): number {",
    )
    .line(19)
    .reason("only used inside this file")
    .existing("export function roundCents(n: number): number {")
    .start_line(19)
    .verified("tree-sitter-typescript: 0 errors")
    .safe(true)
    .progress(1, 4)
    .header("kndo fix");

    let reviewer = DiffReviewer::new(fix1.clone());
    let look = unicode_truecolor_look(100);
    let block = reviewer.block(&look);
    let rendered = Terminal::on(look).block(&block);
    let plain: Vec<String> = rendered.iter().map(Line::text).collect();
    let joined = plain.join("\n");

    // Verify all visual components from kndo-surco-ux.html:
    assert!(joined.contains("kndo fix · needs you · fix 1 of 4 · safe"));
    assert!(joined.contains("▎ Remove unused export keyword from `roundCents`"));
    assert!(joined.contains("▎ --> src/orders/calc.ts:19  (only used inside this file)"));
    assert!(joined.contains("19 │ [-export-]function roundCents"));
    assert!(joined.contains("✓ syntax verified (tree-sitter-typescript: 0 errors)"));
    assert!(joined.contains("▸ apply"));
    assert!(joined.contains("apply all"));
    assert!(joined.contains("y apply · n skip · a all safe · q quit"));

    // Verify 24-bit ANSI output contains Tint background and word-diff Removed styling.
    let ansi = Terminal::on(look).draw(&Doc::new().with(block));
    assert!(ansi.contains("\x1b[48;2;"));
    assert_eq!(strip_sgr(&ansi).lines().count(), rendered.len());

    // Verify ASCII degradation.
    let ascii_rendered =
        Terminal::on(ascii_plain_look(90)).block(&reviewer.block(&ascii_plain_look(90)));
    let ascii_joined: String = ascii_rendered
        .iter()
        .map(Line::text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(ascii_joined.contains("| Remove unused export keyword"));
    assert!(ascii_joined.contains("* apply"));
    assert!(ascii_joined.contains("+ syntax verified"));

    // Interactive batch review: fix1 skipped via 'n', fix2 triggers 'a' (apply all safe).
    let fix2 = DiffFix::new("Drop dead helper", "src/auth/legacy.ts", "// removed")
        .safe(true)
        .progress(2, 4);
    let fix3 = DiffFix::new("Delete unused file", "src/utils/old-date.ts", "")
        .safe(false)
        .progress(3, 4);

    let mut host = MockHost::new(100, 30).with_look(look);
    host.push_strokes([Stroke::Insert('n'), Stroke::Insert('a')]);
    let decisions = prompt_diff_review(&mut host, &[fix1, fix2, fix3]).expect("diff review");
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[0].1.action, DiffAction::Skip);
    assert_eq!(decisions[1].1.action, DiffAction::ApplyAllSafe);
    assert_eq!(host.scrollback().len(), 2);
}

#[test]
fn form_and_survey_handle_navigation_validation_and_inline_editing() {
    // FormPrompt: field 0 (Typed, validated), field 1 (Listed), field 2 (Words).
    let mut host = MockHost::new(80, 24);
    host.push_strokes([
        Stroke::Tab,   // move to Listed
        Stroke::Down,  // select 2nd item ("deep")
        Stroke::Tab,   // move to Words
        Stroke::Right, // select 2nd word ("json")
        Stroke::Enter, // field 0 is empty -> refused & focuses field 0
        Stroke::Insert('s'),
        Stroke::Insert('r'),
        Stroke::Insert('c'),
        Stroke::Enter, // submits
    ]);

    let form = FormPrompt::new([
        FormField::typed("root", "Root path").validator(|v| {
            if v.is_empty() {
                Err("required".to_string())
            } else {
                Ok(())
            }
        }),
        FormField::listed(
            "mode",
            "Analysis mode",
            [
                ChoiceItem::new("fast", "fast".to_string()),
                ChoiceItem::new("deep", "deep".to_string()),
            ],
        ),
        FormField::words(
            "format",
            "Output format",
            ["text".to_string(), "json".to_string()],
        ),
    ]);
    let answers = prompt_form(&mut host, form).expect("form submitted");
    assert_eq!(answers.value_of("root"), Some("src"));
    assert_eq!(answers.value_of("mode"), Some("deep"));
    assert_eq!(answers.value_of("format"), Some("json"));
    assert_eq!(host.discard_count(), 1);

    // SurveyPrompt: row 0 editable, row 1 WordChoice, foot confirm.
    let mut s_host = MockHost::new(80, 24);
    s_host.push_strokes([
        Stroke::Enter, // open inline editor on row 0 ("app")
        Stroke::Backspace,
        Stroke::Backspace,
        Stroke::Backspace,
        Stroke::Insert('w'),
        Stroke::Insert('e'),
        Stroke::Insert('b'),
        Stroke::Enter, // commit "web"
        Stroke::Down,  // row 1 (WordChoice)
        Stroke::Right, // "deep"
        Stroke::Down,  // confirm footer
        Stroke::Enter, // submit survey
    ]);

    let survey = SurveyPrompt::new([
        SurveyItem::editable("detected", "dir", Mark::Done, "source dir", "app", "dir"),
        SurveyItem::words(
            "detected",
            "mode",
            Mark::Absent,
            "scan mode",
            WordChoice::new(["fast".to_string(), "deep".to_string()]),
        ),
    ])
    .pointing_at(0);
    let s_answers = prompt_survey(&mut s_host, survey).expect("survey confirmed");
    assert_eq!(s_answers.get("dir"), Some("web"));
    assert_eq!(s_answers.get("mode"), Some("deep"));
}

#[test]
fn round_prompt_supports_back_navigation_validation_and_said_whole_scrollback() {
    let mut host = MockHost::new(80, 24);
    host.push_strokes([
        Stroke::Enter, // step 0 empty -> refused by validator
        Stroke::Insert('a'),
        Stroke::Enter,   // step 0 -> "a", advances to step 1 (Boolean)
        Stroke::BackTab, // back to step 0!
        Stroke::Insert('b'),
        Stroke::Enter, // step 0 -> "ab", advances to step 1
        Stroke::Down,  // "no"
        Stroke::Enter, // finishes round
    ]);

    let round = RoundPrompt::new(
        "Resolve gate",
        [
            RoundStep::text("target", "Target module"),
            RoundStep::boolean("confirm", "Write lockfile?"),
        ],
    )
    .validator(|id, val| {
        if id == "target" && val.is_none_or(str::is_empty) {
            vec!["target cannot be empty".to_string()]
        } else {
            Vec::new()
        }
    });

    let settled = prompt_round(&mut host, round).expect("round settled");
    assert_eq!(
        settled.answers.get("target").and_then(|v| v.as_deref()),
        Some("ab")
    );
    assert_eq!(
        settled.answers.get("confirm").and_then(|v| v.as_deref()),
        Some("no")
    );
    assert!(host.scrollback().iter().any(|l| l.contains("ab")));
    assert!(host.scrollback().iter().any(|l| l.contains("no")));
}

#[test]
fn deciding_prompt_switches_to_alt_screen_desk_and_falls_back_when_narrow() {
    let doc = Doc::new().with(Prose::new("line 1\nline 2\nline 3"));
    let make_deciding = || {
        let desk = DeskPrompt::new(
            ["workspace", "review"],
            "Decision?",
            [DeskStop::new("1", "check", doc.clone()).proof(doc.clone())],
            [CardAction::new("apply", "apply").shortcut('y')],
        );
        DecidingPrompt::new(
            "Apply changes?",
            [
                CardAction::new("apply", "apply").shortcut('y'),
                CardAction::new("skip", "skip").shortcut('n'),
            ],
            Some(desk),
        )
    };

    // Wide terminal (80x24): 'r' opens alt-screen desk, '1' + Enter confirms on desk.
    let mut wide_host = MockHost::new(80, 24);
    wide_host.push_strokes([
        Stroke::Insert('r'), // open desk
        Stroke::Insert('p'), // toggle proof
        Stroke::PageDown,
        Stroke::Insert('1'), // confirm action 1
        Stroke::Enter,
    ]);
    let outcome = prompt_deciding(&mut wide_host, make_deciding()).expect("decided via desk");
    assert_eq!(outcome.value, "apply");
    assert_eq!(wide_host.enter_alt_count(), 1);
    assert_eq!(wide_host.leave_alt_count(), 1);
    assert!(!wide_host.alt_active());
    assert!(wide_host.output_str().contains(ALT_SCREEN_ON));
    assert!(wide_host.output_str().contains(ALT_SCREEN_OFF));

    // Narrow terminal (36x12 < 40x12): 'r' stays on card with caution note, 'n' skips.
    let mut narrow_host = MockHost::new(36, 12);
    narrow_host.push_strokes([Stroke::Insert('r'), Stroke::Insert('n')]);
    let outcome2 = prompt_deciding(&mut narrow_host, make_deciding()).expect("fallback on card");
    assert_eq!(outcome2.value, "skip");
    assert_eq!(narrow_host.enter_alt_count(), 0);
    assert!(
        narrow_host
            .scrollback()
            .iter()
            .any(|l| l.contains("terminal too small for desk"))
    );

    // ScrollState paging unit check.
    let mut scroll = ScrollState::new();
    scroll.laid(surco_core::Laid {
        top: 0,
        page: 5,
        most: 12,
    });
    scroll.page_down();
    assert_eq!(scroll.sight().top, 4);
    scroll.end();
    assert_eq!(scroll.sight().top, 12);
    scroll.home();
    assert_eq!(scroll.sight().top, 0);
    assert!(scroll.apply(Stroke::Down));
    assert_eq!(scroll.sight().top, 1);
}

#[test]
fn live_region_updates_writes_above_suspends_and_finishes_cleanly() {
    let mut host = MockHost::new(80, 20);
    let mut live = LiveRegion::new().bell_on_finish(true);
    live.set_title(&mut host, "kndo check").expect("set title");
    live.update(&mut host, &Doc::new().with(Prose::new("scanning files")))
        .expect("update 1");
    assert!(live.is_active());

    live.write_above(&mut host, &[Line::new().plain("cached 184 files")])
        .expect("write above");
    assert_eq!(host.scrollback(), ["cached 184 files"]);

    live.suspend(&mut host).expect("suspend");
    assert!(live.is_suspended());
    live.resume(&mut host).expect("resume");
    assert!(!live.is_suspended());

    live.finish(&mut host, Some(&Noted::new(Mark::Done, "all clear")))
        .expect("finish");
    assert!(!live.is_active());
    let out = host.output_str();
    assert!(out.contains(TITLE_RESTORED));
    assert!(out.contains(BELL));
    assert!(out.contains(SHOW_CURSOR));
    assert!(
        host.scrollback()
            .last()
            .is_some_and(|l| l.contains("all clear"))
    );

    // Unattended host writes scrollback cleanly without ANSI cursor/sync noise.
    let mut quiet = MockHost::new(80, 20).with_attended(false);
    let mut quiet_live = LiveRegion::new();
    quiet_live
        .update(&mut quiet, &Doc::new().with(Prose::new("quiet")))
        .expect("quiet update");
    quiet_live
        .write_above(&mut quiet, &[Line::new().plain("note")])
        .expect("quiet write_above");
    quiet_live
        .finish(&mut quiet, Some(&Noted::new(Mark::Done, "done")))
        .expect("quiet finish");
    assert!(quiet.output().is_empty());
    assert_eq!(quiet.scrollback().len(), 2);
}

#[test]
fn crossterm_host_detect_and_env_look_work_without_tty() {
    let env = TerminalEnv::from_lookup(
        |k| match k {
            "SURCO_GLYPHS" => Some("ascii".to_string()),
            "NO_COLOR" => Some("1".to_string()),
            _ => None,
        },
        &surco_cli::EnvNames::SURCO,
        false,
        false,
    );
    let host = surco_cli::interact::CrosstermHost::new(env)
        .with_color(ColorWhen::Auto)
        .with_tty(false, false);
    assert!(!host.is_attended());
    let look = host.look(80);
    assert_eq!(look.glyphs, Glyphs::Ascii);
    assert_eq!(look.paint, Paint::Plain);
    let _ = Duration::from_millis(1);
    let _ = DeskExit::<()>::Back;
}

fn parse_up_count(chunk: &str) -> usize {
    let Some(after_cr) = chunk.split('\r').nth(1) else {
        return 0;
    };
    if let Some(rest) = after_cr.strip_prefix("\x1b[")
        && let Some((digits, tail)) = rest.split_once('A')
        && tail.starts_with(CLEAR_DOWN)
    {
        return digits.parse().unwrap_or(0);
    }
    0
}

#[test]
fn place_climb_preserves_scrollback_on_non_bottom_cursor_resizes() {
    let look = Look::plain();

    // 1. ChoiceListPrompt has cursor on row 0 across all resizes.
    let choice = ChoiceListPrompt::new([
        ChoiceItem::new("alpha", 1).said("first"),
        ChoiceItem::new("beta", 2).said("second"),
        ChoiceItem::new("gamma", 3).said("third"),
    ]);
    let mut host = MockHost::new(40, 12);
    let mut place = Place::default();
    for (cols, rows) in [
        (40, 12),
        (60, 14),
        (80, 24),
        (100, 30),
        (40, 12),
        (81, 24),
        (30, 12),
    ] {
        host.set_size(cols, rows);
        host.clear_output();
        let look_at = host.look(cols);
        let placed = Terminal::on(look_at).held(&choice.block(&look_at), cols, rows);
        place.draw(&mut host, &placed, &look_at).expect("draw");
        assert_eq!(
            parse_up_count(&host.output_str()),
            0,
            "choice list row-0 cursor must climb 0 rows on resize to {cols}x{rows}"
        );
        assert_eq!(place.climb(cols), 0);
        assert_eq!(place.climb(cols + 1), 0);
        assert_eq!(place.climb(cols.saturating_sub(10).max(1)), 0);
    }
    host.clear_output();
    host.set_size(81, 24);
    place.erase(&mut host).expect("erase after resize");
    assert_eq!(parse_up_count(&host.output_str()), 0);

    // 2. TypedInput with hint (cursor sits above the bottom hint row) across
    // 80x24 -> 30x12 and 80 -> 81.
    let typed = TypedInput::asking("Target branch").hint("press enter to confirm");
    let mut host2 = MockHost::new(80, 24);
    let mut place2 = Place::default();
    let placed80 = Terminal::on(host2.look(80)).held(&typed.block(&look), 80, 24);
    let typed_row = placed80.cursor.expect("typed cursor").0;
    assert!(typed_row < placed80.lines.len() - 1);
    place2.draw(&mut host2, &placed80, &look).expect("draw 80");
    assert_eq!(place2.climb(80), typed_row);
    assert_eq!(place2.climb(81), typed_row);
    // The 80-col rounded box top border wraps to 3 rows at 30 cols -> cursor sits
    // at row 1 + 3 = 4 (whereas buggy rows_of - 1 would climb 10 rows into scrollback).
    assert_eq!(place2.climb(30), 4);

    host2.set_size(30, 12);
    host2.clear_output();
    let placed30 = Terminal::on(host2.look(30)).held(&typed.block(&look), 30, 12);
    place2.draw(&mut host2, &placed30, &look).expect("draw 30");
    assert_eq!(parse_up_count(&host2.output_str()), 4);

    // 3. FormPrompt with cursor on first field when second field sits below it.
    let form = FormPrompt::new([
        FormField::typed("first", "First"),
        FormField::typed("second", "Second"),
    ]);
    let mut host3 = MockHost::new(80, 24);
    let mut place3 = Place::default();
    let form_placed = Terminal::on(host3.look(80)).held(&form.block(&look), 80, 24);
    let expected_row = form_placed.cursor.expect("form cursor").0;
    place3
        .draw(&mut host3, &form_placed, &look)
        .expect("draw form");
    assert_eq!(place3.climb(80), expected_row);
    assert_eq!(place3.climb(81), expected_row);
    // At 80 cols, Form's first typed box borders are < 80 cols; verify exact row math at 30.
    let widths3: Vec<usize> = form_placed
        .lines
        .iter()
        .map(|l| surco_core::width::cell_width(&l.text()))
        .collect();
    assert_eq!(place3.climb(30), rows_above(&widths3, 30, expected_row));
}

#[test]
fn typeahead_across_moved_transitions_and_mock_discard_pending_work_genuinely() {
    // 1. Pre-prompt stale input is drained by startup discard_pending(), while
    // interactive typeahead across Tab (`Press::Moved`) in FormPrompt survives.
    let mut form_host = MockHost::new(80, 24).with_eof_on_empty(true);
    form_host.push_pending_strokes([Stroke::Insert('z'), Stroke::Insert('z')]);
    form_host.push_strokes([
        Stroke::Insert('a'),
        Stroke::Insert('b'),
        Stroke::Insert('c'),
        Stroke::Tab,
        Stroke::Insert('x'),
        Stroke::Insert('y'),
        Stroke::Insert('z'),
        Stroke::Enter,
    ]);
    let form = FormPrompt::new([
        FormField::typed("first", "First"),
        FormField::typed("second", "Second"),
    ]);
    let answers = prompt_form(&mut form_host, form).expect("typeahead across Tab completes");
    assert_eq!(answers.value_of("first"), Some("abc"));
    assert_eq!(answers.value_of("second"), Some("xyz"));
    assert_eq!(form_host.discard_count(), 1);

    // 2. RoundPrompt preserves typeahead across step transition (`Press::Moved`).
    let mut round_host = MockHost::new(80, 24).with_eof_on_empty(true);
    round_host.push_strokes([
        Stroke::Insert('a'),
        Stroke::Insert('b'),
        Stroke::Enter,
        Stroke::Insert('x'),
        Stroke::Insert('y'),
        Stroke::Enter,
    ]);
    let round = RoundPrompt::new(
        "Steps",
        [
            RoundStep::text("s1", "Step 1"),
            RoundStep::text("s2", "Step 2"),
        ],
    );
    let settled = prompt_round(&mut round_host, round).expect("round typeahead completes");
    assert_eq!(
        settled.answers.get("s1").and_then(|v| v.as_deref()),
        Some("ab")
    );
    assert_eq!(
        settled.answers.get("s2").and_then(|v| v.as_deref()),
        Some("xy")
    );

    // 3. MockHost::discard_pending clears queued events while raw_active, and
    // with_eof_on_empty(true) returns UnexpectedEof when queue is empty.
    let mut direct = MockHost::new(80, 24).with_eof_on_empty(true);
    direct.enter_raw().expect("enter raw");
    direct.push_stroke(Stroke::Enter);
    direct.discard_pending().expect("discard");
    let err = direct
        .poll_event(Duration::ZERO)
        .expect_err("empty queue returns eof");
    assert_eq!(err.kind(), std::io::ErrorKind::UnexpectedEof);
}

#[test]
fn multi_select_rejects_excess_preselected_and_preserves_filter_cursor_on_refusal() {
    let items = vec![
        ChoiceItem::new("one", 1).said("first"),
        ChoiceItem::new("two", 2).said("second"),
        ChoiceItem::new("three", 3).said("third"),
        ChoiceItem::new("four", 4).said("fourth"),
        ChoiceItem::new("five", 5).said("fifth"),
        ChoiceItem::new("six", 6).said("sixth"),
    ];

    // Preselected exceeds max_selected -> Enter refuses instead of returning Ok.
    let mut prompt = MultiSelectPrompt::new(items.clone())
        .preselected([0, 1])
        .max_selected(1);
    assert!(matches!(
        prompt.press(Stroke::Insert('o')),
        surco_core::Press::Stay
    ));
    assert!(matches!(
        prompt.press(Stroke::Enter),
        surco_core::Press::Stay
    ));

    // At a narrow/short 10-row terminal, refusal keeps filter bar + filter cursor!
    let look = Look::plain();
    let block = prompt.block(&look);
    let placed = Terminal::on(look).held(&block, 60, 10);
    assert!(
        placed.lines.len() <= 8,
        "must budget dynamically to 10-row terminal, got {} lines",
        placed.lines.len()
    );
    assert!(placed.lines[0].text().contains("o"));
    assert!(
        placed
            .lines
            .last()
            .is_some_and(|l| l.text().contains("select at most 1"))
    );
    assert_eq!(placed.cursor, Some((0, 4)));

    // End-to-end: Enter refuses, Space untoggles one, Enter succeeds with [1].
    let mut host = MockHost::new(60, 10).with_eof_on_empty(true);
    host.push_strokes([
        Stroke::Enter,       // 2 > max 1 -> refused
        Stroke::Insert(' '), // untoggle item 0 -> 1 selected
        Stroke::Enter,       // succeeds
    ]);
    let picked = prompt_multi_select(
        &mut host,
        MultiSelectPrompt::new(items)
            .preselected([0, 1])
            .max_selected(1),
    )
    .expect("succeeds after untoggle");
    assert_eq!(picked, vec![2]);
    assert!(host.output_str().contains("select at most 1"));
    assert!(!host.output_str().contains(HIDE_CURSOR));
}

#[test]
fn round_prompt_preserves_none_choice_and_duplicate_names_across_shift_tab() {
    let mut host = MockHost::new(80, 24).with_eof_on_empty(true);
    host.push_strokes([
        Stroke::Down,    // move to "none_opt" (value: None)
        Stroke::Enter,   // commit None, advance to step 1
        Stroke::BackTab, // back to step 0: must stay on "none_opt"
        Stroke::Enter,   // re-commit "none_opt" (None)
        Stroke::Insert('o'),
        Stroke::Insert('k'),
        Stroke::Enter, // finish step 1
    ]);
    let round = RoundPrompt::new(
        "Pick option",
        [
            RoundStep::choice(
                "opt",
                "Option",
                [
                    ChoiceItem::new("first", Some("first".to_string())),
                    ChoiceItem::new("none_opt", None),
                ],
            ),
            RoundStep::text("txt", "Note"),
        ],
    );
    let settled = prompt_round(&mut host, round).expect("round settled");
    assert_eq!(settled.answers.get("opt"), Some(&None));
    assert_eq!(settled.said[0].1, "none_opt");
    assert_eq!(
        settled.answers.get("txt").and_then(|v| v.as_deref()),
        Some("ok")
    );

    // Duplicate ChoiceItem names highlight the exact pointed index.
    let mut dup = RoundPrompt::new(
        "Duplicate names",
        [RoundStep::choice(
            "dup",
            "Dup",
            [
                ChoiceItem::new("same", Some("one".to_string())).said("first"),
                ChoiceItem::new("same", Some("two".to_string())).said("second"),
            ],
        )],
    );
    let _ = dup.press(Stroke::Down);
    let look = Look::plain();
    let rendered = Terminal::on(look).block(&dup.block(&look));
    let plain: Vec<String> = rendered.iter().map(Line::text).collect();
    assert!(
        plain
            .iter()
            .any(|l| l.contains("* same") && l.contains("second")),
        "expected second duplicate-named item to be pointed: {plain:?}"
    );
}

#[test]
fn prompt_desk_unattended_skips_alt_screen() {
    let mut desk = DeskPrompt::new(
        ["desk"],
        "Pick",
        [DeskStop::new("1", "s1", Doc::new().with(Prose::new("hi")))],
        [CardAction::new("ok", "ok")],
    );
    let mut host = MockHost::new(80, 24).with_attended(false);
    let err = prompt_desk(&mut host, &mut desk).expect_err("unattended desk fails");
    assert!(matches!(err, NoAnswer::Unreadable(_)));
    assert_eq!(host.enter_alt_count(), 0);
    assert_eq!(host.leave_alt_count(), 0);
    assert!(host.output().is_empty());
    assert!(!host.output_str().contains(ALT_SCREEN_ON));
    assert!(!host.output_str().contains(ALT_SCREEN_OFF));
}

#[test]
fn diff_fix_empty_proposed_renders_removed_existing_lines() {
    let fix = DiffFix::new("Delete dead helper", "src/old.rs", "")
        .existing("fn dead() {}\nlet x = 1;")
        .start_line(10);
    let reviewer = DiffReviewer::new(fix);
    let look = unicode_truecolor_look(80);
    let block = reviewer.block(&look);
    let rendered = Terminal::on(look).block(&block);
    let plain: Vec<String> = rendered.iter().map(Line::text).collect();
    let joined = plain.join("\n");
    assert!(joined.contains("10 │ [-fn dead() {}-]"));
    assert!(joined.contains("11 │ [-let x = 1;-]"));
    let ansi = Terminal::on(look).draw(&Doc::new().with(block));
    assert!(ansi.contains("\x1b[48;2;"));
}

#[cfg(unix)]
#[test]
fn live_pty_crossterm_host_handles_piped_stdout_size_live_drop_and_form_typeahead()
-> Result<(), Box<dyn std::error::Error>> {
    use std::process::{Command, Stdio};

    const SENTINEL: &str = "SURCO_INTERACT_PTY_CHILD";
    const MODE_VAR: &str = "SURCO_INTERACT_PTY_MODE";

    if std::env::var_os(SENTINEL).is_some() {
        let mode = std::env::var(MODE_VAR)?;
        match mode.as_str() {
            "piped_stdout_size" => {
                let host = surco_cli::interact::CrosstermHost::detect();
                assert!(host.is_attended());
                let size = host.size()?;
                println!("SIZE={size:?}");
            }
            "live_drop_cursor" => {
                let mut host = surco_cli::interact::CrosstermHost::detect();
                let mut live = LiveRegion::new();
                live.update(&mut host, &Doc::new().with(Prose::new("working")))?;
                drop(host);
            }
            "form_typeahead" => {
                let mut host = surco_cli::interact::CrosstermHost::detect();
                let form =
                    FormPrompt::new([FormField::typed("a", "A"), FormField::typed("b", "B")]);
                let answers = prompt_form(&mut host, form)?;
                println!(
                    "FORM={}:{}",
                    answers.value_of("a").unwrap_or(""),
                    answers.value_of("b").unwrap_or("")
                );
            }
            other => return Err(format!("unknown mode {other}").into()),
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, struct, subprocess, sys, termios

mode = sys.argv[1]
exe = sys.argv[2]
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 19, 72, 0, 0))
env = os.environ.copy()
env["SURCO_INTERACT_PTY_CHILD"] = "1"
env["SURCO_INTERACT_PTY_MODE"] = mode
env["TERM"] = "xterm-256color"

proc = subprocess.Popen(
    [exe, "--exact", "live_pty_crossterm_host_handles_piped_stdout_size_live_drop_and_form_typeahead", "--nocapture"],
    stdin=slave,
    stdout=subprocess.PIPE,
    stderr=slave,
    env=env,
    close_fds=True,
)
os.set_blocking(master, False)
pty_chunks = []
sent_typeahead = False
def drain(timeout):
    global sent_typeahead
    while True:
        r, _, _ = select.select([master], [], [], timeout)
        if not r:
            break
        got = False
        while True:
            try:
                d = os.read(master, 4096)
            except (BlockingIOError, OSError):
                d = None
            if not d:
                break
            pty_chunks.append(d)
            got = True
        if mode == "form_typeahead" and not sent_typeahead and b"\x1b[?2026l" in b"".join(pty_chunks):
            os.write(master, b"abc\txyz\r")
            sent_typeahead = True
        if not got:
            break

while proc.poll() is None:
    drain(0.05)
drain(0.05)
os.close(slave)
drain(0.01)
os.close(master)
out, _ = proc.communicate(timeout=10)
sys.stdout.buffer.write(out)
sys.stderr.buffer.write(b"".join(pty_chunks))
sys.exit(proc.returncode)
"#;

    let size_out = Command::new("python3")
        .args(["-c", script, "piped_stdout_size"])
        .arg(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    assert!(size_out.status.success(), "{size_out:?}");
    assert!(
        String::from_utf8_lossy(&size_out.stdout).contains("SIZE=(72, 19)"),
        "stdout={:?}",
        String::from_utf8_lossy(&size_out.stdout)
    );

    let drop_out = Command::new("python3")
        .args(["-c", script, "live_drop_cursor"])
        .arg(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    assert!(drop_out.status.success(), "{drop_out:?}");
    let pty_err = String::from_utf8_lossy(&drop_out.stderr);
    assert!(pty_err.contains(HIDE_CURSOR), "stderr={pty_err:?}");
    assert!(pty_err.contains(SHOW_CURSOR), "stderr={pty_err:?}");

    let form_out = Command::new("python3")
        .args(["-c", script, "form_typeahead"])
        .arg(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    assert!(form_out.status.success(), "{form_out:?}");
    assert!(
        String::from_utf8_lossy(&form_out.stdout).contains("FORM=abc:xyz"),
        "stdout={:?}",
        String::from_utf8_lossy(&form_out.stdout)
    );

    Ok(())
}

#[test]
fn place_draw_wrapped_cursor_at_line_end_uses_right_columns_not_zero() {
    let mut host = MockHost::new(40, 10);
    let mut place = Place::default();
    let placed = Placed {
        lines: vec![
            Line::new().plain("header"),
            Line::new().plain("x".repeat(80)),
        ],
        cursor: Some((1, 80)),
        laid: None,
    };

    place
        .draw(&mut host, &placed, &Look::plain())
        .expect("draw wrapped cursor");

    let out = host.output_str();
    let expected_move = format!("\r{}", surco_cli::paint::right(40));
    assert!(
        out.contains(&expected_move),
        "expected {expected_move:?} for wrapped cursor at cell 80 / 40 cols, got {out:?}"
    );
    assert!(
        !out.ends_with(&format!("\r{SYNC_END}")),
        "cursor must not wrap back to column 0: {out:?}"
    );
    assert_eq!(place.climb(40), 2);
    assert_eq!(place.climb(80), 1);
}

#[cfg(unix)]
#[test]
fn live_pty_crossterm_host_refreshes_stderr_size_on_sigwinch_with_piped_stdout()
-> Result<(), Box<dyn std::error::Error>> {
    use std::process::{Command, Stdio};
    use surco_cli::interact::TerminalGuard;

    const SENTINEL: &str = "SURCO_INTERACT_RESIZE_PTY_CHILD";
    const MODE_VAR: &str = "SURCO_INTERACT_RESIZE_PTY_MODE";

    if std::env::var_os(SENTINEL).is_some() {
        let mode = std::env::var(MODE_VAR)?;
        match mode.as_str() {
            "poll_resize" => {
                let mut host = surco_cli::interact::CrosstermHost::detect();
                assert!(host.is_attended());
                let init_size = host.size()?;
                assert_eq!(init_size, (80, 24));
                let mut guard = TerminalGuard::raw(&mut host)?;
                let _ = guard.host_mut().poll_event(Duration::ZERO)?;
                guard.host_mut().write_bytes(b"READY_POLL\r\n")?;
                guard.host_mut().flush()?;

                let mut resized = None;
                for _ in 0..100 {
                    if let Some(HostEvent::Resize { columns, rows }) =
                        guard.host_mut().poll_event(Duration::from_millis(50))?
                    {
                        resized = Some((columns, rows));
                        break;
                    }
                }
                let (columns, rows) = resized.ok_or("timed out waiting for HostEvent::Resize")?;
                assert_eq!((columns, rows), (47, 15));
                let after_size = guard.host_mut().size()?;
                assert_eq!(after_size, (47, 15));
                drop(guard);
                println!("POLL_RESIZE={init_size:?}->{columns}x{rows}->{after_size:?}");
            }
            "typed_resize" => {
                let mut host = surco_cli::interact::CrosstermHost::detect();
                assert!(host.is_attended());
                let init_size = host.size()?;
                assert_eq!(init_size, (80, 24));
                let answer = prompt_input(
                    &mut host,
                    TypedInput::asking("Target branch").hint("press enter to confirm"),
                )?;
                let after_size = host.size()?;
                println!("TYPED_RESIZE={}:{init_size:?}:{after_size:?}", answer.value);
            }
            other => return Err(format!("unknown resize mode {other}").into()),
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, signal, struct, subprocess, sys, termios

mode = sys.argv[1]
exe = sys.argv[2]
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
env = os.environ.copy()
env["SURCO_INTERACT_RESIZE_PTY_CHILD"] = "1"
env["SURCO_INTERACT_RESIZE_PTY_MODE"] = mode
env["TERM"] = "xterm-256color"
env["SURCO_GLYPHS"] = "unicode"

proc = subprocess.Popen(
    [exe, "--exact", "live_pty_crossterm_host_refreshes_stderr_size_on_sigwinch_with_piped_stdout", "--nocapture"],
    stdin=slave,
    stdout=subprocess.PIPE,
    stderr=slave,
    env=env,
    close_fds=True,
)
os.set_blocking(master, False)
pty_buf = bytearray()
resized = False
first_sync_end = None
sent_enter = False

def drain(timeout):
    global resized, first_sync_end, sent_enter
    while True:
        r, _, _ = select.select([master], [], [], timeout)
        if not r:
            break
        got = False
        while True:
            try:
                d = os.read(master, 4096)
            except (BlockingIOError, OSError):
                d = None
            if not d:
                break
            pty_buf.extend(d)
            got = True
        if mode == "poll_resize" and not resized and b"READY_POLL" in pty_buf:
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 15, 47, 0, 0))
            os.kill(proc.pid, signal.SIGWINCH)
            resized = True
        elif mode == "typed_resize":
            sync_end = b"\x1b[?2026l"
            if not resized:
                idx = pty_buf.find(sync_end)
                if idx != -1:
                    first_sync_end = idx + len(sync_end)
                    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 15, 47, 0, 0))
                    os.kill(proc.pid, signal.SIGWINCH)
                    resized = True
            elif not sent_enter and first_sync_end is not None:
                if pty_buf.find(sync_end, first_sync_end) != -1:
                    os.write(master, b"ok\r")
                    sent_enter = True
        if not got:
            break

while proc.poll() is None:
    drain(0.05)
drain(0.05)
os.close(slave)
drain(0.01)
os.close(master)
out, _ = proc.communicate(timeout=10)
sys.stdout.buffer.write(out)
sys.stderr.buffer.write(bytes(pty_buf))
sys.exit(proc.returncode)
"#;

    let poll_out = Command::new("python3")
        .args(["-c", script, "poll_resize"])
        .arg(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    assert!(poll_out.status.success(), "{poll_out:?}");
    let poll_stdout = String::from_utf8_lossy(&poll_out.stdout);
    assert!(
        poll_stdout.contains("POLL_RESIZE=(80, 24)->47x15->(47, 15)"),
        "stdout={poll_stdout:?}, stderr={:?}",
        String::from_utf8_lossy(&poll_out.stderr)
    );

    let typed_out = Command::new("python3")
        .args(["-c", script, "typed_resize"])
        .arg(&exe)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    assert!(typed_out.status.success(), "{typed_out:?}");
    let typed_stdout = String::from_utf8_lossy(&typed_out.stdout);
    assert!(
        typed_stdout.contains("TYPED_RESIZE=ok:(80, 24):(47, 15)"),
        "stdout={typed_stdout:?}, stderr={:?}",
        String::from_utf8_lossy(&typed_out.stderr)
    );

    let pty_err = String::from_utf8_lossy(&typed_out.stderr);
    let frames: Vec<&str> = pty_err
        .split(SYNC_BEGIN)
        .skip(1)
        .filter_map(|chunk| chunk.split(SYNC_END).next())
        .collect();
    assert!(
        frames.len() >= 2,
        "expected initial and resized sync frames, got {}: {pty_err:?}",
        frames.len()
    );
    let bar_80 = "─".repeat(78);
    let bar_47 = "─".repeat(45);
    assert!(
        frames[0].contains(&bar_80),
        "expected initial 80-col box in frame 0: {:?}",
        frames[0]
    );
    assert!(
        frames[1].contains(&bar_47),
        "expected resized 47-col box in frame 1: {:?}",
        frames[1]
    );
    assert!(
        !frames[1].contains(&bar_80),
        "frame 1 must not stay at 80 cols after resize: {:?}",
        frames[1]
    );

    Ok(())
}

#[cfg(unix)]
#[test]
fn live_pty_crossterm_host_closed_pty_exits_without_spinning()
-> Result<(), Box<dyn std::error::Error>> {
    use std::process::{Command, Stdio};

    const SENTINEL: &str = "SURCO_INTERACT_CLOSED_PTY_CHILD";
    const MODE_VAR: &str = "SURCO_INTERACT_CLOSED_PTY_MODE";

    if std::env::var_os(SENTINEL).is_some() {
        let mode = std::env::var(MODE_VAR)?;
        let mut host = surco_cli::interact::CrosstermHost::detect();
        match mode.as_str() {
            "discard_pending" => {
                let err = host
                    .discard_pending()
                    .expect_err("closed PTY discard_pending must fail");
                println!("CLOSED_PTY_DISCARD_ERR={}", err.kind());
            }
            "poll_event" => {
                let err = host
                    .poll_event(Duration::from_millis(50))
                    .expect_err("closed PTY poll_event must fail");
                println!("CLOSED_PTY_POLL_ERR={}", err.kind());
            }
            "prompt_input" => {
                let err = prompt_input(&mut host, TypedInput::asking("Name?"))
                    .expect_err("closed PTY prompt_input must fail");
                assert!(matches!(err, NoAnswer::Unreadable(_)), "got {err:?}");
                println!("CLOSED_PTY_PROMPT_ERR=Unreadable");
            }
            other => return Err(format!("unknown closed-pty mode {other}").into()),
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import os, pty, subprocess, sys

mode = sys.argv[1]
exe = sys.argv[2]
master, slave = pty.openpty()
env = os.environ.copy()
env["SURCO_INTERACT_CLOSED_PTY_CHILD"] = "1"
env["SURCO_INTERACT_CLOSED_PTY_MODE"] = mode
env["TERM"] = "xterm-256color"

# Close master before child runs discard_pending / poll_event / prompt_input.
os.close(master)
proc = subprocess.Popen(
    [exe, "--exact", "live_pty_crossterm_host_closed_pty_exits_without_spinning", "--nocapture"],
    stdin=slave,
    stdout=subprocess.PIPE,
    stderr=slave,
    env=env,
    close_fds=True,
)
os.close(slave)
out, _ = proc.communicate(timeout=5.0)
sys.stdout.buffer.write(out)
sys.exit(proc.returncode)
"#;

    for (mode, marker) in [
        ("discard_pending", "CLOSED_PTY_DISCARD_ERR="),
        ("poll_event", "CLOSED_PTY_POLL_ERR="),
        ("prompt_input", "CLOSED_PTY_PROMPT_ERR=Unreadable"),
    ] {
        let out = Command::new("python3")
            .args(["-c", script, mode])
            .arg(&exe)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "closed-pty probe ({mode}) failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
            out.status
        );
        assert!(
            stdout.contains(marker),
            "missing marker {marker:?} for {mode}: stdout={stdout:?}, stderr={stderr:?}"
        );
    }

    Ok(())
}

#[cfg(unix)]
#[test]
fn live_pty_crossterm_host_mid_poll_closed_pty_exits_without_spinning()
-> Result<(), Box<dyn std::error::Error>> {
    use std::process::{Command, Stdio};
    use surco_cli::interact::TerminalGuard;

    const SENTINEL: &str = "SURCO_INTERACT_MID_POLL_CLOSED_PTY_CHILD";
    const MODE_VAR: &str = "SURCO_INTERACT_MID_POLL_CLOSED_PTY_MODE";

    if std::env::var_os(SENTINEL).is_some() {
        let mode = std::env::var(MODE_VAR)?;
        let mut host = surco_cli::interact::CrosstermHost::detect();
        match mode.as_str() {
            "poll_event" => {
                let mut guard = TerminalGuard::raw(&mut host)?;
                guard.host_mut().write_bytes(b"MID_POLL_READY\r\n")?;
                guard.host_mut().flush()?;
                let err = guard
                    .host_mut()
                    .poll_event(Duration::from_secs(5))
                    .expect_err("mid-poll closed PTY must return Err");
                drop(guard);
                println!("MID_POLL_ERR={}", err.kind());
            }
            "prompt_card" => {
                let card = CardPrompt::new("Proceed?", [CardAction::new("ok", "ok")]);
                let err = prompt_card(&mut host, card)
                    .expect_err("mid-poll closed PTY prompt_card must fail");
                assert!(matches!(err, NoAnswer::Unreadable(_)), "got {err:?}");
                println!("MID_POLL_CARD_ERR=Unreadable");
            }
            other => return Err(format!("unknown mid-poll mode {other}").into()),
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, struct, subprocess, sys, termios, time

mode = sys.argv[1]
exe = sys.argv[2]
marker = sys.argv[3].encode("ascii")
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
env = os.environ.copy()
env["SURCO_INTERACT_MID_POLL_CLOSED_PTY_CHILD"] = "1"
env["SURCO_INTERACT_MID_POLL_CLOSED_PTY_MODE"] = mode
env["TERM"] = "xterm-256color"

proc = subprocess.Popen(
    [exe, "--exact", "live_pty_crossterm_host_mid_poll_closed_pty_exits_without_spinning", "--nocapture"],
    stdin=slave,
    stdout=subprocess.PIPE,
    stderr=slave,
    env=env,
    close_fds=True,
)
os.close(slave)
os.set_blocking(master, False)

buf = bytearray()
deadline = time.monotonic() + 5.0
saw_marker = False
while time.monotonic() < deadline:
    r, _, _ = select.select([master], [], [], 0.02)
    if r:
        while True:
            try:
                chunk = os.read(master, 4096)
            except (BlockingIOError, OSError):
                chunk = b""
            if not chunk:
                break
            buf.extend(chunk)
        if marker in buf:
            saw_marker = True
            break

if not saw_marker:
    os.close(master)
    proc.kill()
    sys.stderr.write(f"did not observe marker {marker!r}; buf={bytes(buf)!r}\n")
    sys.exit(98)

# Wait 50ms so child is actively blocked mid-poll, then close master_fd.
time.sleep(0.05)
t0 = time.monotonic()
os.close(master)
out, _ = proc.communicate(timeout=1.0)
elapsed = time.monotonic() - t0
sys.stdout.buffer.write(out)
sys.stdout.write(f"ELAPSED={elapsed:.3f}\n")
sys.exit(proc.returncode)
"#;

    for (mode, wait_marker, out_marker) in [
        ("poll_event", "MID_POLL_READY", "MID_POLL_ERR="),
        ("prompt_card", SYNC_END, "MID_POLL_CARD_ERR=Unreadable"),
    ] {
        let out = Command::new("python3")
            .args(["-c", script, mode])
            .arg(&exe)
            .arg(wait_marker)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "mid-poll closed-pty ({mode}) failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
            out.status
        );
        assert!(
            stdout.contains(out_marker),
            "missing {out_marker:?} for {mode}: stdout={stdout:?}, stderr={stderr:?}"
        );
    }

    Ok(())
}

#[cfg(unix)]
#[test]
fn live_pty_crossterm_host_rdonly_stdin_closed_with_live_stderr_exits_without_spinning()
-> Result<(), Box<dyn std::error::Error>> {
    use std::process::{Command, Stdio};
    use surco_cli::interact::TerminalGuard;

    const SENTINEL: &str = "SURCO_INTERACT_RDONLY_STDIN_PTY_CHILD";
    const MODE_VAR: &str = "SURCO_INTERACT_RDONLY_STDIN_PTY_MODE";

    if std::env::var_os(SENTINEL).is_some() {
        let mode = std::env::var(MODE_VAR)?;
        let mut host = surco_cli::interact::CrosstermHost::detect();
        assert!(
            host.is_attended(),
            "split PTY stdin+stderr must be attended"
        );
        match mode.as_str() {
            "poll_event" => {
                let mut guard = TerminalGuard::raw(&mut host)?;
                guard.host_mut().write_bytes(b"RDONLY_POLL_READY\r\n")?;
                guard.host_mut().flush()?;
                let err = guard
                    .host_mut()
                    .poll_event(Duration::from_secs(5))
                    .expect_err("closed O_RDONLY stdin PTY must return Err");
                drop(guard);
                println!("RDONLY_POLL_ERR={}", err.kind());
            }
            "poll_loop" => {
                let mut guard = TerminalGuard::raw(&mut host)?;
                guard.host_mut().write_bytes(b"RDONLY_LOOP_READY\r\n")?;
                guard.host_mut().flush()?;
                let err = loop {
                    match guard.host_mut().poll_event(Duration::ZERO) {
                        Ok(None) => {}
                        Ok(Some(_)) => {}
                        Err(err) => break err,
                    }
                    match guard.host_mut().poll_event(Duration::from_millis(2)) {
                        Ok(None) | Ok(Some(_)) => {}
                        Err(err) => break err,
                    }
                };
                drop(guard);
                println!("RDONLY_LOOP_ERR={}", err.kind());
            }
            "prompt_card" => {
                let card = CardPrompt::new("Proceed?", [CardAction::new("ok", "ok")]);
                let err = prompt_card(&mut host, card)
                    .expect_err("closed O_RDONLY stdin PTY prompt_card must fail");
                assert!(matches!(err, NoAnswer::Unreadable(_)), "got {err:?}");
                println!("RDONLY_CARD_ERR=Unreadable");
            }
            other => return Err(format!("unknown rdonly mode {other}").into()),
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, struct, subprocess, sys, termios, time

mode = sys.argv[1]
exe = sys.argv[2]
marker = sys.argv[3].encode("ascii")
iterations = int(sys.argv[4])
out_marker = sys.argv[5].encode("ascii")

for i in range(iterations):
    m_in, s_in = pty.openpty()
    m_err, s_err = pty.openpty()
    fcntl.ioctl(s_err, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    s_in_ro = os.open(os.ttyname(s_in), os.O_RDONLY)
    os.close(s_in)

    env = os.environ.copy()
    env["SURCO_INTERACT_RDONLY_STDIN_PTY_CHILD"] = "1"
    env["SURCO_INTERACT_RDONLY_STDIN_PTY_MODE"] = mode
    env["TERM"] = "xterm-256color"

    proc = subprocess.Popen(
        [exe, "--exact", "live_pty_crossterm_host_rdonly_stdin_closed_with_live_stderr_exits_without_spinning", "--nocapture"],
        stdin=s_in_ro,
        stdout=subprocess.PIPE,
        stderr=s_err,
        env=env,
        close_fds=True,
    )
    os.close(s_in_ro)
    os.close(s_err)
    os.set_blocking(m_err, False)

    buf = bytearray()
    deadline = time.monotonic() + 5.0
    saw_marker = False
    while time.monotonic() < deadline:
        r, _, _ = select.select([m_err], [], [], 0.02)
        if r:
            while True:
                try:
                    chunk = os.read(m_err, 4096)
                except (BlockingIOError, OSError):
                    chunk = b""
                if not chunk:
                    break
                buf.extend(chunk)
            if marker in buf:
                saw_marker = True
                break

    if not saw_marker:
        os.close(m_in)
        os.close(m_err)
        proc.kill()
        proc.wait()
        sys.stderr.write(f"iter={i} did not observe marker {marker!r}; buf={bytes(buf)!r}\n")
        sys.exit(98)

    # Sweep jitter across poll/read TOCTOU boundaries and close ONLY stdin master while keeping stderr PTY open.
    if iterations > 1:
        time.sleep((i % 20) * 0.0005)
    else:
        time.sleep(0.05)
    t0 = time.monotonic()
    os.close(m_in)
    try:
        out, _ = proc.communicate(timeout=1.5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
        os.close(m_err)
        sys.stderr.write(f"iter={i} mode={mode} SPIN_TIMEOUT after 1.5s\n")
        sys.exit(99)
    elapsed = time.monotonic() - t0
    os.close(m_err)
    if proc.returncode != 0 or out_marker not in out:
        sys.stderr.write(f"iter={i} mode={mode} rc={proc.returncode} out={out!r}\n")
        sys.exit(proc.returncode or 1)
    if i == iterations - 1:
        sys.stdout.buffer.write(out)
        sys.stdout.write(f"ITERS={iterations} LAST_ELAPSED={elapsed:.3f}\n")
"#;

    for (mode, wait_marker, iterations, out_marker) in [
        ("poll_event", "RDONLY_POLL_READY", "1", "RDONLY_POLL_ERR="),
        ("poll_loop", "RDONLY_LOOP_READY", "20", "RDONLY_LOOP_ERR="),
        ("prompt_card", SYNC_END, "5", "RDONLY_CARD_ERR=Unreadable"),
    ] {
        let out = Command::new("python3")
            .args(["-c", script, mode])
            .arg(&exe)
            .arg(wait_marker)
            .arg(iterations)
            .arg(out_marker)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "rdonly stdin closed-pty ({mode} x{iterations}) failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
            out.status
        );
        assert!(
            stdout.contains(out_marker),
            "missing {out_marker:?} for {mode}: stdout={stdout:?}, stderr={stderr:?}"
        );
    }

    Ok(())
}
