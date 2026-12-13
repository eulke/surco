//! Pure Markdown rendering host for Surco: forge pages, size-budgeted pull
//! request descriptions, and split-safe chat channel messages.
//!
//! Three top-level functions cover every Markdown target:
//! - [`page`] for full GitHub-Flavored Markdown files, receipts, and PRs.
//! - [`description`] for size-limited forge descriptions that progressively
//!   omit code lines and fold bodies while noting what was omitted.
//! - [`chat`] for chat platforms (such as Slack `markdown` blocks) with
//!   message-length limits, outline diagrams, no HTML, and clean splits across
//!   code fences and tables.

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

pub mod v1;

use surco_core::{Doc, Leaves, Markup, Screen};

pub use surco_core::Leaves as Omitted;

/// Per-message character limits for [`chat`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Limits {
    /// Maximum characters in [`Message::markdown`] (for example 12,000 for Slack).
    pub markdown: usize,
    /// Maximum characters in [`Message::plain`] (for example 4,000 for screen readers).
    pub plain: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self::SLACK
    }
}

impl Limits {
    /// Standard Slack `markdown` block and accessible `text` fallback limits.
    pub const SLACK: Self = Self {
        markdown: 12_000,
        plain: 4_000,
    };

    /// Creates custom character limits for Markdown and plain text.
    #[must_use]
    pub const fn new(markdown: usize, plain: usize) -> Self {
        Self { markdown, plain }
    }
}

/// One chat message carrying both Markdown and its screen-reader plain text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Message {
    pub markdown: String,
    pub plain: String,
}

/// Renders `doc` as a full forge Markdown document (Mermaid diagrams and
/// `<details>` folds).
#[must_use]
pub fn page(doc: &Doc) -> String {
    doc.markup(&Markup::forge())
}

/// Renders a whole [`Screen`] as a forge Markdown document.
#[must_use]
pub fn page_screen(screen: &Screen) -> String {
    screen.markup(&Markup::forge())
}

/// Renders `doc` as a forge pull-request description under a character budget
/// `limit`, progressively omitting code lines and fold bodies when needed.
#[must_use]
pub fn description(doc: &Doc, limit: usize) -> String {
    for leaves in [Leaves::Everything, Leaves::NoCodeLines, Leaves::NoFolds] {
        let rendered = description_with(doc, leaves);
        if rendered.chars().count() <= limit {
            return rendered;
        }
    }
    description_with(doc, Leaves::NoFolds)
}

/// Renders `doc` as a forge pull-request description with an explicit [`Leaves`]
/// omission level.
#[must_use]
pub fn description_with(doc: &Doc, leaves: Leaves) -> String {
    let mut ctx = Markup::forge();
    ctx.description = true;
    ctx.code = leaves;
    doc.markup(&ctx)
}

/// Renders `doc` for a chat channel (outline diagrams, open title+body folds,
/// no HTML), packed into messages obeying `limits`.
///
/// Whole pieces stay together while they fit `limits.markdown`. A piece longer
/// than `limits.markdown` is split cleanly between lines, closing and reopening
/// any active code fence and repeating the header row of any split table. A
/// single line longer than `limits.markdown` is truncated with an ellipsis.
#[must_use]
pub fn chat(doc: &Doc, limits: Limits) -> Vec<Message> {
    let max_md = limits.markdown.max(8);
    let max_plain = limits.plain.max(8);

    let pieces = render_chat_pieces(doc);
    if pieces.is_empty() {
        return Vec::new();
    }

    let mut chunks: Vec<String> = Vec::new();
    let mut current = String::new();

    for piece in pieces {
        if piece.trim().is_empty() {
            continue;
        }
        let piece_len = piece.chars().count();
        if current.is_empty() && piece_len <= max_md {
            current = piece;
            continue;
        }
        let sep_len = if current.is_empty() { 0 } else { 2 };
        if current.chars().count() + sep_len + piece_len <= max_md {
            if !current.is_empty() {
                current.push_str("\n\n");
            }
            current.push_str(&piece);
            continue;
        }

        if !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }

        if piece_len <= max_md {
            current = piece;
        } else {
            let split = split_piece(&piece, max_md);
            if let Some((last, head)) = split.split_last() {
                chunks.extend_from_slice(head);
                current = last.clone();
            }
        }
    }

    if !current.is_empty() {
        chunks.push(current);
    }

    chunks
        .into_iter()
        .map(|markdown| {
            let plain = truncate_chars(&strip_markdown(&markdown), max_plain);
            Message { markdown, plain }
        })
        .collect()
}

fn render_chat_pieces(doc: &Doc) -> Vec<String> {
    doc.markup_pieces(&Markup::chat())
}

