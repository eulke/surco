use ratatui::layout::Rect;
use surco_core::SideAt;

use super::{Areas, Beside, Boxed, Holds, areas};

const EDGE: u16 = 3;

fn terminal(columns: u16, rows: u16) -> Rect {
    Rect::new(0, 0, columns, rows)
}

fn left_layout(about: u16) -> Holds {
    Holds {
        about,
        side: Some(Beside {
            at: SideAt::Left,
            cells: None,
            edge: EDGE,
            titled: false,
        }),
        main_titled: false,
        meter: false,
        overlay: None,
    }
}

fn right_layout() -> Holds {
    Holds {
        about: 0,
        side: Some(Beside {
            at: SideAt::Right,
            cells: None,
            edge: EDGE,
            titled: false,
        }),
        main_titled: false,
        meter: false,
        overlay: None,
    }
}

fn laid(columns: u16, rows: u16, holds: Holds) -> Areas {
    areas(terminal(columns, rows), holds).expect("enough room")
}

#[test]
fn side_at_left_stands_inside_left_margin() {
    let wide = laid(120, 36, left_layout(4));
    assert_eq!(wide.side, Some(Rect::new(1, 7, 31, 27)));
    assert_eq!(wide.edge, Some(Rect::new(32, 7, 3, 27)));
    assert_eq!(wide.main, Rect::new(35, 7, 84, 27));
}

#[test]
fn side_at_right_stands_at_right_edge() {
    let wide = laid(120, 36, right_layout());
    assert_eq!(wide.main, Rect::new(1, 2, 76, 32));
    assert_eq!(wide.edge, Some(Rect::new(77, 2, 3, 32)));
    assert_eq!(wide.side, Some(Rect::new(80, 2, 39, 32)));
}

#[test]
fn side_stands_at_102_columns_and_collapses_at_101() {
    let left = laid(102, 24, left_layout(4));
    assert_eq!(left.side, Some(Rect::new(1, 7, 31, 15)));
    assert_eq!(left.main, Rect::new(35, 7, 66, 15));
    let right = laid(102, 24, right_layout());
    assert_eq!(right.main, Rect::new(1, 2, 58, 20));
    assert_eq!(right.side, Some(Rect::new(62, 2, 39, 20)));
    for holds in [left_layout(4), right_layout()] {
        let narrow = laid(101, 24, holds);
        assert_eq!(narrow.side, None);
        assert_eq!(narrow.edge, None);
        assert_eq!(narrow.main.x, 1);
        assert_eq!(narrow.main.width, 99);
    }
    let least = laid(60, 14, left_layout(4));
    assert_eq!(least.side, None);
    assert_eq!(least.main, Rect::new(1, 6, 58, 6));
}

#[test]
fn wider_terminals_preserve_side_width_and_expand_main() {
    let left = laid(140, 36, left_layout(4));
    assert_eq!(left.side, Some(Rect::new(1, 7, 31, 27)));
    assert_eq!(left.main, Rect::new(35, 7, 104, 27));
    let right = laid(140, 36, right_layout());
    assert_eq!(right.main, Rect::new(1, 2, 96, 32));
    assert_eq!(right.side, Some(Rect::new(100, 2, 39, 32)));
}

#[test]
fn rows_order_from_trail_to_legend() {
    let areas = laid(80, 24, left_layout(4));
    assert_eq!(areas.trail, Rect::new(1, 0, 78, 1));
    assert_eq!(areas.rule, Rect::new(0, 1, 80, 1));
    assert_eq!(areas.about, Some(Rect::new(1, 2, 78, 4)));
    assert_eq!(areas.attention, Rect::new(1, 22, 78, 1));
    assert_eq!(areas.legend, Rect::new(1, 23, 78, 1));
    let bare = laid(80, 24, left_layout(0));
    assert_eq!(bare.about, None);
    assert_eq!(bare.main.y, 2);
    assert_eq!(bare.main.height, 20);
}

#[test]
fn region_titles_take_first_row_of_their_columns() {
    let titled = |at| Holds {
        side: Some(Beside {
            at,
            cells: None,
            edge: EDGE,
            titled: true,
        }),
        main_titled: true,
        ..left_layout(2)
    };
    let left = laid(120, 36, titled(SideAt::Left));
    assert_eq!(left.side_title, Some(Rect::new(1, 5, 31, 1)));
    assert_eq!(left.main_title, Some(Rect::new(35, 5, 84, 1)));
    assert_eq!(left.edge, Some(Rect::new(32, 5, 3, 29)));
    assert_eq!(left.main, Rect::new(35, 6, 84, 28));
    let right = laid(120, 36, titled(SideAt::Right));
    assert_eq!(right.main_title, Some(Rect::new(1, 5, 76, 1)));
    assert_eq!(right.side_title, Some(Rect::new(80, 5, 39, 1)));
    assert_eq!(right.edge, Some(Rect::new(77, 5, 3, 29)));
    assert_eq!(right.side, Some(Rect::new(80, 6, 39, 28)));
}

