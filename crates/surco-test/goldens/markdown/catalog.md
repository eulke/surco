# **plan**: 4 tasks in 3 steps, 2 risks

## ◆ release (standard) · needs you · for 32m10s · PLAN-1

✓ intake · ✓ brief · ● plan · ▲ review · ○ lint · ◌ ship · plan 3/6

review-gate asks you to approve the plan before anything is built.

Then the run builds the change and checks what it built.

## what it found

- ✓ **git** commits as Ada \<ada@example.com>
- ▲ **forge** github acme/web, reachable
- ◌ **review** no fan-out review

> [!CAUTION]
> - A name with a newline in it breaks the line it is printed on.

- ▲ the budget sits under this workflow's usual spend
  - so: the run may stop before it finishes
  - fix: raise `limits.max_tokens_per_run`

## ✗ **step `lint`**: exit 101

```
line 1
line 2
line 3
```

whole output: `acme status PLAN-1 --step lint`

error: unused import  
  --> src/lib.rs:3:5

**error** `schema` step `fix`: unknown key `promt` for a `prompt` step  
at `.acme/workflows/lint-fix.yaml:9:5`

```text
9 │     promt: "Fix what lint reported."
  │     ^^^^^ unknown field
```

- so: workflow fails validation before execution
- fix: rename `promt` to `prompt`

_help:_ did you mean `prompt`? · `acme schema workflow` lists every key

**warning** the program `cargo-nextest` is not on this machine's PATH

**error:** no run is called `RUN-99`; did you mean `RUN-1`?  
_looked in ~/.config/acme/runs_

- ✓ **2 healthy** assistant-a 2.1.302 · git
- ▲ **first run** a new binary's first run takes 469 ms here, its next 2 ms
  - so: macOS assesses each new executable before its first run
  - fix: add the terminal under Developer Tools, then open it again
- ✗ **runners** none declared, and `lint-fix` needs one
  - fix: declare a runner in .acme/config.yaml:

    ```
    runners:
      implementer:
        - { adapter: assistant-a }
    ```

outside the declared globs:
- `src/main.rs`
- `Cargo.lock` (the lock file)

<details>

<summary><b>T001</b>: Make it</summary>

the file exists

</details>

A change **in Markdown**, with `code`.

- an item

```rust
fn main() {}
```

```mermaid
graph LR
  plan --> build
```

```mermaid
graph TD
  subgraph checks
    lint
    test
  end
  build --> checks
  checks --> ship
  lint -.-> fix
```

`src/lib.rs`: the change

```rust
pub fn greet() {}
```

_1 line_

`src/greet.rs › hello`: greets the person by name

```rust
pub fn hello({+name: &str+}) -> String;
```

_modified · 1 line_

`styles/theme.css`: surface tokens

```css
/* dark ground */
.card {
  background: #[-000000-]{+15131a+};
  padding: [-8px-]{+12px+};
}
```

_modified · 5 lines · from line 10_

`templates/card.html`: status badge

```html
<!-- header -->
<section class="panel" data-tone="done">
  <span>ok</span>
</section>
```

_4 lines · from line 42_

| step | task | status |
|---|---|---|
| ● 1 | pkg `cli-global` target | Global and project flags |

| file | added | removed |
|---|---|---|
| `crates/cli/src/plugin.rs` | +142 | −38 |
| `docs/notes.md` | +38 |  |

7 more files, +232 −49

a line a page composed itself

a row a pointer moves along, cut where it passes the edge it stands at  
the next row

| option | what it does | what happens | command |
|---|---|---|---|
| **approve** | builds the plan | its tasks run, a step at a time | `acme gate resolve PLAN-1 approve` |
| **adjust** | Back to `plan` | the plan is written again with what you say<br>asks: what should change? | `acme gate resolve PLAN-1 adjust --text "<answer>"` |

or

- `acme release close REL-1`: closes it for good

| answer | on GitHub | what happens |
|---|---|---|
| **approve** | approve this pull request | the run goes on |
| **close** | close this pull request | nothing runs; this decision stays open |

on the machine that holds the run

- `acme release resume REL-1`: reads the answer and acts on it

_the run holds its own state on disk._

- tokens: 20.2k spent

tokens per run                         2.00M  
spent                                  1.94M  
it wants more to review what it built

**next**

- `acme status PLAN-1`: where it stands

## on a screen

`↑↓` move · `enter` open · `n` new run · `x` close · `q` quit

◆ needs you: `acme gate resolve PLAN-1 approve` (the plan waits for approval)

◆ needs you: the plan waits for approval · `a` go there

◆ **RUN-1** needs you: the suite passed at baseline and now exits 101 · `a` go there

◆ needs you: step `implement` asks at its terminal

