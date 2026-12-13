//! Unified pure-Rust CommonMark + GFM subset parser producing standard [`Node`] trees.
//!
//! Supports headings (`#`..`######`), fenced code blocks (` ``` ` / `~~~`),
//! GFM pipe tables with column alignment, bullet/ordered/task lists, blockquotes,
//! horizontal rules, paragraphs, and inline formatting (`**bold**`, `*italic*`,
//! `~~strike~~`, `` `code` ``, `[label](url)`).
//!
//! Every link URL is validated strictly through [`Link::parse`]; unsafe schemes
//! (`javascript:`, `data:`, `vbscript:`, etc.) are stripped down to plain label
//! text so untrusted Markdown can never inject executable links into any host.

use surco_tokens::v2::{Space, Tone, TypeRole};

use crate::v1::doc::{
    Block, CodeLine as DocCodeLine, Document, ListItem as DocListItem,
    TableColumn as DocTableColumn, TableRow as DocTableRow,
};
use crate::v1::icon::IconKind;
use crate::v1::id::NodeId;
use crate::v1::node::{
    Axis, CardSurface, CheckState, CodeLine, ColumnAlign, ListItem, Node, TableColumn, TableRow,
    ToggleKind,
};
use crate::v1::text::{HeadingLevel, Link, RichText, TextRun, WrapMode};

/// Parses CommonMark / GFM Markdown source `src` into a portable [`Document`].
///
/// Maps ATX headings to nested [`Block::Section`]s, bullet/ordered/task lists to
/// [`Block::List`], blockquotes and GitHub alerts (`[!NOTE]`, `[!TIP]`,
/// `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`) to [`Block::Callout`], fenced
/// code blocks to [`Block::CodeBlock`], GFM pipe tables to [`Block::Table`],
/// thematic breaks to [`Block::Divider`], and paragraphs to [`Block::Paragraph`].
/// Never panics on malformed, truncated, or adversarial inputs.
#[must_use]
pub fn parse_document(src: &str) -> Document {
    let lines: Vec<&str> = src.lines().collect();
    let flat = parse_doc_blocks(&lines, 0);
    Document {
        title: None,
        subtitle: None,
        metadata: Vec::new(),
        blocks: nest_sections(flat),
    }
}

/// Parses Markdown source `src` into a pure semantic [`Node`] tree.
///
/// Never panics on malformed, truncated, or adversarial inputs.
#[must_use]
pub fn parse(src: &str) -> Node {
    let lines: Vec<&str> = src.lines().collect();
    let mut counter = 0usize;
    let blocks = parse_blocks(&lines, &mut counter, 0);
    match blocks.len() {
        0 => Node::Empty,
        1 => blocks.into_iter().next().unwrap_or(Node::Empty),
        _ => {
            let mut col = Node::column().gap(Space::Sm);
            for block in blocks {
                col = col.with(block);
            }
            col
        }
    }
}