#[test]
fn short_of_rows_flags_least_terminal_and_dropped_blank_gap() {
    assert!(laid(60, 14, right_layout()).short_of_rows);
    assert!(!laid(80, 24, right_layout()).short_of_rows);
    assert!(!laid(120, 36, right_layout()).short_of_rows);
    assert!(laid(60, 14, left_layout(4)).short_of_rows);
    assert!(!laid(80, 24, left_layout(4)).short_of_rows);
}

#[test]
fn short_of_rows_yields_blank_row_then_about_before_regions() {
    let blank_gone = laid(60, 14, left_layout(4));
    assert_eq!(blank_gone.about, Some(Rect::new(1, 2, 58, 4)));
    assert_eq!(blank_gone.main, Rect::new(1, 6, 58, 6));
    let metered = laid(
        60,
        14,
        Holds {
            meter: true,
            ..left_layout(4)
        },
    );
    assert_eq!(metered.about.map(|about| about.height), Some(3));
    assert_eq!(metered.main, Rect::new(1, 5, 58, 6));
    let short = laid(60, 14, left_layout(12));
    assert_eq!(short.about.map(|about| about.height), Some(4));
    assert_eq!(short.main.height, 6);
    let tall = laid(
        80,
        24,
        Holds {
            meter: true,
            ..left_layout(4)
        },
    );
    assert_eq!(tall.about.map(|about| about.height), Some(4));
    assert_eq!(tall.main, Rect::new(1, 7, 78, 14));
}

#[test]
fn box_centers_between_rule_and_meter_and_caps_at_84() {
    let short = laid(
        80,
        24,
        Holds {
            overlay: Some(Boxed {
                columns: 60,
                rows: 6,
            }),
            ..left_layout(2)
        },
    );
    assert_eq!(short.boxed, Some(Rect::new(10, 6, 60, 6)));
    let tall = laid(
        60,
        14,
        Holds {
            overlay: Some(Boxed {
                columns: 84,
                rows: 32,
            }),
            ..left_layout(2)
        },
    );
    assert_eq!(tall.boxed, Some(Rect::new(2, 2, 56, 9)));

    let capped = Holds {
        main_titled: true,
        meter: true,
        overlay: Some(Boxed {
            columns: 118,
            rows: 15,
        }),
        ..left_layout(4)
    };
    assert_eq!(laid(120, 36, capped).boxed.map(|r| r.width), Some(84));
    assert_eq!(laid(140, 36, capped).boxed.map(|r| r.width), Some(84));
}

#[test]
fn under_minimum_dimensions_returns_none() {
    assert_eq!(areas(terminal(59, 14), left_layout(2)), None);
    assert_eq!(areas(terminal(60, 13), left_layout(2)), None);
    assert!(areas(terminal(60, 14), left_layout(2)).is_some());
}

#[test]
fn side_title_is_omitted_when_side_collapses() {
    let titled = Holds {
        side: Some(Beside {
            at: SideAt::Left,
            cells: None,
            edge: EDGE,
            titled: true,
        }),
        ..left_layout(2)
    };
    let narrow = laid(60, 14, titled);
    assert_eq!(narrow.side_title, None);
    assert_eq!(narrow.main_title, None);
    assert_eq!(narrow.main.y, 5);
}

#[test]
fn meter_stands_over_attention_and_measured_side_is_honored() {
    let measured = Holds {
        side: Some(Beside {
            at: SideAt::Left,
            cells: Some(25),
            edge: EDGE,
            titled: false,
        }),
        main_titled: true,
        meter: true,
        ..left_layout(4)
    };
    let wide = laid(120, 36, measured);
    assert_eq!(wide.side, Some(Rect::new(1, 7, 25, 26)));
    assert_eq!(wide.meter, Some(Rect::new(1, 33, 118, 1)));
    assert_eq!(wide.attention, Rect::new(1, 34, 118, 1));
    assert_eq!(wide.legend, Rect::new(1, 35, 118, 1));
}
