# Perceptual OKLCH Tokens & WCAG Matrix

Zero-dependency design tokens verified against nine automated WCAG invariants.

- **Color Space**: OKLCH -> sRGB
- **Exporters**: CSS Custom Properties, Tailwind v4, W3C DTCG 2025.10, TypeScript

`Accent` `Info` `Success` `Warning` `Danger`

## Contrast Verification Matrix

*Minimum measured WCAG 2.1 contrast ratios against surface.base.*

*Built-in OKLCH Theme Presets*

| Preset | Primary | Body | Muted | Focus | Dataviz Min |
| :--- | ---: | ---: | ---: | ---: | ---: |
| Dark | 16.30:1 | 12.79:1 | 6.44:1 | 8.64:1 | 6.19:1 |
| Light | 18.10:1 | 13.63:1 | 6.11:1 | 4.61:1 | 4.76:1 |
| High-Contrast Dark | 20.03:1 | 16.78:1 | 10.32:1 | 12.80:1 | 9.16:1 |
| High-Contrast Light | 20.77:1 | 19.42:1 | 10.71:1 | 7.21:1 | 8.27:1 |

- **Theme Presets**: 4 built-in OKLCH themes
- **WCAG Floor**: AA / AAA enforced in CI

---

*Typography Roles*

Title role - crisp structural hierarchy

Body role - comfortable reading cadence across ANSI terminals, Markdown, and static HTML.

Caption role - secondary metadata and timestamps.