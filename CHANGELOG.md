# Changelog

All notable changes to Surco are documented in this file. Tags never move; breaking changes are listed first in each major release section.

## [2.0.1] - 2026-12-27

### Fixed
- A terminal table with little room keeps an ID, a figure and other short cells whole. It gives up its sentences first, then the headings that are wider than the cells under them, then the rest of its text, and last its figures and short cells. In 2.0.0 every column of text went down to three cells before a column with `ColumnWidth::Shrink` gave any, so an ID was cut beside a figure that still had room.

## [2.0.0] - 2026-12-27

### Breaking Changes
- **New Cases in Closed Types (`surco-core`, `surco-term`)**: `Block` has 17 variants, `CellBg` has three more, `IconKind` has one more, and `CellStyle` has the field `soft`. A `match` over any of the enums, or a `CellStyle` written field by field, needs the new cases. Nothing else has to change.

### Added
- **Meter (`Block::Meter`)**: One figure against a limit, in words and on a bar, with a level (`MeterLevel`) and a certainty for each part (`Certainty::{Settled, InProgress, Reserved, Expected}`). The value stays at any width, a sign says the level without color, and HTML gives assistive technology a `role="meter"` with the figure in one sentence.
- **Bars (`Block::Bars`)**: Rows compared at one scale, each with a label, a figure, and one or more parts, with a legend that gives every named part a tone and a mark.
- **Meter Bar for Full-Screen Terminal Apps (`surco_term::render_meter_bar`, `surco_term::meter_sign`)**: Draws the bar alone in a given number of columns: to an eighth of a cell with 24-bit color, in whole cells with fewer colors, and as `[#########===..]` in ASCII.
- **Bar Colors (`Theme::track`, `Theme::tone_soft`, `TONE_SOFT_PERCENT`)**: The ground of a bar and the softer shade of a tone, with `CellBg::{ToneFg, ToneSoft, Track}` and `CellStyle::soft` for terminal cells.
- **Icon (`IconKind::LimitReached`)**: The octagon beside the value of a meter that is at its limit.
- **Specimens**: `documents/meters` and `documents/bars`.

### Changed
- The plain text of a chat message (`Message::plain`) leaves out the bars of meters and comparisons, and the spaces at the end of a table row.
- `surco_test::check_plain` compares a painted terminal with its own cells, and those cells with the ones of a terminal without color, the bar of a meter aside: how finely it is drawn depends on color, and what it says does not.

