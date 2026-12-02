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
