# Contributing to surco

Thanks for contributing to `surco`! This repository is structured as a 9-crate Rust workspace with strict architectural boundaries enforced by workspace lints and automated tests.

---

## Workspace Architecture (9-Crate DAG)

```text
crates/surco-tokens    WCAG-verified design tokens (0 external deps; optional serde)
crates/surco-core      Pure semantic document, Element tree, Blocks, Diagrams, and Code primitives
crates/surco-cli       Unified CLI/terminal surface (ANSI 24b/16c/NO_COLOR/ASCII stream + `interact` feature for inline prompts)
crates/surco-tui       Full-screen TUI App loop (depends on surco-cli with `default-features = false`)
crates/surco-markdown  Pure Markdown surface over surco-core
crates/surco-web       HTML + CSS custom-property token sheet + SVG diagrams over surco-core
crates/surco-desktop   Reserved native/GPUI design contract crate over surco-tokens + surco-core
crates/surco-test      Dev-only golden matrix, WCAG/ASCII guards, architecture_guard, headless TestDriver
crates/surco-studio    `surco` CLI workbench (TUI + stdlib TcpListener web Storybook/Live Composer/Golden Diff)
```

*(All 9 workspace crates listed in `Cargo.toml` are active and verified together in CI.)*

### Core Architectural Boundaries

- **`surco-tokens`** has zero external runtime dependencies by default (`serde` is strictly optional), zero ANSI escapes, and zero HTML/CSS strings.
- **`surco-core`** has zero IO, terminal, ANSI, HTML, or TUI dependencies.
- **`surco-cli`** keeps inline interactive widgets in `pub mod interact` behind `default = ["interact"]`. Disabling default features (`default-features = false`) yields a pure ANSI stream renderer with zero `crossterm` or `ratatui` dependencies, which `surco-tui` consumes directly.
- **`surco-desktop`** depends solely on `surco-tokens` and `surco-core`.
- **Production safety:** `unsafe_code = "forbid"`, and `unwrap_used`, `expect_used`, `panic`, and `unreachable` are denied in non-test library code.

---

## Toolchain & Local Verification

The Rust toolchain is pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.98.0` with `rustfmt` and `clippy`).

Run the full CI suite locally before opening a pull request:

```sh
# 1. Formatting
cargo fmt --all -- --check

# 2. Strict clippy (no-default, default, and all features)
cargo clippy --workspace --all-targets --no-default-features --locked -- -D warnings
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# 3. Rustdoc warning check (no-default, default, and all features)
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --no-default-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked

# 4. Architecture guard & workspace tests (no-default, default, and all features)
env -u SURCO_BLESS cargo test -p surco-test --test architecture_guard --locked
env -u SURCO_BLESS cargo test -p surco-cli --no-default-features --locked
env -u SURCO_BLESS cargo test -p surco-tui --no-default-features --locked
env -u SURCO_BLESS cargo test --workspace --no-default-features --locked
env -u SURCO_BLESS cargo test --workspace --locked
env -u SURCO_BLESS cargo test --workspace --all-features --locked

# 5. Isolated 9-crate check matrix
for crate in surco-tokens surco-core surco-cli surco-tui surco-markdown surco-web surco-desktop surco-test surco-studio; do
  cargo check -p "$crate" --all-targets --no-default-features --locked
  cargo check -p "$crate" --all-targets --locked
  cargo check -p "$crate" --all-targets --all-features --locked
done

# 6. Dependency governance, release binary, and musl cross-check
cargo deny --locked check
cargo deny --locked --all-features check
cargo build --release --locked --bin surco
cargo check --target x86_64-unknown-linux-musl --locked
```

---

## Commits & Pull Requests

- Use [Conventional Commits](https://www.conventionalcommits.org/) in English: `<type>(<scope>): <subject>` (for example, `feat(tokens): ...`, `fix(cli): ...`, `docs(readme): ...`).
- Keep `Cargo.lock` tracked and up to date so `--locked` CI checks remain reproducible.
- When golden fixtures are active in `surco-test`, regenerate intentional visual diffs with `SURCO_BLESS=1` and inspect every diff before committing.
- Keep `publish = false` in member `Cargo.toml` manifests while workspace crates are under active pre-release development.