#[derive(Debug, Clone)]
struct OpenFence {
    marker: char,
    count: usize,
    opening_line: String,
}

#[derive(Debug, Clone)]
struct OpenTable {
    header_line: String,
    sep_line: String,
}

fn split_piece(piece: &str, max_md: usize) -> Vec<String> {
    let lines: Vec<&str> = piece.lines().collect();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut fence: Option<OpenFence> = None;
    let mut table: Option<OpenTable> = None;

    let mut i = 0usize;
    while i < lines.len() {
        let raw_line = lines[i];

        // Detect start of a pipe table (header + separator row) outside a fence.
        if fence.is_none()
            && table.is_none()
            && is_table_row(raw_line)
            && lines.get(i + 1).is_some_and(|next| is_table_sep(next))
        {
            let header = truncate_chars(raw_line, max_md);
            let sep = truncate_chars(lines[i + 1], max_md);
            let pair = format!("{header}\n{sep}");
            let needed = if buf.is_empty() {
                pair.chars().count()
            } else {
                buf.chars().count() + 1 + pair.chars().count()
            };
            if !buf.is_empty() && needed > max_md {
                out.push(std::mem::take(&mut buf));
            }
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(&pair);
            table = Some(OpenTable {
                header_line: header,
                sep_line: sep,
            });
            i += 2;
            continue;
        }

        // End of a pipe table if this line is no longer a table row.
        if table.is_some() && !is_table_row(raw_line) {
            table = None;
        }

        // Track code fence transitions.
        let mut closing_this_line = false;
        let mut opening_this_line: Option<OpenFence> = None;
        if let Some(open) = &fence {
            if is_closing_fence(raw_line, open.marker, open.count) {
                closing_this_line = true;
            }
        } else if let Some(opened) = parse_opening_fence(raw_line) {
            opening_this_line = Some(opened);
        }

        // Reserve room for closing fence when inside an active fence.
        let close_overhead = fence
            .as_ref()
            .filter(|_| !closing_this_line)
            .map_or(0, |f| 1 + f.count);

        let line_budget = max_md.saturating_sub(close_overhead).max(1);
        let line = truncate_chars(raw_line, line_budget);

        let extra = if buf.is_empty() {
            line.chars().count()
        } else {
            1 + line.chars().count()
        };

        if !buf.is_empty() && buf.chars().count() + extra + close_overhead > max_md {
            if let Some(open) = &fence {
                buf.push('\n');
                for _ in 0..open.count {
                    buf.push(open.marker);
                }
            }
            out.push(std::mem::take(&mut buf));

            // Reopen context in the new chunk.
            if let Some(open) = &fence {
                buf.push_str(&open.opening_line);
            } else if let Some(tbl) = &table {
                buf.push_str(&tbl.header_line);
                buf.push('\n');
                buf.push_str(&tbl.sep_line);
            }
        }

        // Re-check line length against remaining budget after prefix reopening.
        let prefix_len = if buf.is_empty() {
            0
        } else {
            buf.chars().count() + 1
        };
        let avail = max_md
            .saturating_sub(prefix_len)
            .saturating_sub(close_overhead)
            .max(1);
        let fitted = truncate_chars(&line, avail);

        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(&fitted);

        if closing_this_line {
            fence = None;
        } else if let Some(opened) = opening_this_line {
            fence = Some(opened);
        }

        i += 1;
    }

    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

fn parse_opening_fence(line: &str) -> Option<OpenFence> {
    let trimmed = line.trim_start();
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count < 3 {
        return None;
    }
    let rest = &trimmed[count..];
    if first == '`' && rest.contains('`') {
        return None;
    }
    Some(OpenFence {
        marker: first,
        count,
        opening_line: trimmed.to_string(),
    })
}

fn is_closing_fence(line: &str, marker: char, min_count: usize) -> bool {
    let trimmed = line.trim();
    let count = trimmed.chars().take_while(|&c| c == marker).count();
    count >= min_count && trimmed[count..].is_empty()
}

fn is_table_row(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.ends_with('|') && t.len() >= 2
}

fn is_table_sep(line: &str) -> bool {
    if !is_table_row(line) {
        return false;
    }
    let inner = &line.trim()[1..line.trim().len() - 1];
    inner.split('|').all(|cell| {
        let c = cell.trim();
        !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')) && c.contains('-')
    })
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn strip_markdown(md: &str) -> String {
    let mut out_lines = Vec::new();
    let mut in_fence = false;
    for raw in md.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            out_lines.push(raw.to_string());
            continue;
        }
        if is_table_sep(trimmed) {
            continue;
        }
        let mut line = trimmed.trim_start_matches('#').trim_start().to_string();
        if is_table_row(&line) {
            line = line[1..line.len() - 1]
                .split('|')
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("  ");
        }
        let cleaned = strip_inline_markup(&line);
        out_lines.push(cleaned);
    }
    out_lines.join("\n").trim().to_string()
}

