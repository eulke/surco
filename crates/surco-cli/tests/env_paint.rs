use std::collections::BTreeMap;
use std::path::Path;

use surco_cli::paint::{
    self, ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, BELL, CLEAR_DOWN,
    HIDE_CURSOR, HOME, HYPERLINKS_VAR, LOOK_VAR, PASTE_OFF, PASTE_ON, SHOW_CURSOR, SYNC_BEGIN,
    SYNC_END, TITLE_RESTORED, right, title_saved, up,
};
use surco_cli::{
    ColorPolicy, ColorWhen, EnvNames, Glyphs, Ground, Layer, Links, LookChoice, Motion, Paint,
    PaintExt, TerminalEnv, Theme, Tone, ground_of, look_of, strip_sgr,
};
use surco_core::{Fill, Line};

fn lookup_from<'a>(map: &'a BTreeMap<&'a str, &'a str>) -> impl FnMut(&str) -> Option<String> + 'a {
    move |key| map.get(key).map(|value| (*value).to_string())
}

#[test]
fn env_names_default_to_surco_and_can_be_customized() {
    assert_eq!(EnvNames::SURCO, EnvNames::default());
    assert_eq!(LOOK_VAR, "SURCO_LOOK");
    assert_eq!(HYPERLINKS_VAR, "SURCO_HYPERLINKS");
    assert_eq!(EnvNames::SURCO.glyphs, "SURCO_GLYPHS");
    assert_eq!(EnvNames::SURCO.motion, "SURCO_MOTION");

    let custom = EnvNames::new("APP_LOOK", "APP_HYPERLINKS", "APP_GLYPHS", "APP_MOTION");
    let mut vars = BTreeMap::new();
    vars.insert("APP_LOOK", "24");
    vars.insert("APP_HYPERLINKS", "1");
    vars.insert("APP_GLYPHS", "ascii");
    vars.insert("APP_MOTION", "off");
    vars.insert("COLORFGBG", "0;15");
    vars.insert("COLUMNS", "96");
    // Ensure SURCO_* is ignored when custom EnvNames are bound.
    vars.insert("SURCO_LOOK", "plain");
    vars.insert("SURCO_GLYPHS", "unicode");
    vars.insert("SURCO_MOTION", "on");

    let env = TerminalEnv::from_lookup(lookup_from(&vars), &custom, true, false);
    assert_eq!(env.glyphs(), Glyphs::Ascii);
    assert_eq!(env.motion(), Motion::Still);
    assert_eq!(env.columns(), Some(96));
    assert!(!env.is_dumb());
    assert!(env.is_stdout_tty());
    assert!(!env.is_stderr_tty());

    let look = env.look(true, Some(80), ColorWhen::Auto);
    assert_eq!(look.glyphs, Glyphs::Ascii);
    assert_eq!(look.motion, Motion::Still);
    assert_eq!(look.width.cells(), 96);
    assert_eq!(
        look.paint,
        Paint::Color {
            layer: Layer::Truecolor(Ground::Light),
            links: true,
        }
    );

    let row_look = env.row_look(true, 72, ColorWhen::Auto);
    assert_eq!(row_look.width.cells(), 72);
}

