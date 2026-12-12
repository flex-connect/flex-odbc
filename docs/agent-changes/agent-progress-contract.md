# Agent progress and lane contract — applyable proposal

- Target: `.claude/agents/odbc-coder.md`, `.claude/agents/task-architect.md`,
  `.claude/agents/queue-planner.md`, `.claude/commands/queue.md`
- Status: applied 2026-12-11 by the main session.
- Update (2026-12-12): the live checkpoint and mutation commands moved to
  `scripts/queue-control.ps1`, and the planner is proposal-only at
  `scripts/queue-proposer.ps1` (see `queue-proposer-agent.md`). This record
  keeps its before/after shapes with the new command names.
- Contract: `docs/queue-progress.md` (event table, coder sub-stage order,
  checkpoint command) and `docs/queue-lanes.md` (lane model, branch rule,
  delivery). `scripts/queue-control.ps1` is the executable authority for the
  checkpoint and mutation shapes, and `scripts/queue-runner.ps1` owns the run
  and delivery behavior; every instruction below is checked against them in
  [Verification](#verification).

## Apply step

Apply all four edits in one main-session change. They are independent, but the
command shape and the lane rule must stay consistent across them.

1. `.claude/agents/odbc-coder.md`: insert the progress bullet after the
   worktree bullet, before "Edit existing files."
2. `.claude/agents/task-architect.md`: replace the checkpoint paragraph,
   replace the `fixture` branch-creation text, and add the lane-worktree rule.
3. `.claude/agents/queue-planner.md`: add the `progress` bullet and add
   `"progress": []` to the sample record.
4. `.claude/commands/queue.md`: change the usage line, the `next` command, and
   the unattended-loop paragraph.

Every checkpoint uses queue-control's exact shape, and no agent hand-edits
`tasks.json`:

```powershell
.\scripts\queue-control.ps1 -Checkpoint <task-id> -QueuePath '<absolute queue path>' -Event <slug> -Detail '<one-line text>' [-Stage <stage>] [-Notes '<gate result>']
```

Every run is lane-scoped:

```powershell
.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once
```

## 1. `.claude/agents/odbc-coder.md`

### Insert after this bullet (verbatim)

```markdown
- Work in the task worktree and branch the architect provides (roadmap D5);
  do not create or switch worktrees yourself.
```

### Text to insert

```markdown
- Publish coder sub-stage progress through queue-control's locked checkpoint
  as each sub-stage completes, passing the absolute queue path:
  `.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event <slug> -Detail
  '<one-line text>' -QueuePath '<absolute queue path>'`. Slugs in order:
  `sdk-implemented`, `mock-implemented`, `sample-rust`, `sample-csharp`,
  `sample-java`, `gate-start`, `gate-done`; each marks completion of that
  sub-stage. A host-local function skips the three sample events; a wide form
  normally skips `mock-implemented` and the three sample events. Write
  `gate-start` right before the D3 gate and `gate-done` when it is green.
  Missing events are valid. Publish progress only through `-Checkpoint`; never
  print progress to stdout.
```

The following bullet ("- Edit existing files. Use Write only for new files.")
is unchanged.

## 2. `.claude/agents/task-architect.md`

### 2a. Checkpoint paragraph — before (verbatim)

```markdown
Checkpoint the queue file after every step and refresh `claimed_at`, for this
task only. Write the queue in place; do not touch another task's record.
```

### 2a. Checkpoint paragraph — after

````markdown
Checkpoint the queue through queue-control's locked command after every stage
transition and subagent spawn, before you wait:

```powershell
.\scripts\queue-control.ps1 -Checkpoint <task-id> -QueuePath '<absolute queue path>' -Event <slug> -Detail '<one-line text>' [-Stage <stage>] [-Notes '<gate result>']
```

It takes the shared queue lock, appends the progress event, refreshes
`claimed_at`, and updates only this task; it is also how you record the gate
result (`-Notes`). The architect slugs are `tester-start`, `coder-start`,
`reviewer-start`, and `review-fix-start`, and each stage transition sets
`-Stage`. Never hand-edit `tasks.json`, and never print progress to stdout.
````

### 2b. `fixture` branch creation — before (verbatim)

```markdown
- `fixture` — first create or resume the task record's branch from latest
  `main` (`git checkout main`, `git pull`, then `git checkout -b` or checkout
  the existing branch), so the tester edits the task branch. The record's
  branch is `feat/<slug>` for feature work or `fix/<slug>` for a tooling
  hotfix; never invent another prefix. Then spawn
```

### 2b. `fixture` branch creation — after

```markdown
- `fixture` — first create or resume the task record's branch from the remote
  tip, so the tester edits the task branch: `git fetch origin`, then
  `git checkout -b <branch> origin/main` (or `git checkout <branch>` if it
  already exists). The lane worktree is `.worktrees\lane<N>`; never check out
  local `main` and never run `git pull`. The record's branch is `feat/<slug>`
  for feature work or `fix/<slug>` for a tooling hotfix; never invent another
  prefix. Then spawn
```

### 2c. Rules list — insert after this bullet (verbatim)

```markdown
- One task, one branch, one PR. Never push to `main`. Never run two
  `odbc-tester`/`odbc-coder`/`odbc-reviewer` children at once for this task.
```

### 2c. Rules list — text to insert

```markdown
- Work only in the task's lane worktree (`.worktrees\lane<N>`); never use the
  primary checkout.
```

## 3. `.claude/agents/queue-planner.md`

### 3a. Insert before this bullet (verbatim)

```markdown
- Assign `queue` by dependency and file overlap, not by phase. The two lanes
```

### 3a. Text to insert

```markdown
- The `progress` array is optional and backward-compatible: a record without
  the field, or with `null` or `[]`, is valid; the runner creates the array on
  claim and the architect appends events through `-Checkpoint`. Show it empty
  in the sample and never hand-edit progress entries. See
  `docs/queue-progress.md`.
```

### 3b. Sample record — before (verbatim)

```json
      "pr": null, "attempts": 0, "claimed_at": null, "claimed_by_pid": null,
      "last_error": null, "notes": ""
    }]
```

### 3b. Sample record — after

```json
      "pr": null, "attempts": 0, "claimed_at": null, "claimed_by_pid": null,
      "last_error": null, "notes": "", "progress": []
    }]
```

## 4. `.claude/commands/queue.md`

### 4a. Front-matter usage — before (verbatim)

```markdown
description: Task-queue control surface. Usage: /queue init | next | status | unblock <id>
```

### 4a. Front-matter usage — after

```markdown
description: Task-queue control surface. Usage: /queue init | next <lane> | status | unblock <id>
```

### 4b. Command list — before (verbatim)

```markdown
- `init`: `.\scripts\queue-planner.ps1`
- `next`: `.\scripts\queue-runner.ps1 -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `unblock <id>`: `.\scripts\queue-runner.ps1 -Unblock <id>`
```

### 4b. Command list — after

```markdown
- `init`: `.\scripts\queue-proposer.ps1`, then apply with `.\scripts\queue-control.ps1 -ApplyProposal <proposal>`
- `next <lane>` (1 or 2): `.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `unblock <id>`: `.\scripts\queue-control.ps1 -Unblock <id>`

`next` needs a lane because every run is lane-scoped; `init`, `status`, and
`unblock` stay lane-free.
```

### 4c. Unattended loop — before (verbatim)

```markdown
For unattended or overnight work, the user runs
`.\scripts\queue-runner.ps1` in a separate terminal (or a second session);
that loop survives this session ending. Do not launch it as a background tool
job from here.
```

### 4c. Unattended loop — after

```markdown
For unattended or overnight work, the user runs
`.\scripts\queue-runner.ps1 -QueueNumber <lane> -QueuePath '<absolute queue path>'`
in a separate terminal (or a second session); that loop survives this session
ending. Do not launch it as a background tool job from here. A lane runs in
`.worktrees\lane<lane>`; see `docs/queue-lanes.md`.
```

## Verification

Each instruction is checked against the runner and the two contract docs.

- Event slugs. `docs/queue-progress.md:30-56` defines the table; the runner's
  coder list is `scripts/queue-runner.ps1:2462`, and `-Checkpoint` appends the
  event it is given without a slug allow-list (`scripts/queue-runner.ps1:4490-4498`).
  The architect slugs `tester-start`, `coder-start`, `reviewer-start`, and
  `review-fix-start` are the table's architect rows (`docs/queue-progress.md:34-44`).
- Coder sub-stage order and skip rules. `docs/queue-progress.md:64-87` and the
  roadmap coder brief (`docs/roadmap.md:797-808`) carry the same order
  (`sdk-implemented`, `mock-implemented`, `sample-rust`, `sample-csharp`,
  `sample-java`, `gate-start`, `gate-done`), the host-local skip of the three
  sample events, the wide skip of `mock-implemented` plus the samples, and the
  "never print progress to stdout" rule.
- Absolute `-QueuePath`. `docs/queue-progress.md:67-73` and `:97-104` say to
  pass the absolute shared queue path in a lane worktree; the runner brief
  does the same at `scripts/queue-runner.ps1:4689-4691`. `docs/queue-lanes.md:151-166`
  and `:291-293` document the same path and command.
- Branch and worktree. `docs/queue-lanes.md:571-587` gives
  `git fetch origin` plus `git checkout -b <branch> origin/main`, and the
  runner brief repeats it at `scripts/queue-runner.ps1:4692`. Lane N always
  runs in `.worktrees\lane<N>` (`docs/queue-lanes.md:151-156`).
- `/queue next <lane>`. A run requires `-QueueNumber 1|2`
  (`scripts/queue-runner.ps1:4528`), and `docs/queue-lanes.md:240-251` shows the
  lane-scoped run commands while `init`, `status`, and `unblock` stay
  lane-free.
- Planner. `scripts/queue-planner.ps1:63-65` already passes the lane,
  `touches`, and merge rules; `queue-planner.md:40-49` already carries the lane
  and `touches` bullets and the front matter already names
  `target/queue/tasks.json`. The only planner gap left is the sample
  `progress` array, which 3a/3b add.
- `-Notes` and `claimed_at`. `-Checkpoint` sets `notes` only when `-Notes` is
  given and refreshes `claimed_at` in the same locked write
  (`docs/queue-progress.md:97-104`).
