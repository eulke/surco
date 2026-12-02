//! Proposed code read against existing code, word by word: the words it
//! keeps, the ones it puts in and the ones it takes out, each laid out where
//! a reader looks for it on the proposed lines.
//!
//! The two are read as words of their file's language, so a comment, a
//! line break or a comma where a formatter puts one is never a change. The
//! words both say are the longest run of them the two share, in order; a
//! change that only puts words in, or only takes them out, stands where it
//! reads best among the places that say the same; and a short stretch kept
//! between two changes on one line reads as part of one change with them.
//!
//! A diff is computed on demand: it is a function of the proposed code and
//! the existing code. Its marks stand inside the proposed lines, since a diff
//! drawn under them would draw the code twice. An abbreviated snippet shows
//! words it leaves out as removed, which is what its text says. A mark can
//! collide with code such as `vec![-1]`: color tells them apart, and plain
//! output can, rarely, be ambiguous.

use std::ops::Range;

use super::lex::Language;
use crate::glyphs::InAscii;

mod read;

use read::{Read, collapsed};

/// What proposed code is to the existing code at that location.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Against {
    /// Nothing stands there: all of it is new.
    New,
    /// What stands there reads the same, word for word.
    Unchanged,
    /// It changes what stands there: its lines with the words it puts in and
    /// takes out marked, or `None` where the two are too long to compare
    /// word by word.
    Modified(Option<Marks>),
    /// Something of its name stands there, in code that is not compared.
    Uncompared,
}

impl Against {
    /// The words a reader is told it in: `new`, `unchanged`, `modified`,
    /// `modified, too long to mark`, `exists, not compared`.
    #[must_use]
    pub fn word(&self) -> &'static str {
        match self {
            Against::New => "new",
            Against::Unchanged => "unchanged",
            Against::Modified(Some(_)) => "modified",
            Against::Modified(None) => "modified, too long to mark",
            Against::Uncompared => "exists, not compared",
        }
    }
}

impl InAscii for Against {
    fn in_ascii(&self) -> Self {
        match self {
            Against::New => Against::New,
            Against::Unchanged => Against::Unchanged,
            Against::Modified(marks) => Against::Modified(marks.in_ascii()),
            Against::Uncompared => Against::Uncompared,
        }
    }
}

/// Code read against the code it changes, word by word: each of its lines
/// as the parts it reads in, one entry a line of the proposed code's.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Marks {
    pub lines: Vec<Vec<Part>>,
}

impl InAscii for Marks {
    fn in_ascii(&self) -> Self {
        Marks {
            lines: self.lines.in_ascii(),
        }
    }
}

/// A run of a modified line.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Part {
    /// Text the code keeps of the existing code, or what stands between words.
    Kept(String),
    /// Words the code puts in, with what stands between them.
    Added(String),
    /// Words of the existing code it takes out, where they stood.
    Removed(String),
}

impl InAscii for Part {
    fn in_ascii(&self) -> Self {
        match self {
            Part::Kept(text) => Part::Kept(text.in_ascii()),
            Part::Added(text) => Part::Added(text.in_ascii()),
            Part::Removed(text) => Part::Removed(text.in_ascii()),
        }
    }
}

/// The most cells the table that compares two codes word by word holds —
/// a thousand words against a thousand — before the two are said to differ
/// without their marks: the table grows with the product of their lengths.
const COMPARED: usize = 1 << 20;

/// `proposed`, the code in the file at `at`, read against `existing`:
/// unchanged when their words are the same, else modified, each of
/// `proposed`'s lines as the parts it reads in when the two are short enough
/// to compare word by word.
#[must_use]
pub fn compared(at: &str, proposed: &str, existing: &str) -> Against {
    let language = Language::of(at);
    let proposed = Read::of(proposed, language);
    let existing = Read::of(existing, language);
    if proposed.said().eq(existing.said()) {
        return Against::Unchanged;
    }
    let Some(runs) = aligned(&proposed, &existing) else {
        return Against::Modified(None);
    };
    let runs = cleaned(slid(runs, &proposed, &existing), &proposed, &existing);
    Against::Modified(Some(laid_out(&runs, &proposed, &existing)))
}