#[test]
fn color_policy_precedence_handles_flags_and_env_overrides() {
    let mut vars = BTreeMap::new();
    vars.insert("COLORTERM", "truecolor");
    vars.insert("TERM_PROGRAM", "WezTerm");
    let policy = ColorPolicy::from_lookup(ColorWhen::Auto, &EnvNames::SURCO, lookup_from(&vars));
    assert_eq!(
        policy.paint(true),
        Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        }
    );
    assert_eq!(policy.paint(false), Paint::Plain);

    // NO_COLOR disables Auto, even when CLICOLOR_FORCE is set, but --color always overrides.
    vars.insert("NO_COLOR", "1");
    vars.insert("CLICOLOR_FORCE", "1");
    let no_color = ColorPolicy::from_lookup(ColorWhen::Auto, &EnvNames::SURCO, lookup_from(&vars));
    assert_eq!(no_color.paint(true), Paint::Plain);
    let forced_flag =
        ColorPolicy::from_lookup(ColorWhen::Always, &EnvNames::SURCO, lookup_from(&vars));
    assert!(matches!(forced_flag.paint(false), Paint::Color { .. }));
    let never_flag =
        ColorPolicy::from_lookup(ColorWhen::Never, &EnvNames::SURCO, lookup_from(&vars));
    assert_eq!(never_flag.paint(true), Paint::Plain);

    // SURCO_LOOK=plain disables Auto color.
    vars.remove("NO_COLOR");
    vars.remove("CLICOLOR_FORCE");
    vars.insert("SURCO_LOOK", "plain");
    let plain_look =
        ColorPolicy::from_lookup(ColorWhen::Auto, &EnvNames::SURCO, lookup_from(&vars));
    assert_eq!(plain_look.paint(true), Paint::Plain);

    // SURCO_LOOK=16 overrides COLORTERM=truecolor and SURCO_HYPERLINKS=0 suppresses links.
    vars.insert("SURCO_LOOK", "16");
    vars.insert("SURCO_HYPERLINKS", "0");
    let ansi16 = ColorPolicy::from_lookup(ColorWhen::Auto, &EnvNames::SURCO, lookup_from(&vars));
    assert_eq!(ansi16.links, Links::Refused);
    assert_eq!(ansi16.paint(true), Paint::ANSI16);

    // TERM=dumb disables Auto and selects ASCII glyphs unless overridden.
    let mut dumb_vars = BTreeMap::new();
    dumb_vars.insert("TERM", "dumb");
    dumb_vars.insert("LC_ALL", "en_US.UTF-8");
    let dumb_env = TerminalEnv::from_lookup(lookup_from(&dumb_vars), &EnvNames::SURCO, true, true);
    assert!(dumb_env.is_dumb());
    assert_eq!(dumb_env.glyphs(), Glyphs::Ascii);
    assert_eq!(
        dumb_env.color_policy(ColorWhen::Auto).paint(true),
        Paint::Plain
    );
    assert_eq!(dumb_env.glyph_env().term.as_deref(), Some("dumb"));
}

#[test]
fn look_of_ground_of_and_detect_are_well_formed() {
    assert_eq!(look_of(Some(" PLAIN ")), Some(LookChoice::Plain));
    assert_eq!(look_of(Some("16")), Some(LookChoice::Ansi16));
    assert_eq!(look_of(Some("24")), Some(LookChoice::Truecolor));
    assert_eq!(look_of(Some("other")), None);
    assert_eq!(look_of(None), None);

    assert_eq!(ground_of(None), Ground::Dark);
    assert_eq!(ground_of(Some("15;0")), Ground::Dark);
    assert_eq!(ground_of(Some("0;7")), Ground::Light);
    assert_eq!(ground_of(Some("0;15")), Ground::Light);
    assert_eq!(ground_of(Some("bad")), Ground::Dark);

    // Smoke-test live process detection without asserting environment-specific values.
    let _detected = TerminalEnv::detect();
    let _policy = ColorPolicy::from_env(ColorWhen::Auto);
    let _with = ColorPolicy::with_env_names(ColorWhen::Never, &EnvNames::SURCO);
    assert_eq!(_with.paint(true), Paint::Plain);
}

