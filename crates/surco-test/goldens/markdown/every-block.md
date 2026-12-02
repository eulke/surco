# ◆ run PLAN-1 · needs you on a decision

- ✗ **lint** exit 101
- ◌ **fix-lint** not run

- ✗ error: lint failed with exit 101

| step | task | proven by | |
|---|---|---|---|
| ▲ 1 | `cli-global` | no test runs its spec | Global and project flags for every plugin command |
| 2 | `docs` | 1 spec test | The guide says where a plugin installs |

```
line 4
line 5
line 6
line 7
line 8
error[E0425]: cannot find value `undefined_variable_name` in this scope, reported at src/lib.rs:3:5 by the compiler
```

3 lines above · whole output: `~/.config/acme/runs/RUN-1/objects/9f2c`

| option | what it does | what happens | command |
|---|---|---|---|
| **approve** | builds the plan | its tasks run, a step at a time | `acme gate resolve PLAN-1 approve` |
| **adjust** | Back to `plan` | the plan is written again with what you say<br>asks: what should change? | `acme gate resolve PLAN-1 adjust --text "<answer>"` |

or

- `acme release close REL-1`: closes it for good

- progress: 0 of 2 steps done, 1 failed
- tokens: 20.2k spent, 3 past runs, median 18k tokens

… 4 above  
search  global plugin  
read    crates/cli/src/plugin.rs  
read    crates/cli/src/commands/plugin.rs  
read    crates/testkit/src/bin.rs  
edit    crates/cli/src/plugin.rs  
edit    crates/cli/src/cli/plugin.rs  
edit    crates/cli/src/commands/plugin.rs  
edit    crates/cli/src/cli/dispatch.rs  
… 4 under

**next**

- `acme status PLAN-1`: where it stands
- `acme release close REL-1`: closes it for good
