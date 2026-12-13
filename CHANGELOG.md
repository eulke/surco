# Changelog

All notable changes to Surco are documented in this file. Tags never move; before `1.0.0`, breaking changes are listed first in each release section.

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
