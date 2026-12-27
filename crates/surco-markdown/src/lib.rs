//! Pure GitHub-Flavored Markdown, budgeted description, and split-safe chat
//! renderer over portable [`Document`] trees (`wasm32`-clean).

#![deny(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
#![cfg_attr(test, allow(clippy::unreachable))]

mod meter;

use core::fmt::Write;

use surco_core::doc::{
    Block, ChartSpec, CodeLine, ColumnAlign, Document, KeyValueRow, ListItem, ProgressKind,
    TableColumn, TableRow,
};
use surco_core::link::Target;
use surco_core::text::{CodeLineRole, HeadingLevel, RichText, TextRun};
use surco_tokens::Tone;

/// Per-message character limits for [`chat`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Limits {
    /// Maximum Unicode scalar characters in [`Message::markdown`] (12,000 for Slack).
    pub markdown: usize,
    /// Maximum Unicode scalar characters in [`Message::plain`] (4,000 for screen readers).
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

    /// Creates identical character limits for both Markdown and plain text.
    #[must_use]
    pub const fn uniform(limit: usize) -> Self {
        Self {
            markdown: limit,
            plain: limit,
        }
    }
}

/// One chat message carrying both Markdown and its screen-reader plain text.
///
/// The plain text leaves out the bars of a meter and of a comparison.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Message {
    pub markdown: String,
    pub plain: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenderMode {
    Forge,
    Chat,
}

/// Renders a portable [`Document`] as full GitHub-Flavored Markdown (alerts,
/// pipe-escaped tables, fenced code blocks, `<details>` folds, accessible
/// chart tables, and Mermaid graph blocks).
#[must_use]
pub fn page(doc: &Document) -> String {
    render_pieces(doc, RenderMode::Forge).join("\n\n")
}

/// Renders `doc` as GitHub-Flavored Markdown strictly bounded to at most
/// `max_chars` Unicode scalar characters (`chars().count()`), guaranteeing that
/// every opened `<details>` tag and fenced code block is cleanly closed within
/// the budget and appending `"… (+N more)"` when truncated.
#[must_use]
pub fn description(doc: &Document, max_chars: usize) -> String {
    let full = page(doc);
    if full.chars().count() <= max_chars {
        return full;
    }
    if max_chars == 0 {
        return String::new();
    }

    let lines: Vec<&str> = full.lines().collect();
    let total = lines.len();
    let mut buf = String::new();
    let mut buf_chars = 0usize;
    let mut open_fence: Option<(String, char, usize)> = None;
    let mut open_details: Vec<String> = Vec::new();
    let mut taken = 0usize;

    for (idx, &line) in lines.iter().enumerate() {
        let (next_fence, next_details) =
            advance_state(line, open_fence.clone(), open_details.clone());
        let remaining_after = total.saturating_sub(idx + 1);
        let close_overhead = closing_overhead(next_fence.as_ref(), &next_details);
        let suffix_len = if remaining_after > 0 {
            let suffix = format!("… (+{remaining_after} more)");
            1 + suffix.chars().count()
        } else {
            0
        };
        let sep = usize::from(!buf.is_empty());
        let line_chars = line.chars().count();

        if buf_chars + sep + line_chars + close_overhead + suffix_len <= max_chars {
            if !buf.is_empty() {
                buf.push('\n');
                buf_chars += 1;
            }
            buf.push_str(line);
            buf_chars += line_chars;
            open_fence = next_fence;
            open_details = next_details;
            taken = idx + 1;
        } else {
            break;
        }
    }

    // Close any active code fence and open `<details>` tags deterministically.
    if let Some((prefix, marker, count)) = open_fence {
        if !buf.is_empty() {
            buf.push('\n');
            buf_chars += 1;
        }
        buf.push_str(&prefix);
        buf_chars += prefix.chars().count();
        for _ in 0..count {
            buf.push(marker);
            buf_chars += 1;
        }
    }
    for prefix in open_details.into_iter().rev() {
        if !buf.is_empty() {
            buf.push('\n');
            buf_chars += 1;
        }
        buf.push_str(&prefix);
        buf_chars += prefix.chars().count();
        buf.push_str("</details>");
        buf_chars += 10;
    }

    let omitted = total.saturating_sub(taken);
    if omitted > 0 {
        let suffix = format!("… (+{omitted} more)");
        let sep = usize::from(!buf.is_empty());
        let needed = sep + suffix.chars().count();
        if buf_chars + needed <= max_chars {
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(&suffix);
        } else if buf.is_empty() {
            // Very small `max_chars`: fit truncated suffix directly with zero open tags.
            return truncate_chars(&suffix, max_chars);
        }
    }

    debug_assert!(buf.chars().count() <= max_chars);
    buf
}

fn strip_blockquote_prefix(line: &str) -> (String, &str) {
    let mut rest = line.trim_start();
    let mut depth = 0usize;
    while let Some(after) = rest.strip_prefix('>') {
        depth += 1;
        rest = after.trim_start();
    }
    let prefix = if depth == 0 {
        String::new()
    } else {
        "> ".repeat(depth)
    };
    (prefix, rest.trim_end())
}

fn advance_state(
    line: &str,
    mut fence: Option<(String, char, usize)>,
    mut details: Vec<String>,
) -> (Option<(String, char, usize)>, Vec<String>) {
    let (bq_prefix, trimmed) = strip_blockquote_prefix(line);
    if let Some((open_prefix, marker, count)) = &fence {
        if bq_prefix == *open_prefix && is_closing_fence(trimmed, *marker, *count) {
            fence = None;
        }
    } else if let Some(opened) = parse_opening_fence(trimmed) {
        fence = Some((bq_prefix, opened.marker, opened.count));
    } else {
        // Track `<details...>` opens and `</details>` closes, including same-line pairs.
        let mut scan = trimmed;
        while !scan.is_empty() {
            let next_open = find_details_open(scan);
            let next_close = scan.find("</details>");
            match (next_open, next_close) {
                (Some((o, end_gt)), Some(c)) if o < c => {
                    details.push(bq_prefix.clone());
                    scan = &scan[end_gt + 1..];
                }
                (_, Some(c)) => {
                    let _ = details.pop();
                    scan = &scan[c + "</details>".len()..];
                }
                (Some((_, end_gt)), None) => {
                    details.push(bq_prefix.clone());
                    scan = &scan[end_gt + 1..];
                }
                (None, None) => break,
            }
        }
    }
    (fence, details)
}

