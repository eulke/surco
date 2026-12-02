//! A caution, what it means and what fixes it.

use surco_core::components::{Concern, Marked};
use surco_core::width::{INDENT, LABEL_WIDTH, cell_width};
use surco_core::{Line, Look, Mark};

pub(super) fn lines(concern: &Concern, look: &Look) -> Vec<Line> {
    let mut lines = super::document::marked_lines(
        &Marked {
            mark: Mark::Caution,
            items: vec![concern.fact.clone()],
        },
        look,
    );
    let step = cell_width(&look.glyphs.mark(Mark::Caution).to_string()) + 1;
    let label_at = step + cell_width(INDENT);
    lines.extend(super::checklist::hangers(
        (Some(concern.so.as_str()), Some(&concern.fix)),
        label_at,
        label_at + LABEL_WIDTH + 1,
        (look, super::Values::Wrapped),
    ));
    lines
}
