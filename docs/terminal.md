# Terminal Device, CLI Streams & Native TUI Integration

Terminal device ownership in Surco follows a strict single-owner rule enforced by `cargo xtask one-device --check`:

- **`surco-tty`** is the sole crate in the workspace that enters raw mode, emits raw ANSI/OSC/CSI control sequences, or depends on `rustix`, `signal-hook` (Unix), or `crossterm` (Windows).
- **`surco-cli`** builds stream rendering, capability detection, `LiveRegion` updates, and optional `clap` help styling on top of `surco-term` and `surco-tty`.

## `surco-tty`: Cross-Platform Terminal Device

`surco-tty` gives both CLI tools and native full-screen TUI applications (such as apps built directly with Ratatui) one panic-safe terminal layer across macOS, Linux (including musl), and Windows:

- **Raw Mode & Panic-Safe Teardown (`RawTerminal`, `RawOptions`)**: Configures alternate screen, mouse tracking (`?1000h`, `?1002h`, `?1006h` / Windows `EnableMouseCapture`), bracketed paste (`?2004h`), focus reporting (`?1004h`), and Kitty Keyboard Protocol (`>1u`), tracking active protocol flags so `Drop` and panic hooks unwind cleanly in reverse order without emitting unsupported teardown sequences.
- **External Process & Suspend Lifecycle**:
  - `leave()` / `reenter()` and `with_released_terminal(...)` cleanly pause input reading and restore terminal state before spawning `$EDITOR` or child shells.
  - `suspend()` restores terminal state, delivers `SIGTSTP` on Unix, and re-enters raw mode cleanly on `SIGCONT`.
- **Pauseable Event Reader (`Reader`, `StopHandle`, `TtyEvent`)**:
  - Decodes `KeyEvent` (legacy VT + Kitty keyboard), `MouseEvent` (SGR mouse with extra-button filtering), `Resize(cols, rows)`, `Paste(String)` (bounded to 1 MiB UTF-8 with drain), `FocusGained` / `FocusLost`, `Suspend`, and `Closed`.
  - Pausing the `Reader` releases stdin immediately so child processes never fight over input; resuming re-checks pending `SIGWINCH` resize signals so resizes during `$EDITOR` are never dropped.
- **Synchronized Frame Painting (`paint`)**:
  - `render_ansi(&CellGrid, &Theme, ColorDepth, hyperlinks)` serializes a pure `surco_term::CellGrid` with exact SGR attributes (including ANSI-16 reverse) and sanitized row-indexed OSC 8 hyperlinks.
  - `render_synchronized_frame(...)` wraps updates in single `BSU`/`ESU` (`?2026h` / `?2026l`) frames, preserving full-width rightmost cells and clearing trailing lines cleanly when height shrinks.
  - `InlineRegion` supports flicker-free inline redraws with automatic cursor restoration on `clear()`, `suspend()`, and `Drop`.

## Capability Detection & Environment Controls

`TerminalCaps::detect_with(&EnvNames)` and `surco_cli::TerminalEnv` detect TTY status, exact unclamped terminal width (honoring `COLUMNS` and OS ioctl without artificial `60..=120` clamping), `NO_COLOR`, `CLICOLOR` / `CLICOLOR_FORCE`, `COLORTERM`, `TERM`, hyperlink support, and consumer-branded environment variables via `EnvNames { look, hyperlinks, glyphs, motion }`:

```rust
use surco_cli::{ColorWhen, EnvNames, TerminalEnv};

let names = EnvNames::new("APP_LOOK", "APP_LINKS", "APP_GLYPHS", "APP_MOTION");
let env = TerminalEnv::detect_with(&names);
let depth = env.color_depth(env.is_stdout_tty(), ColorWhen::Auto);
```

Per-stream color resolution (`TerminalCaps::color_depth_for(stream_is_tty)`) ensures piped stdout degrades to plain text while TTY stderr keeps color, and `CLICOLOR_FORCE` remains honored when explicitly requested.

## `surco-cli`: Streams, `LiveRegion` & `clap` Styles

- **`Terminal`**: Renders any `surco_core::Document` at exact column widths (`Terminal::draw` / `Terminal::write_to`) with automatic ASCII fallback and OSC 8 hyperlinks.
- **`LiveRegion`**: Deduplicates unchanged frames and renders transient progress updates cleanly, restoring cursor visibility automatically on `finish()`, `clear()`, or `Drop`.
- **`clap_styles`** (behind the optional `clap` feature): Projects a `Theme` and `ColorDepth` directly into `clap::builder::Styles` so CLI `--help` output matches your design tokens.

## Meters & Bars in Cells

`Block::Meter` takes one row: the label, the value with its sign, the bar, and the note. A narrow row drops the note first and the bar next. The value is never cut: words wider than the row wrap. The bar takes the room the words leave, from 10 to 40 columns. `Block::Bars` follows the same rule, with its labels, its bars, and its figures in columns.

The bar is as fine as the terminal allows:

| Terminal | A part ends at | Drawn |
|---|---|---|
| `Truecolor` | an eighth of a cell | `██████████▊███▎` on a track |
| `Ansi256`, `Ansi16`, `Plain` | a whole cell | `███████████▓▓▓░░` |
| `GlyphSet::Ascii`, any depth | a whole cell, between brackets | `[#########===..]` |

A reserved or an expected part is an outline, which takes whole cells everywhere. `MeterLevel::Near` and `MeterLevel::Reached` put `!` before the value in every terminal.

A full-screen host that lays out its own rows draws the bar alone, the way it embeds a graph with `render_graph`:

```rust
use surco_core::{Certainty, MeterBar, MeterLevel};
use surco_term::{ColorDepth, GlyphSet, meter_sign, render_meter_bar};

let bar = MeterBar::new(500)
    .part(Certainty::Settled, 335)
    .part(Certainty::InProgress, 111);
let level = MeterLevel::Near;

let cells = render_meter_bar(&bar, level, 16, ColorDepth::Truecolor, GlyphSet::Unicode);
let sign = meter_sign(level); // Some("!"), drawn in `level.tone()`
```

The result is a `CellGrid` of one row and exactly the width asked for, brackets included in ASCII. It is blank when the width holds fewer than two cells of bar, because one cell cannot show something used without looking full. Resolve its cells with `resolve_cell_style`, as for any grid.

## Building Native Ratatui TUIs on Surco

Surco intentionally does not wrap Ratatui behind a framework abstraction. Interactive TUI applications consume Ratatui directly alongside three Surco crates:

1. **`surco-tty`** for raw mode, Kitty/SGR input parsing, `$EDITOR` handoff (`with_released_terminal`), `SIGTSTP` suspend, and panic-safe teardown.
2. **`surco-tokens`** + **`surco_term::TermPalette`** for WCAG-verified themes and OKLCH→ANSI color quantization.
3. **`surco-core` + `surco-term`** whenever the TUI wants to embed rendered portable documents, receipts, diffs, meters, or box-drawn DAGs inside a viewport.

## Real PTY Verification (`surco_test::PtyDriver`)

Test interactive CLI and TUI flows against a real pseudo-terminal emulated with `vt100` using `surco_test::PtyDriver` (`portable-pty` + `vt100`), verifying exact rendered screen rows, wrapping widths, and escape cleanup across Linux, macOS, and Windows ConPTY.
