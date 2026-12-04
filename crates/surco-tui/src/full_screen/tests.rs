use std::io::IsTerminal;

use surco_cli::paint::{TITLE_RESTORED, title_saved};

use super::{FullScreen, WindowTitle};

#[test]
fn window_title_dedups_and_restores_once() {
    let window = WindowTitle::default();
    let told = |title: Option<&str>| {
        let mut out = Vec::new();
        window.give(title, &mut out).expect("title written");
        String::from_utf8(out).expect("utf-8")
    };
    let given_back = || {
        let mut out = Vec::new();
        window.given_back(&mut out).expect("title restored");
        String::from_utf8(out).expect("utf-8")
    };

    assert_eq!(told(Some("first")), title_saved("first"));
    assert_eq!(told(Some("first")), "");
    assert_eq!(
        told(Some("second")),
        format!("{TITLE_RESTORED}{}", title_saved("second"))
    );
    assert_eq!(told(None), TITLE_RESTORED);
    assert_eq!(given_back(), "");
    assert_eq!(told(Some("third")), title_saved("third"));
    assert_eq!(given_back(), TITLE_RESTORED);
    assert_eq!(given_back(), "");
    assert_eq!(told(Some("third")), title_saved("third"));
}

#[test]
fn held_rejects_non_interactive_streams_cleanly() {
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        return;
    }
    let err = match FullScreen::held() {
        Ok(_) => return,
        Err(err) => err,
    };
    assert_eq!(err.kind(), std::io::ErrorKind::NotConnected);
}

#[cfg(unix)]
#[test]
fn unix_parser_decodes_keys_utf8_escapes_paste_and_recovers_from_invalid_bytes() {
    use std::collections::VecDeque;

    use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

    let mut buf = b"qQ\r\t\x7f\x03\x1a\n".to_vec();
    let mut out = VecDeque::new();
    super::unix_events::parse_buffered(&mut buf, &mut out, false);
    assert!(buf.is_empty());
    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        vec![
            Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
            Event::Key(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT)),
            Event::Key(KeyCode::Enter.into()),
            Event::Key(KeyCode::Tab.into()),
            Event::Key(KeyCode::Backspace.into()),
            Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Event::Key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL)),
            Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL)),
        ]
    );

    // Split escape and UTF-8 wait when more_coming=true, then resolve cleanly.
    let mut buf = b"\x1b".to_vec();
    let mut out = VecDeque::new();
    super::unix_events::parse_buffered(&mut buf, &mut out, true);
    assert_eq!(buf, b"\x1b");
    assert!(out.is_empty());
    buf.extend_from_slice(b"[A\x1b[1;5C\x1b[3~\x1b[Z\x1bOF");
    super::unix_events::parse_buffered(&mut buf, &mut out, true);
    assert!(buf.is_empty());
    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        vec![
            Event::Key(KeyCode::Up.into()),
            Event::Key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL)),
            Event::Key(KeyCode::Delete.into()),
            Event::Key(KeyEvent::new_with_kind(
                KeyCode::BackTab,
                KeyModifiers::SHIFT,
                KeyEventKind::Press,
            )),
            Event::Key(KeyCode::End.into()),
        ]
    );

    // Lone ESC resolves when more_coming=false.
    let mut buf = b"\x1b".to_vec();
    let mut out = VecDeque::new();
    super::unix_events::parse_buffered(&mut buf, &mut out, false);
    assert!(buf.is_empty());
    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        vec![Event::Key(KeyCode::Esc.into())]
    );

    // Split UTF-8 + bracketed paste + OSC skip + invalid UTF-8 skip.
    let mut buf = vec![0xC3];
    let mut out = VecDeque::new();
    super::unix_events::parse_buffered(&mut buf, &mut out, true);
    assert_eq!(buf, vec![0xC3]);
    buf.extend_from_slice(b"\xB1\x1b[200~hello");
    super::unix_events::parse_buffered(&mut buf, &mut out, true);
    assert_eq!(
        out.pop_front(),
        Some(Event::Key(KeyEvent::new(
            KeyCode::Char('ñ'),
            KeyModifiers::NONE
        )))
    );
    assert!(out.is_empty());
    assert!(buf.starts_with(b"\x1b[200~hello"));
    buf.extend_from_slice(b" world\x1b[201~\x1b]0;ignored\x07\xffz");
    super::unix_events::parse_buffered(&mut buf, &mut out, true);
    assert!(buf.is_empty());
    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        vec![
            Event::Paste("hello world".to_string()),
            Event::Key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE)),
        ]
    );

    // Gap 3: ST-terminated OSC/DCS/PM/APC never swallows keystrokes up to a later BEL.
    for prefix in [
        b"\x1b]11;rgb:1515/1313/1a1a".as_slice(),
        b"\x1bP1$q",
        b"\x1b^pm",
        b"\x1b_apc",
    ] {
        let mut buf = Vec::new();
        buf.extend_from_slice(prefix);
        buf.extend_from_slice(b"\x1b\\q\x07");
        let mut out = VecDeque::new();
        super::unix_events::parse_buffered(&mut buf, &mut out, true);
        assert!(buf.is_empty());
        assert_eq!(
            out.into_iter().collect::<Vec<_>>(),
            vec![
                Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
                Event::Key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL)),
            ]
        );
    }

    // Earliest terminator wins when BEL comes before ST too.
    let mut buf = b"\x1b]0;title\x07q\x1b\\".to_vec();
    let mut out = VecDeque::new();
    super::unix_events::parse_buffered(&mut buf, &mut out, true);
    assert_eq!(
        out.pop_front(),
        Some(Event::Key(KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE
        )))
    );

    // Gap 6b: FlushEsc resolves bare ESC without dropping incomplete multi-byte UTF-8.
    let mut buf = b"\xe2\x82".to_vec();
    let mut out = VecDeque::new();
    super::unix_events::parse_buffered_with(&mut buf, &mut out, true, false);
    assert_eq!(buf, b"\xe2\x82");
    assert!(out.is_empty());
    buf.extend_from_slice(b"\xacq");
    super::unix_events::parse_buffered_with(&mut buf, &mut out, true, true);
    assert!(buf.is_empty());
    assert_eq!(
        out.into_iter().collect::<Vec<_>>(),
        vec![
            Event::Key(KeyEvent::new(KeyCode::Char('€'), KeyModifiers::NONE)),
            Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
        ]
    );
}

#[cfg(unix)]
#[test]
fn unix_events_delivers_queued_input_on_pollin_pollhup_before_reporting_broken_pipe() {
    use std::io::{ErrorKind, Write};
    use std::os::fd::OwnedFd;
    use std::time::Duration;

    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

    let (reader, mut writer) = std::io::pipe().expect("pipe");
    writer.write_all(b"q").expect("write q");
    drop(writer);

    let read_file = std::fs::File::from(OwnedFd::from(reader));
    let mut events = super::unix_events::UnixTerminalEvents::from_file(read_file, (80, 24));
    let first = events
        .poll_next(Duration::from_millis(50))
        .expect("must deliver queued 'q' on POLLIN | POLLHUP");
    assert_eq!(
        first,
        Some(Event::Key(KeyEvent::new(
            KeyCode::Char('q'),
            KeyModifiers::NONE
        )))
    );
    let err = events
        .poll_next(Duration::from_millis(50))
        .expect_err("after draining queued input, closed stream returns BrokenPipe");
    assert_eq!(err.kind(), ErrorKind::BrokenPipe);
}
