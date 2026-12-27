# Surco

Surco is a deterministic, cross-surface Rust design system focused on three foundations shared across terminal, Markdown, HTML, desktop, and web products:

1. **Perceptual Design Tokens & Multi-Platform Exporters (`surco-tokens`)** — Zero-dependency OKLCH color system, 4 WCAG-verified themes, unitless geometric scales, a 9-invariant WCAG verifier, and deterministic exporters for Rust, CSS Custom Properties (+ Tailwind CSS v4 `@theme inline`), W3C DTCG 2025.10 JSON, and TypeScript.
2. **Portable Document & Report Engine (`surco-core`, `surco-term`, `surco-cli`, `surco-markdown`, `surco-html`)** — Build a structured document, receipt, table, diff, static chart, or Sugiyama layered DAG once and render it deterministically to ANSI/ASCII terminals, GitHub-Flavored Markdown / chat messages, and static HTML5 + inline SVG pages.
3. **Unified Cross-Platform Terminal Device (`surco-tty`)** — One panic-safe terminal layer (raw mode, Kitty Keyboard Protocol, SGR Mouse, focus reporting, 1 MiB bounded bracketed paste, `SIGTSTP` suspend/resume, `$EDITOR` handoff with pauseable reader, capability detection, single `BSU`/`ESU` synchronized frames, and ANSI/OSC 8 painting) shared by CLI hosts and native Ratatui TUI consumers.

## Architecture

```text
surco-tokens (0 external deps, wasm32-clean)
  ├── OKLCH perceptual themes (dark, light, high-contrast dark/light), unitless scales, WCAG 9-invariant verifier
  └── Zero-dep exporters: CSS (+ Tailwind v4 @theme inline), W3C DTCG 2025.10 JSON, TypeScript
        │
        ├── surco-core (pure, wasm32-clean)
        │     └── 17-variant portable Document/Block IR, RichText, Link, IconKind, static ChartSpec,
        │         static GraphSpec + Sugiyama layout, linear-time CommonMark/GFM markdown::parse
        │           │
        │           ├── surco-term (pure, wasm32-clean, zero ANSI escapes)
        │           │     └── Document & Graph -> UAX #29 CellGrid, GlyphSet, OKLCH -> ANSI 16/256 TermPalette
        │           ├── surco-markdown (pure, wasm32-clean)
        │           │     └── GFM page(), budgeted description(max_chars), split-safe chat(Limits)
        │           └── surco-html (pure, wasm32-clean)
        │                 └── Static HTML5 + scoped inline SVG + token CSS + hardened CSP3 meta (zero WASM)
        │
        ├── surco-tty (native OS; sole owner of raw mode, escape sequences, rustix/signal-hook/crossterm)
        │     └── RawTerminal, leave/reenter, pauseable Reader, Kitty/SGR/focus/paste, InlineRegion, ANSI/OSC 8 painter
        │
        └── surco-cli (native OS; optional `clap` feature)
              └── Unclamped stream Terminal, TerminalEnv/EnvNames, ColorWhen, LiveRegion, clap_styles

Catalog, Verification & CLI:
  surco-catalog (pure, wasm32-clean; specimens covering all 17 Block variants)
  surco-test    (golden matrix, WCAG/ASCII/width/HTML guards, loopback `/` + `/surco/` CSP verifier, PTY driver)
  surco-studio  (`surco` CLI: `tokens export`, `tokens check`, `list`, `show`, `export`)
  xtask         (`cargo xtask ci`, `quick`, `deps`, `pure-core`, `one-device`, `words`, `catalog`, `palette`, `bench`, `release`)
```

## Quick Start: Design Tokens

```rust
use surco_tokens::{Theme, assert_wcag_aa_floors};
use surco_tokens::export::{CssExportOptions, export_default_css_bundle, export_default_dtcg_json};

let dark = Theme::dark();
assert!(assert_wcag_aa_floors(&dark).is_ok());

let css = export_default_css_bundle(&CssExportOptions {
    include_tailwind_theme: true,
    ..CssExportOptions::default()
});
let dtcg_json = export_default_dtcg_json();
```

