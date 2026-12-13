# Working in surco

`surco` is a deterministic, cross-surface Rust design system (`eulke/surco`).

## Where knowledge lives

A fact has one home. Update it in the commit that changes behavior; write nothing the code, its tests, and its `//!` already say.

1. Closed token and IR sets (`Tone`, `Fill`, `Syntax`, `Ground`, `Layer`, `Space`, `RadiusStep`, `TypeRole`, `MotionToken`, `Element`, `Depth`, `Stroke`): the Rust type that defines them.
2. Architecture, purity, single-device, wording, and catalog invariants: enforced automatically by `xtask` (`cargo xtask ci`).
3. Module behavior and rejected alternatives: the module's `//!` doc comment; single-item subtleties: `///` or inline comment.
4. User overview and host matrix: `README.md` and `docs/{pieces,applications,hosts}.md`.

## Dependency rules

- `surco-tokens` has zero external dependencies.
- Pure crates (`surco-tokens`, `surco-core`, `surco-term`, `surco-markdown`, `surco-catalog`) allow only `unicode-width`, `unicode-segmentation`, and `strsim`; zero IO, env, process, thread, `Instant`, `serde`, or `clap`.
- Sibling hosts (`surco-cli`, `surco-tui`, `surco-web`, `surco-desktop`) never depend on one another.
- Single-owner dependencies: `rustix`/`signal-hook`/`crossterm` live only in `surco-tty`; `ratatui` (`default-features = false`) lives only in `surco-tui`.
- Only `surco-tty` emits raw ANSI control sequences or enters raw mode.
- Workspace lints deny `unsafe_code`, `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, and `clippy::unreachable` in non-test code.

## Commands

Run before opening or updating a pull request:

```sh
cargo xtask ci
cargo xtask bench --check
```

For fast local iteration (never run blanket `cargo clean`):

```sh
cargo xtask quick
```

## Conventions

- English only for all code, comments, UI text, and docs.
- Conventional Commits (`feat(...)`, `fix(...)`, `refactor(...)`, `test(...)`, `docs(...)`, `ci(...)`, `chore(...)`).
- Stage paths deliberately (`git add <paths>`). Keep `publish = false` on workspace crates.
