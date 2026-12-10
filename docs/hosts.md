# Hosts

Each host renders `Doc`, `Asks`, or `App` in one medium without duplicating component logic.

## Input and capability matrix

| Capability | Stream & inline (`surco-cli`) | Full-screen TUI (`surco-tui`) | Markdown (`surco-markdown`) | Static HTML (`surco-web`) |
|---|---|---|---|---|
| Entry point | `Terminal::draw`, `hold`, `LiveRegion` | `surco_tui::run` | `page`, `description`, `chat` | `Page::new(title).draw` |
| Keys | Parsed by `surco-tty` into `Stroke` | Parsed by `surco-tty` into `Stroke` | Static | Buttons show `aria-keyshortcuts` and `<kbd>` |
| Paste | Bracketed paste as `Asked::Paste` | Bracketed paste as `Input::Paste` | Static | Native field value |
| Mouse capture | Off (native selection preserved) | Off (native selection preserved) | N/A | Native clicks & links |
| Idle wait | Blocks on `surco-tty::Reader` | Blocks on channel (`0` wakeups on Unix when `pulse() == None`; 50 ms slices on Windows) | N/A | N/A |
| Hyperlinks | OSC 8 (`Web`, `Mail`, `File` when enabled) | OSC 8 with per-frame target diffing | Markdown links | `<a>` for `Web`/`Mail`/`Within`; `data-path` for `File` |
| `Ask::Copy` | N/A | OSC 52 clipboard sequence | N/A | Copy button with hashed inline script |
| `Ask::Bell` | N/A | Terminal `BEL` | N/A | N/A |
| Overlays | N/A | Centered modal box / drawer / choice box | Static | `<dialog>` |
| Screen reader / A11y | ASCII zero-fact-loss | ASCII zero-fact-loss | Plain fallback in `chat` | ARIA landmarks, `:focus-visible`, `rem` scale, `forced-colors`, `prefers-reduced-motion`, `sr-only` chart tables |

## Terminal device (`surco-tty`)

`surco-tty` is the single crate in the workspace that touches raw mode, terminal escape sequences, ANSI/OSC 8 painting, and terminal input parsing:

- **Unix**: `rustix` `termios` raw mode (restoring exact original `Termios` on drop and panic), `rustix::event::poll` on `stdin` plus a wake pipe fed by `signal-hook` for `SIGWINCH` and external shutdown (zero idle timer wakeups; single 20 ms grace timeout after a lone ESC byte), and `SIGTSTP` suspend/resume.
- **Windows**: `crossterm` raw mode and 50 ms polled event slices so stopping the reader exits promptly without stranding subsequent console reads.
- **Parser**: Pure byte-stream decoder for UTF-8, control chords, SS3, CSI, Kitty CSI-u, and bracketed paste, tested identically across all platforms.

## Markdown (`surco-markdown`)

- `page(&doc)`: full forge Markdown with Mermaid diagrams and `<details>` folds.
- `description(&doc, limit)`: progressively omits code lines (`Leaves::NoCodeLines`) and fold bodies (`Leaves::NoFolds`) to stay under a character budget while stating what was omitted.
- `chat(&doc, Limits)`: emits outline diagrams and open titled folds (zero HTML), packs whole pieces under `limits.markdown`, splits oversized pieces cleanly across code fences (closing and reopening) and tables (repeating headers), and produces screen-reader `plain` text under `limits.plain`.

## Static HTML (`surco-web`)

- `stylesheet(&theme)` and `adaptive_stylesheet()` emit CSS custom properties (`--s-*`), `rem` typography/spacing, `:focus-visible` focus rings using `theme.page.focus`, `@media (forced-colors: active)`, and `@media (prefers-reduced-motion: reduce)`.
- `Page::new(title).draw(&doc)` produces a zero-network HTML5 document with a SHA-256 CSP script hash (`script-src 'sha256-...'`), automatic heading TOC when at least two headings are present, and inline SVG diagrams.
