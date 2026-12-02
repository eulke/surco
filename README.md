# surco

`surco` is a deterministic, cross-surface Rust design system. One set of WCAG-verified design tokens and semantic document primitives renders consistently across terminal ANSI streams, inline interactive CLI prompts, full-screen TUIs, Markdown, HTML/CSS/SVG, and native desktop contracts.

## Workspace Layout (9-Crate DAG)

| Crate | Role | Status |
|---|---|---|
| `surco-tokens` | WCAG-verified dark/light palettes, semantic tones/fills/syntax, spacing, radii, motion (`0` external deps; optional `serde`) | Implemented |
| `surco-core` | Pure semantic document, GPUI-style `Element` tree, universal `Block`s, `Diagram` AST, and `Code` lexer/diff | Stub |
| `surco-cli` | Unified terminal/CLI surface: pure ANSI 24b/16c/`NO_COLOR`/ASCII renderer + default feature `interact` for inline prompts | Planned |
| `surco-tui` | Full-screen Elm/GPUI `App` loop over Ratatui (consumes `surco-cli` with `default-features = false`) | Planned |
| `surco-markdown` | Pure GitHub-Flavored Markdown surface over `surco-core` | Planned |
| `surco-web` | HTML + CSS custom-property token sheet + SVG diagrams over `surco-core` | Planned |
| `surco-desktop` | Reserved native/GPUI design contract over `surco-tokens` + `surco-core` | Planned |
| `surco-test` | Dev-only 5-environment golden matrix, WCAG/ASCII-80 guards, `architecture_guard`, headless `TestDriver` | Planned |
| `surco-studio` | `surco` CLI workbench (TUI previewer + stdlib `TcpListener` web Storybook, Live Composer, and Golden Diff Viewer) | Planned |

```text
surco-tokens
  └── surco-core
        ├── surco-cli (default feature `interact`)
        │     └── surco-tui (surco-cli `default-features = false`)
        ├── surco-markdown
        ├── surco-web
        └── surco-desktop
```

## Quickstart (`surco-tokens`)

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

## Development Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo test --workspace --locked
cargo test --workspace --all-features --locked
cargo deny --locked check bans licenses sources
```

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
