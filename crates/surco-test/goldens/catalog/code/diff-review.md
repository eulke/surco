# Dual-Gutter Diff & Syntax Highlighting

`+1` `-1` `Rust`

## Unclamped Terminal Width Patch

**crates/surco-term/src/render.rs**

```rust
 // Render portable document at exact width
-pub fn render_clamped(doc: &Document) -> CellGrid {
+pub fn render_document(doc: &Document, width: u16) -> CellGrid {
     render_blocks(&doc.blocks, width)
 }
```

> Line 39: Exact u16 width preserves narrow 45-col and wide 160-col terminals.

*Respect exact caller terminal width without [60, 120] clamping.*

> [!WARNING]
> **Escaping guarantee**
> Code lines remain pure semantic text in CellGrid; ANSI SGR codes are emitted exclusively by surco-tty.