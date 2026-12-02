use crate::doc::Block;
use crate::glyphs::InAscii;
use crate::look::Look;

use super::{Press, Stroke};

/// What a surface laid out of a region that scrolls: the first of its lines it
/// shows, how many lines a page of it holds, and the last first line a scroll
/// can reach.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Laid {
    pub top: usize,
    pub page: usize,
    pub most: usize,
}

impl Laid {
    /// Whether more of the region stands than a page of it shows.
    #[must_use]
    pub const fn scrolls(self) -> bool {
        self.most > 0
    }
}

impl InAscii for Laid {
    fn in_ascii(&self) -> Self {
        *self
    }
}

/// A prompt a person answers stroke by stroke, drawn as one block on any surface.
/// Not a terminal's prompt loop, which holds one of these at its height: this is what
/// it holds.
pub trait Answerable {
    /// What answering it comes to.
    type Answer;

    /// What a stroke asks of it.
    fn press(&mut self, stroke: Stroke) -> Press<Self::Answer>;

    /// Whether a field is open, where what is pasted is what is typed. Anywhere else a
    /// paste answers nothing.
    fn typing(&self) -> bool;

    /// The prompt as it stands, as the block a surface draws, in the glyphs `look`
    /// draws with.
    fn block(&self, look: &Look) -> Block;

    /// What a surface laid out of a pane it scrolls, handed back after it drew it: a
    /// prompt that scrolls by what was shown reads it on the next stroke. A prompt
    /// with no pane has nothing to read.
    fn laid(&mut self, _laid: Laid) {}
}