### Fixed
- A `|` in a cell of a table stays in the plain text of a chat message: it parted the cell in two and left its `\` behind.
- A terminal table that does not fit cuts its text before its figures: a column with `ColumnWidth::Shrink` is the last one to give its width.

## [1.0.0] - 2026-12-13

### Breaking Changes
- **Focused v1.0 Architecture**: Retired interactive application framework crates (`surco-desktop`, `surco-web`, `surco-tui`, `surco-studio-web`), inline interactive prompt host (`surco_cli::hold`), WebDriver harness (`surco_test::browser`), and the legacy `App`/`Screen`/`Piece`/`Doc` model so consumers build native interactive applications directly on their platform stack while sharing Surco's design tokens, portable document engine, and terminal device layer.
- **Perceptual OKLCH Token Root API (`surco-tokens`)**: Promoted the OKLCH `Theme` model (`dark`, `light`, `high_contrast_dark`, `high_contrast_light`), closed semantic palettes (`SurfacePalette`, `InkPalette`, `BorderPalette`, `ControlPalette`, `SemanticTones`, `DiffPalette`, `DataVizPalette`, `SyntaxPalette`), unitless scales, and 9-invariant WCAG verifier to the `surco-tokens` crate root with zero external dependencies.
- **15-Variant Portable Document IR (`surco-core`)**: Promoted the closed 15-variant `Document` / `Block` IR, `RichText`, strict `Link` / `Target`, `IconKind`, `Depth`, static `ChartSpec`, static Sugiyama `GraphSpec`, and linear-time `markdown::parse` to the `surco-core` crate root.
- **Standalone Static HTML5 Renderer (`surco-html`)**: Replaced `surco-web` with pure, zero-WASM `surco-html` (`Page`, `document_css`, `render_document_fragment`, `static_page_csp_meta`, `render_chart_svg`, `render_graph_svg`).
- **Unified Terminal Device Events (`surco-tty`)**: Replaced legacy stroke/event types with `surco-tty`-owned `KeyEvent`, `KeyCode`, `KeyModifiers`, `MouseEvent`, `TtyEvent`, `RawTerminal::leave()`/`reenter()`/`with_released_terminal()`/`suspend()`, pauseable `Reader`, and `EnvNames` capability detection.
- **Studio CLI (`surco-studio`)**: Switched `surco` to a deterministic CLI (`arg_required_else_help = true`) exposing `tokens export`, `tokens check`, `list`, `show`, and `export`.

### Added
- **Multi-Platform Token Exporters (`surco_tokens::export`)**: Zero-dependency exporters for CSS Custom Properties (with optional Tailwind CSS v4 `@theme inline`), W3C DTCG 2025.10 JSON, and strict TypeScript constants, plus `surco tokens export [--tailwind] [--check]` and `surco tokens check`.
- **WCAG Invariant 9 (`surco_tokens::wcag`)**: Enforces `>= 3.0:1` non-text contrast for all 8 `DataVizPalette.series` colors against `surfaces.base`.
- **Pure Terminal Grid & Color Quantizer (`surco-term`)**: Added UAX #29 `CellGrid`, `render_document`, `render_graph` box-drawing, `CellGrid::to_preview_block()`, and perceptual OKLCH to ANSI 16/256 `TermPalette`.
- **Zero-WASM Static Showcase (`surco export`)**: Generates `index.html`, `tokens.html`, `documents.html`, `charts.html`, `graphs.html`, per-specimen multi-surface pages (HTML5+SVG, colored terminal preview, Plain ASCII, GFM), live Dark/Light/HC Dark/HC Light theme switcher with CSP3 SHA-256 hash, and downloadable `surco.css`, `surco.tokens.json`, and `surco.ts`.
- **Loopback Subpath & CSP Verifier (`surco_test::verify_static_site`)**: Pure-Rust loopback HTTP crawler verifying every static-site asset at both `/` and `/surco/`, CSP3 policy, inline script SHA-256 hashes, and unique inline SVG IDs.
- **Guides**: Replaced legacy guides with `docs/tokens.md`, `docs/documents.md`, and `docs/terminal.md`.

### Fixed
- **Per-stream Color Detection (`surco-tty`, `surco-cli`)**: Resolved piped stdout vs TTY stderr color depth independently (`TerminalCaps::color_depth_for`) and honored `CLICOLOR_FORCE` on non-TTY streams.
- **Cursor Visibility & Synchronized Painting (`surco-tty`, `surco-cli`)**: Guaranteed cursor restoration on `LiveRegion`/`InlineRegion` clear, finish, suspend, and drop; preserved rightmost cells in full-width synchronized frames; emitted SGR reverse in ANSI-16 mode; sanitized OSC 8 control characters; guarded Kitty teardown behind protocol-enable flags; added Windows mouse capture toggling and 1 MiB UTF-8 paste capping; rechecked `SIGWINCH` on Unix reader resume.
- **Link, HTML & Markdown Hardening (`surco-core`, `surco-markdown`, `surco-html`)**: Degraded `Target::File` links safely without emitting `file://` hrefs, enforced exact `max_chars` budgets with balanced fences and `<details>` tags, added `rel="noopener noreferrer"` on external anchors, and scoped every inline SVG `<defs>` ID per document.

### Changed
- Tightened `xtask` workspace invariants (`PURE_CRATES`, `RENDERER_CRATES`, zero `unsafe` exceptions across `crates/`, 15-variant `Block` catalog coverage, and word-boundary domain hygiene across crates, `docs/`, and `README.md`).

## [0.4.1] - 2026-12-12