/// Parses inline Markdown spans (`**bold**`, `*italic*`, `~~strike~~`, `` `code` ``,
/// and sanitized `[label](url)` links) into [`RichText`].
#[must_use]
pub fn parse_inline(src: &str) -> RichText {
    let mut runs = Vec::new();
    let mut plain_buf = String::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut no_close_backtick = false;
    let mut no_close_bracket = false;
    let mut no_close_paren = false;
    let mut no_close_star2 = false;
    let mut no_close_under2 = false;
    let mut no_close_tilde2 = false;
    let mut no_close_star1 = false;

    let flush_plain = |buf: &mut String, out: &mut Vec<TextRun>| {
        if !buf.is_empty() {
            out.push(TextRun::plain(core::mem::take(buf)));
        }
    };

    while i < bytes.len() {
        // Backslash escape for ASCII punctuation.
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_punctuation() {
            plain_buf.push(char::from(bytes[i + 1]));
            i += 2;
            continue;
        }

        // Inline code span: `...` (no backslash-escape processing inside code spans per CommonMark §6.1).
        if bytes[i] == b'`' && !no_close_backtick {
            if let Some(end) = find_closing_code_delim(src, i + 1) {
                flush_plain(&mut plain_buf, &mut runs);
                let inner = &src[i + 1..end];
                if !inner.is_empty() {
                    runs.push(TextRun::plain(inner).code());
                }
                i = end + 1;
                continue;
            }
            no_close_backtick = true;
        }

        // Link: [label](url) — strictly sanitized via Link::parse; empty labels omitted.
        if bytes[i] == b'['
            && !no_close_bracket
            && !no_close_paren
            && let Some((label, url, next_idx)) =
                parse_link_at(src, i, &mut no_close_bracket, &mut no_close_paren)
        {
            flush_plain(&mut plain_buf, &mut runs);
            if !label.is_empty() {
                if let Some(valid_link) = Link::parse(url) {
                    runs.push(TextRun::plain(label).tone(Tone::Accent).link(valid_link));
                } else {
                    // Unsafe schemes (javascript:, data:, vbscript:, file://, etc.) degrade to plain text.
                    runs.push(TextRun::plain(label));
                }
            }
            i = next_idx;
            continue;
        }

        // Bold: **text** (require non-whitespace after opening marker).
        if src[i..].starts_with("**")
            && !no_close_star2
            && src[i + 2..]
                .chars()
                .next()
                .is_some_and(|ch| !ch.is_whitespace())
        {
            if let Some(end) = find_closing_delim(src, i + 2, "**", false) {
                flush_plain(&mut plain_buf, &mut runs);
                let inner = &src[i + 2..end];
                runs.push(TextRun::plain(inner).strong());
                i = end + 2;
                continue;
            }
            no_close_star2 = true;
        }

        // Bold: __text__ (enforce intraword boundaries and non-whitespace flanking per CommonMark §6.2).
        if src[i..].starts_with("__")
            && !no_close_under2
            && src[..i]
                .chars()
                .next_back()
                .is_none_or(|ch| !ch.is_alphanumeric())
            && src[i + 2..]
                .chars()
                .next()
                .is_some_and(|ch| !ch.is_whitespace())
        {
            if let Some(end) = find_closing_delim(src, i + 2, "__", true) {
                flush_plain(&mut plain_buf, &mut runs);
                let inner = &src[i + 2..end];
                runs.push(TextRun::plain(inner).strong());
                i = end + 2;
                continue;
            }
            no_close_under2 = true;
        }

        // Strikethrough: ~~text~~ (require non-whitespace after opening marker).
        if src[i..].starts_with("~~")
            && !no_close_tilde2
            && src[i + 2..]
                .chars()
                .next()
                .is_some_and(|ch| !ch.is_whitespace())
        {
            if let Some(end) = find_closing_delim(src, i + 2, "~~", false) {
                flush_plain(&mut plain_buf, &mut runs);
                let inner = &src[i + 2..end];
                runs.push(TextRun::plain(inner).strikethrough());
                i = end + 2;
                continue;
            }
            no_close_tilde2 = true;
        }

        // Italic: *text* (require non-whitespace adjacent to opening marker, not part of `**`).
        if bytes[i] == b'*'
            && !no_close_star1
            && (i == 0 || bytes[i - 1] != b'*')
            && src[i + 1..]
                .chars()
                .next()
                .is_some_and(|ch| !ch.is_whitespace() && ch != '*')
        {
            if let Some(end) = find_closing_delim(src, i + 1, "*", false) {
                flush_plain(&mut plain_buf, &mut runs);
                let inner = &src[i + 1..end];
                runs.push(TextRun::plain(inner).emphasis());
                i = end + 1;
                continue;
            }
            no_close_star1 = true;
        }

        if let Some(ch) = src[i..].chars().next() {
            plain_buf.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    flush_plain(&mut plain_buf, &mut runs);
    RichText { runs }
}

const MAX_BLOCKQUOTE_DEPTH: usize = 16;

fn parse_blocks(lines: &[&str], counter: &mut usize, depth: usize) -> Vec<Node> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // 1. Fenced code block (``` or ~~~)
        if let Some((fence_char, fence_len, lang)) = parse_fence_open(trimmed) {
            i += 1;
            let mut code_lines = Vec::new();
            let mut raw = String::new();
            while i < lines.len() {
                if is_fence_close(lines[i].trim(), fence_char, fence_len) {
                    i += 1;
                    break;
                }
                if !code_lines.is_empty() {
                    raw.push('\n');
                }
                raw.push_str(lines[i]);
                let num = u32::try_from(code_lines.len() + 1).unwrap_or(u32::MAX);
                code_lines.push(CodeLine::new(RichText::plain(lines[i])).number(num));
                i += 1;
            }
            let id = next_id("md-code", counter);
            out.push(Node::CodeBlock {
                id,
                title: None,
                caption: None,
                language: lang,
                copy_text: Some(raw),
                lines: code_lines,
                virtual_window: None,
            });
            continue;
        }

        // 2. ATX Heading (#..###### )
        if let Some((level, title_src)) = parse_atx_heading(trimmed) {
            out.push(Node::Heading {
                level: Some(level),
                title: Box::new(Node::text(parse_inline(title_src))),
                subtitle: None,
                trailing: None,
            });
            i += 1;
            continue;
        }

        // 3. Thematic horizontal rule (---, ***, ___)
        if is_thematic_break(trimmed) {
            out.push(Node::Divider {
                axis: Axis::Horizontal,
                label: None,
            });
            i += 1;
            continue;
        }

        // 4. Blockquote (`> ...`)
        if trimmed.starts_with('>') && depth < MAX_BLOCKQUOTE_DEPTH {
            let mut quoted = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim_start();
                if let Some(rest) = t.strip_prefix('>') {
                    quoted.push(rest.strip_prefix(' ').unwrap_or(rest));
                    i += 1;
                } else {
                    break;
                }
            }
            let inner = parse_blocks(&quoted, counter, depth + 1);
            let mut body = Node::column().gap(Space::Xs);
            for n in inner {
                body = body.with(n);
            }
            out.push(Node::Card {
                id: None,
                surface: CardSurface::Subtle,
                padding: Space::Sm,
                header: None,
                body: Box::new(body),
                footer: None,
                interactive: false,
                selected: false,
                disabled: false,
            });
            continue;
        }

        // 5. GFM Pipe Table (header row + delimiter row with matching column counts)
        if i + 1 < lines.len()
            && let Some((header_cells, aligns)) = parse_table_header(line, lines[i + 1])
        {
            let col_count = aligns.len();
            let columns: Vec<TableColumn> = (0..col_count)
                .map(|c| {
                    let raw_title = header_cells.get(c).copied().unwrap_or("").trim();
                    let title = parse_inline(raw_title).plain_text();
                    let align = aligns.get(c).copied().unwrap_or(ColumnAlign::Left);
                    TableColumn::new(format!("col-{c}"), title).align(align)
                })
                .collect();
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let row_line = lines[i];
                if row_line.trim().is_empty() || !row_line.contains('|') {
                    break;
                }
                let raw_cells = split_table_row(row_line);
                let cells: Vec<Node> = (0..col_count)
                    .map(|c| {
                        let cell_src = raw_cells.get(c).copied().unwrap_or("").trim();
                        Node::text(parse_inline(cell_src))
                    })
                    .collect();
                rows.push(TableRow::new(cells));
                i += 1;
            }
            let id = next_id("md-table", counter);
            out.push(Node::DataTable {
                id,
                label: String::from("Table"),
                columns,
                rows,
                virtual_window: None,
                sticky_header: false,
                empty: None,
            });
            continue;
        }

        // 6. Unordered, ordered, or task list
        if parse_list_marker(trimmed).is_some() {
            let list_id = next_id("md-list", counter);
            let mut items = Vec::new();
            let mut item_idx = 0usize;
            while i < lines.len() {
                let t = lines[i].trim();
                let Some((task_checked, content_src)) = parse_list_marker(t) else {
                    break;
                };
                let item_id = list_id.child(format!("i{item_idx}"));
                let content = if let Some(checked) = task_checked {
                    Node::Toggle {
                        id: item_id.child("check"),
                        kind: ToggleKind::Checkbox,
                        state: CheckState::from_bool(checked),
                        label: Box::new(Node::text(parse_inline(content_src))),
                        description: None,
                        field_meta: None,
                        disabled: true,
                        invalid: false,
                    }
                } else {
                    Node::text(parse_inline(content_src))
                };
                items.push(ListItem::new(item_id, content));
                item_idx += 1;
                i += 1;
            }
            out.push(Node::List {
                id: list_id,
                label: String::from("List"),
                items,
                virtual_window: None,
                empty: None,
            });
            continue;
        }

        // 7. Paragraph (join consecutive non-special lines)
        let start_i = i;
        let mut para = String::new();
        while i < lines.len() {
            let cur = lines[i];
            let cur_trimmed = cur.trim();
            if cur_trimmed.is_empty()
                || parse_fence_open(cur_trimmed).is_some()
                || parse_atx_heading(cur_trimmed).is_some()
                || is_thematic_break(cur_trimmed)
                || (depth < MAX_BLOCKQUOTE_DEPTH && cur_trimmed.starts_with('>'))
                || parse_list_marker(cur_trimmed).is_some()
                || (i + 1 < lines.len() && parse_table_header(cur, lines[i + 1]).is_some())
            {
                break;
            }
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(cur_trimmed);
            i += 1;
        }
        if !para.is_empty() {
            out.push(Node::text_role(TypeRole::Body, parse_inline(&para)));
        } else if i == start_i {
            // Guaranteed forward progress on any unrecognized construct.
            out.push(Node::text_role(TypeRole::Body, parse_inline(trimmed)));
            i += 1;
        }
    }

    out
}

