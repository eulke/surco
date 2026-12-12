# Hosts

Each host renders `Doc`, `Asks`, or `App` in one medium without duplicating component logic.

## Input and capability matrix

| Capability | Stream & inline (`surco-cli`) | Full-screen TUI (`surco-tui`) | Markdown (`surco-markdown`) | Browser app & static HTML (`surco-web`) | Desktop window (`surco-desktop`) |
|---|---|---|---|---|---|
| Entry point | `Terminal::draw`, `hold`, `LiveRegion` | `surco_tui::run` | `page`, `description`, `chat` | `Page::new(title).draw` / `surco_web::mount` | `surco_desktop::run` |
| `Posture` | `Terminal` | `Terminal` (`chrome: None`) | Static | `Web` (before first `Pulse`) | `Desktop` (before first `Pulse`) |
| Keys | Parsed by `surco-tty` into `Stroke` | Parsed by `surco-tty` into `Stroke` | Static | Window `keydown` -> `Stroke` (`preventDefault()` only when handled; bypassed while typing/composing in fields; `focusin` -> `Input::Focus`) | GPUI `KeyDownEvent` -> `Stroke` (`EntityInputHandler` + grapheme-safe `TextField`/`TextAreaState` editing, caret, click focus/blur) |
| Paste | Bracketed paste as `Asked::Paste` | Bracketed paste as `Input::Paste` | Static | Native field paste / `Input::Edit` | `Cmd/Ctrl+C`, `Cmd/Ctrl+X`, `Cmd/Ctrl+V`, `Cmd/Ctrl+A`, `Cmd/Ctrl+Z`/`Shift+Z`/`Y` in active fields; `Cmd/Ctrl+V` -> `Input::Paste` outside fields |
| Pointer & Canvas | Off (native selection preserved) | Off (native selection preserved) | N/A | Root click/pointer/wheel/pinch; delegated `contextmenu` -> `Input::Context(PartId)` (`preventDefault()` only when handled); local port-drag rubber-band -> `CanvasInput::Connect` | GPUI click/drag/wheel; `MouseButton::Right` on part-bearing elements -> `Input::Context(PartId)`; hit-tested boxes & ports; local rubber-band -> `CanvasInput::Connect` |
| Navigation | N/A | In-app state | Links | History API (`data-routing="history"`) or hash fragments (`data-routing="hash"`) <-> `Ask::Navigate`/`Input::Navigate` | In-app history stack (`Cmd+[`/`Cmd+]`) <-> `Ask::Navigate`/`Input::Navigate` |
| `Input::Drop` | N/A | N/A | N/A | `dragover`/`drop` on `[data-part]` (`Dropped::Text`, real `Dropped::File` bytes up to 16 MiB) | OS file drop (`.on_drop::<ExternalPaths>`) and `DesktopHost::deliver_drop` (`Dropped::Text`, `Dropped::File`, `Dropped::Path`) |
| `Ask::Notify` | N/A | N/A | N/A | Live `role="status"` banner invoking `NotifyAction::Pick \| Navigate` | Compact banner / tray action invoking `NotifyAction::Pick \| Navigate` |
| Idle wait | Blocks on `surco-tty::Reader` | Blocks on channel (`0` wakeups on Unix when `pulse() == None`; 50 ms slices on Windows) | N/A | Browser event loop; visibility-aware pulse | OS window event loop; async `Mailbox` wake & zero-wakeup idle when `pulse() == None` |
| Hyperlinks | OSC 8 (`Web`, `Mail`, `File` when enabled) | OSC 8 with row-indexed per-frame target diffing | Markdown links | `<a>` for `Web`/`Mail`/`Within`; `file://` for `File` | Clickable `Web`/`Mail`/`File` spans via `cx.open_url` |
| `Ask::Copy` | N/A | OSC 52 clipboard sequence | N/A | `navigator.clipboard.writeText` | Native OS clipboard (`ClipboardItem`) |
| Overlays | N/A | Centered modal box / drawer / choice box | Static | `<dialog>.showModal()` (`Box`/`Confirmation`/`Drawer`), viewport-clamped anchored `Popover`, outside-click dismiss & focus restoration | Modal sheet / slide-in `Drawer` / dynamically anchored viewport-clamped `Popover`, outside left/right-click dismiss & focus restoration |
| Screen reader / A11y | ASCII zero-fact-loss | ASCII zero-fact-loss | Plain fallback in `chat` | ARIA roles/labels, `:focus-visible`, `rem` scale, `forced-colors`, `prefers-reduced-motion`, `sr-only` chart tables | AccessKit roles and `aria_label`s on controls, groups, landmarks, and dialogs |