fn strip_inline_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '[' {
            // Look for `[label](url)` -> `label`
            if let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']') {
                let b_end = i + 1 + close_bracket;
                if chars.get(b_end + 1) == Some(&'(')
                    && let Some(close_paren) = chars[b_end + 2..].iter().position(|&c| c == ')')
                {
                    let label: String = chars[i + 1..b_end].iter().collect();
                    out.push_str(&strip_inline_markup(&label));
                    i = b_end + 2 + close_paren + 1;
                    continue;
                }
            }
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            continue;
        }
        if chars[i] == '_' && chars.get(i + 1) == Some(&'_') {
            i += 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::components::{
        Cell, Code, Column, Fold, Headline, Holds, Prose, Row, Section, Table,
    };
    use surco_core::diagram::{Diagram, Direction, Edge, Flowchart, Node};
    use surco_core::{Doc, Line, Mark};

    #[test]
    fn page_and_description_respect_leaves_and_mermaid() {
        let chart = Flowchart::new(Direction::Right)
            .with_node(Node::new("a", "Build"))
            .with_node(Node::new("b", "Ship"))
            .with_edge(Edge::new(0, 1));
        let doc = Doc::new()
            .with(Headline::new(Mark::Done, "release", "ready"))
            .with(Code::whole(
                "src/lib.rs",
                None,
                "let x = 1;\nlet y = 2;\nlet z = 3;",
            ))
            .with(Fold::new(
                Section::new(Line::new().plain("details")).with(Prose::new("hidden body")),
            ))
            .with(Diagram::from(chart));

        let full = page(&doc);
        assert!(full.contains("```mermaid"));
        assert!(full.contains("<details>"));
        assert!(full.contains("let x = 1;"));

        let no_code = description_with(&doc, Leaves::NoCodeLines);
        assert!(!no_code.contains("let x = 1;"));

        let tight = description(&doc, 60);
        assert!(!tight.contains("hidden body"));
    }

    #[test]
    fn chat_splits_cleanly_across_code_fence_and_table_with_no_html() {
        let code = (1..=12)
            .map(|n| format!("line_{n:02}();"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut table = Table::new(vec![
            Column::new("Step", Holds::Words),
            Column::new("Result", Holds::Words),
        ]);
        for n in 1..=8 {
            table.rows.push(Row::new(vec![
                Cell::plain(format!("step-{n}")),
                Cell::plain(format!("ok-{n}")),
            ]));
        }
        let doc = Doc::new()
            .with(Code::whole("src/main.rs", None, &code))
            .with(table)
            .with(Fold::new(
                Section::new(Line::new().plain("notes")).with(Prose::new("kept open")),
            ));

        let messages = chat(&doc, Limits::new(110, 80));
        assert!(
            messages.len() >= 3,
            "expected multiple chat messages: {messages:#?}"
        );
        for msg in &messages {
            assert!(
                msg.markdown.chars().count() <= 110,
                "md exceeded: {}",
                msg.markdown
            );
            assert!(
                msg.plain.chars().count() <= 80,
                "plain exceeded: {}",
                msg.plain
            );
            assert!(
                !msg.markdown.contains("<details>"),
                "chat must emit no HTML"
            );
            // Every opened code fence in a message must be closed in the same message.
            let fence_count = msg
                .markdown
                .lines()
                .filter(|l| l.trim().starts_with("```"))
                .count();
            assert_eq!(fence_count % 2, 0, "unclosed fence in:\n{}", msg.markdown);
        }
        // Split table chunks must repeat the table header.
        let table_chunks: Vec<&Message> = messages
            .iter()
            .filter(|m| m.markdown.contains("step-"))
            .collect();
        assert!(
            table_chunks.len() >= 2,
            "expected table to split across messages"
        );
        for chunk in table_chunks {
            assert!(
                chunk.markdown.contains("| Step | Result |"),
                "split table missing repeated header:\n{}",
                chunk.markdown
            );
        }
    }

    #[test]
    fn chat_truncates_single_oversized_line_with_ellipsis() {
        let doc = Doc::new().with(Prose::new("a".repeat(200)));
        let messages = chat(&doc, Limits::new(40, 25));
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].markdown.chars().count(), 40);
        assert!(messages[0].markdown.ends_with('…'));
        assert_eq!(messages[0].plain.chars().count(), 25);
        assert!(messages[0].plain.ends_with('…'));
    }
}
