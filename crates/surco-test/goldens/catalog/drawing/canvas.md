```mermaid
flowchart LR
  plan["Plan"]
  build["Build"]
  ship["Ship"]
  plan -->|ok| build
  build --> ship
```

connecting `build` →

- **fault (`ship`):** missing release sign-off