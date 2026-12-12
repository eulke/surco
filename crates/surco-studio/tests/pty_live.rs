//! Live pseudo-terminal end-to-end test driving the compiled `surco` binary
//! through `portable-pty` (zero external scripting runtimes).

use std::io::{Read, Write};
use std::num::NonZeroU16;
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
    let mut dsr_cursor = 0usize;
    let respond_dsr = |acc: &[u8], cursor: &mut usize, w: &mut Box<dyn Write + Send>| {
        // Windows ConPTY sends ESC[6n (DSR cursor-position request) on startup
        // and stalls child output until the terminal emulator replies ESC[1;1R.
        let slice = &acc[*cursor..];
        let mut i = 0;
        while i + 4 <= slice.len() {
            if &slice[i..i + 4] == b"\x1b[6n" {
                let _ = w.write_all(b"\x1b[1;1R");
                let _ = w.flush();
                i += 4;
            } else {
                i += 1;
            }
        }
        *cursor = acc.len().saturating_sub(3);
    };

    let wait_until = |needle: &str,
                      timeout: Duration,
                      acc: &mut Vec<u8>,
                      cursor: &mut usize,
                      w: &mut Box<dyn Write + Send>|
     -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            respond_dsr(acc, cursor, w);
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
    // sending any keystrokes.
    assert!(
        wait_until(
            "Surco Studio",
            Duration::from_secs(8),
            &mut captured,
            &mut dsr_cursor,
            &mut writer,
        ),
        "timed out waiting for initial Studio frame; captured: {:?}",
        String::from_utf8_lossy(&captured)
    );

    // Send Tab (next family), then '?' (open help overlay).
    writer.write_all(b"\t?").expect("write tab+help");
    writer.flush().expect("flush");
    assert!(
        wait_until(
            "Surco Studio Help",
            Duration::from_secs(8),
            &mut captured,
            &mut dsr_cursor,
            &mut writer,
        ),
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
            respond_dsr(&captured, &mut dsr_cursor, &mut writer);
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
    assert!(
        !text.contains("\x1b[?2026h\x1b[?2026h") && !text.contains("\x1b[?2026l\x1b[?2026l"),
        "FrameDiffer::diff() must be the single BSU/ESU owner (no duplicate synchronized markers)"
    );
}

#[test]
fn surco_binary_renders_cleanly_at_45_and_160_cols_without_width_clamping() {
    let bin = env!("CARGO_BIN_EXE_surco");
    for &(cols, rows) in &[(45u16, 24u16), (160u16, 36u16)] {
        let pty_system = NativePtySystem::default();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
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
        let mut vt = vt100::Parser::new(
            NonZeroU16::new(rows).expect("non-zero rows"),
            NonZeroU16::new(cols).expect("non-zero cols"),
            0,
        );
        let mut dsr_cursor = 0usize;
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut mounted = false;
        let mut max_row_len = 0usize;
        while Instant::now() < deadline {
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(50)) {
                captured.extend_from_slice(&chunk);
                vt.process(&chunk);
                let slice = &captured[dsr_cursor..];
                let mut i = 0;
                while i + 4 <= slice.len() {
                    if &slice[i..i + 4] == b"\x1b[6n" {
                        let _ = writer.write_all(b"\x1b[1;1R");
                        let _ = writer.flush();
                        i += 4;
                    } else {
                        i += 1;
                    }
                }
                dsr_cursor = captured.len().saturating_sub(3);
                let screen_text = vt.screen().contents();
                if screen_text.contains("Headline") && screen_text.contains("q quit") {
                    max_row_len = vt
                        .screen()
                        .rows(0, cols)
                        .map(|r| r.trim_end().chars().count())
                        .max()
                        .unwrap_or(0);
                    mounted = true;
                    break;
                }
            }
        }
        assert!(
            mounted,
            "surco did not render initial frame at {cols}x{rows} (max_row_len={max_row_len}); screen: {:?}",
            vt.screen().contents()
        );
        let rendered_rows: Vec<String> = vt.screen().rows(0, cols).collect();
        let pre_quit_bytes = captured.clone();

        // Send a burst of navigation keys (`jjjj`) followed by quit (`q`) to verify
        // burst coalescing and clean exit at both narrow (45) and wide (160) widths.
        writer.write_all(b"jjjj").expect("write burst keys");
        writer.flush().expect("flush burst");
        thread::sleep(Duration::from_millis(60));
        writer.write_all(b"q").expect("write quit");
        writer.flush().expect("flush quit");

        let exit_deadline = Instant::now() + Duration::from_secs(8);
        let status = loop {
            while let Ok(chunk) = rx.try_recv() {
                captured.extend_from_slice(&chunk);
                let slice = &captured[dsr_cursor..];
                let mut i = 0;
                while i + 4 <= slice.len() {
                    if &slice[i..i + 4] == b"\x1b[6n" {
                        let _ = writer.write_all(b"\x1b[1;1R");
                        let _ = writer.flush();
                        i += 4;
                    } else {
                        i += 1;
                    }
                }
                dsr_cursor = captured.len().saturating_sub(3);
            }
            if let Some(status) = child.try_wait().expect("poll child") {
                break status;
            }
            if Instant::now() >= exit_deadline {
                let _ = child.kill();
                panic!("surco did not exit cleanly at {cols}x{rows}");
            }
            thread::sleep(Duration::from_millis(25));
        };
        assert!(status.success(), "surco exited non-zero at {cols}x{rows}");

        drop(writer);
        drop(pair.master);
        let _ = reader_thread.join();
        while let Ok(chunk) = rx.try_recv() {
            captured.extend_from_slice(&chunk);
        }

        let text = String::from_utf8_lossy(&captured);
        assert!(
            !text.contains("\x1b[?2026h\x1b[?2026h") && !text.contains("\x1b[?2026l\x1b[?2026l"),
            "duplicate BSU/ESU markers detected at {cols}x{rows}"
        );

        if cols == 160 {
            assert!(
                max_row_len > 120 && max_row_len <= 160,
                "160-col PTY must paint past the old 120-col clamp (measured max_row_len={max_row_len}; rows={rendered_rows:?})"
            );
        } else {
            assert!(
                max_row_len > 0 && max_row_len <= usize::from(cols),
                "45-col PTY must render cleanly within 45 columns (measured max_row_len={max_row_len})"
            );
            // If 45 cols were clamped up to 60 cols, the 60-col horizontal rule on row 1
            // would wrap 15 rule glyphs onto row 2, pushing "Headline" out of row 2.
            assert!(
                rendered_rows
                    .get(2)
                    .is_some_and(|r| r.trim_start().starts_with("Headline")),
                "45-col PTY must not wrap a 60-col rule onto row 2 (rows={rendered_rows:?})"
            );
            // On Unix PTYs (which pass child escapes directly without ConPTY re-wrapping),
            // feeding the 45-col stream into a 60-col terminal verifies zero cells spill past col 45.
            #[cfg(unix)]
            {
                let mut wide_vt = vt100::Parser::new(
                    NonZeroU16::new(rows).expect("rows"),
                    NonZeroU16::new(60).expect("60 cols"),
                    0,
                );
                wide_vt.process(&pre_quit_bytes);
                let spill_max = wide_vt
                    .screen()
                    .rows(0, 60)
                    .map(|r| r.trim_end().chars().count())
                    .max()
                    .unwrap_or(0);
                assert!(
                    spill_max > 0 && spill_max <= usize::from(cols),
                    "45-col frame must not spill past 45 columns (measured spill_max={spill_max})"
                );
            }
            #[cfg(not(unix))]
            let _ = pre_quit_bytes;
        }
    }
}