#[test]
fn paint_layers_fills_osc8_harmless_and_strip_sgr_behave_consistently() {
    let line = Line::new()
        .push(Tone::Done, "ok")
        .plain(" ")
        .path("src/lib.rs", Path::new("/repo/src/lib.rs"))
        .plain(" ")
        .push_filled(Tone::NeedsYou, Fill::Pill, " needs you ")
        .filled(Fill::Tint);

    let plain = Paint::Plain.line(&line);
    assert_eq!(plain, "ok src/lib.rs  needs you ");
    assert!(!plain.contains('\x1b'));

    let ansi = Paint::LINKED.line(&line);
    assert!(ansi.contains("\x1b[32mok\x1b[0m"));
    assert!(ansi.contains("\x1b]8;;file:///repo/src/lib.rs\x1b\\"));
    assert!(!ansi.contains("\x1b[K"));
    assert_eq!(strip_sgr(&ansi), plain);

    let dark = Paint::Color {
        layer: Layer::Truecolor(Ground::Dark),
        links: true,
    }
    .line(&line);
    assert!(dark.contains("\x1b[48;2;36;26;43m\x1b[K\x1b[0m"));
    assert_eq!(strip_sgr(&dark), plain);

    let light = Paint::Color {
        layer: Layer::Truecolor(Ground::Light),
        links: false,
    }
    .line(&line);
    assert!(!light.contains("\x1b]8;;"));
    assert!(light.contains("\x1b[K"));
    assert_eq!(strip_sgr(&light), plain);

    // Pill-only line does not emit erase-to-EOL.
    let pill_only = Line::new().push_filled(Tone::Done, Fill::Pill, " done ");
    let pill_dark = paint::line(
        Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: false,
        },
        &pill_only,
    );
    assert!(!pill_dark.contains("\x1b[K"));
    assert_eq!(strip_sgr(&pill_dark), " done ");

    // Theme override helper works.
    let custom_theme = Theme::light();
    let themed = Paint::Color {
        layer: Layer::Truecolor(Ground::Light),
        links: false,
    }
    .word_with_theme(&custom_theme, Tone::Failed, "err\x1b[31m!");
    assert_eq!(strip_sgr(&themed), "err [31m!");
    assert_eq!(paint::harmless("a\x07b\nc\td"), "a b\nc\td");
    assert_eq!(paint::word(Paint::Plain, Tone::Strong, "hi\x1b"), "hi ");
}

#[test]
fn control_sequences_match_terminal_standards() {
    assert_eq!(HIDE_CURSOR, "\x1b[?25l");
    assert_eq!(SHOW_CURSOR, "\x1b[?25h");
    assert_eq!(CLEAR_DOWN, "\x1b[J");
    assert_eq!(ALT_SCREEN_ON, "\x1b[?1049h");
    assert_eq!(ALT_SCREEN_OFF, "\x1b[?1049l");
    assert_eq!(ALT_SCROLL_ON, "\x1b[?1007s\x1b[?1007h");
    assert_eq!(ALT_SCROLL_OFF, "\x1b[?1007r");
    assert_eq!(HOME, "\x1b[H");
    assert_eq!(up(0), "");
    assert_eq!(up(4), "\x1b[4A");
    assert_eq!(right(0), "");
    assert_eq!(right(7), "\x1b[7C");
    assert_eq!(PASTE_ON, "\x1b[?2004h");
    assert_eq!(PASTE_OFF, "\x1b[?2004l");
    assert_eq!(SYNC_BEGIN, "\x1b[?2026h");
    assert_eq!(SYNC_END, "\x1b[?2026l");
    assert_eq!(BELL, "\x07");
    assert_eq!(TITLE_RESTORED, "\x1b[23;2t");
    assert_eq!(
        title_saved("kndo\n\t\x1b[2J"),
        "\x1b[22;2t\x1b]2;kndo   [2J\x1b\\"
    );
}

#[cfg(feature = "clap")]
#[test]
fn clap_styles_and_color_when_value_enum_work() {
    use clap::ValueEnum;
    assert_eq!(ColorWhen::from_str("auto", false), Ok(ColorWhen::Auto));
    assert_eq!(ColorWhen::from_str("always", false), Ok(ColorWhen::Always));
    assert_eq!(ColorWhen::from_str("never", false), Ok(ColorWhen::Never));

    let plain_styles = surco_cli::clap_styles(Paint::Plain);
    assert!(plain_styles.get_header().get_fg_color().is_none());

    let ansi_styles = surco_cli::clap_styles(Paint::ANSI16);
    assert!(ansi_styles.get_error().get_fg_color().is_some());

    let tc_styles = surco_cli::clap_styles(Paint::Color {
        layer: Layer::Truecolor(Ground::Dark),
        links: false,
    });
    assert!(tc_styles.get_literal().get_fg_color().is_some());
}