fn find_details_open(scan: &str) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    while let Some(pos) = scan[offset..].find("<details") {
        let start = offset + pos;
        let after = &scan[start + "<details".len()..];
        let valid_boundary = after
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c.is_whitespace());
        if valid_boundary && let Some(gt) = scan[start..].find('>') {
            return Some((start, start + gt));
        }
        offset = start + "<details".len();
    }
    None
}

fn closing_overhead(fence: Option<&(String, char, usize)>, details: &[String]) -> usize {
    let fence_len = fence.map_or(0, |(prefix, _, count)| 1 + prefix.chars().count() + count);
    let details_len: usize = details.iter().fold(0usize, |acc, prefix| {
        acc.saturating_add(11 + prefix.chars().count())
    });
    fence_len.saturating_add(details_len)
}

/// Renders `doc` for chat platforms (no raw HTML, outline graphs, split-safe
/// code fences and repeated table headers) packed into [`Message`]s obeying `limits`.
///
/// Effective markdown and plain-text budgets are floored at `8` characters so
/// truncation ellipses and minimal delimiters remain representable.
#[must_use]
pub fn chat(doc: &Document, limits: Limits) -> Vec<Message> {
    let max_md = limits.markdown.max(8);
    let max_plain = limits.plain.max(8);

    let pieces = render_pieces(doc, RenderMode::Chat);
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
            chunks.push(core::mem::take(&mut current));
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
        .map(|chunk| Message {
            plain: truncate_chars(&strip_markdown(&chunk), max_plain),
            markdown: chunk.replace(meter::DRAWING, "`"),
        })
        .collect()
}

fn render_pieces(doc: &Document, mode: RenderMode) -> Vec<String> {
    let mut pieces = Vec::new();
    if let Some(title) = &doc.title
        && !title.is_empty()
    {
        let mut hdr = format!("# {title}");
        if let Some(sub) = &doc.subtitle
            && !sub.is_empty()
        {
            hdr.push_str("\n\n");
            hdr.push_str(&render_rich_text(sub, mode));
        }
        pieces.push(hdr);
    } else if let Some(sub) = &doc.subtitle
        && !sub.is_empty()
    {
        pieces.push(render_rich_text(sub, mode));
    }

    if !doc.metadata.is_empty() {
        pieces.push(render_key_value(&doc.metadata, mode));
    }

    for block in &doc.blocks {
        let rendered = render_block(block, mode, 1);
        if !rendered.trim().is_empty() {
            pieces.push(rendered);
        }
    }
    pieces
}

fn render_block(block: &Block, mode: RenderMode, heading_depth: u8) -> String {
    match block {
        Block::Empty => String::new(),
        Block::Section {
            level,
            title,
            subtitle,
            children,
        } => {
            let rank = level.map_or(heading_depth, HeadingLevel::as_u8).clamp(1, 6);
            let hashes = "#".repeat(usize::from(rank));
            let mut parts = vec![format!("{hashes} {}", render_rich_text(title, mode))];
            if let Some(sub) = subtitle
                && !sub.is_empty()
            {
                parts.push(format!("*{}*", render_rich_text(sub, mode)));
            }
            let child_depth = rank.saturating_add(1).min(6);
            for child in children {
                let s = render_block(child, mode, child_depth);
                if !s.trim().is_empty() {
                    parts.push(s);
                }
            }
            parts.join("\n\n")
        }
        Block::Paragraph { content, .. } => render_rich_text(content, mode),
        Block::List { ordered, items } => render_list(*ordered, items, mode, 0),
        Block::KeyValue { rows } => render_key_value(rows, mode),
        Block::Table {
            caption,
            columns,
            rows,
            empty,
        } => render_table(caption.as_deref(), columns, rows, empty.as_deref(), mode),
        Block::CodeBlock {
            title,
            caption,
            language,
            lines,
        } => render_code_block(
            title.as_deref(),
            caption.as_deref(),
            language.as_deref(),
            lines,
            mode,
        ),
        Block::Callout {
            tone, title, body, ..
        } => render_callout(*tone, title.as_ref(), body, mode, heading_depth),
        Block::BadgeRow { badges } => badges
            .iter()
            .map(|b| inline_code_span(&b.label))
            .collect::<Vec<_>>()
            .join(" "),
        Block::Progress { kind } => match kind {
            ProgressKind::Bar { value, label, .. } => {
                let pct = match value {
                    Some(v) if v.is_finite() => {
                        format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
                    }
                    _ => String::from("in progress"),
                };
                if label.is_empty() {
                    pct
                } else {
                    format!("**{label}**: {pct}")
                }
            }
            ProgressKind::Segmented {
                label,
                denominator,
                segments,
                ..
            } => {
                let total: u64 = segments
                    .iter()
                    .fold(0u64, |acc, s| acc.saturating_add(s.count));
                let denom = (*denominator).max(total);
                let breakdown = segments
                    .iter()
                    .map(|s| format!("{} {}", s.label, s.count))
                    .collect::<Vec<_>>()
                    .join(", ");
                if label.is_empty() {
                    format!("{total}/{denom} ({breakdown})")
                } else {
                    format!("**{label}**: {total}/{denom} ({breakdown})")
                }
            }
        },
        Block::Meter(meter) => meter::render_meter(meter, mode),
        Block::Bars(bars) => meter::render_bars(bars, mode),
        Block::Divider { label } => match label {
            Some(l) if !l.is_empty() => format!("---\n\n*{l}*"),
            _ => String::from("---"),
        },
        Block::Disclosure {
            summary,
            open,
            body,
        } => {
            let sum_text = render_rich_text(summary, mode);
            let inner = body
                .iter()
                .map(|b| render_block(b, mode, heading_depth))
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            match mode {
                RenderMode::Forge => {
                    let open_attr = if *open { " open" } else { "" };
                    let escaped_sum = escape_html_summary(&sum_text);
                    if inner.is_empty() {
                        format!(
                            "<details{open_attr}>\n<summary>{escaped_sum}</summary>\n</details>"
                        )
                    } else {
                        format!(
                            "<details{open_attr}>\n<summary>{escaped_sum}</summary>\n\n{inner}\n\n</details>"
                        )
                    }
                }
                RenderMode::Chat => {
                    if inner.is_empty() {
                        format!("**{sum_text}**")
                    } else {
                        format!("**{sum_text}**\n\n{inner}")
                    }
                }
            }
        }
        Block::Chart(spec) => render_chart(spec, mode),
        Block::Graph(spec) => match mode {
            RenderMode::Forge => {
                let mut out = String::new();
                if let Some(title) = &spec.title {
                    let _ = writeln!(out, "**{title}**\n");
                }
                let mermaid = spec.to_mermaid();
                let fence = "`".repeat(longest_backtick_run(&mermaid).max(2) + 1);
                let _ = writeln!(out, "{fence}mermaid");
                out.push_str(&mermaid);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&fence);
                out
            }
            RenderMode::Chat => {
                let mut lines = Vec::new();
                if let Some(title) = &spec.title {
                    lines.push(format!("**{title}**"));
                }
                for item in spec.outline() {
                    lines.push(format!("- {item}"));
                }
                lines.join("\n")
            }
        },
        Block::AtDepth { child, .. } => render_block(child, mode, heading_depth),
    }
}

