# Layered Build & Release Graph

Sugiyama layered layout rendered as box-drawing ASCII/Unicode, Mermaid fences, and inline SVG.

## Surco Rendering Architecture

```mermaid
flowchart LR
  subgraph g0["Pure Core"]
    n0["Tokens<br/>OKLCH + WCAG"]
    n1["Document IR<br/>15 blocks"]
  end
  subgraph g1["Output Targets"]
    n2["Terminal<br/>CellGrid"]
    n3["Markdown<br/>GFM + Chat"]
    n4["HTML5 + SVG<br/>Zero WASM"]
  end
  subgraph g2["Quality Gate"]
    n5["WCAG Audit<br/>9 invariants"]
  end
  n0 ==>|"palette"| n1
  n1 -->|"cells"| n2
  n1 ---|"gfm"| n3
  n1 -->|"svg"| n4
  n0 -.->|"verify"| n5
  n5 -.->|"tune"| n0
```

> [!NOTE]
> **Deterministic layout**
> Identical node ordering, port assignment, and waypoint routing on native targets and wasm32.