#[test]
fn osc8_rejects_control_bearing_targets_and_preserves_valid_links() {
    use surco_cli::{Look, Surface, Terminal, Width};
    use surco_core::Doc;

    let paints = [
        Paint::Color {
            layer: Layer::Ansi16,
            links: true,
        },
        Paint::Color {
            layer: Layer::Truecolor(Ground::Dark),
            links: true,
        },
    ];

    for bad in [
        "https://evil.com/\x1b\\PWNED\x1b[31m",
        "https://evil.com/\x07PWNED",
        "https://evil.com/\u{9c}PWNED",
        "https://evil.com/\nPWNED",
        "https://evil.com/\rPWNED",
        "https://evil.com/\tPWNED",
        "https://evil.com/\x7fPWNED",
    ] {
        let line = Line::new().link(Tone::Plain, bad, "click");
        let doc = Doc::new().with(vec![line.clone()]);
        for paint in paints {
            let painted_line = paint.line(&line);
            assert!(!painted_line.contains("\x1b]8;;"));
            assert!(!painted_line.contains("PWNED"));
            assert!(!painted_line.contains('\x07'));
            assert_eq!(strip_sgr(&painted_line), "click");

            let term = Terminal::on(Look {
                glyphs: Glyphs::Unicode,
                paint,
                width: Width::exact(80),
                motion: Motion::Still,
            });
            let drawn = term.draw(&doc);
            assert!(!drawn.contains("\x1b]8;;"));
            assert!(!drawn.contains("PWNED"));
            assert!(!drawn.contains('\x07'));
            assert_eq!(strip_sgr(&drawn), "click\n");
        }
    }

    let valid_url = Line::new().link(Tone::Plain, "https://example.com/ok", "docs");
    let painted_url = Paint::LINKED.line(&valid_url);
    assert!(painted_url.contains("\x1b]8;;https://example.com/ok\x1b\\"));
    assert_eq!(strip_sgr(&painted_url), "docs");

    let valid_path = Line::new().path("src/lib.rs", Path::new("/repo/src/lib.rs"));
    let painted_path = Paint::LINKED.line(&valid_path);
    assert!(painted_path.contains("\x1b]8;;file:///repo/src/lib.rs\x1b\\"));
}

#[test]
fn strip_sgr_preserves_text_after_bel_terminated_osc8() {
    let bel_only = "before \x1b]8;;https://example.com\x07link\x1b]8;;\x07 after";
    assert_eq!(strip_sgr(bel_only), "before link after");

    let bel_then_st = "a \x1b]8;;https://one.example\x07b\x1b]8;;\x1b\\ c";
    assert_eq!(strip_sgr(bel_then_st), "a b c");

    let st_then_bel = "a \x1b]8;;https://one.example\x1b\\b\x1b]8;;\x07 c";
    assert_eq!(strip_sgr(st_then_bel), "a b c");

    let title_bel_plus_sgr = "a \x1b]2;win\x07mid\x1b[31mred\x1b[0m";
    assert_eq!(strip_sgr(title_bel_plus_sgr), "a midred");
}

