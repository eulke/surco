#![cfg(feature = "interact")]

use surco_cli::interact::{
    CardAction, CardPrompt, ChoiceItem, ChoiceListPrompt, DecidingPrompt, DeskPrompt, DeskStop,
    DiffAction, DiffFix, DiffReviewer, EscapeAction, LiveRegion, MockHost, MultiSelectPrompt,
    NoAnswer, RoundPrompt, RoundStep, SurveyItem, SurveyPrompt, TypedInput, ask_line, prompt_card,
    prompt_choice, prompt_deciding, prompt_diff_review, prompt_form, prompt_input,
    prompt_multi_select, prompt_round, prompt_survey,
};
use surco_core::components::{Noted, Prose, WordChoice};
use surco_core::{
    Doc, Glyphs, Ground, Layer, Line, Look, Mark, Motion, Paint, Stroke, Theme, Width,
};
use surco_test::{DriverError, TestDriver};

fn truecolor_host(cols: usize, rows: usize, ground: Ground, glyphs: Glyphs) -> MockHost {
    let look = Look {
        glyphs,
        paint: Paint::Color {
            layer: Layer::Truecolor(ground),
            links: false,
        },
        width: Width::row(cols, None),
        motion: Motion::Still,
    };
    let theme = match ground {
        Ground::Dark => Theme::dark(),
        Ground::Light => Theme::light(),
    };
    MockHost::new(cols, rows).with_look(look).with_theme(theme)
}

#[test]
fn interact_diff_reviewer_step_by_step_and_batch_review() {
    let fix1 = DiffFix::new("replace unused import", "src/lib.rs", "use crate::core;\n")
        .line(12)
        .reason("dead import")
        .existing("use crate::old;\n")
        .start_line(12)
        .verified("tree-sitter-rust: 0 errors")
        .safe(true)
        .progress(1, 2)
        .header("kndo fix");
    let fix2 = DiffFix::new("drop dead helper", "src/util.rs", "")
        .line(40)
        .existing("fn old() {}\n")
        .start_line(40)
        .safe(true)
        .progress(2, 2)
        .header("kndo fix");

    // Step-by-step live inspection in dark truecolor Unicode.
    let host_dark = truecolor_host(100, 24, Ground::Dark, Glyphs::Unicode);
    let mut driver =
        TestDriver::interact_with_host(DiffReviewer::new(fix1.clone()), host_dark).unwrap();
    let frame = driver.current_frame_screen().unwrap();
    assert!(frame.holds("needs you"), "{}", frame.contents);
    assert!(frame.holds("▎"), "{}", frame.contents);
    assert!(frame.holds("--> src/lib.rs:12"), "{}", frame.contents);
    assert!(frame.holds("✓ syntax verified"), "{}", frame.contents);
    assert!(frame.holds("[-old-]"), "{}", frame.contents);
    assert!(frame.holds("▸"), "{}", frame.contents);

    // Check dark ground RGB on card cells.
    let card_cell = driver.vt().cell(2, 0).expect("card edge cell");
    assert_ne!(card_cell.fgcolor(), vt100::Color::Default);

    // Move pointer with Down and '3', then apply via 'y'.
    assert!(driver.press(Stroke::Down).unwrap());
    assert!(driver.press(Stroke::Insert('3')).unwrap());
    assert!(!driver.press(Stroke::Insert('y')).unwrap());
    assert!(driver.is_finished());
    assert_eq!(
        driver.into_outcome().unwrap().unwrap().action,
        DiffAction::Apply
    );

    // ASCII degradation & Light theme check.
    let host_ascii = truecolor_host(80, 24, Ground::Light, Glyphs::Ascii);
    let ascii_driver =
        TestDriver::interact_with_host(DiffReviewer::new(fix1.clone()), host_ascii).unwrap();
    ascii_driver.check_ascii().unwrap();
    ascii_driver.check_contains("--> src/lib.rs:12").unwrap();

    // Batch review via TestDriver::run_interact + VT100 frame replay.
    let mut batch_host = MockHost::new(100, 24);
    batch_host.push_strokes([Stroke::Insert('n'), Stroke::Insert('y')]);
    let run = TestDriver::run_interact(batch_host, |h| {
        prompt_diff_review(h, &[fix1.clone(), fix2.clone()])
    })
    .unwrap();
    let frames = run.frames().unwrap();
    assert!(frames.len() >= 2);
    assert!(frames[0].holds("src/lib.rs"));
    assert!(frames[1].holds("src/util.rs"));
    let final_screen = run.final_screen().unwrap();
    assert!(
        !final_screen.holds("needs you"),
        "erase should clear prompt"
    );
    assert!(
        run.scrollback()
            .iter()
            .any(|s| s.contains("skipped src/lib.rs"))
    );
    assert!(
        run.scrollback()
            .iter()
            .any(|s| s.contains("applied src/util.rs"))
    );
    let decisions = run.into_result().unwrap();
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[0].1.action, DiffAction::Skip);
    assert_eq!(decisions[1].1.action, DiffAction::Apply);

    // 'a' applies all remaining safe fixes in one decision.
    let mut apply_all_host = MockHost::new(100, 24);
    apply_all_host.push_stroke(Stroke::Insert('a'));
    let all_run = TestDriver::run_interact(apply_all_host, |h| {
        prompt_diff_review(h, &[fix1.clone(), fix2.clone()])
    })
    .unwrap();
    assert!(
        all_run
            .scrollback()
            .iter()
            .any(|s| s.contains("remaining safe fixes"))
    );
    assert_eq!(
        all_run.into_result().unwrap()[0].1.action,
        DiffAction::ApplyAllSafe
    );

    // 'q' quits batch review early.
    let mut quit_host = MockHost::new(100, 24);
    quit_host.push_stroke(Stroke::Insert('q'));
    let quit_run =
        TestDriver::run_interact(quit_host, |h| prompt_diff_review(h, &[fix1, fix2])).unwrap();
    assert!(
        quit_run
            .scrollback()
            .iter()
            .any(|s| s.contains("stopped interactive review"))
    );
    assert_eq!(
        quit_run.into_result().unwrap()[0].1.action,
        DiffAction::Quit
    );
}