fn next_id(prefix: &str, counter: &mut usize) -> NodeId {
    let idx = *counter;
    *counter = counter.saturating_add(1);
    NodeId::new(format!("{prefix}-{idx}"))
}

fn parse_fence_open(trimmed: &str) -> Option<(u8, usize, Option<String>)> {
    let first = *trimmed.as_bytes().first()?;
    if first != b'`' && first != b'~' {
        return None;
    }
    let count = trimmed.bytes().take_while(|&b| b == first).count();
    if count < 3 {
        return None;
    }
    let info = trimmed[count..].trim();
    // Backtick fences cannot contain backticks in the info string per CommonMark.
    if first == b'`' && info.contains('`') {
        return None;
    }
    let lang = info
        .split_whitespace()
        .next()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    Some((first, count, lang))
}

fn is_fence_close(trimmed: &str, fence_char: u8, min_len: usize) -> bool {
    let count = trimmed.bytes().take_while(|&b| b == fence_char).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

fn parse_atx_heading(trimmed: &str) -> Option<(HeadingLevel, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let content = rest.trim();
    let without_trailing_hashes = content.trim_end_matches('#');
    let title = if without_trailing_hashes.is_empty()
        || without_trailing_hashes.ends_with(' ')
        || without_trailing_hashes.ends_with('\t')
    {
        without_trailing_hashes.trim_end()
    } else {
        content
    };
    Some((HeadingLevel::from_u8(hashes as u8), title))
}

fn is_thematic_break(trimmed: &str) -> bool {
    let mut marker: Option<u8> = None;
    let mut count = 0usize;
    for b in trimmed.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if !matches!(b, b'-' | b'*' | b'_') {
            return false;
        }
        match marker {
            None => marker = Some(b),
            Some(m) if m != b => return false,
            Some(_) => {}
        }
        count += 1;
    }
    count >= 3
}