/// A stretch of the two codes lined up: the proposed code's words in it and
/// the existing code's, which say the same one for one where it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    proposed: Range<usize>,
    existing: Range<usize>,
    kept: bool,
}

/// What one word of the two codes is to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Both say it.
    Kept,
    /// Only the proposed code says it.
    Added,
    /// Only the existing code says it.
    Removed,
}

/// The two codes' words lined up: the longest run of words both say kept,
/// in order, and what stands between them changed. The runs go from a kept
/// one, which may hold no words, to another, a change between each two.
/// `None` when what differs between the words both open and close with is
/// too long to line up.
fn aligned(proposed: &Read, existing: &Read) -> Option<Vec<Run>> {
    let (p, e) = (proposed.words.len(), existing.words.len());
    let head = (0..p.min(e))
        .take_while(|&at| proposed.word(at) == existing.word(at))
        .count();
    let tail = (0..(p - head).min(e - head))
        .take_while(|&back| proposed.word(p - 1 - back) == existing.word(e - 1 - back))
        .count();
    let middle = (head..p - tail, head..e - tail);
    if middle.0.len().saturating_mul(middle.1.len()) > COMPARED {
        return None;
    }
    let mut runs = vec![Run {
        proposed: 0..head,
        existing: 0..head,
        kept: true,
    }];
    let mut at = (head, head);
    for step in steps(proposed, existing, middle) {
        let next = (
            at.0 + usize::from(step != Step::Removed),
            at.1 + usize::from(step != Step::Added),
        );
        joined(&mut runs, at.0..next.0, at.1..next.1, step == Step::Kept);
        at = next;
    }
    joined(&mut runs, at.0..p, at.1..e, true);
    Some(runs)
}

/// `runs` with the stretch of words `proposed` and `existing` after them: part
/// of the last run when it is of the same kind, a run of its own otherwise.
fn joined(runs: &mut Vec<Run>, proposed: Range<usize>, existing: Range<usize>, kept: bool) {
    match runs.last_mut() {
        Some(last) if last.kept == kept => {
            last.proposed.end = proposed.end;
            last.existing.end = existing.end;
        }
        _ => runs.push(Run {
            proposed,
            existing,
            kept,
        }),
    }
}

/// What each word of the proposed code's words `rows` and existing `columns`
/// is to the other, in order, read from the longest run of words both say.
fn steps(
    proposed: &Read,
    existing: &Read,
    (rows, columns): (Range<usize>, Range<usize>),
) -> Vec<Step> {
    let width = columns.len() + 1;
    let same = |row: usize, column: usize| {
        proposed.word(rows.start + row) == existing.word(columns.start + column)
    };
    // How many words the two say alike, in order, from a row and a column
    // on; there is nothing to count where either says no word.
    let cells = match rows.is_empty() || columns.is_empty() {
        true => 0,
        false => (rows.len() + 1) * width,
    };
    let mut longest = vec![0u32; cells];
    for row in (0..rows.len()).rev() {
        for column in (0..columns.len()).rev() {
            longest[row * width + column] = match same(row, column) {
                true => longest[(row + 1) * width + column + 1] + 1,
                false => longest[(row + 1) * width + column].max(longest[row * width + column + 1]),
            };
        }
    }
    let (mut row, mut column) = (0, 0);
    let mut steps = Vec::with_capacity(rows.len() + columns.len());
    while row < rows.len() || column < columns.len() {
        let step = match (row < rows.len(), column < columns.len()) {
            (true, true) if same(row, column) => Step::Kept,
            (true, true)
                if longest[(row + 1) * width + column] >= longest[row * width + column + 1] =>
            {
                Step::Added
            }
            (true, false) => Step::Added,
            _ => Step::Removed,
        };
        row += usize::from(step != Step::Removed);
        column += usize::from(step != Step::Added);
        steps.push(step);
    }
    steps
}

