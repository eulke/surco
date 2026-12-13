# Spacing, Radius, Motion, Syntax & Dataviz Scales

Unitless geometric primitives and categorical palettes exported identically to CSS, DTCG JSON, and TypeScript.

## Spacing Scale (2px / 0.125rem grid)

| Token | Units | Web | Desktop |
| :--- | ---: | ---: | ---: |
| `--s-space-xxs` | 1x | 0.125rem | 2px |
| `--s-space-xs` | 2x | 0.250rem | 4px |
| `--s-space-sm` | 4x | 0.500rem | 8px |
| `--s-space-md` | 6x | 0.750rem | 12px |
| `--s-space-lg` | 8x | 1.000rem | 16px |
| `--s-space-xl` | 12x | 1.500rem | 24px |
| `--s-space-xxl` | 16x | 2.000rem | 32px |

## Corner Radius, Elevation Shadows & Motion Timing

| Token | Step | Web CSS | Desktop |
| :--- | ---: | ---: | ---: |
| `--s-radius-none` | 0 | 0px | 0px |
| `--s-radius-xs` | 3 | 0.1875rem | 3px |
| `--s-radius-sm` | 6 | 0.375rem | 6px |
| `--s-radius-md` | 8 | 0.5rem | 8px |
| `--s-radius-lg` | 12 | 0.75rem | 12px |
| `--s-radius-full` | 9999 | 9999px | 9999px |

- **Motion Durations**: instant 0ms, fast 120ms, normal 180ms, slow 260ms
- **Motion Easings**: standard cubic-bezier(0.2, 0.0, 0.0, 1.0), enter cubic-bezier(0.0, 0.0, 0.2, 1.0), exit cubic-bezier(0.4, 0.0, 1.0, 1.0)
- **Elevation Shadows (Dark)**: sm: 0 1px 2px 0px (a=82) / 0 1px 3px 0px (a=56); md: 0 4px 12px -2px (a=118) / 0 2px 4px -1px (a=77); lg: 0 12px 32px -4px (a=153) / 0 4px 10px -2px (a=102)
- **Elevation Shadows (Light)**: sm: 0 1px 2px 0px (a=18) / 0 1px 3px 0px (a=12); md: 0 4px 12px -2px (a=30) / 0 2px 4px -1px (a=18); lg: 0 12px 32px -4px (a=46) / 0 4px 10px -2px (a=24)
- **Type Ratios**: title1 1.57x, body 1.00x, code 0.93x

## Eight-Role Syntax Palette

**syntax-palette.rs**

```rust
#[must_use]
pub fn audit(theme: &Theme) -> f64 {
    // Verify WCAG AA contrast floor
    assert!(4.5 <= ratio, "contrast floor");
    ratio
}
```

*Keyword, Type, Function, String, Number, Comment, Attribute, and Macro roles.*

## Eight-Series Categorical Dataviz Palette

*Every series satisfies >= 3.0:1 graphical contrast against surface.base across all themes.*

| Series | Dark Hex | Dark Ratio | Light Hex | Light Ratio |
| :--- | ---: | ---: | ---: | ---: |
| `--s-dataviz-0` | `#5c94ff` | 6.32:1 | `#265ecb` | 5.92:1 |
| `--s-dataviz-1` | `#00bfa5` | 7.97:1 | `#007465` | 5.70:1 |
| `--s-dataviz-2` | `#e5a323` | 8.50:1 | `#9f6700` | 4.76:1 |
| `--s-dataviz-3` | `#f26966` | 6.19:1 | `#ba2a31` | 6.06:1 |
| `--s-dataviz-4` | `#b985f1` | 6.81:1 | `#7d44b2` | 6.28:1 |
| `--s-dataviz-5` | `#64c06a` | 8.23:1 | `#107823` | 5.63:1 |
| `--s-dataviz-6` | `#02bced` | 8.35:1 | `#00779a` | 5.12:1 |
| `--s-dataviz-7` | `#e970b9` | 6.63:1 | `#a8347f` | 6.06:1 |