//! A caution a reader acts on: the observed fact, its consequence, and how to fix it.

use super::Fix;

/// What stands against a decision or action: the fact, what it means (`so`),
/// and what fixes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Concern {
    pub fact: String,
    pub so: String,
    pub fix: Fix,
}

impl Concern {
    /// Creates a concern with `fact`, impact `so`, and remediation `fix`.
    #[must_use]
    pub fn new(fact: impl Into<String>, so: impl Into<String>, fix: Fix) -> Self {
        Self {
            fact: fact.into(),
            so: so.into(),
            fix,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn concern_folds_all_fields_to_ascii() {
        let concern = Concern::new(
            "missing lockfile — unverified",
            "builds may drift",
            Fix::said("run `cargo generate-lockfile`")
                .with_paste(["cargo generate-lockfile".into()]),
        );
        let ascii = concern.in_ascii();
        assert_eq!(ascii.fact, "missing lockfile -- unverified");
        assert_eq!(ascii.so, "builds may drift");
        assert_eq!(ascii.fix.paste, ["cargo generate-lockfile"]);
    }
}
