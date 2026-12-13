# Layered Build & Release Graph

Sugiyama layered layout rendered as box-drawing ASCII/Unicode, Mermaid fences, and inline SVG.

## Surco Rendering Architecture

- Tokens -> (palette) Document IR
- Document IR -> (cells) Terminal
- Document IR -- (gfm) Markdown
- Document IR -> (svg) HTML5 + SVG
- Tokens -> (verify) WCAG Audit -> (tune) Tokens
- Pure Core: Tokens, Document IR
- Output Targets: Terminal, Markdown, HTML5 + SVG
- Quality Gate: WCAG Audit

> **Deterministic layout**
> Identical node ordering, port assignment, and waypoint routing on native targets and wasm32.