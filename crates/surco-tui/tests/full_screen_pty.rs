#![cfg(unix)]

use std::io::Write;
use std::num::NonZeroU16;
use std::process::{Command, Stdio};

use surco_cli::paint::{
    ALT_SCREEN_OFF, ALT_SCREEN_ON, ALT_SCROLL_OFF, ALT_SCROLL_ON, HIDE_CURSOR, PASTE_OFF, PASTE_ON,
    SHOW_CURSOR, SYNC_BEGIN, SYNC_END, TITLE_RESTORED, title_saved,
};
use surco_core::components::{Prose, Region, Screen};
use surco_core::{Doc, Look, Stroke};
use surco_tui::{Action, App, Exit, FullScreen, RunConfig, TerminalFailure, TuiEvent, run};

const CHILD_ENV: &str = "SURCO_TUI_PTY_CHILD";
const MODE_ENV: &str = "SURCO_TUI_PTY_MODE";

struct PtyTestApp;

impl App for PtyTestApp {
    type Event = ();

    fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
        match event {
            TuiEvent::Stroke(Stroke::Insert('q')) => Action::leave(),
            TuiEvent::Stroke(Stroke::Interrupt) => Action::interrupt(),
            _ => Action::keep(),
        }
    }

    fn view(&self, _look: &Look) -> Screen {
        Screen::new(Region::new(Doc::new().with(Prose::new("pty live view"))).titled(["live"]))
            .trail(["surco", "pty"])
            .title("surco pty title")
    }
}

