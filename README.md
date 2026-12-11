# Surco

Surco is a deterministic, cross-surface Rust design system. Write a piece or interactive application once against pure core types, and render it faithfully across terminal streams, inline interactive prompts, full-screen TUIs, GitHub-Flavored Markdown, chat channels, standalone HTML/SVG pages, interactive WebAssembly browser apps, and native GPUI desktop windows.

## Architecture

```text
surco-tokens (0 external deps)
  └── surco-core (open Piece/LaysRegion/Doc, Screen, App/Turns, prompts, diagrams, canvas; pure)
        ├── surco-tty (single terminal device, VT/kitty input parser, ANSI/OSC 8 painter)
        │     ├── surco-cli (stream renderer, inline `hold` prompt host, LiveRegion, optional clap styles)
        │     └── surco-tui (full-screen Ratatui host over surco-tty, zero idle wakeups on Unix)
        ├── surco-markdown (forge page, size-budgeted description, split-safe chat messages)
        ├── surco-web (static HTML5/SVG/CSS token sheet + wasm32 browser application host + `build` bundler)
        ├── surco-desktop (native GPUI desktop window host with AccessKit semantics; separate sub-workspace)
        └── surco-catalog (single canonical story catalog and StudioApp shared by tests and all hosts)

Tools & Verification:
  surco-test       (5-env golden matrix, 8 quality guards, property tests, headless/PTY & WebDriver drivers)
  surco-studio     (`surco` TUI, `surco web` loopback server, `surco desktop`, `surco export <dir>`)
  surco-studio-web (`cdylib` WebAssembly entry mounting StudioApp with zero unsafe and zero wasm-bindgen dep)
  xtask            (`cargo xtask ci`, `quick`, `web`, `release`, `deps`, `pure-core`, `one-device`, `words`, `catalog`, `palette`, `bench`)
```

## Quick start: a piece and a document

```rust
use surco_cli::{Paint, Terminal};
use surco_core::components::{Headline, Prose};
use surco_core::{Cells, Doc, Mark};

let doc = Doc::new()
    .with(Headline::new(Mark::Done, "release", "all checks passed").edge("12s"))
    .with(Prose::new("Every piece renders cleanly across cells, Markdown, and boxes."));

let terminal = Terminal::new(Cells::unicode(80), Paint::Plain);
print!("{}", terminal.draw(&doc));
let md = surco_markdown::page(&doc);
let html = surco_web::Page::new("Release").draw(&doc);
```

## Quick start: an interactive application

```rust
use surco_core::components::{Legend, Prose, Region};
use surco_core::{App, Doc, Input, Leaving, NoopPerformer, Screen, Step, Stroke, View};
use surco_tui::{Config, run};

struct Counter(usize);

impl App for Counter {
    type News = ();
    type Effect = ();

    fn update(&mut self, input: Input<()>) -> Step<()> {
        match input {
            Input::Key(Stroke::Up) => { self.0 += 1; Step::handled() }
            Input::Key(Stroke::Char('q')) => Step::leave(Leaving::Done),
            Input::Posture(_) | Input::Pulse(_) | Input::Laid(_) | Input::Fits(_) => Step::handled(),
            _ => Step::ignored(),
        }
    }

    fn view(&self, _on: &View) -> Screen {
        let doc = Doc::new().with(Prose::new(format!("Count: {}", self.0)));
        Screen::new(Region::new(doc).titled(["Counter"]))
            .legend(Legend::new().key(Stroke::Up, "increment").key(Stroke::Char('q'), "quit"))
    }
}
```

## Hosts and proven platforms

| Host | Crate | Target | Proven on | Notes & limits |
|---|---|---|---|---|
| Terminal stream & inline prompt | `surco-cli` + `surco-tty` | Streams & TTYs | macOS, Linux, Windows | Pure ANSI/OSC 8 painting; inline `hold` prompt host; `LiveRegion`. |
| Full-screen TUI | `surco-tui` + `surco-tty` | Interactive TTYs | macOS, Linux, Windows | Ratatui buffer diff + OSC 8 link diffing; 0 idle wakeups on Unix (50 ms poll slices on Windows); Ctrl-Z suspend on Unix. |
| Markdown & chat | `surco-markdown` | Files, PRs, chat | All + `wasm32` | `page`, budget-aware `description`, and fence/table-safe `chat` chunking. |
| Static HTML / SVG | `surco-web` | Standalone pages | All + `wasm32` | `rem` scale, `:focus-visible`, `forced-colors`, `prefers-reduced-motion`, SHA-256 CSP script hash. |
| Browser application | `surco-web` | `wasm32-unknown-unknown` | Chrome & Firefox (Linux), Safari (macOS) | Keyed DOM patcher with `O(1)` `Memo` skipping, windowed virtualization, Undo/IME preservation, zero Node build (`wasm-bindgen-cli-support`), `< 400 KiB` gzipped Studio module. |
| Native desktop window | `surco-desktop` | macOS, Linux, Windows | macOS, Linux, Windows | GPUI window + AccessKit roles/labels, async `Mailbox` wake, zero-idle `App::pulse()`, dynamic title, display-clamped geometry, live appearance switching, graceful close, GPUI menu bar actions (native macOS menu bar), and live cross-platform `TrayHandle` (macOS/Windows native + pure-Rust Linux StatusNotifierItem); isolated sub-workspace so GPUI never leaks into terminal/web lockfiles. No trackpad pinch gesture (zoom uses Cmd/Ctrl+wheel); release builds on macOS/Windows compile shaders ahead (Xcode / `fxc.exe`), while dev builds default to `runtime-shaders`. |

## Studio & export

```sh
cargo run --bin surco                  # interactive terminal catalog
cargo run --bin surco -- list          # list every story
cargo xtask web --check                # build & audit Studio WASM bundle (<= 400 KiB gzip)
cargo run --bin surco -- web           # serve Studio browser app on 127.0.0.1:4173
cargo run --bin surco -- desktop       # launch native GPUI desktop Studio window
cargo run --bin surco -- export ./site # export standalone static HTML catalog (+ browser app if built)
```

## Guides & releases

- [docs/pieces.md](docs/pieces.md) — writing custom `Piece` and `LaysRegion` types and checking them with the guards.
- [docs/applications.md](docs/applications.md) — `App`, `Turns`, effects, `Mailbox`, prompts, and headless/PTY testing.
- [docs/hosts.md](docs/hosts.md) — how each host maps inputs, focus, overlays, scroll, links, and styling.
- [CHANGELOG.md](CHANGELOG.md) — release history (breaking changes listed first per tag). Each release publishes the standalone Studio catalog (including the live WebAssembly browser Studio) to [GitHub Pages](https://eulke.github.io/surco/) and attaches `surco-studio-v<version>.tar.gz` to [GitHub Releases](https://github.com/eulke/surco/releases).
