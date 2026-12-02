//! Scrollable region state: what a person asked to see ([`Sight`]) and what
//! a surface laid out ([`Laid`]).

pub use crate::prompt::Laid;

/// What of a scrollable region a person asked to have in sight.
///
/// Not [`Laid`]: what a surface actually laid out.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct Sight {
    /// The first line, as laid out by a surface, that the reader asked to see.
    pub top: usize,
    /// Whether the line the pointer stands on must remain in view regardless of `top`.
    pub follows_pointer: bool,
}

impl Sight {
    /// Starts the viewport at line `top`.
    #[must_use]
    pub const fn from_line(top: usize) -> Self {
        Self {
            top,
            follows_pointer: false,
        }
    }

    /// Starts at the first line and scrolls automatically to keep the pointer visible.
    #[must_use]
    pub const fn following_pointer() -> Self {
        Self {
            top: 0,
            follows_pointer: true,
        }
    }

    /// Pins the viewport to the end of a growing list.
    #[must_use]
    pub const fn at_the_end() -> Self {
        Self::from_line(usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn sight_constructors_and_laid_unification_hold() {
        assert_eq!(TypeId::of::<Laid>(), TypeId::of::<crate::prompt::Laid>());
        assert_eq!(Sight::default(), Sight::from_line(0));
        assert_eq!(
            Sight::following_pointer(),
            Sight {
                top: 0,
                follows_pointer: true
            }
        );
        assert_eq!(
            Sight::at_the_end(),
            Sight {
                top: usize::MAX,
                follows_pointer: false
            }
        );
        let sight = Sight::from_line(12);
        assert_eq!(sight.in_ascii(), sight);
    }
}
