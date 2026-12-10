//! Pure prompt state machine contract ([`Asks`]) and inputs ([`Asked`]).

use crate::boxes::PartId;
use crate::components::scroll::Laid;
use crate::doc::Doc;

use super::field::Selection;
use super::press::Press;
use super::stroke::Stroke;

/// Inputs forwarded to an interactive prompt, with [`PartId`] paths scoped
/// relative to the prompt via [`PartId::under`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Key(Stroke),
    Paste(String),
    Pick(PartId),
    Edit {
        field: PartId,
        value: String,
        selection: Selection,
    },
    Select {
        field: PartId,
        value: String,
    },
    Toggle {
        field: PartId,
        checked: bool,
    },
    Focus(PartId),
}

/// Interactive prompt state machine whose visual representation is a [`Doc`].
pub trait Asks {
    /// Answer produced when the user completes the prompt.
    type Answer;

    /// Consumes one input and returns the prompt transition.
    fn take(&mut self, input: Asked) -> Press<Self::Answer>;

    /// Current visual state as a [`Doc`].
    fn doc(&self) -> Doc;

    /// Part inside [`Self::doc`] that should currently hold focus, if any.
    fn focus(&self) -> Option<PartId> {
        None
    }

    /// Scroll layout feedback reported by the host after drawing.
    fn laid(&mut self, _laid: Laid) {}
}
