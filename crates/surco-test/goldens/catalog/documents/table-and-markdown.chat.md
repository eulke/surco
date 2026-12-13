# Responsive Tables & Parsed Markdown

Inspect [project docs](https://example.com/surco), jump to [parsed GFM](#parsed-gfm), or open local file `crates/surco-core/src/doc.rs`.

## Surface Output Matrix

*Supported Renderers*

| Crate | Target | WASM | Escapes |
| :--- | :--- | :---: | ---: |
| `surco-term` | CellGrid | Yes | 0 |
| `surco-markdown` | GFM + Chat | Yes | 0 |
| `surco-html` | HTML5 + SVG | Yes | 0 |
| `surco-tty` | ANSI + OSC 8 | Native | Sole owner |

### Parsed GFM Excerpt

> **Note**
> Parsed deterministically in linear time.

1. Zero catastrophic backtracking
2. Safe link scheme filtering