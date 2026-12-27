# Design Tokens & Multi-Platform Exporters

`surco-tokens` is the zero-dependency visual source of truth for Surco. Every color, semantic tone, typography role, geometric scale, elevation shadow, and motion timing value is pure Rust value data (`Copy + PartialEq + Eq + Hash` on `Theme`) that compiles cleanly to native targets and `wasm32-unknown-unknown` with zero external crates.

## Perceptual OKLCH Color System

Surco derives all palettes in perceptual **OKLCH** space (`Oklch { l, c, h }`) with gamut-safe binary-search chroma reduction into sRGB (`Rgb`, `Rgba`).

Four built-in themes ship verified against WCAG 2.1 AA/AAA floors:

- `Theme::dark()` — standard dark theme (`Ground::Dark`)
- `Theme::light()` — standard light theme (`Ground::Light`)
- `Theme::high_contrast_dark()` — elevated contrast dark theme (`Ground::Dark`)
- `Theme::high_contrast_light()` — elevated contrast light theme (`Ground::Light`)

Each `Theme` provides closed, typed semantic token families:

- `surfaces: SurfacePalette` — `canvas`, `base`, `subtle`, `raised`, `overlay`, `scrim`
- `ink: InkPalette` — `primary`, `body`, `muted`, `disabled`, `inverse`
- `borders: BorderPalette` — `subtle`, `default`, `strong`, `focus`
- `controls: ControlPalette` — `highlight`, `active`, `selected`, `selected_border`, `disabled_bg`, `primary_bg`, `primary_highlight`, `primary_active`, `primary_ink`
- `tones: SemanticTones` — `accent`, `success`, `warning`, `danger`, `info` (each a `ToneTriplet { solid, fg, bg, border }`)
- `diff: DiffPalette` — `added_fg`, `added_bg`, `added_emphasis`, `removed_fg`, `removed_bg`, `removed_emphasis`
- `dataviz: DataVizPalette` — 8 perceptually distinct chart/graph series colors (`series: [Rgb; 8]`)
- `syntax: SyntaxPalette` — 8 code roles (`keyword`, `ty`, `function`, `string`, `number`, `comment`, `attribute`, `macro_name`)

### Colors of a Bar

`Block::Meter` and `Block::Bars` add no token: they take their colors from the ones above, on every surface.

- **Track**: `Theme::track()`, which is `borders.subtle`.
- **Full part**: `Theme::tone_fg(tone)`. `MeterLevel::tone()` gives `Accent`, `Warning`, or `Danger`; a part of `Bars` has the tone its writer gives it.
- **Softer part**, for what is in progress: `Theme::tone_soft(tone)`, 70% of the ink over the track (`TONE_SOFT_PERCENT`).

In the four built-in themes the softer part of the five tones of color keeps `3.0:1` against the track and `1.4:1` against the full part. A neutral tone, such as `Muted`, keeps less. In 256 colors the two shades of a tone can round to one, so a terminal draws the softer part as a shade of its own only with 24-bit color, and as another character below that.

## Unitless Scales

Layout, typography, elevation, and motion scales live on `Theme` in unitless ratios and integer units so each target surface projects them without drift:

- **Typography (`TypeScale` / `TypeRole`)**: 7 roles (`Title1`, `Title2`, `Title3`, `Body`, `Label`, `Caption`, `Code`) with milli-ratios (`ratio_milli`, `line_height_milli`, `tracking_milli`) and `TypeWeight`.
- **Spacing (`Spacing` / `Space` / `Density`)**: 8 steps (`None`, `Xxs`, `Xs`, `Sm`, `Md`, `Lg`, `Xl`, `Xxl`) scaled by `Density::{Compact, Default, Comfortable}`.
- **Radius (`Radius` / `RadiusStep`)**: `None`, `Xs`, `Sm`, `Md`, `Lg`, and pill `Full`.
- **Shadows (`ShadowScale` / `ElevationShadow`)**: polarity-aware `sm`, `md`, and `lg` dual-layer shadows.
- **Motion (`MotionScale` / `MotionToken`)**: `Instant`, `Fast`, `Normal`, `Slow` durations plus `CubicBezier` `standard`, `enter`, and `exit` curves (zeroed under `prefers-reduced-motion: reduce`).