fn parse_doc_blocks(lines: &[&str], depth: usize) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // 1. Fenced code block (``` or ~~~)
        if let Some((fence_char, fence_len, lang)) = parse_fence_open(trimmed) {
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if is_fence_close(lines[i].trim(), fence_char, fence_len) {
                    i += 1;
                    break;
                }
                let num = u32::try_from(code_lines.len() + 1).unwrap_or(u32::MAX);
                code_lines.push(DocCodeLine::new(RichText::plain(lines[i])).number(num));
                i += 1;
            }
            out.push(Block::CodeBlock {
                title: None,
                caption: None,
                language: lang,
                lines: code_lines,
            });
            continue;
        }

        // 2. ATX Heading (#..######) -> flat Section (nested deterministically afterward)
        if let Some((level, title_src)) = parse_atx_heading(trimmed) {
            out.push(Block::Section {
                level: Some(level),
                title: parse_inline(title_src),
                subtitle: None,
                children: Vec::new(),
            });
            i += 1;
            continue;
        }

        // 3. Thematic horizontal rule (---, ***, ___)
        if is_thematic_break(trimmed) {
            out.push(Block::Divider { label: None });
            i += 1;
            continue;
        }

        // 4. Blockquote (`> ...`) and GitHub-Flavored Markdown alerts (`> [!NOTE]` etc.)
        if trimmed.starts_with('>') && depth < MAX_BLOCKQUOTE_DEPTH {
            let mut quoted = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim_start();
                if let Some(rest) = t.strip_prefix('>') {
                    quoted.push(rest.strip_prefix(' ').unwrap_or(rest));
                    i += 1;
                } else {
                    break;
                }
            }
            let (tone, icon, title, body_lines) = parse_gfm_alert(&quoted);
            let body = nest_sections(parse_doc_blocks(body_lines, depth + 1));
            out.push(Block::Callout {
                tone,
                icon,
                title,
                body,
            });
            continue;
        }

        // 5. GFM Pipe Table
        if i + 1 < lines.len()
            && let Some((header_cells, aligns)) = parse_table_header(line, lines[i + 1])
        {
            let col_count = aligns.len();
            let columns: Vec<DocTableColumn> = (0..col_count)
                .map(|c| {
                    let raw_title = header_cells.get(c).copied().unwrap_or("").trim();
                    let title = parse_inline(raw_title).plain_text();
                    let align = aligns.get(c).copied().unwrap_or(ColumnAlign::Left);
                    DocTableColumn::new(title).align(align)
                })
                .collect();
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let row_line = lines[i];
                if row_line.trim().is_empty() || !row_line.contains('|') {
                    break;
                }
                let raw_cells = split_table_row(row_line);
                let cells: Vec<RichText> = (0..col_count)
                    .map(|c| {
                        let cell_src = raw_cells.get(c).copied().unwrap_or("").trim();
                        parse_inline(cell_src)
                    })
                    .collect();
                rows.push(DocTableRow::new(cells));
                i += 1;
            }
            out.push(Block::Table {
                caption: None,
                columns,
                rows,
                empty: None,
            });
            continue;
        }

        // 6. Ordered, unordered, or GFM task list (grouping homogeneous ordered/unordered runs)
        if let Some((first_ordered, _, _)) = parse_typed_list_marker(trimmed) {
            let mut items = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                let Some((is_ordered, task_checked, content_src)) = parse_typed_list_marker(t)
                else {
                    break;
                };
                if is_ordered != first_ordered {
                    break;
                }
                let mut item = DocListItem::new(parse_inline(content_src));
                item.checked = task_checked;
                items.push(item);
                i += 1;
            }
            out.push(Block::List {
                ordered: first_ordered,
                items,
            });
            continue;
        }

        // 7. Paragraph
        let start_i = i;
        let mut para = String::new();
        while i < lines.len() {
            let cur = lines[i];
            let cur_trimmed = cur.trim();
            if cur_trimmed.is_empty()
                || parse_fence_open(cur_trimmed).is_some()
                || parse_atx_heading(cur_trimmed).is_some()
                || is_thematic_break(cur_trimmed)
                || (depth < MAX_BLOCKQUOTE_DEPTH && cur_trimmed.starts_with('>'))
                || parse_typed_list_marker(cur_trimmed).is_some()
                || (i + 1 < lines.len() && parse_table_header(cur, lines[i + 1]).is_some())
            {
                break;
            }
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(cur_trimmed);
            i += 1;
        }
        if !para.is_empty() {
            out.push(Block::Paragraph {
                role: TypeRole::Body,
                wrap: WrapMode::Wrap,
                content: parse_inline(&para),
            });
        } else if i == start_i {
            out.push(Block::Paragraph {
                role: TypeRole::Body,
                wrap: WrapMode::Wrap,
                content: parse_inline(trimmed),
            });
            i += 1;
        }
    }

    out
}

