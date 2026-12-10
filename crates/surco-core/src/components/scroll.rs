//! Scrollable region state: requested [`Sight`] and host-reported [`Laid`].

use crate::boxes::BoxSight;

/// What of a scrollable region an application asks to keep in sight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sight {
    /// Start at row `0`-based index `first`.
    From(usize),
    /// Pin the viewport to the end of a growing log or feed.
    AtTheEnd,
    /// Follow the currently selected/pointed row automatically.
    FollowingPointer,
}

impl Default for Sight {
    fn default() -> Self {
        Self::From(0)
    }
}

impl Sight {
    #[must_use]
    pub const fn from_line(first: usize) -> Self {
        Self::From(first)
    }

    #[must_use]
    pub const fn following_pointer() -> Self {
        Self::FollowingPointer
    }

    #[must_use]
    pub const fn at_the_end() -> Self {
        Self::AtTheEnd
    }

    #[must_use]
    pub const fn to_box_sight(self, pointer: Option<usize>) -> BoxSight {
        match self {
            Self::From(0) => BoxSight::Start,
            Self::From(n) => BoxSight::Row(n),
            Self::AtTheEnd => BoxSight::End,
            Self::FollowingPointer => match pointer {
                Some(p) => BoxSight::Pointer(p),
                None => BoxSight::Start,
            },
        }
    }
}

/// What a host actually laid out of a scrolling region after layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Laid {
    /// First row currently shown.
    pub first: usize,
    /// How many rows fit in the viewport.
    pub shown: usize,
    /// Largest reachable `first` row (`0` when everything fits without scrolling).
    pub last_first: usize,
}

impl Laid {
    #[must_use]
    pub const fn new(first: usize, shown: usize, last_first: usize) -> Self {
        Self {
            first,
            shown,
            last_first,
        }
    }

    /// True when more content exists than fits in the viewport.
    #[must_use]
    pub const fn scrolls(self) -> bool {
        self.last_first > 0
    }
}