fn run_pty_mode(
    test_fn: &str,
    mode: &str,
    input_after_marker: Option<(&str, &[u8])>,
) -> Result<(i32, String, String), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let marker_hex = input_after_marker
        .map(|(marker, _)| {
            marker
                .as_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        })
        .unwrap_or_default();
    let payload_hex = input_after_marker
        .map(|(_, bytes)| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
        .unwrap_or_default();

    let script = r#"
import fcntl, os, pty, select, signal, struct, subprocess, sys, termios, time

mode = sys.argv[1]
exe = sys.argv[2]
test_fn = sys.argv[3]
marker = bytes.fromhex(sys.argv[4]) if sys.argv[4] else b""
payload = bytes.fromhex(sys.argv[5]) if sys.argv[5] else b""

master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
env = os.environ.copy()
env["SURCO_TUI_PTY_CHILD"] = "1"
env["SURCO_TUI_PTY_MODE"] = mode
env["TERM"] = "xterm-256color"

def child_setup():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

proc = subprocess.Popen(
    [exe, "--exact", test_fn, "--nocapture"],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=env,
    preexec_fn=child_setup,
    close_fds=True,
)
# Hold the slave until the master is drained: on macOS the last close of the slave
# discards output the master has not read yet, and the child's exit would be that close.
os.set_blocking(master, False)

chunks = []
sent = False

def read_available():
    global sent
    got = False
    while True:
        try:
            data = os.read(master, 4096)
        except (BlockingIOError, OSError):
            break
        if not data:
            break
        chunks.append(data)
        got = True
    if marker and not sent and marker in b"".join(chunks):
        if payload:
            os.write(master, payload)
        sent = True
    return got

deadline = time.monotonic() + 15.0
while time.monotonic() < deadline:
    r, _, _ = select.select([master], [], [], 0.05)
    if r:
        read_available()
    pid, status = os.waitpid(proc.pid, os.WNOHANG | os.WUNTRACED)
    if pid != 0:
        if os.WIFSTOPPED(status):
            os.kill(proc.pid, signal.SIGCONT)
            continue
        if os.WIFEXITED(status):
            rc = os.WEXITSTATUS(status)
            break
        if os.WIFSIGNALED(status):
            rc = -os.WTERMSIG(status)
            break
else:
    proc.kill()
    os.close(master)
    sys.stderr.buffer.write(b"".join(chunks))
    sys.exit(99)

# Drain remaining output
for _ in range(5):
    r, _, _ = select.select([master], [], [], 0.02)
    if not r or not read_available():
        break

attrs = termios.tcgetattr(master)
lflag = attrs[3]
icanon = bool(lflag & termios.ICANON)
echo = bool(lflag & termios.ECHO)
os.close(master)
os.close(slave)

sys.stdout.write(f"TERMIOS:icanon={int(icanon)}:echo={int(echo)}\n")
sys.stderr.buffer.write(b"".join(chunks))
sys.exit(rc)
"#;

    let out = Command::new("python3")
        .args([
            "-c",
            script,
            mode,
            &exe.to_string_lossy(),
            test_fn,
            &marker_hex,
            &payload_hex,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;

    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let pty_stream = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((code, stdout, pty_stream))
}

fn assert_terminal_restored(pty_stream: &str, stdout_info: &str) {
    assert!(
        stdout_info.contains("TERMIOS:icanon=1:echo=1"),
        "termios not restored ({stdout_info:?})\n{pty_stream:?}"
    );
    let mut parser = vt100::Parser::new(
        NonZeroU16::new(24).unwrap_or(NonZeroU16::MIN),
        NonZeroU16::new(80).unwrap_or(NonZeroU16::MIN),
        0,
    );
    parser.process(pty_stream.as_bytes());
    let screen = parser.screen();
    assert!(!screen.alternate_screen(), "alt screen still active");
    assert!(!screen.hide_cursor(), "cursor still hidden");
    assert!(!screen.bracketed_paste(), "bracketed paste still active");
    assert!(pty_stream.contains(ALT_SCREEN_ON));
    assert!(pty_stream.contains(ALT_SCREEN_OFF));
    assert!(pty_stream.contains(PASTE_ON));
    assert!(pty_stream.contains(PASTE_OFF));
    assert!(pty_stream.contains(HIDE_CURSOR));
    assert!(pty_stream.contains(SHOW_CURSOR));
    let last_on = pty_stream.rfind(ALT_SCROLL_ON);
    let last_off = pty_stream.rfind(ALT_SCROLL_OFF);
    assert!(
        last_on.is_some() && last_off.is_some() && last_off > last_on,
        "alt scroll not restored after last on"
    );
}

#[test]
fn live_pty_fullscreen_drop_unwind_and_suspend_restore_terminal()
-> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os(CHILD_ENV).is_some() {
        let mode = std::env::var(MODE_ENV)?;
        match mode.as_str() {
            "drop" => {
                let held = FullScreen::held()?;
                let mut out = std::io::stdout();
                write!(out, "\rHELD_DROP")?;
                out.flush()?;
                drop(held);
            }
            "unwind" => {
                let caught = std::panic::catch_unwind(|| {
                    if let Ok(_held) = FullScreen::held() {
                        let mut out = std::io::stdout();
                        let _ = write!(out, "\rHELD_UNWIND");
                        let _ = out.flush();
                        std::panic::resume_unwind(Box::new("deliberate unwind"));
                    }
                });
                assert!(caught.is_err());
                let mut out = std::io::stdout();
                write!(out, "\rAFTER_UNWIND")?;
                out.flush()?;
            }
            "suspend" => {
                let mut held = FullScreen::held()?;
                let mut out = std::io::stdout();
                write!(out, "\rHELD_BEFORE_STOP")?;
                out.flush()?;
                held.suspend()?;
                write!(out, "\rHELD_AFTER_STOP")?;
                out.flush()?;
                drop(held);
            }
            other => return Err(format!("unknown mode {other}").into()),
        }
        return Ok(());
    }

    let fn_name = "live_pty_fullscreen_drop_unwind_and_suspend_restore_terminal";

    let (code, info, stream) = run_pty_mode(fn_name, "drop", None)?;
    assert_eq!(code, 0, "{stream}");
    assert!(stream.contains("HELD_DROP"));
    assert_terminal_restored(&stream, &info);

    let (code, info, stream) = run_pty_mode(fn_name, "unwind", None)?;
    assert_eq!(code, 0, "{stream}");
    assert!(stream.contains("HELD_UNWIND"));
    assert!(stream.contains("AFTER_UNWIND"));
    assert_terminal_restored(&stream, &info);

    let (code, info, stream) = run_pty_mode(fn_name, "suspend", None)?;
    assert_eq!(code, 0, "{stream}");
    let before = stream.find("HELD_BEFORE_STOP").ok_or("before stop")?;
    let after = stream.find("HELD_AFTER_STOP").ok_or("after stop")?;
    let between = &stream[before..after];
    assert!(between.contains(ALT_SCROLL_OFF));
    assert!(between.contains(ALT_SCREEN_OFF));
    assert!(between.rfind(ALT_SCROLL_ON) > between.rfind(ALT_SCREEN_OFF));
    assert_terminal_restored(&stream, &info);

    Ok(())
}

#[test]
fn live_pty_run_renders_sync_frame_and_handles_quit_interrupt_and_suspend()
-> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os(CHILD_ENV).is_some() {
        let mode = std::env::var(MODE_ENV)?;
        let mut app = PtyTestApp;
        let exit = run(&mut app, RunConfig::default())?;
        match (mode.as_str(), exit) {
            ("quit", Exit::Left) | ("interrupt", Exit::Interrupted) => {}
            (m, e) => return Err(format!("unexpected exit {e:?} for mode {m}").into()),
        }
        return Ok(());
    }

    let fn_name = "live_pty_run_renders_sync_frame_and_handles_quit_interrupt_and_suspend";

    let (code, info, stream) = run_pty_mode(fn_name, "quit", Some((SYNC_END, b"q")))?;
    assert_eq!(code, 0, "{stream}");
    assert!(stream.contains(SYNC_BEGIN));
    assert!(stream.contains(SYNC_END));
    assert!(stream.contains("pty"));
    assert!(stream.contains("view"));
    assert!(stream.contains(&title_saved("surco pty title")));
    assert!(stream.contains(TITLE_RESTORED));
    assert_terminal_restored(&stream, &info);

    let (code, info, stream) = run_pty_mode(fn_name, "interrupt", Some((SYNC_END, b"\x03")))?;
    assert_eq!(code, 0, "{stream}");
    assert_terminal_restored(&stream, &info);

    // Ctrl-Z suspend followed by 'q' exit
    let (code, info, stream) = run_pty_mode(fn_name, "quit", Some((SYNC_END, b"\x1aq")))?;
    assert_eq!(code, 0, "{stream}");
    assert_terminal_restored(&stream, &info);

    Ok(())
}

