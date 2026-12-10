```mermaid
flowchart LR
  subgraph g_main["Pipeline"]
    plan["Plan"]
    run["Run"]
    check["Check"]
  end
  subgraph g_side["Standby"]
    audit["Audit<br/>observer"]
  end
  plan -->|spec| run
  run -->|artifact| check
  run -.->|logs| check
  check -.->|retry| run
  check -->|report| audit
```