#[test]
fn interact_choice_list_filter_paste_guard_decline_and_interrupt() {
    let items = vec![
        ChoiceItem::new("alpha", 1).said("first option"),
        ChoiceItem::new("beta", 2).said("second option"),
        ChoiceItem::new("gamma", 3).said("third option"),
    ];
    let mut driver = TestDriver::interact(ChoiceListPrompt::new(items.clone()), 80, 24).unwrap();
    driver.check_contains("alpha").unwrap();

    // ChoiceListPrompt::typing() == false, so paste is ignored.
    assert!(driver.paste("beta").unwrap());
    assert_eq!(driver.prompt().filter(), None);

    // Typing filters live; Backspace clears; Enter selects.
    assert!(driver.type_text("gam").unwrap());
    driver.check_contains("gamma").unwrap();
    assert!(!driver.current_frame_screen().unwrap().holds("alpha"));
    assert!(driver.press(Stroke::Backspace).unwrap());
    assert!(driver.press(Stroke::Backspace).unwrap());
    assert!(driver.press(Stroke::Backspace).unwrap());
    driver.check_contains("alpha").unwrap();

    assert!(driver.press(Stroke::Down).unwrap());
    assert!(!driver.press(Stroke::Enter).unwrap());
    assert_eq!(driver.into_outcome().unwrap().unwrap(), 2);

    // Esc -> Declined.
    let mut esc_driver =
        TestDriver::interact(ChoiceListPrompt::new(items.clone()), 80, 24).unwrap();
    assert!(!esc_driver.press(Stroke::Decline).unwrap());
    assert!(matches!(
        esc_driver.into_outcome().unwrap(),
        Err(NoAnswer::Declined)
    ));

    // Ctrl-C -> Interrupted.
    let mut int_driver =
        TestDriver::interact(ChoiceListPrompt::new(items.clone()), 80, 24).unwrap();
    assert!(!int_driver.press(Stroke::Interrupt).unwrap());
    assert!(matches!(
        int_driver.into_outcome().unwrap(),
        Err(NoAnswer::Interrupted)
    ));

    // Scripted prompt_choice emits Noted scrollback.
    let mut host = MockHost::new(80, 24);
    host.push_strokes([Stroke::Down, Stroke::Enter]);
    let run =
        TestDriver::run_interact(host, |h| prompt_choice(h, ChoiceListPrompt::new(items))).unwrap();
    assert_eq!(*run.result.as_ref().unwrap(), 2);
    assert!(run.scrollback().iter().any(|s| s.contains("beta")));
}