#[test]
fn live_pty_run_with_stop_returns_asked_to_end_and_restores()
-> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os(CHILD_ENV).is_some() {
        let mut app = PtyTestApp;
        let mut polls = 0usize;
        let exit = surco_tui::run_with_stop(&mut app, RunConfig::default(), || {
            polls += 1;
            (polls >= 2).then_some("stopped")
        })?;
        assert_eq!(exit, Exit::AskedToEnd("stopped"));
        return Ok(());
    }

    let fn_name = "live_pty_run_with_stop_returns_asked_to_end_and_restores";
    let (code, info, stream) = run_pty_mode(fn_name, "stop", None)?;
    assert_eq!(code, 0, "{stream}");
    assert!(stream.contains(SYNC_BEGIN));
    assert_terminal_restored(&stream, &info);
    Ok(())
}

#[test]
fn live_pty_run_mid_session_closed_pty_exits_cleanly_without_spinning()
-> Result<(), Box<dyn std::error::Error>> {
    const RESULT_ENV: &str = "SURCO_TUI_PTY_RESULT_FILE";

    if std::env::var_os(CHILD_ENV).is_some() {
        let result_path = std::env::var(RESULT_ENV)?;
        let mut app = PtyTestApp;
        let err = run(&mut app, RunConfig::default())
            .expect_err("mid-session closed PTY must return TerminalFailure::Lost");
        assert!(
            matches!(err, TerminalFailure::Lost(_)),
            "expected TerminalFailure::Lost, got {err:?}"
        );
        std::fs::write(result_path, "LOST")?;
        return Ok(());
    }

    let tmp = tempfile::NamedTempFile::new()?;
    let result_path = tmp.path().to_path_buf();
    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, signal, struct, subprocess, sys, termios, time

exe = sys.argv[1]
result_path = sys.argv[2]
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
env = os.environ.copy()
env["SURCO_TUI_PTY_CHILD"] = "1"
env["SURCO_TUI_PTY_MODE"] = "mid_session_close"
env["SURCO_TUI_PTY_RESULT_FILE"] = result_path
env["TERM"] = "xterm-256color"

def child_setup():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
    # Closing the master sends SIGHUP to the child, the session leader. At its default
    # it ends the child before the library reads the lost terminal, so ignore it, as a
    # host does that runs under nohup or handles SIGHUP itself.
    signal.signal(signal.SIGHUP, signal.SIG_IGN)

proc = subprocess.Popen(
    [exe, "--exact", "live_pty_run_mid_session_closed_pty_exits_cleanly_without_spinning", "--nocapture"],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=env,
    preexec_fn=child_setup,
    close_fds=True,
)
os.close(slave)
os.set_blocking(master, False)

buf = bytearray()
deadline = time.monotonic() + 5.0
saw_frame = False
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
        if b"\x1b[?2026l" in buf:
            saw_frame = True
            break

if not saw_frame:
    os.close(master)
    proc.kill()
    sys.stderr.write(f"did not observe first sync frame; buf={bytes(buf)!r}\n")
    sys.exit(98)

# Wait 50ms so held_sync is blocked inside poll, then close master_fd.
time.sleep(0.05)
t0 = time.monotonic()
os.close(master)
rc = proc.wait(timeout=2.0)
elapsed = time.monotonic() - t0
sys.stdout.write(f"RC={rc}:ELAPSED={elapsed:.3f}\n")
"#;

    let out = Command::new("python3")
        .args(["-c", script])
        .arg(&exe)
        .arg(&result_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "mid-session closed-pty TUI harness failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
        out.status
    );
    let result = std::fs::read_to_string(&result_path)?;
    assert_eq!(
        result, "LOST",
        "child must return TerminalFailure::Lost cleanly (stdout={stdout:?}, stderr={stderr:?})"
    );
    Ok(())
}