### Fixed
- fix(desktop,tui,tty,cli): fix terminal width, graphemes, paste, suspend, and desktop list/field/overlay bugs
- fix(test): enforce blocking sockets, bounded HTTP header draining, and all-features clippy hygiene
- fix(web): key virtual spacers, disable scroll anchoring, and stabilize Safari live session
- fix(web): relative subpath bundles, canonical CSP, guarded input, and virtualized scroll

### Changed
- test(studio): validate live PTY 45/160-col layout via vt100 for Windows ConPTY compatibility

## [0.4.0] - 2026-12-12

### Breaking Changes
- feat(core)!: add Input::Context(PartId) and dynamically anchored desktop popovers

## [0.3.0] - 2026-12-11

### Added
- feat(desktop): complete host lifecycle with async Mailbox wake, pulse timer, menus, geometry, and live TrayHandle
- feat(controls): add rich interactive form controls and stable PartId scoping

### Fixed
- fix(web): load bundle assets from root for SPA deep routes and type chars individually in browser_live

## [0.2.1] - 2026-12-10

### Fixed
- fix(docs): remove wasm-only intra-doc link in surco-studio-web

### Changed
- chore(toolchain): unify workspace and CI on Rust 1.100.1 (MSRV 1.100)

## [0.2.0] - 2026-12-10

### Breaking Changes
- **Open `Piece` and `LaysRegion` traits (`surco-core`)**: Replaced the closed `Block` enum with open `Piece` (`cells`, `markup`, `boxes`) and `LaysRegion` traits composed in `Doc` and `Screen`, and removed the `clap` feature from `surco-core`.
- **Unified `App` / `Turns` contract (`surco-core`, `surco-tui`)**: Moved `App` (`update(&mut self, Input<News>) -> Step<Effect>`, `view(&self, &View) -> Screen`), `Turns`, `Mailbox`, `View.beside`, `Posture`, and typed `Stroke` into `surco-core`; `surco_tui::run` now takes `(app, performer, Config)`.
- **Single-device terminal I/O (`surco-tty`, `surco-cli`)**: Replaced `CrosstermHost` and ad-hoc ANSI emitters with `surco-tty` and inline `surco_cli::hold` / `hold_scripted` prompt hosts.
- **Document & HTML renderers (`surco-markdown`, `surco-web`)**: Replaced `Markdown` / `Html` wrapper types with `surco_markdown::{page, page_screen, description, chat}` and `surco_web::{Page, render_element, render_screen, mount}`.
- **WCAG AA palette tuning (`surco-tokens`)**: Adjusted dark and light token ramps to meet WCAG AA contrast floors across both grounds.

### Added
- feat(hosts): browser WASM host, GPUI desktop host, and WebDriver driver
- feat(tokens): meet WCAG AA contrast floors across dark and light palettes
- feat(workspace): open piece model, unified surco-tty, catalog, and guards

### Fixed
- fix(web): cache document title updates and drive real WebDriver activation in live browser test
- fix(ci): warm up Safari frame benchmark and run Linux Xvfb desktop still under dbus-run-session
- fix(web): pass explicit WASM module URL in boot.js and fix desktop cargo-deny manifest-path
- fix(tui): use ratatui std feature without critical-section and harden PTY test

### Changed
- test(studio): answer ConPTY ESC[6n cursor-position query in live PTY test
- test(studio): synchronize live PTY test on rendered content for Windows ConPTY

## [0.1.1] - 2026-12-05

### Fixed
- fix(surco-tui): resize `HeadlessApp` without querying the host terminal
- fix(repo): check text files out with LF on every host
- test(surco-tui): hold the PTY slave until the master is drained and ignore `SIGHUP` in closed-PTY children
- test(surco-core): format path cases in the host separator
- ci(deny): pass `--all-features` once and check the default dependency graph

## [0.1.0] - 2026-12-04

### Added
- Initial cross-surface design system workspace (`surco-tokens`, `surco-core`, `surco-cli`, `surco-tui`, `surco-markdown`, `surco-web`, `surco-catalog`, `surco-studio`, `surco-test`, and `xtask`).
