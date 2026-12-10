//! Code reading, highlighting, diff comparison, and fence scanning shared across media.

mod diff;
mod highlight;
mod lex;

pub use diff::{Against, Marks, Part, compared};
pub use highlight::{highlighted, painted};
pub use lex::{
    Fence, Fences, Language, MIN_FENCE, code_spans, fence, fence_left_open, heading_level, is_word,
    masked, uncommented,
};

/// Whether `word` is one of the words `list` holds, apart by spaces.
fn listed(list: &str, word: &str) -> bool {
    list.split_ascii_whitespace().any(|listed| listed == word)
}
