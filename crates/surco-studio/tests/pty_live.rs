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
    let drain_for = |dur: Duration, acc: &mut Vec<u8>| {
        let deadline = Instant::now() + dur;
        while let Some(rem) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(rem) {
                Ok(chunk) => acc.extend_from_slice(&chunk),
                Err(_) => break,
            }
        }
    };

    // Wait for initial frame before any input.
    drain_for(Duration::from_millis(250), &mut captured);

    // Send Tab (next family), '?' (open help), Esc (close help), 'q' (quit).
    writer.write_all(b"\t?").expect("write tab+help");
    writer.flush().expect("flush");
    drain_for(Duration::from_millis(150), &mut captured);

    writer.write_all(b"\x1b").expect("write esc");
    writer.flush().expect("flush");
    drain_for(Duration::from_millis(150), &mut captured);

    writer.write_all(b"q").expect("write q");
    writer.flush().expect("flush");

    let status = child.wait().expect("wait child");
    assert!(status.success(), "surco exited non-zero: {status:?}");

    drop(writer);
    drop(pair.master);
    drain_for(Duration::from_millis(200), &mut captured);
    let _ = reader_thread.join();

    let text = String::from_utf8_lossy(&captured);
    assert!(
        text.contains("\x1b[?1049h") && text.contains("\x1b[?1049l"),
        "expected alternate screen enter and clean restore"
    );
    assert!(
        text.contains("Surco Studio Help"),
        "expected help overlay to render in real PTY"
    );
}