#[test]
fn interact_multi_select_toggles_bounds_and_refusal() {
    let items = vec![
        ChoiceItem::new("one", "1"),
        ChoiceItem::new("two", "2"),
        ChoiceItem::new("three", "3"),
    ];
    let prompt = MultiSelectPrompt::new(items.clone())
        .min_selected(1)
        .max_selected(1)
        .escape(EscapeAction::Cancel);
    let mut driver = TestDriver::interact(prompt, 80, 24).unwrap();

    // Enter with 0 selected triggers min_selected refusal in VT100.
    assert!(driver.press(Stroke::Enter).unwrap());
    driver.check_contains("select at least 1 item(s)").unwrap();

    // Toggle item 1 on, then try item 2 -> max_selected refusal.
    assert!(driver.press(Stroke::Insert(' ')).unwrap());
    assert!(driver.press(Stroke::Down).unwrap());
    assert!(driver.press(Stroke::Insert(' ')).unwrap());
    driver.check_contains("select at most 1").unwrap();

    // Confirm returns ["1"].
    assert!(!driver.press(Stroke::Enter).unwrap());
    assert_eq!(driver.into_outcome().unwrap().unwrap(), vec!["1"]);

    // Scripted ASCII run.
    let mut host = MockHost::new(80, 24).with_look(Look {
        glyphs: Glyphs::Ascii,
        paint: Paint::Plain,
        width: Width::row(80, None),
        motion: Motion::Still,
    });
    host.push_strokes([Stroke::Insert(' '), Stroke::Enter]);
    let run = TestDriver::run_interact(host, |h| {
        prompt_multi_select(h, MultiSelectPrompt::new(items))
    })
    .unwrap();
    for frame in run.frames().unwrap() {
        assert!(frame.is_ascii());
    }
    assert!(run.scrollback().iter().any(|s| s.contains("selected one")));
}