◆ **RUN-1** needs you: step `intake` asks 3 questions: nothing is recorded until every one is answered

✓ Recorded: approve. On to `pr`.

◆ **plan `T001` needs a decision** · review-gate · PLAN-1

the tasks document the planner handed over

- **approve** On to `implement`
- ▸ **adjust** Back to `plan`: sends what you say one more planning session
- **abort** Pause here: nothing runs

then plan, then this gate asks again

`↑↓` choose · `enter` answer · `esc` leave it waiting

**plan** · PLAN-1 · review · 2 tasks · pending  review

Make it

you asked: a file the run is about

- the change
- ▸ 1 T001
- T002

**what it says**
- decided for you 2 `d`

**what weighs on it**
- the suite is red at baseline

**proof · T001** · step 1 of 1

tested by    the file exists  
**test -f made.txt**

◆ **Plan registered. Approve?**

`1` approve · `2` adjust · `3` abort

`tab` next place · `p` proof · `esc` leave it waiting

**What do you want to build?**

> _add support for installing a plugin globally_

this becomes the brief; asks before deciding for you

quick · ▸ **standard** · full

**What do you want to build?**

> add support

this becomes the brief; release asks only what it cannot decide for you

workflow

- ▸ **acme/release** the full cycle: questions, plan, tests, work, review, PR
- **lint-fix** lint and format, with one fix round
- **run-tasks** a tasks document you wrote by hand

mode

▸ **quick** · standard · full

adapter

▸ **as configured in settings.yaml** · assistant-a · assistant-b

what runs

◌ intake pending · ◌ plan pending · ○ review skipped · ◌ ship pending

intake plan ship  
it stops for you at ship

This repository has no workspace config. Nothing is written until you say so.

## what this repository is

✓ **name** acme  
✓ **language** rust  
✓ **suite** cargo test

## who does the work

✓ **planner** assistant-a  
▸ ✓ **executor** ▸ assistant-a  assistant-b  
model:  
enter with none leaves it to the adapter  
✓ **verifier** assistant-a

enter write config · esc keep current

- `acme plugin add https://github.com/acme/plugins//packs/starter@v0.1.0`
- `acme init`

filter **n**

- **one-step** one command whose exit code is the check
- ▸ **lint-fix** a check, and a step that fixes what it finds

`↑↓` choose · `enter` answer · `esc` take the first

_You never have to remember more than this._

- `/` anything: only what can be done here, with its command
- `n` start a new run, wherever no prompt stands
- `j k` move; the footer always says what they move
- `pgup pgdn` scroll the pane a page at a time
- `enter` open, answer, confirm
- `esc` one step back; what it leaves stays waiting
- `a` go to what needs you
- `f` follow what the run is doing
- `s g` what it cost, its graph
- `c` stop it and everything under it
- `o` the whole page, in a browser
- `q` go to the list; it keeps going
- `ctrl-c` leave: every run keeps going without this window

## ▸ **lint-fix**: a check, and an agent that fixes what it finds

- run: acme run lint-fix

## **tasks**: a plan of tasks, and an agent that works through them

- run: acme run tasks

- ✓ **acme/lint** v1.2.0 (3f9c2e1), as its lock records it
- ▸ ▲ **acme/review** v0.4.0 (91ab7d0), modified: its files no longer match its lock

- ✓ major: Global plugin paths ignore the configured ACME_HOME
  - fixed: Global plugin paths now use the shared user_state_root resolver, which honors ACME_HOME.
- ▸ ▲ major: **Global plugin commands ignore the configured ACME_HOME state root**
- ◌ minor: Plugin audit cannot inspect globally installed plugins
- ✓ blocking: Plugin target API shapes are defined outside the declared file
  - fixed: PluginTarget and its path functions are now defined in crates/cli/src/plugin.rs.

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

967k tokens ▃▂█▁▁▁▁▁▁▁▁▁▁▁▁ · 2m34s at work · 5m00s waiting on you

**surco** `0.1.0`  
_cross-surface design system_

Element tree header

aligned centered text

--- **primitives** ---

✓ ok **action** `█████████` 75%

✓ pass (75%) · ✗ fail (25%) · 3/4

✓ done (50%) · ◌ remaining (50%) · half

`▂▅▃▇▆█` latency

- surco-core pure
  - **element** 14 nodes
  - doc 46 blocks
- surco-web html

> **Rounded**
>
> Rounded panel body

> **Square**
>
> Square panel body

**Tinted**

Tinted panel body

> **Accent**
>
> Accent panel body

> Left pane

> Right pane

> **Build Summary**
>
> _workspace gate_
>
> ✓ 12 passed ▲ 2 warnings **ready**
>
> ---
>
> `█████████████▊` check ratio