fn render_chart(spec: &ChartSpec, mode: RenderMode) -> String {
    let table = spec.to_table();
    let rendered = render_block(&table, mode, 2);
    match &spec.subtitle {
        Some(sub) if !sub.is_empty() => {
            if rendered.is_empty() {
                format!("*{sub}*")
            } else if let Some((first, rest)) = rendered.split_once("\n\n") {
                format!("{first}\n\n*{sub}*\n\n{rest}")
            } else {
                format!("*{sub}*\n\n{rendered}")
            }
        }
        _ => rendered,
    }
}

fn render_list(ordered: bool, items: &[ListItem], mode: RenderMode, indent: usize) -> String {
    let mut lines = Vec::new();
    let pad = " ".repeat(indent);
    for (idx, item) in items.iter().enumerate() {
        let bullet = if ordered {
            format!("{}. ", idx + 1)
        } else {
            String::from("- ")
        };
        let check = match item.checked {
            Some(true) => "[x] ",
            Some(false) => "[ ] ",
            None => "",
        };
        lines.push(format!(
            "{pad}{bullet}{check}{}",
            render_rich_text(&item.content, mode)
        ));
        for child in &item.children {
            let child_md = match child {
                Block::List {
                    ordered: c_ord,
                    items: c_items,
                } => render_list(*c_ord, c_items, mode, indent + 2),
                other => {
                    let rendered = render_block(other, mode, 3);
                    rendered
                        .lines()
                        .map(|l| format!("{}  {l}", pad))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            };
            if !child_md.trim().is_empty() {
                lines.push(child_md);
            }
        }
    }
    lines.join("\n")
}

fn render_key_value(rows: &[KeyValueRow], mode: RenderMode) -> String {
    rows.iter()
        .map(|row| {
            let mut line = format!("- **{}**: {}", row.key, render_rich_text(&row.value, mode));
            if let Some(hint) = &row.hint
                && !hint.is_empty()
            {
                let _ = write!(line, " ({hint})");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_table(
    caption: Option<&str>,
    columns: &[TableColumn],
    rows: &[TableRow],
    empty: Option<&str>,
    mode: RenderMode,
) -> String {
    let mut out = String::new();
    if let Some(cap) = caption
        && !cap.is_empty()
    {
        let _ = writeln!(out, "*{cap}*\n");
    }
    if rows.is_empty() {
        out.push_str(empty.unwrap_or("No entries."));
        return out;
    }
    if columns.is_empty() {
        return out;
    }

    out.push('|');
    for col in columns {
        let _ = write!(out, " {} |", escape_table_cell(&col.title, mode));
    }
    out.push('\n');

    out.push('|');
    for col in columns {
        let sep = match col.align {
            ColumnAlign::Left => ":---",
            ColumnAlign::Center => ":---:",
            ColumnAlign::Right => "---:",
        };
        let _ = write!(out, " {sep} |");
    }

    for row in rows {
        out.push('\n');
        out.push('|');
        for ci in 0..columns.len() {
            let cell = row
                .cells
                .get(ci)
                .map(|rt| render_rich_text(rt, mode))
                .unwrap_or_default();
            let _ = write!(out, " {} |", escape_table_cell(&cell, mode));
        }
    }
    out
}

fn escape_table_cell(raw: &str, mode: RenderMode) -> String {
    let nl_replacement = match mode {
        RenderMode::Forge => "<br>",
        RenderMode::Chat => "; ",
    };
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '|' => out.push_str("\\|"),
            '\n' => out.push_str(nl_replacement),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn render_code_block(
    title: Option<&str>,
    caption: Option<&str>,
    language: Option<&str>,
    lines: &[CodeLine],
    mode: RenderMode,
) -> String {
    let has_diff = lines
        .iter()
        .any(|l| matches!(l.role, CodeLineRole::Added | CodeLineRole::Removed));
    let mut body_lines = Vec::with_capacity(lines.len());
    let mut notes = Vec::new();
    for (idx, cl) in lines.iter().enumerate() {
        let plain = cl.line.plain_text();
        let prefix = if has_diff {
            match cl.role {
                CodeLineRole::Added => "+",
                CodeLineRole::Removed => "-",
                CodeLineRole::Folded => " ",
                CodeLineRole::Context => " ",
            }
        } else {
            ""
        };
        body_lines.push(format!("{prefix}{plain}"));
        if let Some(note) = &cl.note
            && !note.is_empty()
        {
            let line_label = cl
                .head
                .or(cl.number)
                .or(cl.base)
                .unwrap_or((idx + 1) as u32);
            notes.push(format!(
                "> Line {line_label}: {}",
                render_rich_text(note, mode)
            ));
        }
    }
    let body = body_lines.join("\n");
    let fence_len = longest_backtick_run(&body).max(2) + 1;
    let fence = "`".repeat(fence_len);
    let lang = if has_diff && language.is_none() {
        String::from("diff")
    } else {
        sanitize_fence_info(language.unwrap_or(""))
    };

    let mut out = String::new();
    if let Some(t) = title
        && !t.is_empty()
    {
        let _ = writeln!(out, "**{t}**\n");
    }
    let _ = writeln!(out, "{fence}{lang}");
    if !body.is_empty() {
        out.push_str(&body);
        out.push('\n');
    }
    out.push_str(&fence);

    if !notes.is_empty() {
        out.push_str("\n\n");
        out.push_str(&notes.join("\n"));
    }
    if let Some(cap) = caption
        && !cap.is_empty()
    {
        let _ = write!(out, "\n\n*{cap}*");
    }
    out
}

fn longest_backtick_run(s: &str) -> usize {
    let mut best = 0usize;
    let mut cur = 0usize;
    for b in s.bytes() {
        if b == b'`' {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

fn render_callout(
    tone: Tone,
    title: Option<&RichText>,
    body: &[Block],
    mode: RenderMode,
    heading_depth: u8,
) -> String {
    let alert_tag = match tone {
        Tone::Info => Some("[!NOTE]"),
        Tone::Success => Some("[!TIP]"),
        Tone::Accent => Some("[!IMPORTANT]"),
        Tone::Warning => Some("[!WARNING]"),
        Tone::Danger => Some("[!CAUTION]"),
        Tone::Default | Tone::Strong | Tone::Muted => None,
    };

    let mut lines = Vec::new();
    if mode == RenderMode::Forge
        && let Some(tag) = alert_tag
    {
        lines.push(format!("> {tag}"));
    }
    if let Some(t) = title
        && !t.is_empty()
    {
        let text = render_rich_text(t, mode);
        // Avoid duplicating redundant title when GFM alert header already names it.
        let redundant = mode == RenderMode::Forge
            && matches!(
                (alert_tag, text.to_ascii_lowercase().as_str()),
                (Some("[!NOTE]"), "note")
                    | (Some("[!TIP]"), "tip")
                    | (Some("[!IMPORTANT]"), "important")
                    | (Some("[!WARNING]"), "warning")
                    | (Some("[!CAUTION]"), "caution")
            );
        if !redundant {
            lines.push(format!("> **{text}**"));
        }
    }

    let inner = body
        .iter()
        .map(|b| render_block(b, mode, heading_depth))
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    for line in inner.lines() {
        if line.is_empty() {
            lines.push(String::from(">"));
        } else {
            lines.push(format!("> {line}"));
        }
    }
    lines.join("\n")
}

fn render_rich_text(rt: &RichText, _mode: RenderMode) -> String {
    let mut out = String::new();
    for run in &rt.runs {
        if run.text.is_empty() {
            continue;
        }
        out.push_str(&render_run(run));
    }
    out
}

fn render_run(run: &TextRun) -> String {
    let mut text = if run.code {
        inline_code_span(&run.text)
    } else {
        run.text.clone()
    };

    if !run.code {
        if run.strikethrough {
            text = format!("~~{text}~~");
        }
        if run.emphasis {
            text = format!("*{text}*");
        }
        if run.strong {
            text = format!("**{text}**");
        }
    }

    if let Some(link) = &run.link {
        match link.target() {
            Target::Web(url) | Target::Mail(url) | Target::Relative(url) => {
                let safe_label = escape_link_label(&text);
                let safe_url = escape_link_dest(url);
                format!("[{safe_label}]({safe_url})")
            }
            Target::Within(anchor) => {
                let safe_label = escape_link_label(&text);
                let safe_anchor = escape_link_dest(anchor);
                format!("[{safe_label}](#{safe_anchor})")
            }
            // Target::File NEVER emits `file://` in Markdown; degrade cleanly to inline code.
            Target::File(_) => inline_code_span(&run.text),
        }
    } else {
        text
    }
}

fn inline_code_span(text: &str) -> String {
    let ticks = longest_backtick_run(text) + 1;
    let delim = "`".repeat(ticks);
    let pad = text.starts_with('`') || text.ends_with('`');
    if pad {
        format!("{delim} {text} {delim}")
    } else {
        format!("{delim}{text}{delim}")
    }
}

fn sanitize_fence_info(raw: &str) -> String {
    raw.split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|&c| !c.is_control() && c != '`')
        .collect()
}

fn escape_link_label(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn escape_link_dest(s: &str) -> String {
    s.replace('(', "%28").replace(')', "%29")
}

fn escape_html_summary(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// --- Chat splitting & CommonMark-safe plain-text stripping ---

#[derive(Debug, Clone)]
struct OpenFence {
    bq_prefix: String,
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
    let mut dropped_fence: Option<(String, char, usize)> = None;
    let mut table: Option<OpenTable> = None;

    let mut i = 0usize;
    while i < lines.len() {
        let raw_line = lines[i];

        if let Some((ref drop_bq, m, c)) = dropped_fence {
            let (line_bq, inner) = strip_blockquote_prefix(raw_line);
            if line_bq == *drop_bq && is_closing_fence(inner, m, c) {
                dropped_fence = None;
                i += 1;
                continue;
            }
        }

        // Table header pair: only repeat headers across splits when `header + \n + sep + \n + 1 char` fits in `max_md`.
        if fence.is_none()
            && dropped_fence.is_none()
            && table.is_none()
            && is_table_row(raw_line)
            && lines.get(i + 1).is_some_and(|next| is_table_sep(next))
        {
            let header = raw_line;
            let sep = lines[i + 1];
            let pair_len = header.chars().count() + 1 + sep.chars().count();
            if pair_len + 2 <= max_md {
                let needed = if buf.is_empty() {
                    pair_len
                } else {
                    buf.chars().count() + 1 + pair_len
                };
                if !buf.is_empty() && needed > max_md {
                    out.push(core::mem::take(&mut buf));
                }
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(header);
                buf.push('\n');
                buf.push_str(sep);
                table = Some(OpenTable {
                    header_line: header.to_string(),
                    sep_line: sep.to_string(),
                });
                i += 2;
                continue;
            }
        }

        if table.is_some() && !is_table_row(raw_line) {
            table = None;
        }

        // Closing an active fence: always fits because we reserve `close_overhead` on every write.
        if let Some(open) = &fence {
            let (line_bq, inner) = strip_blockquote_prefix(raw_line);
            if line_bq == open.bq_prefix && is_closing_fence(inner, open.marker, open.count) {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(&open.bq_prefix);
                for _ in 0..open.count {
                    buf.push(open.marker);
                }
                fence = None;
                i += 1;
                continue;
            }
        }

        // Opening a new code fence (including inside callout blockquotes): only track as active
        // fence when `opening + \n + 1 + \n + close <= max_md`.
        if fence.is_none() && dropped_fence.is_none() {
            let (line_bq, inner) = strip_blockquote_prefix(raw_line);
            if let Some(mut opened) = parse_opening_fence(inner) {
                opened.bq_prefix = line_bq.clone();
                if !line_bq.is_empty() {
                    opened.opening_line = format!("{line_bq}{}", opened.opening_line);
                }
                let bq_len = opened.bq_prefix.chars().count();
                let close_len = 1 + bq_len + opened.count;
                let min_open_len = bq_len + opened.count;
                let min_fenced_len = min_open_len + 2 + close_len;
                if min_fenced_len <= max_md {
                    let max_open_len = max_md.saturating_sub(close_len + 2).max(min_open_len);
                    if opened.opening_line.chars().count() > max_open_len {
                        let markers: String =
                            std::iter::repeat_n(opened.marker, opened.count).collect();
                        opened.opening_line = format!("{}{markers}", opened.bq_prefix);
                    }
                    let open_len = opened.opening_line.chars().count();
                    let needed = if buf.is_empty() {
                        open_len + close_len
                    } else {
                        buf.chars().count() + 1 + open_len + close_len
                    };
                    if !buf.is_empty() && needed > max_md {
                        out.push(core::mem::take(&mut buf));
                    }
                    if !buf.is_empty() {
                        buf.push('\n');
                    }
                    buf.push_str(&opened.opening_line);
                    fence = Some(opened);
                    i += 1;
                    continue;
                }
                // Budget too tight for fenced code delimiters; emit body lines unfenced cleanly.
                dropped_fence = Some((line_bq, opened.marker, opened.count));
                i += 1;
                continue;
            }
        }

        let close_overhead = fence
            .as_ref()
            .map_or(0, |f| 1 + f.bq_prefix.chars().count() + f.count);
        let raw_len = raw_line.chars().count();
        let current_prefix = if buf.is_empty() {
            0
        } else {
            buf.chars().count() + 1
        };
        let avail_now = max_md.saturating_sub(current_prefix + close_overhead);

        // Flush `buf` before appending if the line won't fit (and `buf` isn't already a fresh header/fence opener).
        let is_fresh_opener = fence.as_ref().is_some_and(|f| buf == f.opening_line)
            || table
                .as_ref()
                .is_some_and(|t| buf == format!("{}\n{}", t.header_line, t.sep_line));

        if !buf.is_empty() && raw_len > avail_now && !is_fresh_opener {
            if let Some(open) = &fence {
                buf.push('\n');
                buf.push_str(&open.bq_prefix);
                for _ in 0..open.count {
                    buf.push(open.marker);
                }
            }
            out.push(core::mem::take(&mut buf));

            if let Some(open) = &fence {
                buf.push_str(&open.opening_line);
            } else if let Some(tbl) = &table {
                buf.push_str(&tbl.header_line);
                buf.push('\n');
                buf.push_str(&tbl.sep_line);
            }
        }

        let prefix_len = if buf.is_empty() {
            0
        } else {
            buf.chars().count() + 1
        };
        let avail = max_md.saturating_sub(prefix_len + close_overhead);
        if prefix_len + close_overhead > max_md || (avail == 0 && !raw_line.is_empty()) {
            if let Some(open) = &fence {
                buf.push('\n');
                buf.push_str(&open.bq_prefix);
                for _ in 0..open.count {
                    buf.push(open.marker);
                }
            }
            if !buf.is_empty() {
                out.push(core::mem::take(&mut buf));
            }
            if let Some(open) = &fence {
                buf.push_str(&open.opening_line);
            } else if let Some(tbl) = &table {
                buf.push_str(&tbl.header_line);
                buf.push('\n');
                buf.push_str(&tbl.sep_line);
            }
        }
        let final_prefix = if buf.is_empty() {
            0
        } else {
            buf.chars().count() + 1
        };
        let final_avail = max_md.saturating_sub(final_prefix + close_overhead);
        let fitted = truncate_chars(raw_line, final_avail);

        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(&fitted);
        i += 1;
    }

    if !buf.is_empty() {
        if let Some(open) = &fence {
            let close_len = 1 + open.bq_prefix.chars().count() + open.count;
            if buf.chars().count() + close_len <= max_md {
                buf.push('\n');
                buf.push_str(&open.bq_prefix);
                for _ in 0..open.count {
                    buf.push(open.marker);
                }
            }
        }
        out.push(buf);
    }

    for chunk in &out {
        debug_assert!(
            chunk.chars().count() <= max_md,
            "chat chunk exceeded max_md ({} > {max_md}): {chunk:?}",
            chunk.chars().count()
        );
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
        bq_prefix: String::new(),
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

/// The cells of a table row, without its outer pipes. An escaped pipe is text.
fn cells_of(row: &str) -> impl Iterator<Item = &str> {
    let mut escaped = false;
    row.split(move |c| {
        let ends_a_cell = c == '|' && !escaped;
        escaped = c == '\\' && !escaped;
        ends_a_cell
    })
}

fn is_table_sep(line: &str) -> bool {
    if !is_table_row(line) {
        return false;
    }
    let trimmed = line.trim();
    let inner = &trimmed[1..trimmed.len() - 1];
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
    if max_chars == 0 {
        return String::new();
    }
    if max_chars == 1 {
        return String::from("…");
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn strip_markdown(md: &str) -> String {
    let mut out_lines = Vec::new();
    let mut open_fence: Option<(char, usize)> = None;
    for raw in md.lines() {
        let trimmed = raw.trim();
        let (_, body) = strip_blockquote_prefix(raw);
        let body_trimmed = body.trim();
        if let Some((marker, count)) = open_fence {
            if is_closing_fence(body_trimmed, marker, count) {
                open_fence = None;
            } else {
                out_lines.push(body.to_string());
            }
            continue;
        }
        if let Some(opened) = parse_opening_fence(body_trimmed) {
            open_fence = Some((opened.marker, opened.count));
            continue;
        }
        if is_table_sep(trimmed) {
            continue;
        }
        let mut line = trimmed
            .trim_start_matches('>')
            .trim_start()
            .trim_start_matches('#')
            .trim_start()
            .to_string();
        if is_table_row(&line) {
            line = cells_of(&line[1..line.len() - 1])
                .map(str::trim)
                .filter(|cell| !meter::is_drawing(cell))
                .collect::<Vec<_>>()
                .join("  ")
                .trim_end()
                .to_string();
        }
        out_lines.push(strip_inline_markup(&meter::without_drawings(&line)));
    }
    out_lines.join("\n").trim().to_string()
}

/// Strips inline Markdown formatting (`*`, `**`, `_`, `__`, `~~`, `` ` ``,
/// `[label](url)`) while keeping code spans verbatim and honoring CommonMark
/// intraword underscore boundaries so identifiers like `surco_core` and
/// `` `__init__` `` are never mangled.
#[must_use]
pub fn strip_inline_markup(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    // Pre-index backtick run positions in one O(N) pass so code-span matching is never quadratic.
    let mut tick_runs: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    let mut scan = 0usize;
    while scan < chars.len() {
        if chars[scan] == '`' {
            let run = chars[scan..].iter().take_while(|&&c| c == '`').count();
            tick_runs.entry(run).or_default().push(scan);
            scan += run;
        } else {
            scan += 1;
        }
    }

    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut link_skip_until = 0usize;
    let mut no_close_bracket = false;
    let mut no_close_paren = false;
    let mut no_close_star2 = false;
    let mut no_close_star1 = false;
    let mut no_close_under2 = false;
    let mut no_close_under1 = false;
    let mut no_close_tilde2 = false;

    while i < chars.len() {
        // Backslash escape for ASCII punctuation.
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1].is_ascii_punctuation() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }

        // Inline code spans (1+ backticks): emit inner content verbatim!
        if chars[i] == '`' {
            let ticks = chars[i..].iter().take_while(|&&c| c == '`').count();
            if let Some(positions) = tick_runs.get(&ticks) {
                let next_idx = positions.partition_point(|&pos| pos < i + ticks);
                if let Some(&close) = positions.get(next_idx) {
                    let mut inner: String = chars[i + ticks..close].iter().collect();
                    if inner.len() >= 2
                        && inner.starts_with(' ')
                        && inner.ends_with(' ')
                        && inner.chars().any(|c| c != ' ')
                    {
                        inner = inner[1..inner.len() - 1].to_string();
                    }
                    out.push_str(&inner);
                    i = close + ticks;
                    continue;
                }
            }
            for _ in 0..ticks {
                out.push('`');
            }
            i += ticks;
            continue;
        }

        // Inline link `[label](url)` -> stripped label.
        if chars[i] == '[' && i >= link_skip_until && !no_close_bracket && !no_close_paren {
            match parse_md_link(&chars, i) {
                LinkScan::Found(label, end_idx) => {
                    out.push_str(&strip_inline_markup(&label));
                    i = end_idx;
                    continue;
                }
                LinkScan::NoBracket => no_close_bracket = true,
                LinkScan::NoParen => no_close_paren = true,
                LinkScan::NotLink(cb) => link_skip_until = cb + 1,
            }
        }

        // `**bold**`
        if !no_close_star2
            && chars[i] == '*'
            && chars.get(i + 1) == Some(&'*')
            && chars.get(i + 2).is_some_and(|c| !c.is_whitespace())
        {
            if let Some(close) = find_delim_chars(&chars, i + 2, &['*', '*'], false) {
                let inner: String = chars[i + 2..close].iter().collect();
                out.push_str(&strip_inline_markup(&inner));
                i = close + 2;
                continue;
            }
            no_close_star2 = true;
        }

        // `~~strikethrough~~`
        if !no_close_tilde2
            && chars[i] == '~'
            && chars.get(i + 1) == Some(&'~')
            && chars.get(i + 2).is_some_and(|c| !c.is_whitespace())
        {
            if let Some(close) = find_delim_chars(&chars, i + 2, &['~', '~'], false) {
                let inner: String = chars[i + 2..close].iter().collect();
                out.push_str(&strip_inline_markup(&inner));
                i = close + 2;
                continue;
            }
            no_close_tilde2 = true;
        }

        // `__strong__` (intraword-safe + preserve single-token `__dunder__` identifiers).
        if !no_close_under2
            && chars[i] == '_'
            && chars.get(i + 1) == Some(&'_')
            && (i == 0 || !chars[i - 1].is_alphanumeric())
            && chars.get(i + 2).is_some_and(|c| !c.is_whitespace())
        {
            if let Some(close) = find_delim_chars(&chars, i + 2, &['_', '_'], true) {
                let inner_slice = &chars[i + 2..close];
                let looks_like_dunder = !inner_slice.is_empty()
                    && inner_slice
                        .iter()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
                    && inner_slice.iter().any(|c| c.is_ascii_lowercase());
                if looks_like_dunder {
                    for &ch in &chars[i..close + 2] {
                        out.push(ch);
                    }
                    i = close + 2;
                    continue;
                }
                let inner: String = inner_slice.iter().collect();
                out.push_str(&strip_inline_markup(&inner));
                i = close + 2;
                continue;
            } else {
                no_close_under2 = true;
            }
        }

        // `*italic*`
        if !no_close_star1
            && chars[i] == '*'
            && (i == 0 || chars[i - 1] != '*')
            && chars
                .get(i + 1)
                .is_some_and(|c| !c.is_whitespace() && *c != '*')
        {
            if let Some(close) = find_delim_chars(&chars, i + 1, &['*'], false) {
                let inner: String = chars[i + 1..close].iter().collect();
                out.push_str(&strip_inline_markup(&inner));
                i = close + 1;
                continue;
            }
            no_close_star1 = true;
        }

        // `_italic_` (CommonMark intraword-safe: `surco_core` stays untouched!).
        if !no_close_under1
            && chars[i] == '_'
            && (i == 0 || !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_')
            && chars
                .get(i + 1)
                .is_some_and(|c| !c.is_whitespace() && *c != '_')
        {
            if let Some(close) = find_delim_chars(&chars, i + 1, &['_'], true) {
                let inner: String = chars[i + 1..close].iter().collect();
                out.push_str(&strip_inline_markup(&inner));
                i = close + 1;
                continue;
            }
            no_close_under1 = true;
        }

        out.push(chars[i]);
        i += 1;
    }

    out
}

enum LinkScan {
    Found(String, usize),
    NotLink(usize),
    NoBracket,
    NoParen,
}

fn find_delim_chars(
    chars: &[char],
    from: usize,
    delim: &[char],
    intraword_guard: bool,
) -> Option<usize> {
    let mut i = from;
    while i + delim.len() <= chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        if i > from && &chars[i..i + delim.len()] == delim {
            let prev_ok = !chars[i - 1].is_whitespace();
            let after = i + delim.len();
            let next_ok = if intraword_guard {
                chars
                    .get(after)
                    .is_none_or(|c| !c.is_alphanumeric() && *c != '_')
            } else {
                true
            };
            // Avoid matching `*` inside `**` when searching for single `*`.
            let single_mismatch = delim.len() == 1
                && (chars.get(after) == Some(&delim[0]) || chars[i - 1] == delim[0]);
            if prev_ok && next_ok && !single_mismatch {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn parse_md_link(chars: &[char], start: usize) -> LinkScan {
    let mut i = start + 1;
    let mut close_bracket = None;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            i += 2;
            continue;
        }
        if chars[i] == ']' {
            close_bracket = Some(i);
            break;
        }
        i += 1;
    }
    let Some(cb) = close_bracket else {
        return LinkScan::NoBracket;
    };
    if chars.get(cb + 1) != Some(&'(') {
        return LinkScan::NotLink(cb);
    }
    let mut j = cb + 2;
    let mut depth = 0usize;
    while j < chars.len() {
        if chars[j] == '\\' && j + 1 < chars.len() {
            j += 2;
            continue;
        }
        match chars[j] {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    let label: String = chars[start + 1..cb].iter().collect();
                    return LinkScan::Found(label, j + 1);
                }
                depth -= 1;
            }
            _ => {}
        }
        j += 1;
    }
    LinkScan::NoParen
}

#[cfg(test)]
mod tests {
    use super::*;
    use surco_core::doc::{
        Axis, BarMode, ChartKind, ChartPoint, ChartSeries, ChartSpec, CodeLine, Document,
        KeyValueRow, ListItem, TableColumn, TableRow,
    };
    use surco_core::graph::{GraphEdge, GraphNode, GraphSpec};
    use surco_core::link::Link;
    use surco_core::text::{HeadingLevel, RichText};

    #[test]
    fn page_renders_gfm_alerts_escaped_tables_mermaid_charts_and_degrades_file_links() {
        let chart = ChartSpec::new(ChartKind::Bar {
            orientation: Axis::Horizontal,
            mode: BarMode::Single,
        })
        .title("Throughput")
        .series(ChartSeries::new(
            "s",
            "Ops/s",
            vec![ChartPoint::new("v1", 120.0)],
        ));
        let graph = GraphSpec::new()
            .node(GraphNode::new("a", "Build"))
            .node(GraphNode::new("b", "Ship"))
            .edge(GraphEdge::new("a", "b").label("ok"));

        let doc = Document::new()
            .title("Release")
            .meta(KeyValueRow::new("Tag", "v1.0.0"))
            .with(Block::Paragraph {
                role: surco_tokens::TypeRole::Body,
                wrap: surco_core::text::WrapMode::Wrap,
                content: RichText::new()
                    .push_link("Docs", Link::parse("https://surco.dev").expect("web"))
                    .push_plain(" and ")
                    .push_link("local.rs", Link::file("/etc/hosts")),
            })
            .with(Block::Callout {
                tone: Tone::Warning,
                icon: None,
                title: Some(RichText::plain("Warning")),
                body: vec![Block::paragraph("Check diff carefully.")],
            })
            .with(Block::Table {
                caption: None,
                columns: vec![
                    TableColumn::new("Col|A"),
                    TableColumn::new("Col B").align(ColumnAlign::Right),
                ],
                rows: vec![TableRow::new(vec![
                    RichText::plain("a|b\nc"),
                    RichText::plain("42"),
                ])],
                empty: None,
            })
            .with(Block::Chart(Box::new(chart)))
            .with(Block::Graph(Box::new(graph)));

        let md = page(&doc);
        assert!(md.contains("[Docs](https://surco.dev)"));
        assert!(md.contains("`local.rs`"));
        assert!(
            !md.contains("file://"),
            "Target::File must never emit file:// in Markdown:\n{md}"
        );
        assert!(md.contains("> [!WARNING]"));
        assert!(md.contains("a\\|b<br>c"));
        assert!(md.contains("| :--- | ---: |"));
        assert!(md.contains("```mermaid"));
        assert!(md.contains("| Category | Ops/s |"));
    }

    #[test]
    fn description_strictly_obeys_max_chars_and_closes_details_and_fences() {
        let lines: Vec<CodeLine> = (1..=30)
            .map(|n| CodeLine::new(format!("let line_{n:02} = {n};")))
            .collect();
        let doc = Document::new().title("Audit").with(Block::Disclosure {
            summary: RichText::plain("Code listing"),
            open: false,
            body: vec![Block::CodeBlock {
                title: None,
                caption: None,
                language: Some(String::from("rust")),
                lines,
            }],
        });

        for budget in [0, 5, 24, 80, 140, 260, 420] {
            let out = description(&doc, budget);
            assert!(
                out.chars().count() <= budget,
                "budget {budget} exceeded ({}):\n{out}",
                out.chars().count()
            );
            let opens = out.matches("<details").count();
            let closes = out.matches("</details>").count();
            assert_eq!(
                opens, closes,
                "unclosed <details> at budget {budget}:\n{out}"
            );
            let fence_lines = out.lines().filter(|l| l.trim().starts_with("```")).count();
            assert_eq!(
                fence_lines % 2,
                0,
                "unclosed code fence at budget {budget}:\n{out}"
            );
        }
        let mid = description(&doc, 220);
        assert!(mid.contains("… (+"), "expected truncation notice:\n{mid}");
    }

    #[test]
    fn chat_splits_cleanly_uses_outline_and_preserves_intraword_identifiers() {
        assert_eq!(Limits::uniform(500), Limits::new(500, 500));
        assert_eq!(
            strip_inline_markup(
                "Use `surco_core` and surco_core with `__init__` and __init__ plus **bold**, *em*, _ital_, __Strong Text__, ~~old~~, [docs](https://surco.dev)"
            ),
            "Use surco_core and surco_core with __init__ and __init__ plus bold, em, ital, Strong Text, old, docs"
        );

        let graph = GraphSpec::new()
            .node(GraphNode::new("a", "Parse"))
            .node(GraphNode::new("b", "Emit"))
            .edge(GraphEdge::new("a", "b"));
        let doc = Document::new().with(Block::Section {
            level: Some(HeadingLevel::H2),
            title: RichText::plain("Pipeline"),
            subtitle: None,
            children: vec![
                Block::List {
                    ordered: false,
                    items: vec![ListItem::new(
                        RichText::new()
                            .push_code("surco_core")
                            .push_plain(" calls ")
                            .push_code("__init__"),
                    )],
                },
                Block::Disclosure {
                    summary: RichText::plain("Notes"),
                    open: false,
                    body: vec![Block::paragraph("No HTML in chat")],
                },
                Block::Graph(Box::new(graph)),
            ],
        });

        let msgs = chat(&doc, Limits::new(120, 90));
        assert!(!msgs.is_empty());
        for m in &msgs {
            assert!(m.markdown.chars().count() <= 120);
            assert!(m.plain.chars().count() <= 90);
            assert!(!m.markdown.contains("<details"));
            assert!(!m.markdown.contains("```mermaid"));
        }
        let all_plain: String = msgs
            .iter()
            .map(|m| m.plain.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all_plain.contains("surco_core"));
        assert!(all_plain.contains("__init__"));
        assert!(all_plain.contains("Parse -> Emit"));
    }

    #[test]
    fn chat_strictly_obeys_markdown_budget_on_wide_tables_and_long_fences() {
        let doc = Document::new()
            .with(Block::Table {
                caption: None,
                columns: vec![
                    TableColumn::new("Column One Header"),
                    TableColumn::new("Column Two Header"),
                ],
                rows: vec![
                    TableRow::new(vec![
                        RichText::plain("alpha value"),
                        RichText::plain("beta value"),
                    ]),
                    TableRow::new(vec![
                        RichText::plain("gamma value"),
                        RichText::plain("delta value"),
                    ]),
                ],
                empty: None,
            })
            .with(Block::CodeBlock {
                title: None,
                caption: None,
                language: Some(String::from("typescript")),
                lines: vec![
                    CodeLine::new("const alpha = 1234567890;"),
                    CodeLine::new(""),
                    CodeLine::new("const beta = 9876543210;"),
                ],
            });

        for budget in [8usize, 10, 12, 20, 40, 120] {
            let msgs = chat(&doc, Limits::new(budget, budget));
            assert!(!msgs.is_empty());
            for msg in &msgs {
                assert!(
                    msg.markdown.chars().count() <= budget,
                    "budget {budget} exceeded ({}):\n{}",
                    msg.markdown.chars().count(),
                    msg.markdown
                );
                assert!(msg.plain.chars().count() <= budget);
                let fence_lines = msg
                    .markdown
                    .lines()
                    .filter(|l| l.trim().starts_with("```"))
                    .count();
                assert_eq!(
                    fence_lines % 2,
                    0,
                    "unbalanced fence at budget {budget}:\n{}",
                    msg.markdown
                );
            }
        }
    }

    #[test]
    fn description_closes_details_and_fences_nested_inside_callouts_and_sanitizes_lang() {
        let doc = Document::new()
            .with(Block::Callout {
                tone: Tone::Info,
                icon: None,
                title: Some(RichText::plain("Note")),
                body: vec![Block::Disclosure {
                    summary: RichText::plain("More"),
                    open: false,
                    body: vec![Block::paragraph("x".repeat(200))],
                }],
            })
            .with(Block::CodeBlock {
                title: None,
                caption: None,
                language: Some(String::from("rust`break\n```\n<img src=x>")),
                lines: vec![CodeLine::new("let ok = 1;")],
            });

        let full = page(&doc);
        assert!(full.contains("```rustbreak\n"));
        assert!(!full.contains("<img src=x>"));

        for budget in [40usize, 70, 100, 140] {
            let out = description(&doc, budget);
            assert!(out.chars().count() <= budget);
            assert_eq!(
                out.matches("<details").count(),
                out.matches("</details>").count(),
                "unclosed <details> inside callout at budget {budget}:\n{out}"
            );
        }
    }

    #[test]
    fn strip_inline_markup_runs_in_linear_time_on_adversarial_unclosed_delimiters() {
        for payload in [
            "[a".repeat(20_000),
            format!("{}]", "[".repeat(50_000)),
            format!("{}]", "[a".repeat(50_000)),
            "[a](b".repeat(20_000),
            "*a ".repeat(20_000),
            "**a ".repeat(20_000),
            "_a ".repeat(20_000),
            "__a ".repeat(20_000),
            format!("{}a__", "__".repeat(25_000)),
            format!("{}a__", "_".repeat(50_000)),
            "~~a ".repeat(20_000),
            format!("`{}", "`` ".repeat(20_000)),
        ] {
            let stripped = strip_inline_markup(&payload);
            assert!(!stripped.is_empty());
        }
    }

    #[test]
    fn chat_splits_codeblock_nested_inside_callout_with_balanced_blockquoted_fences_and_clean_plain()
     {
        let lines: Vec<CodeLine> = (1..=12)
            .map(|i| CodeLine::new(format!("let value_{i} = compute({i});")))
            .collect();
        let doc = Document::new().with(Block::Callout {
            tone: Tone::Info,
            icon: None,
            title: Some(RichText::plain("Build snippet")),
            body: vec![Block::CodeBlock {
                title: None,
                caption: None,
                language: Some(String::from("rust")),
                lines,
            }],
        });

        let msgs = chat(&doc, Limits::new(140, 140));
        assert!(msgs.len() >= 2, "expected multiple split chunks: {msgs:?}");
        for msg in &msgs {
            assert!(msg.markdown.chars().count() <= 140);
            assert!(msg.plain.chars().count() <= 140);
            let fence_count = msg
                .markdown
                .lines()
                .filter(|l| strip_blockquote_prefix(l).1.trim_start().starts_with("```"))
                .count();
            assert_eq!(
                fence_count % 2,
                0,
                "unbalanced blockquoted code fences in chunk:\n{}",
                msg.markdown
            );
            assert!(
                !msg.plain.contains("```"),
                "plain text must not leak fence backticks from blockquoted code:\n{}",
                msg.plain
            );
        }
    }
}
