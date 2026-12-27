# Contributing to surco

Thanks for contributing to `surco`! This repository is structured as a 10-crate Rust workspace (plus `xtask`) with strict architectural boundaries enforced automatically by workspace lints and `cargo xtask ci`.

---

## Workspace Architecture

```text
crates/surco-tokens    Perceptual OKLCH design tokens, 9 WCAG invariants, CSS/DTCG/TS exporters (0 external deps, wasm32-clean)
crates/surco-core      17-variant portable Document IR, Meter, Bars, ChartSpec, Sugiyama GraphSpec, Link, markdown::parse (pure, wasm32-clean)
crates/surco-term      UAX #29 CellGrid, Document/Graph layout, OKLCH -> ANSI 16/256 quantization (pure, wasm32-clean, 0 escapes)
crates/surco-tty       Single terminal device owner: raw mode, Kitty/SGR/focus/paste, leave/reenter, ANSI/OSC 8 painter
crates/surco-cli       Stream renderer, TerminalEnv/EnvNames, LiveRegion, optional clap_styles
crates/surco-markdown  GFM page, character-budgeted description, split-safe chat renderer (pure, wasm32-clean)
crates/surco-html      Static HTML5 + scoped inline SVG + token CSS + hardened CSP3 renderer (pure, wasm32-clean, zero WASM)
crates/surco-catalog   Canonical specimens covering all 17 Block variants (pure, wasm32-clean)
crates/surco-test      Cross-surface golden matrix, quality guards, loopback `/` + `/surco/` CSP site verifier, PTY driver
crates/surco-studio    `surco` CLI for token export/check, catalog previews, and static showcase export
xtask                  Automated CI checks, architecture invariants, WCAG palette audit, benchmarks, and release automation
```

### Core Architectural Boundaries

- **`surco-tokens`** has zero external dependencies (direct or transitive).
- **Pure crates** (`surco-tokens`, `surco-core`, `surco-term`, `surco-markdown`, `surco-html`, `surco-catalog`) allow only `unicode-width` and `unicode-segmentation`, prohibit `std::{env,fs,io,net,process,thread}` and `std::time::Instant`, and compile cleanly for `wasm32-unknown-unknown`.
- **Renderer isolation**: `surco-cli`, `surco-markdown`, and `surco-html` never depend on one another; only leaf crates (`surco-test`, `surco-studio`) may combine multiple renderers.
- **Single-device ownership**: `rustix`, `signal-hook`, and `crossterm` live exclusively in `surco-tty`, and only `surco-tty` emits raw ANSI escape sequences or enters raw mode.
- **Production safety**: `unsafe_code`, `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, and `clippy::unreachable` are denied workspace-wide, with zero `unsafe` exceptions anywhere under `crates/`.

---

## Toolchain & Local Verification

The Rust toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.100.1`, MSRV `1.100`, with `rustfmt` and `clippy`).

For fast local iteration:

```sh
cargo xtask quick
```

Before opening or updating a pull request, run the full verification suite and performance budgets:

```sh
cargo xtask ci
cargo xtask bench --check
```

`cargo xtask ci` runs formatting, all static `xtask` invariant checks (`deps`, `pure-core`, `one-device`, `words`, `catalog`), strict `clippy`, `rustdoc -D warnings`, and the workspace test suite (including live PTY and loopback HTTP static-site verification).

GitHub Actions (`.github/workflows/ci.yml`) additionally runs `--no-default-features` and `--all-features` matrices across Linux, macOS, and Windows, release `surco` CLI smoke checks (including `surco tokens check` and `surco export`), `wasm32-unknown-unknown` builds for all six pure crates, `x86_64-unknown-linux-musl`, MSRV `1.100.1`, `cargo deny --locked check`, and `cargo xtask bench --check`.

---

## Commits & Pull Requests

- Write all code, comments, UI text, and docs in English.
- Use [Conventional Commits](https://www.conventionalcommits.org/): `<type>(<scope>): <subject>` (for example, `feat(tokens): ...`, `fix(tty): ...`, `docs(readme): ...`).
- Stage paths deliberately (`git add <paths>`) and keep `Cargo.lock` up to date so `--locked` CI checks stay reproducible.
- Regenerate intentional golden changes with `SURCO_BLESS=1 cargo test -p surco-test --test catalog_goldens` and inspect every diff before committing.
- Keep `publish = false` on workspace crates.
