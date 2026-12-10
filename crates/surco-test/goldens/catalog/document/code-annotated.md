`src/greet.rs`: modified

```rust
10 | fn greet(name: &str) -> String {
11*|     let msg = format!("hello, {name}");
12 |     msg
   | }
```

> **note (line 11):**
>
> _Ensure `name` is trimmed before formatting._

_4 lines_