## Terminal device (`surco-tty`)

`surco-tty` is the single crate in the workspace that touches raw mode, terminal escape sequences, ANSI/OSC 8 painting, and terminal input parsing:

- **Unix**: `rustix` `termios` raw mode (restoring exact original `Termios` on drop and panic), `rustix::event::poll` on `stdin` plus a wake pipe fed by `signal-hook` for `SIGWINCH` and external shutdown (zero idle timer wakeups; single 20 ms grace timeout after a lone ESC byte), and `SIGTSTP` suspend/resume in both `FullScreen` and `InlineRegion`.
- **Windows**: `crossterm` raw mode and 50 ms polled event slices so stopping the reader exits promptly without stranding subsequent console reads.
- **Parser**: Pure byte-stream decoder for UTF-8, control chords, SS3, CSI, Kitty CSI-u, and streaming bracketed paste (capping stored bytes at 1 MiB and discarding oversize tails cleanly until `\x1b[201~`), tested identically across all platforms.
- **Terminal rendering (`surco-tui` / `surco-cli`)**: Renders at exact terminal column widths (`Width::exact(cols)`), segments lines by UAX #29 grapheme clusters (preserving ZWJ emoji, skin tones, flags, and combining marks), emits a single BSU/ESU synchronized update wrap per frame, indexes OSC 8 link spans per row, and coalesces burst input/resize/news events before painting.

## Markdown (`surco-markdown`)

- `page(&doc)`: full forge Markdown with Mermaid diagrams and `<details>` folds.
- `description(&doc, limit)`: progressively omits code lines (`Leaves::NoCodeLines`) and fold bodies (`Leaves::NoFolds`) to stay under a character budget while stating what was omitted.
- `chat(&doc, Limits)`: emits outline diagrams and open titled folds (zero HTML), packs whole pieces under `limits.markdown`, splits oversized pieces cleanly across code fences (closing and reopening) and tables (repeating headers), and produces screen-reader `plain` text under `limits.plain`.

## Browser host & static HTML (`surco-web`)

- `stylesheet(&theme)` and `adaptive_stylesheet()` emit CSS custom properties (`--s-*`), `rem` typography/spacing, `:focus-visible` focus rings using `theme.page.focus`, `@media (forced-colors: active)`, and `@media (prefers-reduced-motion: reduce)`.
- `Page::new(title).draw(&doc)` produces a zero-network HTML5 document with a SHA-256 CSP script hash (`script-src 'sha256-...'`), automatic heading TOC when at least two headings are present, and inline SVG diagrams.
- `surco_web::mount(app, performer, root)` runs any `App` on `wasm32-unknown-unknown`:
  - Patches the live DOM keyed by `data-part`, skipping unchanged `Element::Memo` subtrees in `O(1)` and moving siblings around any focused or composing element without detaching it.
  - Preserves native browser Undo (`Cmd/Ctrl+Z`) and Safari IME carets by never rewriting `input.value` when unchanged or during active composition (`compositionstart`..`compositionend`), while keeping controlled `<select>` `.value` and `<input type="checkbox" role="switch">` `.checked` strictly synchronized and emitting `Input::Focus` on `focusin`.
  - Renders `SelectStyle::Chips` as clickable `role="radiogroup"` / `role="radio"` chips, `SelectStyle::Dropdown` as native `<select>` (with disabled empty placeholder when unanswered), and `Toggle` as a token-styled switch track + thumb.
  - Delegates `contextmenu` at the mount root to `Input::Context(PartId)` on the nearest `[data-part]` ancestor, calling `preventDefault()` strictly when `Step::handled` is `true` so unhandled prose, links, and inputs keep the browser's native context menu.
  - Anchors `OverlayKind::Popover { anchor }` near `[data-part="<anchor>"]`, flips above or clamps inside the viewport so popovers never clip off any viewport edge, repositions on scroll/resize, dismisses on outside left/right click or `Escape`, and restores focus to the anchor.
  - Virtualizes long `List`, `Stream`, and `Code` regions around passive container `scroll` updates and `BoxSight` scroll sync.
  - Applies custom `Root.dark` / `Root.light` themes via CSSOM `documentElement.style.setProperty(...)` without injecting `<style>` tags, and detaches all DOM listeners and pending animation frames when `Mounted` drops.
  - Records event-to-`requestAnimationFrame` timings in a 1,000-entry ring buffer on `window.__surcoFrameTimes`.