#[test]
fn interact_typed_input_cursor_paste_validation_and_ask_line() {
    let prompt = TypedInput::asking("Project name")
        .placeholder("my-app")
        .hint("lowercase only")
        .default_kept("default-proj")
        .validator(|val| {
            if val.contains('!') {
                Err("exclamation not allowed".to_string())
            } else {
                Ok(())
            }
        });

    let mut driver = TestDriver::interact(prompt, 80, 24).unwrap();
    let initial = driver.current_frame_screen().unwrap();
    assert!(!initial.cursor_hidden);
    let c0 = initial.cursor;

    assert!(driver.type_text("ab!").unwrap());
    let c_after = driver.current_frame_screen().unwrap().cursor;
    assert_eq!(c_after.0, c0.0);
    assert_eq!(c_after.1, c0.1 + 3);

    // Enter hits validator refusal and keeps cursor active.
    assert!(driver.press(Stroke::Enter).unwrap());
    driver.check_contains("exclamation not allowed").unwrap();
    assert!(!driver.current_frame_screen().unwrap().cursor_hidden);

    // Backspace removes '!', paste folds newlines, Enter submits.
    assert!(driver.press(Stroke::Backspace).unwrap());
    assert!(driver.paste("c\nd").unwrap());
    assert!(!driver.press(Stroke::Enter).unwrap());
    let typed = driver.into_outcome().unwrap().unwrap();
    assert_eq!(typed.value, "abc d");
    assert!(typed.folded);

    // prompt_input emits folded caution notice to scrollback.
    let mut p_host = MockHost::new(80, 24);
    p_host.push_event(surco_cli::interact::HostEvent::Paste("x\ny".to_string()));
    p_host.push_stroke(Stroke::Enter);
    let p_run =
        TestDriver::run_interact(p_host, |h| prompt_input(h, TypedInput::asking("Title"))).unwrap();
    assert!(p_run.result.as_ref().unwrap().folded);
    assert!(
        p_run
            .scrollback()
            .iter()
            .any(|s| s.contains("line breaks were folded"))
    );

    // ask_line fallback on Decline and None on Interrupt.
    let mut decl_host = MockHost::new(80, 24);
    decl_host.push_stroke(Stroke::Decline);
    assert_eq!(
        ask_line(&mut decl_host, Line::new().plain("User"), Some("fallback")),
        Some("fallback".to_string())
    );

    let mut int_host = MockHost::new(80, 24);
    int_host.push_stroke(Stroke::Interrupt);
    assert_eq!(
        ask_line(&mut int_host, Line::new().plain("User"), Some("fallback")),
        None
    );
}

#[test]
fn interact_form_navigation_validation_and_typeahead() {
    use surco_cli::interact::FormField;

    let form = surco_cli::interact::FormPrompt::new([
        FormField::typed("name", "Name").validator(|s| {
            if s.trim().is_empty() {
                Err("name required".to_string())
            } else {
                Ok(())
            }
        }),
        FormField::listed(
            "mode",
            "Mode",
            [
                ChoiceItem::new("fast", "fast".to_string()),
                ChoiceItem::new("safe", "safe".to_string()),
            ],
        ),
        FormField::words("color", "Color", ["auto".to_string(), "never".to_string()]),
    ])
    .asked(Line::new().plain("Configure project"));

    let mut driver = TestDriver::interact(form, 80, 24).unwrap();
    assert!(!driver.current_frame_screen().unwrap().cursor_hidden);

    // Tab to Listed field (cursor hides), pick "safe".
    assert!(driver.press(Stroke::Tab).unwrap());
    assert!(driver.current_frame_screen().unwrap().cursor_hidden);
    assert!(driver.press(Stroke::Down).unwrap());

    // Tab to Words field, pick "never".
    assert!(driver.press(Stroke::Tab).unwrap());
    assert!(driver.press(Stroke::Right).unwrap());

    // Enter while name is empty jumps focus back to field 0 and shows refusal.
    assert!(driver.press(Stroke::Enter).unwrap());
    assert_eq!(driver.prompt().focus(), 0);
    driver.check_contains("name required").unwrap();
    assert!(!driver.current_frame_screen().unwrap().cursor_hidden);

    // Type name and submit.
    assert!(driver.type_text("kndo").unwrap());
    assert!(!driver.press(Stroke::Enter).unwrap());
    let answers = driver.into_outcome().unwrap().unwrap();
    assert_eq!(answers.value_of("name"), Some("kndo"));
    assert_eq!(answers.value_of("mode"), Some("safe"));
    assert_eq!(answers.value_of("color"), Some("never"));

    // Scripted prompt_form emits Noted.
    let mut host = MockHost::new(80, 24);
    host.push_strokes([Stroke::Insert('a'), Stroke::Enter]);
    let run = TestDriver::run_interact(host, |h| {
        prompt_form(
            h,
            surco_cli::interact::FormPrompt::new([FormField::typed("x", "X")]),
        )
    })
    .unwrap();
    assert!(
        run.scrollback()
            .iter()
            .any(|s| s.contains("confirmed 1 field(s)"))
    );
}