/// Nests flat heading [`Block::Section`]s by heading level deterministically.
fn nest_sections(flat: Vec<Block>) -> Vec<Block> {
    let mut root: Vec<Block> = Vec::new();
    let mut stack: Vec<(u8, Block)> = Vec::new();

    for block in flat {
        if let Block::Section { level, .. } = &block {
            let rank = level.map_or(1, HeadingLevel::as_u8);
            while let Some(&(top_rank, _)) = stack.last() {
                if top_rank >= rank {
                    if let Some((_, finished)) = stack.pop() {
                        push_into_section_or_root(&mut stack, &mut root, finished);
                    }
                } else {
                    break;
                }
            }
            stack.push((rank, block));
        } else {
            push_into_section_or_root(&mut stack, &mut root, block);
        }
    }
    while let Some((_, finished)) = stack.pop() {
        push_into_section_or_root(&mut stack, &mut root, finished);
    }
    root
}

fn push_into_section_or_root(stack: &mut [(u8, Block)], root: &mut Vec<Block>, block: Block) {
    if let Some((_, Block::Section { children, .. })) = stack.last_mut() {
        children.push(block);
    } else {
        root.push(block);
    }
}

fn parse_gfm_alert<'a>(
    quoted: &'a [&'a str],
) -> (Tone, Option<IconKind>, Option<RichText>, &'a [&'a str]) {
    let Some(first) = quoted.first().map(|s| s.trim()) else {
        return (Tone::Muted, None, None, quoted);
    };
    let alert = match first.to_ascii_uppercase().as_str() {
        "[!NOTE]" => Some((Tone::Info, IconKind::Info, "Note")),
        "[!TIP]" => Some((Tone::Success, IconKind::Sparkles, "Tip")),
        "[!IMPORTANT]" => Some((Tone::Accent, IconKind::Info, "Important")),
        "[!WARNING]" => Some((Tone::Warning, IconKind::Warning, "Warning")),
        "[!CAUTION]" => Some((Tone::Danger, IconKind::Danger, "Caution")),
        _ => None,
    };
    if let Some((tone, icon, title)) = alert {
        (tone, Some(icon), Some(RichText::plain(title)), &quoted[1..])
    } else {
        (Tone::Muted, None, None, quoted)
    }
}

