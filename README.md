# surco

`surco` is a deterministic, cross-surface Rust design system. One set of WCAG-verified design tokens and semantic document primitives renders consistently across terminal ANSI streams, inline interactive CLI prompts, full-screen TUIs, Markdown, HTML/CSS/SVG, and native desktop contracts.

## Workspace Layout (9-Crate DAG)

| Crate | Role | Status |
|---|---|---|
| `surco-tokens` | WCAG-verified dark/light palettes, semantic roles, spacing, radii, motion (`0` external deps; optional `serde`) | Implemented |
| `surco-core` | Pure semantic document, GPUI-style `Element` tree, universal `Block`s, `Diagram` AST, `Code` lexer/diff, and prompt state machines | Implemented |
| `surco-cli` | Unified terminal/CLI surface: pure ANSI 24b/16c/`NO_COLOR`/ASCII stream renderer (`--no-default-features`) + default `interact` feature for inline non-alt-screen prompts (`CardPrompt`, `DiffReviewer`, `ChoiceListPrompt`, `MultiSelectPrompt`, `TypedInput`, `FormPrompt`, `SurveyPrompt`, `RoundPrompt`, `DeskPrompt`, `DecidingPrompt`, `LiveRegion`) | Implemented |
| `surco-tui` | Full-screen Elm/GPUI `App` loop over Ratatui (depends on `surco-cli` with `default-features = false`, Unix-only `nix`, optional `async` feature) | Implemented |
| `surco-markdown` | Pure GitHub-Flavored Markdown surface over `surco-core` (`0` extra deps) | Implemented |
| `surco-web` | HTML + CSS custom-property token sheet + SVG diagrams over `surco-core` (`0` terminal deps) | Implemented |
| `surco-desktop` | Reserved native/GPUI design contract over `surco-tokens` + `surco-core` (`0` terminal/TUI deps) | Implemented (contract) |
| `surco-test` | Dev-only 5-environment golden matrix, MD/HTML goldens, WCAG/ASCII-80/width guards, headless `TestDriver` (`vt100`), and `architecture_guard` | Implemented |
| `surco-studio` | `surco` CLI workbench (TUI previewer + stdlib `TcpListener` web Storybook, Live Composer, Golden Diff Viewer, and `--export <dir>`) | Implemented |

```text
surco-tokens (0 external deps; optional `serde`)
  └── surco-core (optional `clap`)
        ├── surco-cli (`default = ["interact"]` -> `crossterm`; `--no-default-features` -> `0` terminal-control deps; optional `clap`)
        │     └── surco-tui (`surco-cli` `default-features = false`, `ratatui`, `crossterm`, `#[cfg(unix)] nix`, optional `async` -> `tokio` + `futures-core`)
        ├── surco-markdown (0 extra deps)
        ├── surco-web (0 terminal deps)
        └── surco-desktop (0 external/terminal/TUI deps)

Dev / Workbench:
  surco-test (dev-only; `default = ["interact"]` -> `surco-cli/interact`, `surco-tui`, `vt100`, `tempfile`)
  surco-studio (`surco` binary: TUI workbench + stdlib `TcpListener` web Storybook, Live Composer, Golden Diff Viewer, and `--export <dir>`)
```

## Quickstart

### Design Tokens (`surco-tokens`)

```rust
use surco_tokens::{
    assert_wcag_floors, style, Fill, Ground, Layer, Theme, Tone,
};

let dark = Theme::dark();
assert!(assert_wcag_floors(&dark).is_ok());

let pill = style(
    Layer::Truecolor(Ground::Light),
    Tone::Done,
    Some(Fill::Pill),
    None,
);
assert!(pill.bold);
```

### Terminal Stream & Inline Prompts (`surco-cli`)

- Stream rendering (available even with `--no-default-features`): `TerminalEnv::detect()` selects glyphs/color/width and `Terminal::on(look).draw(&doc)` emits ANSI 24-bit, 16-color, `NO_COLOR`, or ASCII output.
- Inline prompts (behind default feature `interact`): `surco_cli::interact::{prompt_diff_review, prompt_choice, prompt_multi_select, prompt_input, prompt_form, prompt_survey, prompt_round, prompt_card, prompt_desk, prompt_deciding, LiveRegion}` render non-alt-screen prompts with `Place` redraw and `TerminalGuard` RAII cleanup.

### Full-Screen Applications (`surco-tui`)

- Implement `surco_tui::App` (`update`, `view(&self, look: &Look) -> Screen`) and launch via `surco_tui::run` / `Application::run` (sync by default, or `run_async` with `--features async`).
- `surco-tui` depends on `surco-cli` with `default-features = false` and never pulls `surco-cli/interact`.

### Markdown, Web & Desktop Surfaces (`surco-markdown`, `surco-web`, `surco-desktop`)

- `surco-markdown`: `surco_markdown::Markdown::new()` (with `surco_core::Surface::draw` or `Markdown::screen`) emits pure GitHub-Flavored Markdown with zero extra dependencies.
- `surco-web`: `surco_web::Html::new()` (plus `token_stylesheet` / `adaptive_token_stylesheet`) emits self-contained HTML, `--s-*` CSS custom-property sheets, and SVG diagrams.
- `surco-desktop`: `surco_desktop::{DesktopSurface, ContractSurface, Theme, Viewport, Element, Screen}` defines the pure native/GPUI design contract over `surco-tokens` and `surco-core`.

### Headless & Golden Verification (`surco-test`)

- `GoldenSuite` / `assert_golden`, `assert_wcag_floors`, and `assert_ascii_zero_fact_loss` verify all surfaces across the 5-environment terminal matrix (`SURCO_BLESS=1` to bless snapshots).
- `TestDriver::tui` / `TestDriver::draw_screen` and `TestDriver::interact` / `TestDriver::run_interact` (`interact` feature) drive `surco-tui` and `surco-cli::interact` headlessly over `vt100`.

### Workbench (`surco-studio`)

- Launch the interactive TUI preview workbench (`40..=140` width, surface/depth/preset switcher):

  ```sh
  cargo run -p surco-studio -- studio
  ```

- Start the pure `std::net::TcpListener` web Storybook, Live Composer, and Golden Diff Viewer (zero Node/npm/axum/tokio):

  ```sh
  cargo run -p surco-studio -- studio --web --port 3737 --no-open
  ```

- Export a self-contained offline static HTML/CSS/JS/JSON bundle:

  ```sh
  cargo run -p surco-studio -- studio --export ./studio-bundle
  ```

## Development Verification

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

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
