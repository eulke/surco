//! Embedded Markdown (`Block::Markdown`) rendering with Mermaid diagram
//! splitting, headings, lists, blockquotes, pipe blocks, and syntax-colored code fences.

mod prose;

use surco_core::code::{Fences, Language, heading_level, highlighted, painted};
use surco_core::diagram::split::{Part, parts};

use super::{diagram, text};
use prose::{list_item, marked_spans, spans};

/// Renders embedded Markdown into `<div class="written">...</div>`, splitting
/// Mermaid fences into SVG diagrams.
pub(super) fn markdown(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let blocks: Vec<String> = parts(&normalized)
        .iter()
        .map(|part| match part {
            Part::Text(said) => blocks_of(said),
            Part::Diagram(diagram) => diagram::diagram(diagram),
        })
        .collect();
    let said = blocks.join("\n");
    match said.trim().is_empty() {
        true => String::new(),
        false => format!("<div class=\"written\">{said}</div>"),
    }
}

fn blocks_of(source: &str) -> String {
    let mut page = Page {
        fences: Fences::of(source),
        ..Page::default()
    };
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        page.read(source, at, line.trim_end_matches(['\n', '\r']));
        at += line.len();
    }
    page.done()
}

#[derive(Default)]
struct Page {
    blocks: Vec<String>,
    open: Open,
    fences: Fences,
}

#[derive(Default)]
enum Open {
    #[default]
    Nothing,
    Paragraph(String),
    List {
        ordered: bool,
        items: Vec<String>,
    },
    Lines(Vec<String>),
    Fence(Fenced),
}

struct Fenced {
    language: Option<Language>,
    closing: Option<usize>,
    next: usize,
    indent: usize,
    lines: Vec<String>,
}

impl Page {
    fn read(&mut self, source: &str, at: usize, line: &str) {
        if matches!(&self.open, Open::Fence(fenced) if at >= fenced.next) {
            self.close();
        }
        if matches!(self.open, Open::Fence(_)) {
            return self.code(at, line);
        }
        let trimmed = line.trim();
        let marks = at + line.len() - line.trim_start().len();
        let opened = self.fences.at(marks).map(|fence| Fenced {
            language: Language::named(&source[fence.info.clone()]),
            closing: fence.closing.as_ref().map(|closing| closing.start),
            next: fence.next,
            indent: fence.indent,
            lines: Vec::new(),
        });
        if let Some(fenced) = opened {
            self.close();
            self.open = Open::Fence(fenced);
            return;
        }
        if trimmed.is_empty() {
            self.close();
            return;
        }
        match list_item(trimmed) {
            Some(("", heading)) => self.heading(trimmed, heading),
            Some((mark, _)) => self.item(trimmed, mark),
            None => self.plain(line, trimmed),
        }
    }

    fn code(&mut self, at: usize, line: &str) {
        let Open::Fence(fenced) = &mut self.open else {
            return;
        };
        let closes = fenced
            .closing
            .is_some_and(|marks| (at..=at + line.len()).contains(&marks));
        if closes {
            self.close();
        } else {
            let lead = line.len() - line.trim_start_matches(' ').len();
            fenced
                .lines
                .push(line[lead.min(fenced.indent)..].to_string());
        }
    }

    fn heading(&mut self, trimmed: &str, heading: &str) {
        self.close();
        let level = heading_level(trimmed).unwrap_or(1).clamp(1, 6);
        let words = marked_spans(trimmed, trimmed.len() - heading.len());
        self.blocks
            .push(format!("<h{level}>{}</h{level}>", text::line(&words)));
    }

    fn item(&mut self, trimmed: &str, mark: &str) {
        let ordered = mark.starts_with(|ch: char| ch.is_ascii_digit());
        let item = format!(
            "<li>{}</li>",
            text::line(&marked_spans(trimmed, mark.len()))
        );
        if let Open::List {
            ordered: open,
            items,
        } = &mut self.open
            && *open == ordered
        {
            items.push(item);
            return;
        }
        self.close();
        self.open = Open::List {
            ordered,
            items: vec![item],
        };
    }

    fn plain(&mut self, line: &str, trimmed: &str) {
        if let Some(quoted) = trimmed.strip_prefix("> ") {
            self.quote(quoted);
        } else if trimmed.starts_with('|') {
            self.run_line(line);
        } else {
            self.paragraph(trimmed);
        }
    }

    fn quote(&mut self, quoted: &str) {
        self.close();
        self.blocks.push(format!(
            "<blockquote>{}</blockquote>",
            text::line(&spans(quoted))
        ));
    }

    fn run_line(&mut self, line: &str) {
        if let Open::Lines(lines) = &mut self.open {
            lines.push(text::esc(line));
            return;
        }
        self.close();
        self.open = Open::Lines(vec![text::esc(line)]);
    }

    fn paragraph(&mut self, trimmed: &str) {
        if let Open::Paragraph(said) = &mut self.open {
            said.push_str(trimmed);
            said.push(' ');
            return;
        }
        self.close();
        self.open = Open::Paragraph(format!("{trimmed} "));
    }

    fn close(&mut self) {
        let drawn = match std::mem::take(&mut self.open) {
            Open::Nothing => None,
            Open::Paragraph(said) => Some(format!("<p>{}</p>", text::line(&spans(said.trim())))),
            Open::List { ordered, items } => {
                let tag = if ordered { "ol" } else { "ul" };
                Some(format!("<{tag}>{}</{tag}>", items.concat()))
            }
            Open::Lines(lines) => Some(format!("<pre class=\"lines\">{}</pre>", lines.join("\n"))),
            Open::Fence(fenced) => code_block(fenced),
        };
        self.blocks.extend(drawn);
    }

    fn done(mut self) -> String {
        self.close();
        self.blocks.join("\n")
    }
}

fn code_block(fenced: Fenced) -> Option<String> {
    if fenced.lines.is_empty() {
        return None;
    }
    let source = fenced.lines.join("\n");
    let colored = highlighted(&source, fenced.language);
    let mut start = 0;
    let lines: Vec<String> = fenced
        .lines
        .iter()
        .map(|line| {
            let range = start..start + line.len();
            start = range.end + 1;
            text::line(&painted(&source, range, &colored))
        })
        .collect();
    Some(format!("<pre class=\"code\">{}</pre>", lines.join("\n")))
}
