//! Live pseudo-terminal end-to-end test driving the compiled `surco` binary
//! through `portable-pty` (zero external scripting runtimes).

use std::io::{Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, NativePtySystem, PtySize, PtySystem};

#[test]
fn surco_binary_runs_in_real_pty_handles_keys_and_exits_cleanly() {
    let bin = env!("CARGO_BIN_EXE_surco");
    let pty_system = NativePtySystem::default();
    let pair = pty_system
        .openpty(PtySize {
            rows: 30,
            cols: 120,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("open pty");

    let mut cmd = CommandBuilder::new(bin);
    cmd.env("TERM", "xterm-256color");
    cmd.env("SURCO_LOOK", "16");
    cmd.env("SURCO_MOTION", "off");
    let mut child = pair.slave.spawn_command(cmd).expect("spawn surco");
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().expect("clone reader");
    let mut writer = pair.master.take_writer().expect("take writer");

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let reader_thread = thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let mut captured = Vec::new();
    let wait_until = |needle: &str, timeout: Duration, acc: &mut Vec<u8>| -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if String::from_utf8_lossy(acc).contains(needle) {
                return true;
            }
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            match rx.recv_timeout(rem) {
                Ok(chunk) => acc.extend_from_slice(&chunk),
                Err(_) => return String::from_utf8_lossy(acc).contains(needle),
            }
        }
    };

    // Wait until the initial Studio frame is visible on the PTY master before
    // sending any keystrokes (ConPTY translates ?1049h internally on Windows,
    // so synchronizing on rendered content works identically on every OS).
    assert!(
        wait_until("Surco Studio", Duration::from_secs(8), &mut captured),
        "timed out waiting for initial Studio frame; captured: {:?}",
        String::from_utf8_lossy(&captured)
    );

    // Send Tab (next family), then '?' (open help overlay).
    writer.write_all(b"\t?").expect("write tab+help");
    writer.flush().expect("flush");
    assert!(
        wait_until("Surco Studio Help", Duration::from_secs(8), &mut captured),
        "timed out waiting for help overlay; captured: {:?}",
        String::from_utf8_lossy(&captured)
    );

    // Send Esc (close help), pause past the 20ms lone-ESC grace window, then 'q' (quit).
    writer.write_all(b"\x1b").expect("write esc");
    writer.flush().expect("flush");
    thread::sleep(Duration::from_millis(120));

    writer.write_all(b"q").expect("write q");
    writer.flush().expect("flush");

    let exit_deadline = Instant::now() + Duration::from_secs(8);
    let status = loop {
        while let Ok(chunk) = rx.try_recv() {
            captured.extend_from_slice(&chunk);
        }
        if let Some(status) = child.try_wait().expect("poll child") {
            break status;
        }
        if Instant::now() >= exit_deadline {
            let _ = child.kill();
            panic!(
                "timed out waiting for surco to exit cleanly; captured: {:?}",
                String::from_utf8_lossy(&captured)
            );
        }
        thread::sleep(Duration::from_millis(25));
    };
    assert!(status.success(), "surco exited non-zero: {status:?}");

    drop(writer);
    drop(pair.master);
    let drain_deadline = Instant::now() + Duration::from_millis(300);
    while let Some(rem) = drain_deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(rem) {
            Ok(chunk) => captured.extend_from_slice(&chunk),
            Err(_) => break,
        }
    }
    let _ = reader_thread.join();

    let text = String::from_utf8_lossy(&captured);
    #[cfg(unix)]
    assert!(
        text.contains("\x1b[?1049h") && text.contains("\x1b[?1049l"),
        "expected alternate screen enter and clean restore"
    );
    assert!(
        text.contains("Surco Studio Help"),
        "expected help overlay to render in real PTY"
    );
}