fn parse_typed_list_marker(trimmed: &str) -> Option<(bool, Option<bool>, &str)> {
    let (ordered, rest) = if let Some(after) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        (false, after)
    } else {
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let after_num = &trimmed[digits..];
        let after = after_num
            .strip_prefix(". ")
            .or_else(|| after_num.strip_prefix(") "))?;
        (true, after)
    };

    if let Some(task) = rest
        .strip_prefix("[x] ")
        .or_else(|| rest.strip_prefix("[X] "))
    {
        return Some((ordered, Some(true), task.trim()));
    }
    if let Some(task) = rest.strip_prefix("[ ] ") {
        return Some((ordered, Some(false), task.trim()));
    }
    Some((ordered, None, rest.trim()))
}

fn parse_list_marker(trimmed: &str) -> Option<(Option<bool>, &str)> {
    parse_typed_list_marker(trimmed).map(|(_, checked, content)| (checked, content))
}

fn parse_table_header<'a>(
    header_line: &'a str,
    delim_line: &str,
) -> Option<(Vec<&'a str>, Vec<ColumnAlign>)> {
    if !header_line.contains('|') || !delim_line.contains('|') {
        return None;
    }
    let aligns = parse_table_delimiter(delim_line)?;
    let header_cells = split_table_row(header_line);
    if header_cells.len() != aligns.len() {
        return None;
    }
    Some((header_cells, aligns))
}

fn parse_table_delimiter(line: &str) -> Option<Vec<ColumnAlign>> {
    let trimmed = line.trim();
    if !trimmed.contains('-') {
        return None;
    }
    let cells = split_table_row(trimmed);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for raw in cells {
        let cell = raw.trim();
        if cell.is_empty() {
            return None;
        }
        let (left, core) = match cell.strip_prefix(':') {
            Some(rest) => (true, rest),
            None => (false, cell),
        };
        let (right, core) = match core.strip_suffix(':') {
            Some(rest) => (true, rest),
            None => (false, core),
        };
        if core.is_empty() || !core.bytes().all(|b| b == b'-') {
            return None;
        }
        let align = match (left, right) {
            (true, true) => ColumnAlign::Center,
            (false, true) => ColumnAlign::Right,
            _ => ColumnAlign::Left,
        };
        aligns.push(align);
    }
    Some(aligns)
}

