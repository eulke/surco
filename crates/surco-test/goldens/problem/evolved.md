**error** `cycle` import cycle across 3 modules  
at `src/tax.rs:14:9`

```text
14 │ use crate::b::x;
   │         ^^^^^^^^ closes cycle
```

- so: prevents dead-code elimination
- fix: extract shared trait into `src/core.rs`

  ```
  pub trait Shared {
      fn id(&self) -> u64;
  }
  ```

_help:_ run `app trace src/tax.rs` · see docs/cycles.md

**warning** `unused` unused helper `legacy`

- so: increases binary size without callers
- fix: remove `legacy` or export it from `src/lib.rs`
