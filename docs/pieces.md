# Writing Pieces

Surco's model is open: downstream products write domain-specific pieces directly against `surco_core::Piece` without modifying Surco or wrapping an enum.

## The `Piece` trait

Every piece implements three deterministic, pure drawings:

- `cells(&self, to: &Cells) -> Vec<Line>`: terminal rows using `to.glyphs`, `to.width`, `to.motion`, and `to.letters`. Call `to.text(...)`, `to.wrap_text(...)`, or `to.cut(...)` so ASCII folding and display-cell widths stay exact.
- `markup(&self, to: &Markup) -> String`: GitHub-Flavored Markdown respecting `to.diagrams` (`Mermaid` vs `Outline`), `to.folds` (`Details` vs `Titled`), `to.code` (`Leaves`), and `to.heading`.
- `boxes(&self, to: &Boxes) -> Element`: unitless semantic box tree with scoped `PartId` paths (`to.part("segment")`, `to.within("child")`), stable order-independent piece scopes (`Doc::with_named(id, piece)` and `Section::with_named(id, piece)`), explicit control segments (`.part(id)` on `Select`, `Toggle`, `TypedAnswer`, `TextArea`, and `WordChoice`), and optional `Doc::memo(id, revision, || ...)` caching.

## Interactive form controls

- `Select`: supports `SelectStyle::Dropdown` (default) and `SelectStyle::Chips` (`role="radiogroup"` / clickable chips), `.unselected()` for unanswered state, `.placeholder(...)`, `.hint(...)`, and `.part(...)`.
- `Toggle`: renders a switch track + thumb on web and desktop (`role="switch"` / `accesskit::Role::Switch`), optional `.hint(...)`, and `.part(...)`.
- `TypedAnswer`: supports `.focused(bool)` (omitting the terminal caret when unfocused so multiple inline fields coexist cleanly in one `Doc`) and `.part(...)`.
- `Form`: supports `FormValue::Typed`, `FormValue::Listed`, `FormValue::Words`, `FormValue::Select(Select)`, and `FormValue::Toggle(Toggle)`.

Optional hooks:
- `stands(&self) -> Stands`: controls inter-piece spacing rhythm in `Doc::cells` (`Apart`, `Under`, `Heads`).
- `lays_region(&self) -> Option<&dyn LaysRegion>`: opt in to viewport-height-aware layout inside a `Screen` region.

## Implementing `LaysRegion`

Pieces that scroll, window long lists, or fill remaining vertical space (such as `Feed`, `Rows`, `KeyList`, or `Horizon`) implement `LaysRegion::lay(&self, to: &Cells, within: &Within<'_>) -> Paned`:

- `within.above` and `within.under` hold the sibling documents above and below the piece inside the same region.
- `within.rows` is the strict height budget; `Paned.lines.len()` must never exceed `within.rows`.
- Use `surco_core::window_rows` and `surco_core::find_caret` for shared pointer-following scroll windows and caret tracking.
- A single region `Doc` may contain at most one `LaysRegion` piece (enforced by `check_region`).

## Testing custom pieces with `surco-test`

Wrap product pieces in `surco_catalog::Story` entries and run `surco_test`'s reusable guards and `GoldenSuite`:

```rust
use surco_test::{GoldenSuite, check_story_guards};

let suite = GoldenSuite::new("tests/goldens").with_bless_env("MYAPP_BLESS");
for story in my_product_stories() {
    check_story_guards(&story).unwrap();
    suite.check_story(&story).unwrap();
}
```

The eight guards verify ASCII zero-fact-loss, strict width bounds (`40..=160`), SGR-free plain equivalence, cross-medium fact retention, legend handling and overlay key trapping, WCAG contrast floors, semantic box integrity (`PartId` uniqueness, labels, `List`/`Pick` rules, `Popover` anchors), and region row budgets.
