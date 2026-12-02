//! The end of what a command printed, and where the rest is.

use surco_core::components::{Evidence, Whole};
use surco_core::text::counted;
use surco_core::width::{INDENT, cell_width, truncate};
use surco_core::{Hidden, Line, Look, Tone};

pub(super) fn lines(evidence: &Evidence, look: &Look) -> Vec<Line> {
    let gutter = format!("{INDENT}{} ", look.glyphs.gutter());
    let room = look.width.cells().saturating_sub(cell_width(&gutter));
    let skipped = evidence.above();
    let counted_above = evidence
        .cut()
        .then(|| Line::hidden(skipped, Hidden::Above, look.glyphs))
        .flatten()
        .map(|count| Line::new().push(Tone::Muted, gutter.as_str()).then(count));
    let quoted = evidence.quoted().iter().map(|said| {
        Line::new()
            .push(Tone::Muted, gutter.as_str())
            .plain(truncate(said, room, look.glyphs).trim_end())
    });
    let mut out: Vec<Line> = counted_above.into_iter().chain(quoted).collect();
    let mut rest: Vec<Line> = Vec::new();
    if skipped > 0 && !evidence.cut() {
        rest.push(Line::new().push(Tone::Muted, format!("{} above", counted(skipped, "line"))));
    }
    if let Some(whole) = &evidence.whole {
        let said = Line::new().push(Tone::Muted, "whole output: ");
        rest.push(match whole {
            Whole::File { shown, path } => said.path(shown.as_str(), path),
            Whole::Command(command) => said.push(Tone::Strong, command.as_str()),
        });
    }
    let sep = look.glyphs.spaced_sep();
    let joined = rest.iter().map(Line::text).collect::<Vec<_>>().join(&sep);
    let room = look.width.cells().saturating_sub(cell_width(INDENT));
    match cell_width(&joined) <= room {
        true if !rest.is_empty() => {
            let mut line = Line::new().plain(INDENT);
            for (at, part) in rest.into_iter().enumerate() {
                if at > 0 {
                    line = line.push(Tone::Muted, sep.as_str());
                }
                line = line.then(part);
            }
            out.push(line);
        }
        _ => out.extend(rest.into_iter().map(|part| part.under(INDENT))),
    }
    out
}