## Exhaustive WCAG Verification (9 Invariants)

`assert_wcag_aa_floors(&theme)` verifies every contrast and perceptual separation invariant mathematically — including custom consumer themes:

1. Ink hierarchy on content surfaces (`surfaces.canvas`, `surfaces.base`, `surfaces.subtle`, `surfaces.overlay`): `ink.primary >= 10.0:1`, `ink.body >= 4.5:1` (`>= 7.0:1` in high-contrast presets), and `ink.muted >= 4.5:1`.
2. Semantic `ToneTriplet` foregrounds (`tones.*.fg`) on `surfaces.base`, `surfaces.subtle`, `surfaces.overlay`, and their own tinted background (`tones.*.bg`) >= `4.5:1`.
3. Inverse ink (`ink.inverse`) on every `tones.*.solid` and `controls.primary_bg`, plus `controls.primary_ink` on `controls.primary_bg`, `controls.primary_highlight`, and `controls.primary_active` >= `4.5:1`.
4. Focus ring (`borders.focus`) >= `3.0:1` against all five surfaces (`canvas`, `base`, `subtle`, `raised`, `overlay`) plus `tones.accent.bg`, and distinct from warning, danger, accent, and selected borders/solids.
5. Structural strong border (`borders.strong`) against `surfaces.base` >= `3.0:1`.
6. Selection lightness separation: `oklch_lightness_delta(controls.selected, surfaces.base)` and `oklch_lightness_delta(controls.selected, surfaces.canvas)` >= `MIN_SELECTION_LIGHTNESS_DELTA` (`0.045`).
7. All 8 `SyntaxPalette` roles >= `4.5:1` on `surfaces.subtle` and pairwise distinct.
8. `DiffPalette` foregrounds (`diff.added_fg`, `diff.removed_fg`) on their respective line-wash (`*_bg`) and inline-emphasis (`*_emphasis`) backgrounds >= `4.5:1`.
9. All 8 `DataVizPalette.series` colors on `surfaces.base` >= `3.0:1` (`>= 4.5:1` in high-contrast presets).

Run the built-in audit at any time:

```sh
cargo run --bin surco -- tokens check
```

## Multi-Platform Exporters

`surco_tokens::export` serializes all four presets and scales deterministically with zero external dependencies:

| Target | Function | Format |
|---|---|---|
| CSS Custom Properties + Tailwind v4 | `export_default_css_bundle(&CssExportOptions)` | `--s-*` custom properties, `[data-theme]` / `[data-contrast]` / `[data-density]`, `prefers-color-scheme` / `prefers-contrast` / `prefers-reduced-motion`, optional `@theme inline` |
| W3C Design Tokens | `export_default_dtcg_json()` | W3C DTCG 2025.10 JSON (`$value`, `$type`) with sRGB hex + OKLCH metadata |
| TypeScript | `export_default_ts_tokens()` | Strict `as const` module exporting `ThemeMode`, `SurcoThemeTokens`, `SURCO_THEMES`, and `SURCO_CSS_VARS` |

Export and drift-check from the CLI:

```sh
# Generate CSS (with Tailwind v4 @theme inline), DTCG JSON, and TypeScript artifacts
surco tokens export --format all --tailwind --out ./design-tokens

# Verify committed token artifacts match byte-for-byte in CI
surco tokens export --format all --tailwind --out ./design-tokens --check
```

## Terminal Color Quantization

`surco_term::color` maps a `Theme` into terminal color depths (`ColorDepth::{Plain, Ansi16, Ansi256, Truecolor}`) using perceptual OKLCH distance (`TermPalette::from_theme`, `quantize`, `nearest_ansi256`, `nearest_ansi16`) so terminals without 24-bit color preserve semantic hierarchy without hand-maintained lookup tables.
