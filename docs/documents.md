# Portable Documents, Charts & Graphs

Surco's document engine lets you construct structured output once against pure `surco-core` value types and render it deterministically to ANSI/ASCII terminals (`surco-term`, `surco-cli`), GitHub-Flavored Markdown and chat channels (`surco-markdown`), and static HTML5 + inline SVG reports (`surco-html`).

All core and pure renderer crates (`surco-tokens`, `surco-core`, `surco-term`, `surco-markdown`, `surco-html`, `surco-catalog`) contain zero IO, environment, threading, or clock dependencies and compile cleanly for `wasm32-unknown-unknown`.

## The 15-Variant Portable `Document` IR

A `Document` holds an optional `title`, optional `subtitle` (`RichText`), top-level `metadata: Vec<KeyValueRow>`, and an ordered `Vec<Block>`.

`Block` is a closed 15-variant enum (`BLOCK_VARIANT_COUNT == 15`):

1. `Block::Empty` — explicit no-op block.
2. `Block::Section` — titled hierarchy with optional `HeadingLevel`, subtitle, and child blocks.
3. `Block::Paragraph` — `RichText` styled with a `TypeRole` and `WrapMode`.
4. `Block::List` — ordered, unordered, or task checklists (`ListItem { checked, content, children }`).
5. `Block::KeyValue` — aligned metadata pairs with optional muted hints.
6. `Block::Table` — typed columns (`ColumnAlign`, `ColumnWidth`), rows, optional caption, and empty fallback.
7. `Block::CodeBlock` — syntax-highlighted listings and unified/dual-gutter diffs (`CodeLine` with `base`/`head`/`number`, `CodeLineRole`, inline `note`).
8. `Block::Callout` — semantic `Tone` + optional `IconKind` + title + nested body blocks.
9. `Block::BadgeRow` — inline semantic status pills (`Badge { label, tone, variant, icon }`).
10. `Block::Progress` — determinate/indeterminate bars (`ProgressKind::Bar`) and multi-segment breakdown bars (`ProgressKind::Segmented`).
11. `Block::Divider` — plain or labeled separator rule.
12. `Block::Disclosure` — collapsible summary + nested blocks (`<details>` in HTML and GFM).
13. `Block::Chart(Box<ChartSpec>)` — static data visualization (`Bar`, `Line`, `Area`, `Sparkline`, `Histogram`) with nice axis ticks and NaN/Inf sanitization.
14. `Block::Graph(Box<GraphSpec>)` — static layered directed graph with deterministic Sugiyama layout (`layout_graph`), `GraphLane` / `GraphGroup` clustering, `to_mermaid()`, and accessible `outline()`.
15. `Block::AtDepth { depth, child }` — progressive disclosure (`Depth::{Glance, Full, Dig}`), filtered cleanly via `Document::at_depth(depth)`.

## Inline Rich Text & Safe Links

`RichText` is a sequence of `TextRun` values carrying semantic `Tone`, `TextFill`, `Syntax`, inline emphasis/strong/strikethrough/code/diff marks, and optional validated `Link`. Semantic `IconKind` icons attach directly to structured block elements (`ListItem::marker`, `Callout::icon`, `Badge::icon`, and `GraphNode::icon`).

`Link::parse` enforces strict URL safety across all renderers:

- Allows `https://`, `http://` (`Target::Web`), `mailto:` (`Target::Mail`), `#anchor` (`Target::Within`), and safe relative paths (`Target::Relative`).
- Strictly rejects `file://`, `javascript:`, `data:`, `vbscript:`, control characters, whitespace, quotes, angle brackets, backslashes, protocol-relative `//`, and parent traversal `..`.
- Local file references (`Target::File`) are constructed exclusively programmatically via `Link::file(path)` (never parsed from untrusted text); terminal hosts emit OSC 8 links while `surco-html` and `surco-markdown` degrade `Target::File` safely to inline monospace code (never leaking `href="file://..."`), and `surco-html` emits `rel="noopener noreferrer"` on external anchors.

## Linear-Time Markdown Ingestion

`surco_core::markdown::parse(input: &str) -> Document` parses untrusted CommonMark/GFM input (headings, paragraphs, nested lists, task lists, fenced code blocks, tables, blockquotes, links, inline formatting) in linear time with zero catastrophic backtracking and applies `Link::parse` to every parsed link.

## Renderers

### Terminal Grid & Stream (`surco-term` + `surco-cli`)

```rust
use surco_cli::{ColorDepth, GlyphSet, Terminal};
use surco_core::{Block, Document, RichText};
use surco_tokens::Theme;

let doc = Document::new()
    .title("Build Summary")
    .with(Block::paragraph(RichText::plain("All checks passed.")));

let terminal = Terminal::new(80, Theme::dark(), ColorDepth::Truecolor, GlyphSet::Unicode, true);
print!("{}", terminal.draw(&doc));
```

`surco_term::render_document` renders any `Document` into a pure UAX #29 grapheme-aware `CellGrid` (zero ANSI escape codes). Calling `CellGrid::to_preview_block()` converts a rendered grid into a syntax-safe `Block::CodeBlock` so static HTML documentation can display faithful colored terminal previews without round-tripping raw escape sequences.

### GitHub-Flavored Markdown & Chat (`surco-markdown`)

- `surco_markdown::page(&doc)` — full GFM with `[!NOTE]`/`[!WARNING]` alerts, pipe-escaped tables, `<details>` folds, accessible chart tables, and Mermaid graph blocks.
- `surco_markdown::description(&doc, max_chars)` — hard character-budget truncation that closes any open code fence or `<details>` block cleanly and appends `… (+N more)`.
- `surco_markdown::chat(&doc, Limits::SLACK)` — splits long documents into fence-safe, table-header-repeating `Message { markdown, plain }` chunks with screen-reader fallback text.

### Static HTML5 + Inline SVG (`surco-html`)

- `surco_html::Page::new(&doc)` builds a complete standalone HTML5 page with token-driven CSS (`document_css()`), per-SVG scoped `<defs>` IDs (`s-svg-{idx}-...`) for charts and Sugiyama graphs, zero WebAssembly, zero `data:` URIs, and a hardened CSP3 `<meta>` policy (`static_page_csp_meta`) that computes inline script `'sha256-...'` hashes internally and omits `frame-ancestors` per W3C CSP3 §8.1.

## Catalog & Verification (`surco-catalog`, `surco-test`, `surco-studio`)

- `surco-catalog` defines canonical specimens covering all 15 `Block` variants, verified automatically by `cargo xtask catalog --check`.
- `surco-test` provides cross-surface golden snapshots (`ansi`, `ascii`, `markdown`, `html`), quality guards (`check_ascii`, `check_width`, `check_plain`, `check_facts`, `check_html_safety`, `check_contrast`), and `verify_static_site(dir)` — a pure-Rust loopback HTTP crawler that validates every exported asset at both `/` and `/surco/` alongside CSP3 and SHA-256 script hashes.
- `surco export <dir>` generates the complete zero-WASM Design System & Document Showcase (`index.html`, `tokens.html`, `documents.html`, `charts.html`, `graphs.html`, per-specimen multi-surface pages, `surco.css`, `surco.tokens.json`, `surco.ts`).