#[test]
fn live_pty_run_repeated_resizes_never_drop_quit_or_spin() -> Result<(), Box<dyn std::error::Error>>
{
    if std::env::var_os(CHILD_ENV).is_some() {
        let mut app = PtyTestApp;
        let exit = run(&mut app, RunConfig::default())?;
        assert_eq!(exit, Exit::Left);
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, struct, subprocess, sys, termios, time

exe = sys.argv[1]
iterations = int(sys.argv[2])

for idx in range(iterations):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 14, 40, 0, 0))
    env = os.environ.copy()
    env["SURCO_TUI_PTY_CHILD"] = "1"
    env["SURCO_TUI_PTY_MODE"] = "resize_stress"
    env["TERM"] = "xterm-256color"

    def child_setup():
        os.setsid()
        fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

    proc = subprocess.Popen(
        [exe, "--exact", "live_pty_run_repeated_resizes_never_drop_quit_or_spin", "--nocapture"],
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env=env,
        preexec_fn=child_setup,
        close_fds=True,
    )
    os.close(slave)
    os.set_blocking(master, False)

    buf = bytearray()
    def drain():
        while True:
            try:
                chunk = os.read(master, 65536)
            except (BlockingIOError, OSError):
                break
            if not chunk:
                break
            buf.extend(chunk)

    t0 = time.monotonic()
    while time.monotonic() - t0 < 5.0:
        r, _, _ = select.select([master], [], [], 0.02)
        if r:
            drain()
        if b"\x1b[?2026l" in buf:
            break
    else:
        proc.kill()
        proc.wait()
        os.close(master)
        sys.stderr.write(f"iter {idx}: missing initial frame\n")
        sys.exit(97)

    start = len(buf)
    fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
    if idx % 2 == 0:
        # Half the iterations send 'q' immediately alongside TIOCSWINSZ (t2_a7_05 race).
        os.write(master, b"q")
    else:
        # Half wait for the 140x40 re-render first, then send 'q'.
        t1 = time.monotonic()
        while time.monotonic() - t1 < 5.0:
            r, _, _ = select.select([master], [], [], 0.02)
            if r:
                drain()
            if b"\x1b[?2026l" in buf[start:]:
                break
        os.write(master, b"q")

    t2 = time.monotonic()
    rc = None
    while time.monotonic() - t2 < 3.0:
        r, _, _ = select.select([master], [], [], 0.02)
        if r:
            drain()
        rc = proc.poll()
        if rc is not None:
            break

    if rc is None:
        proc.kill()
        proc.wait()
        os.close(master)
        sys.stderr.write(f"iter {idx}: timed out waiting for exit after resize+'q'\n")
        sys.exit(98)

    if rc != 0:
        os.close(master)
        sys.stderr.write(f"iter {idx}: unexpected rc={rc}\n")
        sys.exit(99)

    attrs = termios.tcgetattr(master)
    lflag = attrs[3]
    os.close(master)
    if not ((lflag & termios.ICANON) and (lflag & termios.ECHO)):
        sys.stderr.write(f"iter {idx}: termios not restored\n")
        sys.exit(100)

sys.stdout.write(f"RESIZE_OK:{iterations}\n")
"#;

    let out = Command::new("python3")
        .args(["-c", script])
        .arg(&exe)
        .arg("24")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "repeated resize PTY stress failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
        out.status
    );
    assert!(stdout.contains("RESIZE_OK:24"), "{stdout:?}");
    Ok(())
}

