# Queue command retarget — applyable proposal

- Targets: `.claude/agents/odbc-coder.md`,
  `.claude/agents/task-architect.md`, `.claude/commands/queue.md`, and
  `.claude/skills/document-audit/SKILL.md`
- Status: open; apply after this PR merges and both lanes are quiet
  (`docs/deferred.md`, task queue tooling, 2026-12-12).
- Contract: `docs/queue-progress.md`, `docs/queue-lanes.md` ("Queue control",
  "Queue proposer", "Proposals"), and `scripts/queue-control.ps1`.
- Why: every operator mutation and checkpoint moved from
  `scripts/queue-runner.ps1` to `scripts/queue-control.ps1`, and planning is
  proposal-only in `scripts/queue-proposer.ps1`. The runner still owns lane
  runs and reports. This record supersedes the command-caller edits proposed
  in `queue-control-callers.md`; apply it in the same main-session change as
  `queue-proposer-agent.md`.

Apply all four edits in one main-session change. Every checkpoint or mutation
command names `scripts/queue-control.ps1`; planning names
`scripts/queue-proposer.ps1` and is applied with
`scripts/queue-control.ps1 -ApplyProposal`. No agent hand-edits `tasks.json`.

## Verification against `origin/main`

Checked against the merged scripts on 2026-12-12:

- `scripts/queue-control.ps1` owns `-Checkpoint`, `-AddTask`, `-ApplyProposal`,
  `-Unblock`, `-Block`, `-Done`, `-Remove`, and `-SetLane`.
- `scripts/queue-runner.ps1` still owns the lane run and report switches
  `-QueueNumber`, `-Once`, `-Status`, `-StopAfterCurrent`, `-GracefullyStop`,
  and `-Progress`. It has no `-Checkpoint`, `-AddTask`, or `-Unblock`.
- `scripts/queue-proposer.ps1` is the only planning entrypoint;
  `scripts/queue-planner.ps1` no longer exists.
- `docs/queue-lanes.md` ("Queue control") and `docs/queue-progress.md`
  ("Architect checkpoint") already show
  `scripts/queue-control.ps1 -Checkpoint`; only the harness-guarded `.claude/`
  files lag.

## 1. `.claude/agents/odbc-coder.md:33-36` — before (verbatim)

```markdown
- Publish coder sub-stage progress through the runner's locked checkpoint as
  each sub-stage completes, passing the absolute queue path:
  `.\scripts\queue-runner.ps1 -Checkpoint <task-id> -Event <slug> -Detail
  '<one-line text>' -QueuePath '<absolute queue path>'`. Slugs in order:
```

## 1. `.claude/agents/odbc-coder.md:33-36` — after

```markdown
- Publish coder sub-stage progress through queue-control's locked checkpoint as
  each sub-stage completes, passing the absolute queue path:
  `.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event <slug> -Detail
  '<one-line text>' -QueuePath '<absolute queue path>'`. Slugs in order:
```

The rest of the bullet, including "Publish progress only through
`-Checkpoint`", is unchanged.

## 2. `.claude/agents/task-architect.md:17-28` — before (verbatim)

````markdown
Checkpoint the queue through the runner's locked command after every stage
transition and subagent spawn, before you wait:

```powershell
.\scripts\queue-runner.ps1 -Checkpoint <task-id> -QueuePath '<absolute queue path>' -Event <slug> -Detail '<one-line text>' [-Stage <stage>] [-Notes '<gate result>']
```

It takes the shared queue lock, appends the progress event, refreshes
`claimed_at`, and updates only this task; it is also how you record the gate
result (`-Notes`). The architect slugs are `tester-start`, `coder-start`,
`reviewer-start`, and `review-fix-start`, and each stage transition sets
`-Stage`. Never hand-edit `tasks.json`, and never print progress to stdout.
````

## 2. `.claude/agents/task-architect.md:17-28` — after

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

The `reviewed` stage text (`:58-67`) needs no command change; it records the
gate result through the same `-Notes` checkpoint.