/// `runs` with each change that only puts words in, or only takes words
/// out, moved among the places that say the same to the one it reads best
/// at.
fn slid(mut runs: Vec<Run>, proposed: &Read, existing: &Read) -> Vec<Run> {
    for at in 0..runs.len() {
        let run = &runs[at];
        let (read, words) = match (run.kept, run.proposed.is_empty(), run.existing.is_empty()) {
            (false, false, true) => (proposed, run.proposed.clone()),
            (false, true, false) => (existing, run.existing.clone()),
            _ => continue,
        };
        let to = best_place(&runs, at, read, &words);
        shift(&mut runs, at, words.start, to);
    }
    runs
}

/// Where the change at `at`, words `words` of `read`, starts at its best:
/// among the places it reaches moving past the words the kept runs beside
/// it say alike at its two ends, the one it fits best, the rightmost of
/// two that fit as well.
fn best_place(runs: &[Run], at: usize, read: &Read, words: &Range<usize>) -> usize {
    let back = (1..=room(runs, at.checked_sub(1)))
        .take_while(|&by| read.word(words.start - by) == read.word(words.end - by))
        .count();
    let ahead = (0..room(runs, Some(at + 1)))
        .take_while(|&by| read.word(words.end + by) == read.word(words.start + by))
        .count();
    (words.start - back..=words.start + ahead)
        .max_by_key(|&start| (fit(read, start..start + words.len()), start))
        .unwrap_or(words.start)
}

/// How many words the kept run at `at` can give the change beside it: all
/// of them at either end of the code, all but one between two changes, so
/// the two stay apart.
fn room(runs: &[Run], at: Option<usize>) -> usize {
    let Some(run) = at.and_then(|at| runs.get(at)).filter(|run| run.kept) else {
        return 0;
    };
    let edge = at == Some(0) || at == Some(runs.len() - 1);
    run.proposed.len().saturating_sub(usize::from(!edge))
}

/// How well words `run` of `read` read as one change: two points when they
/// end where a part of the code does (on a `;` or a `}`, or before a comma,
/// a line break, a closing bracket or nothing at all), and one when they
/// start where one does (after a `;`, a `}`, a comma, a line break or an
/// opening bracket, or with the code). A `;` or a `}` is the last word of
/// the item it ends, so an item put in among others reads whole.
fn fit(read: &Read, run: Range<usize>) -> u8 {
    let ends_an_item = |word: &str| matches!(word, ";" | "}");
    let closes = run.end == read.words.len()
        || ends_an_item(read.word(run.end - 1))
        || read.gap(run.end - 1).contains([',', '\n'])
        || matches!(read.word(run.end), ")" | "]" | "}");
    let opens = run.start == 0
        || ends_an_item(read.word(run.start - 1))
        || read.gap(run.start - 1).contains([',', '\n'])
        || matches!(read.word(run.start - 1), "(" | "[" | "{");
    u8::from(closes) * 2 + u8::from(opens)
}

/// The change at `at` moved from starting at word `from` of the text that
/// holds its words to starting at `to`: every bound around it moves as far
/// in both codes, the kept runs beside it giving or taking the words it
/// moves past.
fn shift(runs: &mut [Run], at: usize, from: usize, to: usize) {
    let moved = |bound: usize| bound + to - from;
    if let Some(before) = at.checked_sub(1).and_then(|before| runs.get_mut(before)) {
        before.proposed.end = moved(before.proposed.end);
        before.existing.end = moved(before.existing.end);
    }
    if let Some(run) = runs.get_mut(at) {
        run.proposed = moved(run.proposed.start)..moved(run.proposed.end);
        run.existing = moved(run.existing.start)..moved(run.existing.end);
    }
    if let Some(after) = runs.get_mut(at + 1) {
        after.proposed.start = moved(after.proposed.start);
        after.existing.start = moved(after.existing.start);
    }
}

/// `runs` with each kept run that stands between two changes on one proposed
/// line, and says no more than either of them, read as part of one change
/// with both: a word left standing between two replaced ones reads as
/// replaced too.
fn cleaned(mut runs: Vec<Run>, proposed: &Read, existing: &Read) -> Vec<Run> {
    while let Some(at) =
        (1..runs.len().saturating_sub(1)).find(|&at| absorbed(&runs, at, proposed, existing))
    {
        let after = runs.remove(at + 1);
        runs.remove(at);
        let before = &mut runs[at - 1];
        before.proposed.end = after.proposed.end;
        before.existing.end = after.existing.end;
    }
    runs
}