#[test]
fn interact_survey_inline_edit_and_word_choice() {
    let items = vec![
        SurveyItem::found("Detected", "lang", Mark::Done, "Language", "Rust"),
        SurveyItem::editable("Config", "target", Mark::Caution, "Target", "old", "target")
            .hint("enter value"),
        SurveyItem::words(
            "Config",
            "mode",
            Mark::Done,
            "Mode",
            WordChoice::new(["strict".to_string(), "relaxed".to_string()]),
        ),
    ];

    let mut driver =
        TestDriver::interact(SurveyPrompt::new(items.clone()).pointing_at(1), 80, 24).unwrap();
    // Open inline TypedInPlace on editable row, type, Esc cancels edit without leaving survey.
    assert!(driver.press(Stroke::Enter).unwrap());
    assert!(driver.type_text("_tmp").unwrap());
    assert!(driver.press(Stroke::Decline).unwrap());
    driver.check_contains("old").unwrap();

    // Open again, backspace 'old', type 'new', Enter commits inline edit.
    assert!(driver.press(Stroke::Enter).unwrap());
    assert!(
        driver
            .press_all([Stroke::Backspace, Stroke::Backspace, Stroke::Backspace])
            .unwrap()
    );
    assert!(driver.type_text("new\n").unwrap());
    driver.check_contains("new").unwrap();

    // Move to WordChoice row, toggle Right, move to confirm footer, Enter finishes.
    assert!(driver.press(Stroke::Down).unwrap());
    assert!(driver.press(Stroke::Right).unwrap());
    assert!(driver.press(Stroke::Down).unwrap());
    assert!(!driver.press(Stroke::Enter).unwrap());
    let answers = driver.into_outcome().unwrap().unwrap();
    assert_eq!(answers.get("target"), Some("new"));
    assert_eq!(answers.get("mode"), Some("relaxed"));

    let mut host = MockHost::new(80, 24);
    host.push_stroke(Stroke::Enter);
    let run =
        TestDriver::run_interact(host, |h| prompt_survey(h, SurveyPrompt::new(items))).unwrap();
    assert!(
        run.scrollback()
            .iter()
            .any(|s| s.contains("confirmed 3 item(s)"))
    );
}

#[test]
fn interact_card_shortcuts_saying_note_and_escape_recovery() {
    let prompt = CardPrompt::new(
        "Proceed with release?",
        [
            CardAction::new("approve", "approved").shortcut('a'),
            CardAction::new("adjust", "adjusted")
                .shortcut('e')
                .asks("what should change?"),
        ],
    )
    .allow_note(true)
    .edge("1 of 1");

    let mut driver = TestDriver::interact(prompt.clone(), 80, 24).unwrap();
    // Shortcut 'e' opens asks box; Enter on empty is refused; Esc returns to choices.
    assert!(driver.press(Stroke::Insert('e')).unwrap());
    assert!(driver.press(Stroke::Enter).unwrap());
    driver.check_contains("please enter a note").unwrap();
    assert!(driver.press(Stroke::Decline).unwrap());
    driver.check_contains("Proceed with release?").unwrap();

    // Jump to item 1, press 'n' for optional note, type note and submit.
    assert!(driver.press(Stroke::Insert('1')).unwrap());
    assert!(driver.press(Stroke::Insert('n')).unwrap());
    assert!(!driver.type_text("looks good\n").unwrap());
    let out = driver.into_outcome().unwrap().unwrap();
    assert_eq!(out.value, "approved");
    assert_eq!(out.words.as_deref(), Some("looks good"));

    let mut host = MockHost::new(80, 24);
    host.push_stroke(Stroke::Insert('a'));
    let run = TestDriver::run_interact(host, |h| prompt_card(h, prompt)).unwrap();
    assert!(run.scrollback().iter().any(|s| s.contains("approve")));
}