#[cfg(feature = "async")]
#[test]
fn live_pty_run_async_handles_channel_event_and_asked_to_end()
-> Result<(), Box<dyn std::error::Error>> {
    struct AsyncApp {
        seen: Vec<&'static str>,
    }

    impl App for AsyncApp {
        type Event = &'static str;

        fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
            if let TuiEvent::App(msg) = event {
                self.seen.push(msg);
            }
            Action::keep()
        }

        fn view(&self, _look: &Look) -> Screen {
            Screen::new(Region::new(Doc::new().with(Prose::new("async live view"))))
                .trail(["surco", "async"])
        }
    }

    if std::env::var_os(CHILD_ENV).is_some() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut app = AsyncApp { seen: Vec::new() };
        let exit = rt.block_on(async {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let _ = tx.send("hello-async");
            surco_tui::run_async(&mut app, RunConfig::default(), rx, async {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                42u32
            })
            .await
        })?;
        assert_eq!(exit, Exit::AskedToEnd(42));
        assert_eq!(app.seen, ["hello-async"]);
        return Ok(());
    }

    let fn_name = "live_pty_run_async_handles_channel_event_and_asked_to_end";
    let (code, info, stream) = run_pty_mode(fn_name, "async", None)?;
    assert_eq!(code, 0, "{stream}");
    assert!(stream.contains(SYNC_BEGIN));
    assert_terminal_restored(&stream, &info);
    Ok(())
}

#[cfg(feature = "async")]
#[test]
fn live_pty_run_async_mid_session_closed_pty_exits_cleanly_without_spinning()
-> Result<(), Box<dyn std::error::Error>> {
    const RESULT_ENV: &str = "SURCO_TUI_ASYNC_PTY_RESULT_FILE";

    if std::env::var_os(CHILD_ENV).is_some() {
        let result_path = std::env::var(RESULT_ENV)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut app = PtyTestApp;
        let err = rt
            .block_on(async {
                let (_tx, rx) = tokio::sync::mpsc::unbounded_channel();
                surco_tui::run_async(
                    &mut app,
                    RunConfig::default(),
                    rx,
                    std::future::pending::<()>(),
                )
                .await
            })
            .expect_err("mid-session closed PTY run_async must return TerminalFailure::Lost");
        assert!(
            matches!(err, TerminalFailure::Lost(_)),
            "expected TerminalFailure::Lost, got {err:?}"
        );
        std::fs::write(result_path, "LOST_ASYNC")?;
        return Ok(());
    }

    let tmp = tempfile::NamedTempFile::new()?;
    let result_path = tmp.path().to_path_buf();
    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, signal, struct, subprocess, sys, termios, time

exe = sys.argv[1]
result_path = sys.argv[2]
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
env = os.environ.copy()
env["SURCO_TUI_PTY_CHILD"] = "1"
env["SURCO_TUI_ASYNC_PTY_RESULT_FILE"] = result_path
env["TERM"] = "xterm-256color"

def child_setup():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)
    # Closing the master sends SIGHUP to the child, the session leader. At its default
    # it ends the child before the library reads the lost terminal, so ignore it, as a
    # host does that runs under nohup or handles SIGHUP itself.
    signal.signal(signal.SIGHUP, signal.SIG_IGN)

proc = subprocess.Popen(
    [exe, "--exact", "live_pty_run_async_mid_session_closed_pty_exits_cleanly_without_spinning", "--nocapture"],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=env,
    preexec_fn=child_setup,
    close_fds=True,
)
os.close(slave)
os.set_blocking(master, False)

buf = bytearray()
deadline = time.monotonic() + 5.0
saw_frame = False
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
        if b"\x1b[?2026l" in buf:
            saw_frame = True
            break

if not saw_frame:
    os.close(master)
    proc.kill()
    sys.stderr.write(f"did not observe first sync frame; buf={bytes(buf)!r}\n")
    sys.exit(98)

time.sleep(0.05)
t0 = time.monotonic()
os.close(master)
rc = proc.wait(timeout=2.0)
elapsed = time.monotonic() - t0
sys.stdout.write(f"RC={rc}:ELAPSED={elapsed:.3f}\n")
"#;

    let out = Command::new("python3")
        .args(["-c", script])
        .arg(&exe)
        .arg(&result_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "mid-session closed-pty run_async failed: status={:?}, stdout={stdout:?}, stderr={stderr:?}",
        out.status
    );
    let result = std::fs::read_to_string(&result_path)?;
    assert_eq!(
        result, "LOST_ASYNC",
        "child must return TerminalFailure::Lost cleanly (stdout={stdout:?}, stderr={stderr:?})"
    );
    Ok(())
}

