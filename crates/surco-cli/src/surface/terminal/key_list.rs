//! Vertical list of key bindings with scrolling window support.

use surco_core::components::{KeyList, Laid, Sight};
use surco_core::width::cell_width;
use surco_core::{Hidden, Line, Look, Tone};

const KEY_COLUMN: usize = 7;
const KEY_GAP: usize = 2;
const FOOT: usize = 2;

pub(super) fn lines(list: &KeyList, look: &Look) -> Vec<Line> {
    let said = said_line(list, look);
    let blank = said.as_ref().map(|_| Line::new());
    said.into_iter()
        .chain(blank)
        .chain(rows(list, look))
        .collect()
}

pub(super) fn held(list: &KeyList, look: &Look, sight: Sight, height: usize) -> (Vec<Line>, Laid) {
    let said: Vec<Line> = said_line(list, look).into_iter().collect();
    let keys = rows(list, look);
    let whole = said.len() + keys.len();
    if whole <= height {
        let spare = height - whole;
        let under = said.len().min(spare);
        let foot = FOOT.min(spare - under);
        let blank = |count: usize| std::iter::repeat_n(Line::new(), count);
        let laid = Laid {
            top: 0,
            page: keys.len(),
            most: 0,
        };
        let out = said
            .into_iter()
            .chain(blank(under))
            .chain(keys)
            .chain(blank(foot))
            .collect();
        return (out, laid);
    }
    let (window, laid) = windowed(keys, sight.top, height.saturating_sub(said.len()), look);
    (said.into_iter().chain(window).take(height).collect(), laid)
}

fn said_line(list: &KeyList, look: &Look) -> Option<Line> {
    let said = list.said.as_deref()?;
    Some(
        Line::new()
            .push(Tone::Muted, said)
            .cut(look.width.cells(), look.glyphs),
    )
}

fn rows(list: &KeyList, look: &Look) -> Vec<Line> {
    let spelled: Vec<&str> = list
        .keys
        .0
        .iter()
        .map(|binding| binding.keys.spelled(look.glyphs))
        .collect();
    let column = key_column(&spelled);
    spelled
        .iter()
        .zip(&list.keys.0)
        .map(|(key, binding)| {
            let pad = " ".repeat(column - cell_width(key));
            Line::new()
                .push(Tone::Strong, format!("{key}{pad}"))
                .plain(binding.does.as_str())
                .cut(look.width.cells(), look.glyphs)
        })
        .collect()
}

fn key_column(keys: &[&str]) -> usize {
    let widest = keys.iter().map(|key| cell_width(key)).max().unwrap_or(0);
    match widest < KEY_COLUMN {
        true => KEY_COLUMN,
        false => widest + KEY_GAP,
    }
}

fn windowed(keys: Vec<Line>, top: usize, budget: usize, look: &Look) -> (Vec<Line>, Laid) {
    let len = keys.len();
    let most = (len + 1).saturating_sub(budget);
    let top = top.min(most);
    let laid = Laid {
        top,
        page: budget,
        most,
    };
    let counted = |count: usize, side: Hidden| Line::hidden(count, side, look.glyphs);
    if budget < 2 {
        return (keys.into_iter().skip(top).take(budget).collect(), laid);
    }
    let above = counted(top, Hidden::Above);
    let room = budget - usize::from(above.is_some());
    let end = match top + room >= len {
        true => len,
        false => top + room - 1,
    };
    let under = counted(len - end, Hidden::Under);
    let window = above
        .into_iter()
        .chain(keys.into_iter().take(end).skip(top))
        .chain(under)
        .collect();
    (window, laid)
}
