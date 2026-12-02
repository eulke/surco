use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use surco_core::Stroke;

use super::{pasted, stroke, suspends};

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn with_control(character: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(character), KeyModifiers::CONTROL)
}

#[test]
fn key_table_maps_standard_keys_and_altgr_and_shift_tab() {
    let alt_gr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    let table = [
        (press(KeyCode::Char('a')), Stroke::Insert('a')),
        (
            KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT),
            Stroke::Insert('A'),
        ),
        (press(KeyCode::Char('é')), Stroke::Insert('é')),
        (press(KeyCode::Char(' ')), Stroke::Insert(' ')),
        (
            KeyEvent::new(KeyCode::Char('@'), alt_gr),
            Stroke::Insert('@'),
        ),
        (
            KeyEvent::new(KeyCode::Char('c'), alt_gr),
            Stroke::Insert('c'),
        ),
        (
            KeyEvent::new(KeyCode::Char('z'), alt_gr),
            Stroke::Insert('z'),
        ),
        (press(KeyCode::Enter), Stroke::Enter),
        (press(KeyCode::Esc), Stroke::Decline),
        (with_control('c'), Stroke::Interrupt),
        (with_control('C'), Stroke::Interrupt),
        (press(KeyCode::Backspace), Stroke::Backspace),
        (press(KeyCode::Delete), Stroke::Delete),
        (press(KeyCode::Left), Stroke::Left),
        (press(KeyCode::Right), Stroke::Right),
        (press(KeyCode::Up), Stroke::Up),
        (press(KeyCode::Down), Stroke::Down),
        (press(KeyCode::Home), Stroke::Home),
        (press(KeyCode::End), Stroke::End),
        (press(KeyCode::PageUp), Stroke::PageUp),
        (press(KeyCode::PageDown), Stroke::PageDown),
        (press(KeyCode::Tab), Stroke::Tab),
        (
            KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT),
            Stroke::BackTab,
        ),
        (
            KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            Stroke::BackTab,
        ),
        (with_control('x'), Stroke::Ignored),
        (
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT),
            Stroke::Ignored,
        ),
        (press(KeyCode::F(5)), Stroke::Ignored),
    ];
    for (key, expected) in table {
        assert_eq!(stroke(key), Some(expected), "{key:?}");
        assert!(!suspends(key), "{key:?}");
    }
}

#[test]
fn release_is_ignored_and_repeat_passes_through() {
    let mut released = press(KeyCode::Char('q'));
    released.kind = KeyEventKind::Release;
    assert_eq!(stroke(released), None);

    let mut released_suspend = with_control('z');
    released_suspend.kind = KeyEventKind::Release;
    assert!(!suspends(released_suspend));

    let mut repeated = press(KeyCode::Down);
    repeated.kind = KeyEventKind::Repeat;
    assert_eq!(stroke(repeated), Some(Stroke::Down));
}

#[test]
fn ctrl_z_suspends_and_returns_no_stroke() {
    assert!(suspends(with_control('z')));
    assert!(suspends(with_control('Z')));
    assert_eq!(stroke(with_control('z')), None);
    assert_eq!(stroke(with_control('Z')), None);
}

#[test]
fn paste_emits_strokes_only_when_typing() {
    assert_eq!(
        pasted("ab\r\nc\r\nd\te\x07", true),
        [
            Stroke::Insert('a'),
            Stroke::Insert('b'),
            Stroke::PastedBreak,
            Stroke::Insert('c'),
            Stroke::PastedBreak,
            Stroke::Insert('d'),
            Stroke::Insert(' '),
            Stroke::Insert('e'),
        ]
    );
    assert_eq!(pasted("a\nb", true)[1], Stroke::PastedBreak);
    assert_eq!(pasted("a\rb", true)[1], Stroke::PastedBreak);
    assert!(pasted("ab\ncd", false).is_empty());
}