#[test]
fn live_pty_run_osc_st_then_q_bel_and_split_utf8_across_30ms_deliver_all_keys()
-> Result<(), Box<dyn std::error::Error>> {
    const CHARS_ENV: &str = "SURCO_TUI_PTY_CHARS_FILE";

    struct CharCaptureApp {
        chars: Vec<char>,
    }

    impl App for CharCaptureApp {
        type Event = ();

        fn update(&mut self, event: TuiEvent<Self::Event>) -> Action {
            match event {
                TuiEvent::Stroke(Stroke::Insert('q')) => Action::leave(),
                TuiEvent::Stroke(Stroke::Insert(ch)) => {
                    self.chars.push(ch);
                    Action::keep()
                }
                _ => Action::keep(),
            }
        }

        fn view(&self, _look: &Look) -> Screen {
            Screen::new(Region::new(Doc::new().with(Prose::new("pty edge view"))).titled(["edge"]))
        }
    }

    if std::env::var_os(CHILD_ENV).is_some() {
        let mode = std::env::var(MODE_ENV)?;
        let mut app = CharCaptureApp { chars: Vec::new() };
        let exit = run(&mut app, RunConfig::default())?;
        assert_eq!(exit, Exit::Left);
        if mode == "split_utf8" {
            let path = std::env::var(CHARS_ENV)?;
            let recorded: String = app.chars.into_iter().collect();
            std::fs::write(path, recorded)?;
        }
        return Ok(());
    }

    let fn_name = "live_pty_run_osc_st_then_q_bel_and_split_utf8_across_30ms_deliver_all_keys";

    // Gap 3: ST-terminated OSC followed immediately by `q\x07` must exit cleanly without swallowing `q`.
    let (code, info, stream) = run_pty_mode(
        fn_name,
        "osc_st_q_bel",
        Some((SYNC_END, b"\x1b]11;rgb:1515/1313/1a1a\x1b\\q\x07")),
    )?;
    assert_eq!(code, 0, "{stream}");
    assert_terminal_restored(&stream, &info);

    // Gap 6b: 3-byte UTF-8 `'€'` split across a 30ms gap (> ESC_GRACE 20ms) before `'q'`.
    let tmp = tempfile::NamedTempFile::new()?;
    let chars_path = tmp.path().to_path_buf();
    let exe = std::env::current_exe()?;
    let script = r#"
import fcntl, os, pty, select, struct, subprocess, sys, termios, time

exe = sys.argv[1]
chars_path = sys.argv[2]
master, slave = pty.openpty()
fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
env = os.environ.copy()
env["SURCO_TUI_PTY_CHILD"] = "1"
env["SURCO_TUI_PTY_MODE"] = "split_utf8"
env["SURCO_TUI_PTY_CHARS_FILE"] = chars_path
env["TERM"] = "xterm-256color"

def child_setup():
    os.setsid()
    fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

proc = subprocess.Popen(
    [exe, "--exact", "live_pty_run_osc_st_then_q_bel_and_split_utf8_across_30ms_deliver_all_keys", "--nocapture"],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=env,
    preexec_fn=child_setup,
    close_fds=True,
)
os.close(slave)
os.set_blocking(master, False)

buf = bytearray()
deadline = time.monotonic() + 5.0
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
        if b"\x1b[?2026l" in buf:
            break

os.write(master, b"\xe2\x82")
time.sleep(0.03)
os.write(master, b"\xacq")

t0 = time.monotonic()
rc = None
while time.monotonic() - t0 < 3.0:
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
    rc = proc.poll()
    if rc is not None:
        break

if rc is None:
    proc.kill()
    proc.wait()
    os.close(master)
    sys.stderr.write(f"timed out waiting for exit after split_utf8; buf={bytes(buf)!r}\n")
    sys.exit(99)

os.close(master)
sys.exit(rc)
"#;

    let out = Command::new("python3")
        .args(["-c", script])
        .arg(&exe)
        .arg(&chars_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    assert!(out.status.success(), "{out:?}");
    assert_eq!(std::fs::read_to_string(&chars_path)?, "€");

    Ok(())
}
