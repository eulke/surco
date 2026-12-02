//! Pending decision blocks listing options, tradeoffs, and command or
//! external resolution paths.

use std::collections::BTreeMap;

/// One option on a [`Decision`] menu.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DecisionOption {
    pub id: String,
    /// Human-readable description; hidden when identical to [`Self::id`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Cost or consequence of choosing this option.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tradeoff: Option<String>,
    /// Extra input required when picking this option.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asks: Option<String>,
}

impl DecisionOption {
    /// Creates an option identified by `id`.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: None,
            tradeoff: None,
            asks: None,
        }
    }

    /// Sets the display label for this option.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets the tradeoff description for this option.
    #[must_use]
    pub fn tradeoff(mut self, tradeoff: impl Into<String>) -> Self {
        self.tradeoff = Some(tradeoff.into());
        self
    }

    /// Sets what extra input this option asks for.
    #[must_use]
    pub fn asks(mut self, asks: impl Into<String>) -> Self {
        self.asks = Some(asks.into());
        self
    }

    /// Label shown after `id`, returning `None` when it adds nothing beyond `id`.
    #[must_use]
    pub fn said_label(&self) -> Option<&str> {
        self.label
            .as_deref()
            .filter(|label| *label != self.id.as_str())
    }
}

/// Where a [`Decision`]'s options are resolved.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Chosen {
    /// Resolved locally via CLI commands keyed by [`DecisionOption::id`].
    Here {
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        commands: BTreeMap<String, String>,
    },
    /// Resolved externally on a code forge; `elsewhere` holds follow-up notes.
    OnTheForge { forge: String, elsewhere: String },
}

/// A pending decision presenting options, their tradeoffs, and how to act on
/// or bypass them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Decision {
    pub chosen: Chosen,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<DecisionOption>,
    /// Fallback commands `(command, description)` that resolve or close the flow
    /// without selecting an option.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub otherwise: Vec<(String, String)>,
}

impl Decision {
    /// Creates a locally resolvable decision mapping option IDs to commands.
    #[must_use]
    pub fn here(commands: BTreeMap<String, String>) -> Self {
        Self {
            chosen: Chosen::Here { commands },
            options: Vec::new(),
            otherwise: Vec::new(),
        }
    }

    /// Creates a decision resolved externally on `forge`.
    #[must_use]
    pub fn on_the_forge(forge: impl Into<String>, elsewhere: impl Into<String>) -> Self {
        Self {
            chosen: Chosen::OnTheForge {
                forge: forge.into(),
                elsewhere: elsewhere.into(),
            },
            options: Vec::new(),
            otherwise: Vec::new(),
        }
    }

    /// Appends an option to this decision.
    #[must_use]
    pub fn option(mut self, option: DecisionOption) -> Self {
        self.options.push(option);
        self
    }

    /// Appends a fallback `(command, description)` entry.
    #[must_use]
    pub fn otherwise(mut self, command: impl Into<String>, does: impl Into<String>) -> Self {
        self.otherwise.push((command.into(), does.into()));
        self
    }

    /// Returns the shell command for `option` when chosen locally via [`Chosen::Here`].
    #[must_use]
    pub fn command(&self, option: &DecisionOption) -> Option<String> {
        let Chosen::Here { commands } = &self.chosen else {
            return None;
        };
        commands.get(&option.id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::InAscii;

    #[test]
    fn decision_option_deduplicates_identical_label_and_looks_up_commands() {
        let same = DecisionOption::new("apply").label("apply");
        assert_eq!(same.said_label(), None);

        let distinct = DecisionOption::new("skip")
            .label("leave untouched — safe")
            .tradeoff("keeps existing export")
            .asks("reason");
        assert_eq!(distinct.said_label(), Some("leave untouched — safe"));

        let mut cmds = BTreeMap::new();
        cmds.insert("apply".into(), "kndo fix --only unused".into());
        let local = Decision::here(cmds)
            .option(same.clone())
            .option(distinct.clone())
            .otherwise("kndo baseline", "record current findings");
        assert_eq!(
            local.command(&same).as_deref(),
            Some("kndo fix --only unused")
        );
        assert_eq!(local.command(&distinct), None);

        let remote = Decision::on_the_forge("GitHub", "review on PR #42").option(same.clone());
        assert_eq!(remote.command(&same), None);

        let ascii = local.in_ascii();
        assert_eq!(
            ascii.options[1].said_label(),
            Some("leave untouched -- safe")
        );
    }
}
