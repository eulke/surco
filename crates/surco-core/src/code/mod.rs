//! Code as a reader of a document meets it: one reading of its comments,
//! literals and words in each language it knows, shared by every reader of
//! code, and what each word is, which colors it; one reading of the items a
//! text declares, in Rust, Go, JavaScript or TypeScript, and Python, which
//! callers and the fold of a test file share; a test file folded to what
//! a review judges; and proposed code read against existing code.

mod diff;
mod fold;
mod highlight;
pub mod items;
mod lex;

pub use diff::{Against, Marks, Part, compared};
pub use fold::folded;
pub use highlight::{highlighted, painted};
pub use lex::{
    Fence, Fences, Language, MIN_FENCE, code_spans, fence, fence_left_open, heading_level, is_word,
    masked,
};

/// Whether `word` is one of the words `list` holds, apart by spaces: the way
/// a reader of code keeps a language's lists of words.
fn listed(list: &str, word: &str) -> bool {
    list.split_ascii_whitespace().any(|listed| listed == word)
}