- Behind the native `build` feature, `surco_web::build_bundle` runs `wasm-bindgen-cli-support` as a library (zero Node), writes relative `./surco.css` and `./boot.js` references alongside canonical `surco_web::csp` policies (`WEB_APP_CSP_META`, `WEB_APP_CSP_HEADER`, `static_page_csp_meta`), reports gzipped size, and audits the `.wasm` import section.
- `crates/surco-web/src/wasm_entry.rs` is the sole module in the workspace permitted `allow(unsafe_code)`, exporting `export_web_app!` so consumer WASM crates deny `unsafe_code` and carry zero direct `wasm-bindgen` dependencies.

## Desktop window (`surco-desktop`)

- Isolated in its own sub-workspace (`crates/surco-desktop`, excluded from root `[workspace]`) so GPUI never enters the lockfile of terminal or web consumers.
- Consumer crates configure `Window`, `WindowGeometry`, `Menu`, `Tray`, and live `TrayHandle` without importing any GPUI symbol.
- Honors the full `Window` and `App` lifecycle natively:
  - Async `Mailbox` wake callback wired to a foreground GPUI task so background threads delivering `Input::News` immediately wake, drain, run asks, sync `Screen.title`, and repaint without waiting for user input.
  - Timer-driven `App::pulse()` loop waking only at the requested interval and sleeping completely with zero wakeups while `pulse()` returns `None`.
  - Native window title initialized from `Window.title` and updated live from `Screen.title`, display-clamped `WindowGeometry` placement plus deduplicated `Window.on_geometry` observation (flushed on close/quit), initial and live OS appearance switching (`Window.dark` / `Window.light`), graceful `Closing::WindowClosed` delivery, menu bar installation (`Window.menus` -> `Input::Key(stroke)`, surfaced in the native macOS menu bar via GPUI `set_menus`), and a cross-platform live system tray (`TrayHandle::update` refreshes icon/mark, tooltip, and menu items from any thread across macOS, Windows, and pure-Rust Linux StatusNotifierItem; activating a tray item focuses the window and dispatches `TrayAction::Stroke` or `TrayAction::Navigate`, degrading gracefully in headless sessions without a tray host).
- Keeps persistent state under `PartId` (focus, scroll offsets, split divider ratios, fold open state, open dropdown menus, canvas pan/zoom and live port-drag rubber-band preview, field IME composing range) across frame redraws and asynchronous `News`.
- Renders `SelectStyle::Chips` as clickable `RadioGroup`/`RadioButton` chip rows, `SelectStyle::Dropdown` as a floating `deferred()` `ComboBox`/`ListBox` overlay with zero layout shift, `Toggle` as a visual `Switch` track + thumb with optional hints, `List`/`Stream`/`Code` past 120 rows with full row rendering, selection, click handlers, `BoxSight` scroll sync, and `part_bounds`, clickable `Span.link` URLs, OS external file drops, and `Element::Field` with visible caret, selection highlight, grapheme-safe editing (`Backspace`, `Delete`, `Left`, `Right`, `Home`, `End`, `Cmd/Ctrl+A`, `Cmd/Ctrl+C`, `Cmd/Ctrl+X`, `Cmd/Ctrl+V`, `Cmd/Ctrl+Z`, `Cmd/Ctrl+Shift+Z`/`Y`), IME preedit preservation, and outside-click blur.
- Dispatches `MouseButton::Right` on part-bearing elements as `Input::Context(PartId)` (preserving focus, IME preedit, and open dropdowns when `Step::ignored()`), positions `OverlayKind::Popover { anchor }` dynamically at the anchor's measured bounds clamped inside the viewport (falling back to top-right when absent), and dismisses open popovers cleanly on outside left/right click or `Stroke::Decline` while restoring focus to the anchor.
- Records the last 1,000 frame durations (`DesktopHost::frame_stats()`) and exposes `DesktopHost` directly to GPUI `TestAppContext` headless tests across macOS, Linux, and Windows.
