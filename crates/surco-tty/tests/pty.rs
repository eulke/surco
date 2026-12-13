//! Live pseudo-terminal and pipe tests using `portable-pty` (zero external
//! scripting runtimes).

#[cfg(unix)]
#[test]
fn unix_reader_has_zero_idle_wakeups_and_decodes_keys_mouse_focus_paste_esc_and_eof() {
    use std::io::Write;
    use std::sync::mpsc;
    use std::time::Duration;

    use rustix::pipe::pipe;
    use surco_tty::{
        KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseKind, Reader, TtyEvent,
    };

    let (read_fd, write_fd) = pipe().expect("pipe");
    let mut writer = std::fs::File::from(write_fd);
    let (tx, rx) = mpsc::channel();
    let reader = Reader::spawn_from_fd(read_fd, (80, 24), move |ev| {
        let _ = tx.send(ev);
    })
    .expect("spawn reader");

    // Idle for 150 ms: blocked in poll(2) with zero timer wakeups.
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(reader.wakeup_count(), 0, "idle Unix reader must not wake");

    // Send UTF-8, arrows, SGR mouse, focus events, bracketed paste, and a lone ESC.
    writer
        .write_all(b"x\x1b[A\x1b[I\x1b[<0;10;4M\x1b[O\x1b[200~hello\nworld\x1b[201~\x1b")
        .expect("write input");
    writer.flush().expect("flush");

    let e1 = rx.recv_timeout(Duration::from_secs(1)).expect("x");
    let e2 = rx.recv_timeout(Duration::from_secs(1)).expect("up");
    let e3 = rx.recv_timeout(Duration::from_secs(1)).expect("focus in");
    let e4 = rx.recv_timeout(Duration::from_secs(1)).expect("mouse");
    let e5 = rx.recv_timeout(Duration::from_secs(1)).expect("focus out");
    let e6 = rx.recv_timeout(Duration::from_secs(1)).expect("paste");
    let e7 = rx.recv_timeout(Duration::from_secs(1)).expect("esc");

    assert_eq!(e1, TtyEvent::Key(KeyEvent::plain(KeyCode::Char('x'))));
    assert_eq!(e2, TtyEvent::Key(KeyEvent::plain(KeyCode::Up)));
    assert_eq!(e3, TtyEvent::FocusGained);
    assert_eq!(
        e4,
        TtyEvent::Mouse(MouseEvent {
            kind: MouseKind::Down,
            button: Some(MouseButton::Left),
            col: 9,
            row: 3,
            modifiers: KeyModifiers::NONE,
        })
    );
    assert_eq!(e5, TtyEvent::FocusLost);
    assert_eq!(e6, TtyEvent::Paste("hello\nworld".to_string()));
    assert_eq!(e7, TtyEvent::Key(KeyEvent::plain(KeyCode::Esc)));

    // Closing the write end delivers TtyEvent::Closed and terminates cleanly.
    drop(writer);
    let closed = rx.recv_timeout(Duration::from_secs(1)).expect("closed");
    assert_eq!(closed, TtyEvent::Closed);
    reader.shutdown();
}

#[test]
fn portable_pty_opens_and_closes_cleanly_across_platforms() {
    use portable_pty::{NativePtySystem, PtySize, PtySystem};

    let pty_system = NativePtySystem::default();
    let pair = pty_system
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("open pty");
    pair.master
        .resize(PtySize {
            rows: 30,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("resize pty");
    drop(pair.master);
    drop(pair.slave);
}