/// Whether the kept run at `at`, between two changes, reads as part of one
/// change with them: it says no more than either of them, and it stands on
/// one proposed line with both.
fn absorbed(runs: &[Run], at: usize, proposed: &Read, existing: &Read) -> bool {
    let (Some(before), Some(kept), Some(after)) =
        (runs.get(at - 1), runs.get(at), runs.get(at + 1))
    else {
        return false;
    };
    if !kept.kept || before.kept || after.kept {
        return false;
    }
    let size = |read: &Read, words: &Range<usize>| read.spoken(words).chars().count();
    let says = size(proposed, &kept.proposed);
    let outsaid = |change: &Run| {
        says <= size(proposed, &change.proposed).max(size(existing, &change.existing))
    };
    let line = proposed.place(&before.proposed).start..proposed.place(&after.proposed).end;
    outsaid(before) && outsaid(after) && !proposed.text[line].contains('\n')
}

/// `runs` laid out on the proposed code's lines, each line as the parts it
/// reads in: what it keeps, what it puts in, and what it takes out where
/// that stood.
fn laid_out(runs: &[Run], proposed: &Read, existing: &Read) -> Marks {
    let mut added: Vec<Range<usize>> = Vec::new();
    let mut removed: Vec<(usize, String)> = Vec::new();
    for run in runs.iter().filter(|run| !run.kept) {
        added.extend(proposed.on_lines(&run.proposed));
        if run.existing.is_empty() {
            continue;
        }
        removed.push(match run.proposed.is_empty() {
            true => (
                proposed.after(run.proposed.start),
                taken_out(existing, &run.existing),
            ),
            false => (
                proposed.place(&run.proposed).start,
                existing.spoken(&run.existing),
            ),
        });
    }
    let mut start = 0;
    let lines = proposed
        .text
        .split('\n')
        .map(|said| {
            let line = start..start + said.len();
            start = line.end + 1;
            parts(proposed.text, line, &added, &removed)
        })
        .collect();
    Marks { lines }
}

/// The parts the line at `line` of `text` reads in: each stretch of `added`
/// on it, each of `removed` that stands there, and what it keeps between.
fn parts(
    text: &str,
    line: Range<usize>,
    added: &[Range<usize>],
    removed: &[(usize, String)],
) -> Vec<Part> {
    let mut marked: Vec<(Range<usize>, Part)> = removed
        .iter()
        .filter(|(at, _)| (line.start..=line.end).contains(at))
        .map(|(at, said)| (*at..*at, Part::Removed(said.clone())))
        .chain(
            added
                .iter()
                .filter(|stretch| line.contains(&stretch.start))
                .map(|stretch| {
                    (
                        stretch.clone(),
                        Part::Added(text[stretch.clone()].to_string()),
                    )
                }),
        )
        .collect();
    // What comes out stands before what goes in at the same place.
    marked.sort_by_key(|(stretch, _)| (stretch.start, stretch.end));
    let mut parts = Vec::new();
    let mut at = line.start;
    for (stretch, part) in marked {
        if at < stretch.start {
            parts.push(Part::Kept(text[at..stretch.start].to_string()));
        }
        parts.push(part);
        at = at.max(stretch.end);
    }
    if at < line.end {
        parts.push(Part::Kept(text[at..line.end].to_string()));
    }
    parts
}

/// Words `range` of existing code as a change that only takes them out says
/// them: with the comma that stood before them, or else the one after them,
/// so what is left reads as code.
fn taken_out(existing: &Read, range: &Range<usize>) -> String {
    let parting = |gap: String| gap.contains(',').then_some(gap);
    let before = range
        .start
        .checked_sub(1)
        .and_then(|at| parting(existing.gap(at)));
    let after = (range.end < existing.words.len())
        .then(|| existing.gap(range.end - 1))
        .and_then(parting);
    let words = existing.spoken(range);
    let said = match (before, after) {
        (Some(before), _) => format!("{before}{words}"),
        (None, Some(after)) => format!("{words}{after}"),
        (None, None) => words,
    };
    collapsed(&said).trim_start().to_string()
}

#[cfg(test)]
mod tests;