## Quick Start: Portable Documents

```rust
use surco_cli::{ColorDepth, GlyphSet, Terminal};
use surco_core::{Block, Document, RichText};
use surco_tokens::Theme;

let doc = Document::new()
    .title("Release Verification")
    .with(Block::paragraph(RichText::plain(
        "Every portable document renders cleanly across terminal streams, Markdown, and HTML5 + SVG.",
    )));

let terminal = Terminal::new(80, Theme::dark(), ColorDepth::Truecolor, GlyphSet::Unicode, true);
print!("{}", terminal.draw(&doc));

let markdown = surco_markdown::page(&doc);
let html = surco_html::Page::new(&doc).render();
```

## Surfaces and Proven Platforms

| Surface | Crate | Target | Proven on | Notes |
|---|---|---|---|---|
| Design tokens & exporters | `surco-tokens` | Native & `wasm32` | Linux, macOS, Windows, `wasm32` | Zero external dependencies; CSS (+ Tailwind v4), W3C DTCG 2025.10 JSON, TypeScript, WCAG 9-invariant verifier. |
| Terminal layout & color quantization | `surco-term` | Native & `wasm32` | Linux, macOS, Windows, `wasm32` | Pure UAX #29 `CellGrid`, box-drawn Sugiyama graphs, perceptual OKLCH to ANSI 16/256/Truecolor; zero escape sequences. |
| Terminal device & input | `surco-tty` | Native OS | Linux (glibc + musl), macOS, Windows | Raw mode, Kitty keyboard, SGR mouse, focus events, 1 MiB paste cap, `SIGTSTP`, `$EDITOR` handoff, `BSU`/`ESU` painting. |
| CLI streams & live progress | `surco-cli` | Native OS | Linux (glibc + musl), macOS, Windows | Unclamped terminal widths, `NO_COLOR`/`CLICOLOR_FORCE`, `LiveRegion` with cursor restore, optional `clap_styles`. |
| Markdown & chat | `surco-markdown` | Native & `wasm32` | Linux, macOS, Windows, `wasm32` | GFM `page`, hard-budget `description`, split-safe `chat` with screen-reader fallback, Mermaid graphs. |
| Static HTML5 & inline SVG | `surco-html` | Native & `wasm32` | Linux, macOS, Windows, `wasm32` | Scoped per-SVG `<defs>`, zero WebAssembly, zero `data:` URIs, hardened CSP3 `<meta>` with SHA-256 script hashes. |

## `surco` CLI

```sh
cargo run --bin surco -- --help
cargo run --bin surco -- tokens check
cargo run --bin surco -- tokens export --format all --tailwind --out ./tokens
cargo run --bin surco -- tokens export --format all --tailwind --out ./tokens --check
cargo run --bin surco -- list
cargo run --bin surco -- show documents/receipt --format ansi --width 90
cargo run --bin surco -- export ./site
```

## Guides & Releases

- [docs/tokens.md](docs/tokens.md) — perceptual OKLCH tokens, 9 WCAG invariants, unitless scales, and CSS/DTCG/TypeScript exporters.
- [docs/documents.md](docs/documents.md) — 17-variant portable `Document` IR, meters and bars, static charts, Sugiyama graphs, Markdown ingestion, and cross-surface renderers.
- [docs/terminal.md](docs/terminal.md) — `surco-tty` device lifecycle, `surco-cli` streams & `LiveRegion`, native Ratatui integration, and PTY testing.
- [CONTRIBUTING.md](CONTRIBUTING.md) — workspace boundaries, local CI verification, and commit conventions.
- [CHANGELOG.md](CHANGELOG.md) — release history. Each release publishes the standalone static Design System & Document Showcase to [GitHub Pages](https://eulke.github.io/surco/) and attaches `surco-studio-v<version>.tar.gz` to [GitHub Releases](https://github.com/eulke/surco/releases).