fn split_table_row(line: &str) -> Vec<&str> {
    let mut trimmed = line.trim();
    if let Some(stripped) = trimmed.strip_prefix('|') {
        trimmed = stripped;
    }
    if let Some(stripped) = trimmed.strip_suffix('|') {
        let trailing_backslashes = stripped.bytes().rev().take_while(|&b| b == b'\\').count();
        if trailing_backslashes % 2 == 0 {
            trimmed = stripped;
        }
    }
    let mut out = Vec::new();
    let bytes = trimmed.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
            if let Some(ch) = trimmed[i..].chars().next() {
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == b'|' {
            out.push(&trimmed[start..i]);
            start = i + 1;
            i += 1;
            continue;
        }
        if let Some(ch) = trimmed[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out.push(&trimmed[start..]);
    out
}

fn find_closing_code_delim(src: &str, from: usize) -> Option<usize> {
    src[from..].find('`').map(|rel| from + rel)
}

fn find_closing_delim(
    src: &str,
    from: usize,
    delim: &str,
    require_non_alnum_after: bool,
) -> Option<usize> {
    let mut i = from;
    let bytes = src.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
            if let Some(ch) = src[i..].chars().next() {
                i += ch.len_utf8();
            }
            continue;
        }
        if i > from && src[i..].starts_with(delim) {
            let prev_ok = src[from..i]
                .chars()
                .next_back()
                .is_some_and(|ch| !ch.is_whitespace());
            let after = i + delim.len();
            let next_ok = if require_non_alnum_after {
                src[after..]
                    .chars()
                    .next()
                    .is_none_or(|ch| !ch.is_alphanumeric())
            } else {
                true
            };
            if prev_ok && next_ok {
                return Some(i);
            }
        }
        if let Some(ch) = src[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    None
}

fn parse_link_at<'a>(
    src: &'a str,
    start: usize,
    no_close_bracket: &mut bool,
    no_close_paren: &mut bool,
) -> Option<(&'a str, &'a str, usize)> {
    const MAX_URL_PAREN_DEPTH: usize = 4;

    let bytes = src.as_bytes();
    let mut i = start + 1;
    let mut close_bracket = None;
    let mut bracket_aborted = false;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 1;
            if let Some(ch) = src[i..].chars().next() {
                i += ch.len_utf8();
            }
            continue;
        }
        if bytes[i] == b'[' || bytes[i] == b'\n' || bytes[i] == b'\r' {
            bracket_aborted = true;
            break;
        }
        if bytes[i] == b']' {
            close_bracket = Some(i);
            break;
        }
        if let Some(ch) = src[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    let Some(close_bracket) = close_bracket else {
        if !bracket_aborted {
            *no_close_bracket = true;
        }
        return None;
    };

    let label = &src[start + 1..close_bracket];
    let after = close_bracket + 1;
    if !src[after..].starts_with('(') {
        return None;
    }

    let mut j = after + 1;
    let mut paren_depth = 0usize;
    let mut saw_any_close_paren = false;
    let mut close_paren = None;
    let mut paren_aborted = false;
    while j < bytes.len() {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 1;
            if let Some(ch) = src[j..].chars().next() {
                j += ch.len_utf8();
            }
            continue;
        }
        match bytes[j] {
            b'\n' | b'\r' => {
                paren_aborted = true;
                break;
            }
            b'(' => {
                paren_depth += 1;
                if paren_depth > MAX_URL_PAREN_DEPTH {
                    paren_aborted = true;
                    break;
                }
                j += 1;
            }
            b')' => {
                saw_any_close_paren = true;
                if paren_depth == 0 {
                    close_paren = Some(j);
                    break;
                }
                paren_depth -= 1;
                j += 1;
            }
            _ => {
                if let Some(ch) = src[j..].chars().next() {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }
    let Some(close_paren) = close_paren else {
        if !paren_aborted && !saw_any_close_paren {
            *no_close_paren = true;
        }
        return None;
    };

    let url = src[after + 1..close_paren].trim();
    Some((label, url, close_paren + 1))
}