#[test]
fn interact_round_back_navigation_validation_and_said_whole() {
    let steps = vec![
        RoundStep::text("repo", "Repository name"),
        RoundStep::choice(
            "license",
            "License",
            [
                ChoiceItem::new("Apache-2.0", Some("Apache-2.0".to_string())),
                ChoiceItem::new("skip", None),
            ],
        ),
        RoundStep::boolean("ci", "Enable CI?"),
    ];
    let build_round = || {
        RoundPrompt::new("Setup", steps.clone())
            .validator(|id, val| {
                if id == "repo" && val.is_none_or(str::is_empty) {
                    vec!["repo cannot be empty".to_string()]
                } else {
                    Vec::new()
                }
            })
            .edge("3 steps")
    };

    let mut driver = TestDriver::interact(build_round(), 80, 24).unwrap();
    // Empty repo rejected.
    assert!(driver.press(Stroke::Enter).unwrap());
    driver.check_contains("repo cannot be empty").unwrap();

    // Enter repo, advance to license, go back via BackTab, update repo, finish.
    assert!(driver.type_text("surco\n").unwrap());
    assert_eq!(driver.prompt().current_step(), 1);
    assert!(driver.press(Stroke::BackTab).unwrap());
    assert_eq!(driver.prompt().current_step(), 0);
    assert!(driver.type_text("-cli\n").unwrap());

    // Step 1: pick None ("skip").
    assert!(driver.press(Stroke::Down).unwrap());
    assert!(driver.press(Stroke::Enter).unwrap());
    // Step 2: boolean "yes".
    assert!(!driver.press(Stroke::Enter).unwrap());
    let settled = driver.into_outcome().unwrap().unwrap();
    assert_eq!(
        settled.answers.get("repo"),
        Some(&Some("surco-cli".to_string()))
    );
    assert_eq!(settled.answers.get("license"), Some(&None));
    assert_eq!(settled.answers.get("ci"), Some(&Some("yes".to_string())));

    // Scripted prompt_round emits said_whole + folded caution.
    let mut host = MockHost::new(80, 24);
    host.push_event(surco_cli::interact::HostEvent::Paste("a\nb".to_string()));
    host.push_strokes([Stroke::Enter, Stroke::Enter, Stroke::Enter]);
    let run = TestDriver::run_interact(host, |h| prompt_round(h, build_round())).unwrap();
    assert!(
        run.scrollback()
            .iter()
            .any(|s| s.contains("Repository name"))
    );
    assert!(
        run.scrollback()
            .iter()
            .any(|s| s.contains("line breaks were folded"))
    );
}

#[test]
fn interact_live_region_lifecycle_and_suspend_around_prompt() {
    let mut host = MockHost::new(80, 24);
    host.push_stroke(Stroke::Enter);

    let mut live = LiveRegion::new().bell_on_finish(true);
    live.set_title(&mut host, "running checks").unwrap();
    live.update(&mut host, &Doc::new().with(Prose::new("step 1: parsing")))
        .unwrap();
    assert!(live.is_active());

    live.write_above(&mut host, &[Line::new().plain("note: found 3 files")])
        .unwrap();
    live.suspend(&mut host).unwrap();
    assert!(live.is_suspended());

    let picked = prompt_choice(
        &mut host,
        ChoiceListPrompt::new([ChoiceItem::new("continue", 1)]),
    )
    .unwrap();
    assert_eq!(picked, 1);

    live.resume(&mut host).unwrap();
    assert!(!live.is_suspended());
    live.finish(
        &mut host,
        Some(&Noted::new(Mark::Done, "all checks passed")),
    )
    .unwrap();
    assert!(!live.is_active());

    let out = host.output_str();
    assert!(out.contains("running checks"));
    assert!(out.contains("\x07"), "expected BEL on finish");
    assert!(
        host.scrollback()
            .iter()
            .any(|s| s.contains("found 3 files"))
    );
    assert!(
        host.scrollback()
            .iter()
            .any(|s| s.contains("all checks passed"))
    );

    // Unattended host suppresses cursor escapes and title sequences.
    let mut unattended = MockHost::new(80, 24).with_attended(false);
    let mut u_live = LiveRegion::new();
    u_live.set_title(&mut unattended, "ignored").unwrap();
    u_live
        .update(&mut unattended, &Doc::new().with(Prose::new("hidden")))
        .unwrap();
    u_live
        .finish(&mut unattended, Some(&Noted::new(Mark::Done, "summary")))
        .unwrap();
    assert!(unattended.output().is_empty());
    assert!(
        unattended
            .scrollback()
            .iter()
            .any(|s| s.contains("summary"))
    );
}

