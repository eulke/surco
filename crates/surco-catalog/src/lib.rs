//! Canonical story catalog for Surco, shared by `surco-test`, `surco-studio`,
//! and downstream consumers.
//!
//! Pure and platform-independent: compiles for native targets and
//! `wasm32-unknown-unknown` with zero IO or host dependencies.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod apps;
pub mod asked;
pub mod composition;
pub mod document;
pub mod drawing;
pub mod facts;
pub mod state;
pub mod story;
pub mod studio;

pub use apps::{CanvasApp, Catalog200App, InteractiveFormApp};
pub use drawing::large_benchmark_chart;
pub use story::{
    BoxedPrompt, ErasedApp, ErasedPerformer, ErasedPrompt, Family, NoopErasedPerformer, PureApp,
    RunningStoryApp, RunningStoryPerformer, Story, StoryEffect, StoryKind, StoryNews,
};
pub use studio::StudioApp;

/// Returns all canonical Surco stories across every family and story kind.
#[must_use]
pub fn catalog() -> Vec<Story> {
    let mut all = Vec::new();
    all.extend(facts::stories());
    all.extend(document::stories());
    all.extend(state::stories());
    all.extend(composition::stories());
    all.extend(asked::stories());
    all.extend(drawing::stories());
    all.extend(apps::stories());
    all
}

/// Finds a story by its stable identifier (e.g. `"facts/headline"`).
#[must_use]
pub fn find(id: &str) -> Option<Story> {
    catalog().into_iter().find(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use surco_core::{Boxes, Cells, Markup};

    #[test]
    fn catalog_ids_are_unique_and_every_document_story_renders_in_all_three_media() {
        let stories = catalog();
        assert!(!stories.is_empty());
        let mut seen = BTreeSet::new();
        for story in &stories {
            assert!(seen.insert(story.id), "duplicate story id: {}", story.id);
            if let StoryKind::Document(build) = story.kind {
                let doc = build();
                let cells = doc.cells(&Cells::unicode(100));
                let md = doc.markup(&Markup::forge());
                let boxes = doc.boxes(&Boxes::default());
                assert!(!cells.is_empty(), "{} produced empty cells", story.id);
                assert!(!md.is_empty(), "{} produced empty markdown", story.id);
                assert!(
                    !boxes.outline().is_empty(),
                    "{} produced empty boxes",
                    story.id
                );
            }
        }
    }
}
