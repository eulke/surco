//! Pure, host-independent keyboard strokes, grapheme-accurate fields, and
//! interactive prompt state machines.

mod asks;
mod field;
mod machines;
mod press;
mod stroke;

pub use asks::{Asked, Asks};
pub use field::{Edit, Selection, TextAreaState, TextField, Typed, snap_grapheme};
pub use machines::{
    CardAnswer, CardPrompt, ChoiceListPrompt, SelectPrompt, TextAreaPrompt, TogglePrompt,
    TypedAnswerPrompt, WordChoicePrompt,
};
pub use press::Press;
pub use stroke::{Key, Keys, Mods, Stroke};