#[test]
fn osc8_links_reject_unsafe_schemes() {
    let theme = Theme::dark();
    let linked = Paint::Color {
        layer: Layer::Ansi16,
        links: true,
    };

    for unsafe_target in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(2)",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:msgbox(1)",
        "about:blank",
        "//evil.example/path",
        "https:///missing-host",
        "file://",
        "relative/path.html",
    ] {
        let line = Line::new().link(Tone::Plain, unsafe_target, "click");
        let rendered = paint::line_with_theme(&theme, linked, &line);
        assert!(
            !rendered.contains("\x1b]8;;"),
            "unexpected OSC 8 escape for {unsafe_target:?}: {rendered:?}"
        );
        assert!(
            !rendered
                .to_ascii_lowercase()
                .contains(&unsafe_target.to_ascii_lowercase()),
            "unsafe target leaked into output for {unsafe_target:?}: {rendered:?}"
        );
        assert_eq!(strip_sgr(&rendered), "click");
    }

    for safe_target in [
        "https://example.com/ok",
        "http://localhost:8080/path",
        "mailto:dev@example.com",
        "file:///repo/src/lib.rs",
    ] {
        let line = Line::new().link(Tone::Plain, safe_target, "open");
        let rendered = paint::line_with_theme(&theme, linked, &line);
        assert!(
            rendered.contains(&format!("\x1b]8;;{safe_target}\x1b\\")),
            "expected OSC 8 escape for {safe_target:?}: {rendered:?}"
        );
        assert_eq!(strip_sgr(&rendered), "open");
    }
}

