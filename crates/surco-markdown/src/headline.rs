//! A document's headlines and title as Markdown: the headline it opens with,
//! the headlines under it, and the title that names it.

use surco_core::components::{Headline, Title};

use super::text::{line as render_line, plain_text};
use super::{GLYPHS, Page};

/// A headline under a document's first block, a heading of the second level
/// over what it says.
pub(super) fn headline(headline: &Headline) -> String {
    format!("## {}", said(headline))
}

/// A document's first headline: in a file, a heading of the first level over
/// what it says; in a description, a line of its own with its subject in bold,
/// since the forge's title heads the page.
pub(super) fn first(headline: &Headline, page: Page) -> String {
    match page.description {
        true => {
            let subject = if headline.subject.trim().is_empty() {
                String::new()
            } else {
                format!("**{}**", plain_text(headline.subject.trim()))
            };
            said_with(headline, &subject)
        }
        false => format!("# {}", said(headline)),
    }
}

/// A document's title: a heading of the first level in a file, and one of the
/// second in a description, under the title the forge draws.
pub(super) fn title(title: &Title, page: Page) -> String {
    let level = match page.description {
        true => 2,
        false => 1,
    };
    let rendered = title_line(title);
    if rendered.trim().is_empty() {
        return String::new();
    }
    format!("{} {}", "#".repeat(level), rendered.trim())
}

/// A title on one line: its name's inline spans, then its facts after a colon,
/// a comma apart, when it has any.
fn title_line(title: &Title) -> String {
    let name = render_line(&title.name);
    if title.facts.is_empty() {
        return name;
    }
    let facts: Vec<String> = title.facts.iter().map(|fact| plain_text(fact)).collect();
    if name.is_empty() {
        facts.join(", ")
    } else {
        format!("{name}: {}", facts.join(", "))
    }
}

/// What a headline says: its mark, its subject, its word and the facts beside
/// it, and what names it.
fn said(headline: &Headline) -> String {
    said_with(headline, &plain_text(&headline.subject))
}

/// What a headline says, with its subject given already written. The caller
/// writes the subject through `plain_text`, since it may sit in bold; each
/// word after it goes through `plain_text` here, so a sign HTML would read as
/// a tag is read as written.
fn said_with(headline: &Headline, subject: &str) -> String {
    let sep = GLYPHS.sep();
    let mut parts = Vec::new();
    if !subject.trim().is_empty() {
        parts.push(subject.trim().to_string());
    }
    if !headline.said.trim().is_empty() {
        parts.push(plain_text(&headline.said));
    }
    for fact in headline.facts.iter().chain(&headline.edge) {
        if !fact.trim().is_empty() {
            parts.push(plain_text(fact));
        }
    }
    let mark = GLYPHS.mark(headline.mark);
    if parts.is_empty() {
        mark.to_string()
    } else {
        format!("{mark} {}", parts.join(&format!(" {sep} ")))
    }
}
