# Changelog

All notable changes to Surco are documented in this file. Tags never move; before `1.0.0`, breaking changes are listed first in each release section.

## [0.2.0] - 2026-12-10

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