#[cfg(unix)]
#[test]
fn live_pty_detect_and_detect_with_observe_real_tty() -> Result<(), Box<dyn std::error::Error>> {
    use std::process::{Command, Stdio};

    const SENTINEL: &str = "SURCO_PTY_PROBE_CHILD";
    const MODE_VAR: &str = "SURCO_PTY_PROBE_MODE";

    if std::env::var_os(SENTINEL).is_some() {
        let mode = std::env::var(MODE_VAR)?;
        let custom = EnvNames::new("APP_LOOK", "APP_HYPERLINKS", "APP_GLYPHS", "APP_MOTION");
        let env = TerminalEnv::detect();
        let custom_env = TerminalEnv::detect_with(&custom);
        match mode.as_str() {
            "both_tty" => {
                assert!(env.is_stdout_tty());
                assert!(env.is_stderr_tty());
                assert_eq!(env.glyphs(), Glyphs::Ascii);
                assert_eq!(env.motion(), Motion::Still);
                assert_eq!(env.columns(), Some(104));
                assert_eq!(
                    env.look(env.is_stdout_tty(), None, ColorWhen::Auto).paint,
                    Paint::Color {
                        layer: Layer::Truecolor(Ground::Light),
                        links: true,
                    }
                );
                assert_eq!(
                    ColorPolicy::from_env(ColorWhen::Auto).paint(env.is_stdout_tty()),
                    Paint::Color {
                        layer: Layer::Truecolor(Ground::Light),
                        links: true,
                    }
                );

                assert!(custom_env.is_stdout_tty());
                assert!(custom_env.is_stderr_tty());
                assert_eq!(custom_env.glyphs(), Glyphs::Unicode);
                assert_eq!(custom_env.motion(), Motion::Moves);
                assert_eq!(
                    custom_env
                        .look(custom_env.is_stdout_tty(), None, ColorWhen::Auto)
                        .paint,
                    Paint::ANSI16
                );
                assert_eq!(
                    ColorPolicy::from_env_with(ColorWhen::Auto, &custom).paint(true),
                    Paint::ANSI16
                );
                assert_eq!(
                    ColorPolicy::with_env_names(ColorWhen::Auto, &custom).paint(true),
                    Paint::ANSI16
                );
                println!("PTY_PROBE_OK both_tty");
            }
            "stdout_tty_stderr_pipe" => {
                assert!(env.is_stdout_tty());
                assert!(!env.is_stderr_tty());
                assert_eq!(
                    env.look(env.is_stdout_tty(), None, ColorWhen::Auto).paint,
                    Paint::Color {
                        layer: Layer::Truecolor(Ground::Light),
                        links: true,
                    }
                );
                assert_eq!(
                    env.look(env.is_stderr_tty(), None, ColorWhen::Auto).paint,
                    Paint::Plain
                );
                println!("PTY_PROBE_OK mixed_tty");
            }
            "both_pipe" => {
                assert!(!env.is_stdout_tty());
                assert!(!env.is_stderr_tty());
                assert_eq!(
                    env.look(env.is_stdout_tty(), None, ColorWhen::Auto).paint,
                    Paint::Plain
                );
                println!("PTY_PROBE_OK both_pipe");
            }
            other => return Err(format!("unexpected probe mode: {other}").into()),
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import os, pty, select, subprocess, sys

mode = sys.argv[1]
exe = sys.argv[2]
master, slave = pty.openpty()
env = os.environ.copy()
for k in ("NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE"):
    env.pop(k, None)
env.update({
    "SURCO_PTY_PROBE_CHILD": "1",
    "SURCO_PTY_PROBE_MODE": mode,
    "SURCO_LOOK": "24",
    "SURCO_HYPERLINKS": "1",
    "SURCO_GLYPHS": "ascii",
    "SURCO_MOTION": "off",
    "APP_LOOK": "16",
    "APP_HYPERLINKS": "0",
    "APP_GLYPHS": "unicode",
    "APP_MOTION": "on",
    "COLORTERM": "truecolor",
    "COLORFGBG": "0;15",
    "COLUMNS": "104",
    "TERM": "xterm-256color",
    "TERM_PROGRAM": "WezTerm",
})
stderr_target = slave if mode == "both_tty" else subprocess.PIPE
proc = subprocess.Popen(
    [exe, "--exact", "live_pty_detect_and_detect_with_observe_real_tty", "--nocapture"],
    stdin=slave,
    stdout=slave,
    stderr=stderr_target,
    env=env,
    close_fds=True,
    start_new_session=True,
)
# Keep `slave` open in the parent until the child exits and all buffered PTY
# output is drained from `master` (prevents macOS XNU early EOF on last slave close).
os.set_blocking(master, False)
chunks = []

def drain_master(timeout):
    while True:
        ready, _, _ = select.select([master], [], [], timeout)
        if not ready:
            break
        drained = False
        while True:
            try:
                data = os.read(master, 4096)
            except (BlockingIOError, OSError):
                data = None
            if not data:
                break
            chunks.append(data)
            drained = True
        if not drained:
            break

while proc.poll() is None:
    drain_master(0.05)

drain_master(0.05)
os.close(slave)
drain_master(0.01)
os.close(master)
_, err = proc.communicate(timeout=15)
out = b"".join(chunks).decode("utf-8", errors="replace")
if proc.returncode != 0:
    sys.stderr.write(out)
    if err:
        sys.stderr.buffer.write(err)
    sys.exit(proc.returncode)
sys.stdout.write(out)
"#;

    for (mode, marker) in [
        ("both_tty", "PTY_PROBE_OK both_tty"),
        ("stdout_tty_stderr_pipe", "PTY_PROBE_OK mixed_tty"),
    ] {
        let output = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(mode)
            .arg(&exe)
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "python3 PTY probe ({mode}) failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
            output.status
        );
        assert!(
            stdout.contains(marker),
            "missing marker {marker:?} in PTY stdout={stdout:?}"
        );
    }

    let piped = Command::new(&exe)
        .args([
            "--exact",
            "live_pty_detect_and_detect_with_observe_real_tty",
            "--nocapture",
        ])
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR")
        .env_remove("CLICOLOR_FORCE")
        .env(SENTINEL, "1")
        .env(MODE_VAR, "both_pipe")
        .env("SURCO_LOOK", "24")
        .env("COLORTERM", "truecolor")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    let piped_stdout = String::from_utf8_lossy(&piped.stdout);
    let piped_stderr = String::from_utf8_lossy(&piped.stderr);
    assert!(
        piped.status.success(),
        "piped probe failed: status={:?}, stdout={piped_stdout:?}, stderr={piped_stderr:?}",
        piped.status
    );
    assert!(
        piped_stdout.contains("PTY_PROBE_OK both_pipe"),
        "missing marker in piped stdout={piped_stdout:?}"
    );

    Ok(())
}
