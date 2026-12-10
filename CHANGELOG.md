# Changelog

All notable changes to Surco are documented in this file. Tags never move; before `1.0.0`, breaking changes are listed first in each release section.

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
