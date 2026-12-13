# Static Data Visualizations

Purely static charts rendered as Unicode/ASCII bars, accessible GFM tables, and scoped inline SVG.

## Latency Breakdown

Each renderer executes deterministically with zero external layout engines.

*Renderer p95 Latency*

*Lower is faster (milliseconds)*

| Category | p95 latency |
| :--- | ---: |
| surco-tokens | 0.4 ms |
| surco-core | 1.8 ms |
| surco-term | 3.2 ms |
| surco-html | 2.9 ms |
| surco-markdown | 1.1 ms |

---

*Trend & Sparkline*

*Render Budget Over Releases*

| Category | Terminal | HTML+SVG |
| :--- | ---: | ---: |
| v0.2 | 18 ms | 22 ms |
| v0.3 | 12 ms | 14 ms |
| v0.4 | 6.5 ms | 7.1 ms |
| v1.0 | 3.2 ms | 2.9 ms |

*Throughput Sparkline*

| Category | Throughput |
| :--- | ---: |
| t1 | 42 |
| t2 | 58 |
| t3 | 54 |
| t4 | 71 |
| t5 | 88 |
| t6 | 96 |

- **Series Palette**: 8 WCAG-checked categorical colors
- **NaN / Inf Handling**: Sanitized deterministically