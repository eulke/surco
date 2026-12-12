# Applications and Prompts

## Application contract (`App`, `Turns`, `Performs`, `Mailbox`)

Interactive applications implement `surco_core::App`:

- `update(&mut self, input: Input<Self::News>) -> Step<Self::Effect>` mutates state purely and returns side-effect descriptions (`effects`) plus host requests (`asks`: `Bell`, `Copy`, `Navigate`, `Notify`, `Leave`). Graphical hosts emit `Input::Context(PartId)` on secondary clicks / context-menu requests; return `Step::ignored()` when a part has no custom context menu so hosts preserve default platform behavior (such as native browser copy, paste, spellcheck, or inspect menus), and open an anchored `OverlayKind::Popover { anchor: part }` when handled (keeping a keyboard shortcut path so terminal hosts remain fully reachable without mouse capture).
- `view(&self, on: &View) -> Screen` produces the current layout. `on.posture` names the host shell (`Terminal`, `Web`, `Desktop`) and `on.beside` reports whether a side region fits beside `main`.
- `pulse(&self) -> Option<Duration>` opts into periodic ticks only while animation or live polling is active; returning `None` lets hosts sleep with zero idle wakeups.

Every host runs the exact same turn order through `surco_core::Turns`:

1. Deliver `Input::Posture(posture)`, then an initial `Input::Pulse(tick)`, then draw the first frame before any user input arrives.
2. Wait for the next input, mailbox message, pulse, or external close.
3. Run `App::update`, execute every `Step::effects` through `Performs::perform(effect, &mailbox)`, then execute `Step::asks`.
4. Drain any queued `Mailbox` messages as `Input::News` in FIFO order.
5. When handled, call `App::view` once, draw once, and report `Input::Laid` if scroll bounds changed.

Keep `Screen.chrome = None` on `Posture::Terminal` so terminal layouts place navigation in `trail` and `legend` without losing facts.

## Inline prompts (`Asks`)

Prompt state machines implement `surco_core::Asks`:
- `WordChoicePrompt`
- `TypedAnswerPrompt`
- `TextAreaPrompt`
- `SelectPrompt`
- `TogglePrompt`
- `ChoiceListPrompt`
- `CardPrompt`

Run any prompt inline under the cursor with `surco_cli::hold(&mut prompt, &env, color_when)`, or embed its `doc()` and `take(Asked::...)` inside a larger `App`.

## Text editing (`TextField` & `TextAreaState`)

Both single-line `TextField` and multi-line `TextAreaState` track grapheme-aligned `Selection { anchor, head }` byte offsets (including backward selections, emoji, CJK, and combining marks). Hosts send either keystrokes (`press`) or atomic controlled-field updates (`set`), which converge to identical state.

## Testing applications headlessly

Use `surco_test::TerminalDriver` to drive any `App` + `Performs` through `Turns`, `FrameDiffer`, and a virtual `vt100` screen, inspecting rendered text, ANSI/OSC 8 bytes, `Ask`s, `Leaving`, and per-frame latencies.
