# Working in surco

`surco` is a deterministic, cross-surface Rust design system (`eulke/surco`) for terminal streams, inline interactive prompts, full-screen TUIs, Markdown, HTML/CSS/SVG, and native desktop contracts.

## Where knowledge lives

A fact has one home. Read it there, and update it there in the commit that changes behavior; write nothing the code, its tests, and its `//!` already say.

1. Closed sets (`Tone`, `Fill`, `Syntax`, `Ground`, `Layer`, `Ansi`, `MotionToken`, `Block`, `Element`, `Depth`): the Rust type that defines them — never duplicated in prose.
2. Architectural invariants (strict 9-crate DAG, pure `surco-tokens` and `surco-core`, `surco-cli` feature-gated `interact` purity, `surco-desktop` zero-terminal purity, WCAG contrast floors, ASCII zero-fact-loss): enforced by automated tests (`surco-tokens` unit tests and `surco-test` / `architecture_guard`).
3. How a module works or why it rejects an alternative: its `//!` doc comment. One item or subtlety: its `///` doc comment or an inline comment at that line.
4. What users do and rely on: `README.md`.
5. Contributor workflow and verification commands: `CONTRIBUTING.md`. Why something changed: the commit message.

Delete stale prose rather than letting it drift; git keeps the history.

## 9-Crate Architecture & Invariants

```text
surco-tokens (0 external deps; optional serde)
  └── surco-core (surco-tokens, pure IR, Elements, Blocks, Diagrams, Code; zero IO/ANSI/HTML/TUI deps)
        ├── surco-cli (unified terminal/CLI surface: ANSI stream renderer + default feature `interact` for inline prompts)
        │     └── surco-tui (depends on surco-cli with `default-features = false`; full-screen Ratatui App loop)
        ├── surco-markdown (pure Markdown surface; 0 extra deps)
        ├── surco-web (HTML + CSS custom-property token sheet + SVG diagrams; 0 terminal deps)
        └── surco-desktop (reserved native/GPUI design contract over surco-tokens + surco-core; 0 terminal/TUI deps)

Dev / Workbench:
  surco-test (dev-only golden matrix, WCAG/ASCII guards, headless TestDriver)
  surco-studio (`surco` binary: TUI workbench + stdlib TcpListener web Storybook/Live Composer/Golden Diff)
```

- **Strict DAG:** Dependencies flow strictly downward in the 9-crate DAG above. Sibling surfaces (`surco-cli`, `surco-markdown`, `surco-web`, `surco-desktop`) never depend on one another.
- **`surco-tokens` purity:** Zero external runtime dependencies by default (only optional `serde`), zero ANSI escapes, zero HTML/CSS strings, and zero panicking paths.
- **`surco-core` purity:** Zero IO, platform, ANSI escape, HTML, or TUI dependencies.
- **`surco-cli` feature isolation:** Core ANSI rendering (`default-features = false`) has zero `crossterm` or `ratatui` dependencies. Inline interactive prompts live in `surco_cli::interact` behind the `interact` feature (enabled in `default = ["interact"]`). `surco-tui` depends on `surco-cli` with `default-features = false`.
- **Zero panic/unsafe in production code:** `unsafe_code = "forbid"` and workspace clippy lints deny `unwrap_used`, `expect_used`, `panic`, and `unreachable` in non-test library code (`clippy.toml` permits `unwrap`/`expect`/`panic` in tests; crate roots allow `clippy::unreachable` under `#[cfg(test)]`).
- **Cross-platform:** All crates compile cleanly on Linux (`x86_64-unknown-linux-musl` static builds included), macOS, and Windows (any Unix-only dependency such as `nix` is strictly `#[cfg(unix)]`).

## Commands

Run before opening or updating a pull request (matching `.github/workflows/ci.yml`):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --no-default-features --locked -- -D warnings
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --no-default-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
env -u SURCO_BLESS cargo test -p surco-test --test architecture_guard --locked
env -u SURCO_BLESS cargo test -p surco-cli --no-default-features --locked
env -u SURCO_BLESS cargo test -p surco-tui --no-default-features --locked
env -u SURCO_BLESS cargo test --workspace --no-default-features --locked
env -u SURCO_BLESS cargo test --workspace --locked
env -u SURCO_BLESS cargo test --workspace --all-features --locked
cargo deny --locked check
cargo deny --locked --all-features check
cargo build --release --locked --bin surco
cargo check --target x86_64-unknown-linux-musl --locked
for crate in surco-tokens surco-core surco-cli surco-tui surco-markdown surco-web surco-desktop surco-test surco-studio; do
  cargo check -p "$crate" --all-targets --no-default-features --locked
  cargo check -p "$crate" --all-targets --locked
  cargo check -p "$crate" --all-targets --all-features --locked
done
```

## How to work

- Use English for all documentation, comments, UI text, and examples.
- Use Conventional Commits (`feat(...)`, `fix(...)`, `docs(...)`, `ci(...)`, `refactor(...)`, `test(...)`, `chore(...)`).
- Stage paths deliberately (`git add <paths>`) so unrelated edits are never swept into a commit.
- Keep `publish = false` on workspace crates until a release is explicitly intended; never push crates manually.