## 2b. `.claude/agents/task-architect.md:70-71` — before (verbatim)

```markdown
- `blocked` — stop. The scheduler moves to the next task; a blocked task is
  retried only with `/queue unblock <id>` (or `-Unblock`), not automatically.
```

## 2b. `.claude/agents/task-architect.md:70-71` — after

```markdown
- `blocked` — stop. The scheduler moves to the next task; a blocked task is
  retried only with `/queue unblock <id>` (or
  `.\scripts\queue-control.ps1 -Unblock <id>`), not automatically.
```

## 3. `.claude/commands/queue.md:14-22` — before (verbatim)

```markdown
Run the matching command with the PowerShell tool and relay its output:

- `init`: `.\scripts\queue-planner.ps1`
- `next <lane>` (1 or 2): `.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `unblock <id>`: `.\scripts\queue-runner.ps1 -Unblock <id>`

`next` needs a lane because every run is lane-scoped; `init`, `status`, and
`unblock` stay lane-free.
```

## 3. `.claude/commands/queue.md:14-22` — after

```markdown
Run the matching command with the PowerShell tool and relay its output:

- `init`: `.\scripts\queue-proposer.ps1`, then apply the printed proposal with
  `.\scripts\queue-control.ps1 -ApplyProposal <proposal>`
- `next <lane>` (1 or 2): `.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `unblock <id>`: `.\scripts\queue-control.ps1 -Unblock <id>`

`next` needs a lane because every run is lane-scoped; `init`, `status`, and
`unblock` stay lane-free. The proposer reads the live queue without a lock and
never writes it; queue-control applies the proposal under the lock.
```

Also update the opening paragraph. Before (verbatim, `:5-10`):

```markdown
You are the queue control surface. Never implement, edit source, run builds, or
spawn tester/coder/reviewer agents yourself. All queue work runs in a fresh
`claude -p` process through the runner, so the model context resets for every
task; the runner then pushes, opens the PR, waits for CI, and merges. The queue
is `target/queue/tasks.json`; it is local, git-ignored state and the only
source of truth across runs. Per-attempt logs are under `target/queue/logs/`.
```

After:

```markdown
You are the queue control surface. Never implement, edit source, run builds, or
spawn tester/coder/reviewer agents yourself. All queue work runs in a fresh
`claude -p` process through the runner, so the model context resets for every
task; the runner then pushes, opens the PR, waits for CI, and merges. The queue
is `target/queue/tasks.json`; it is local, git-ignored state and the only
source of truth across runs. Planning is proposal-only:
`scripts/queue-proposer.ps1` reads the queue without a lock and writes a
proposal; `scripts/queue-control.ps1` applies it and owns every other mutation
and checkpoint. The runner only runs lanes and reports. Per-attempt logs are
under `target/queue/logs/`.
```

No other wording changes.

## 4. `.claude/skills/document-audit/SKILL.md:149-152` — before (verbatim)

```markdown
2. Append it with
   `.\scripts\queue-runner.ps1 -AddTask .\target\audit-queue\<id>.json`.
   `-AddTask` refuses an existing id, a non-pending status, and a branch that
   is not `feat/` or `fix/`.
```

## 4. `.claude/skills/document-audit/SKILL.md:149-152` — after

```markdown
2. Append it with
   `.\scripts\queue-control.ps1 -AddTask .\target\audit-queue\<id>.json`.
   `-AddTask` refuses an existing id, a non-pending status, and a branch that
   is not `feat/` or `fix/`.
```

## 4b. `.claude/skills/document-audit/SKILL.md:153-154` — before (verbatim)

```markdown
3. If the queue file does not exist, do not create one; print the ready-to-run
   command in the deliverable and report it.
```

## 4b. `.claude/skills/document-audit/SKILL.md:153-154` — after

```markdown
3. If the queue file does not exist, `-AddTask` creates the default skeleton
   under the queue lock; that is the only supported first create.
```