#[test]
fn interact_deciding_alt_screen_narrow_fallback_and_resize() {
    let stop1 = DeskStop::new("1", "T001", Doc::new().with(Prose::new("stop one body")))
        .proof(Doc::new().with(Prose::new("proof doc")))
        .place("src/lib.rs:10");
    let desk = DeskPrompt::new(
        ["surco", "desk"],
        "Pick decision",
        [stop1],
        [CardAction::new("approve", "ok").shortcut('a')],
    );
    let deciding = DecidingPrompt::new(
        "Approve plan?",
        [CardAction::new("approve", "ok").shortcut('a')],
        Some(desk),
    );

    // Attended wide host: 'r' opens alt-screen desk, Esc returns to card, 'a' picks.
    let mut host = MockHost::new(80, 24);
    host.push_strokes([Stroke::Insert('r'), Stroke::Decline, Stroke::Insert('a')]);
    let run = TestDriver::run_interact(host, |h| prompt_deciding(h, deciding.clone())).unwrap();
    assert_eq!(run.host.enter_alt_count(), 1);
    assert_eq!(run.host.leave_alt_count(), 1);
    assert!(!run.host.alt_active());
    let frames = run.frames().unwrap();
    assert!(
        frames
            .iter()
            .any(|f| f.alternate_screen && f.holds("stop one body")),
        "expected alt-screen desk frame"
    );
    assert_eq!(run.into_result().unwrap().value, "ok");

    // Narrow <40x12 terminal stays on card and emits caution scrollback.
    let mut narrow_host = MockHost::new(38, 10);
    narrow_host.push_strokes([Stroke::Insert('r'), Stroke::Insert('a')]);
    let narrow_run =
        TestDriver::run_interact(narrow_host, |h| prompt_deciding(h, deciding)).unwrap();
    assert_eq!(narrow_run.host.enter_alt_count(), 0);
    assert!(
        narrow_run
            .scrollback()
            .iter()
            .any(|s| s.contains("terminal too small for desk"))
    );

    // Unattended host fails immediately with NotConnected.
    let mut unattended = MockHost::new(80, 24).with_attended(false);
    assert!(matches!(
        prompt_choice(
            &mut unattended,
            ChoiceListPrompt::new([ChoiceItem::new("x", 1)])
        ),
        Err(NoAnswer::Unreadable(_))
    ));

    // InteractDriver resize across 60x14, 80x24, 100x30, 120x40 + wrapping shrink
    // validating Place::climb and current_frame_screen() under vt100 0.18.1 non-reflow.
    let long_prompt = CardPrompt::new(
        "Review a very long prompt question that wraps when terminal columns shrink below forty cells",
        [CardAction::new("ok", 1), CardAction::new("cancel", 2)],
    );
    let mut driver = TestDriver::interact(long_prompt, 120, 40).unwrap();
    for (cols, rows) in [(100, 30), (80, 24), (60, 14), (30, 14)] {
        driver.resize(cols, rows).unwrap();
        assert_eq!(
            driver.place().size(),
            (usize::from(cols), usize::from(rows))
        );
        let frame = driver.current_frame_screen().unwrap();
        assert!(
            frame.holds("Review a very long"),
            "{cols}x{rows}: {}",
            frame.contents
        );
        assert!(driver.place().climb(usize::from(cols)) > 0);
    }
    assert!(matches!(
        driver.resize(0, 14),
        Err(DriverError::InvalidSize { cols: 0, rows: 14 })
    ));
}
