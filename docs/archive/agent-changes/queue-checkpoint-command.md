# Queue command retarget — applyable proposal

- Targets: `.claude/agents/task-coder.md`,
  `.claude/agents/task-architect.md`, `.claude/commands/queue.md`, and
  `.claude/skills/document-audit/SKILL.md`
- Status: applied 2026-12-24 by the main session (PR #966, `f0b016e1`); all
  four edits are in the tree. This file is the durable apply record.
- Contract: `docs/queue-progress.md`, `docs/queue-lanes.md` ("Queue control",
  "Queue proposer", "Proposals"), and `scripts/queue-control.ps1`.
- Why: every operator mutation and checkpoint moved from
  `scripts/queue-runner.ps1` to `scripts/queue-control.ps1`, and planning is
  proposal-only in `scripts/queue-proposer.ps1`. The runner still owns lane
  runs and reports. This record superseded the command-caller edits proposed
  in `queue-control-callers.md` and was applied in the same main-session change
  as `queue-proposer-agent.md`.

All four edits were applied in one main-session change. Every checkpoint or
mutation command names `scripts/queue-control.ps1`; planning names
`scripts/queue-proposer.ps1` and is applied with
`scripts/queue-control.ps1 -ApplyProposal`. No agent hand-edits `tasks.json`.

## Verification against `origin/main`

Checked against the merged scripts on 2026-12-12. Re-checked against the
current tree on 2026-12-30: §1, §2b, §3, and §4/§4b are already applied
(PR #966, `f0b016e1`, 2026-12-24), and the line anchors below are refreshed to
the current tree.

- `scripts/queue-control.ps1` owns `-Checkpoint`, `-AddTask`, `-ApplyProposal`,
  `-Unblock`, `-Block`, `-Done`, `-Remove`, and `-SetLane`.
- `scripts/queue-runner.ps1` still owns the lane run and report switches
  `-QueueNumber`, `-Once`, `-Status`, `-StopAfterCurrent`, `-GracefullyStop`,
  and `-Progress`. It has no `-Checkpoint`, `-AddTask`, or `-Unblock`.
- `scripts/queue-proposer.ps1` is the only planning entrypoint;
  `scripts/queue-planner.ps1` no longer exists.
- `docs/queue-lanes.md` ("Queue control") and `docs/queue-progress.md`
  ("Architect checkpoint") show `scripts/queue-control.ps1 -Checkpoint`; the
  harness-guarded `.claude/` files now match (applied 2026-12-24).

## 1. `.claude/agents/task-coder.md:40-43` — already applied

The tree reads (verbatim):

```markdown
- Publish coder sub-stage progress through queue-control's locked checkpoint as
  each sub-stage completes, passing the absolute queue path:
  `.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event <slug> -Detail
  '<one-line text>' -QueuePath '<absolute queue path>'`. Slugs in order:
```

The rest of the bullet, including "Publish progress only through
`-Checkpoint`", is unchanged.

## 2. `.claude/agents/task-architect.md:24-36` — already applied

The tree already reads "Checkpoint the queue through the locked control
command" and names `.\scripts\queue-control.ps1 -Checkpoint ...`; it also
lists the full slug set (`tester-start`, `coder-start`, `reviewer-start`,
`reviewer-done`, `review-fix-start`, and `review-fix-done`). No edit is
needed. The `reviewed` stage text (`:78-88`) needs no command change either;
it records the gate result through the same `-Notes` checkpoint.

## 2b. `.claude/agents/task-architect.md:91-95` — already applied

The tree reads (verbatim; the bullet continues on `:95` with "A correction you
can make — ..."):

```markdown
- `blocked` — if you need a human decision, checkpoint `architect-blocked` with
  `-Detail 'needs human input: <one-line question>'` and stop. The runner turns
  that into an operator block; only
  `.\scripts\queue-control.ps1 -Unblock <id>` clears it. Do not use
  `.\scripts\queue-control.ps1 -Block` on your own claimed task.
```

## 3. `.claude/commands/queue.md:18-33` — already applied

The tree reads (verbatim; `monitor` and `ready` were added after the apply):

```markdown
Run the matching command with the PowerShell tool and relay its output:

- `init`: `.\scripts\queue-proposer.ps1`, then apply the printed proposal with
  `.\scripts\queue-control.ps1 -ApplyProposal <proposal>`
- `next <lane>` (1 or 2): `.\scripts\queue-runner.ps1 -QueueNumber <lane> -Once`
- `status` (default): `.\scripts\queue-runner.ps1 -Status`
- `monitor`: `.\scripts\queue-monitor.ps1 -Once` — one pass over both lanes:
  repair settled blocked tasks and top up drained lanes
- `unblock <id>`: `.\scripts\queue-control.ps1 -Unblock <id>`
- `ready <id>`: `.\scripts\queue-control.ps1 -MarkReady <id>` — after an
  operator fixed the branch outside the queue, resume delivery from the marker
  (the runner watches the GitHub checks and merges)

`next` needs a lane because every run is lane-scoped; `init`, `status`, and
`unblock` stay lane-free. The proposer reads the live queue without a lock and
never writes it; queue-control applies the proposal under the lock.
```

The opening paragraph (`:5-14`) is also applied:

```markdown
You are the queue control surface. Never implement, edit source, run builds, or
spawn tester/coder/reviewer agents yourself. All queue work runs in a fresh
`claude -p` process through the runner, so the model context resets for every
task; the runner then pushes, opens the PR, waits for CI, and merges. The queue
is `.local/queue/tasks.json`; it is local, git-ignored state and the only
source of truth across runs. Planning is proposal-only:
`scripts/queue-proposer.ps1` reads the queue without a lock and writes a
proposal; `scripts/queue-control.ps1` applies it and owns every other mutation
and checkpoint. The runner only runs lanes and reports. Per-attempt logs are
under `.local/queue/logs/`.
```

## 4. `.claude/skills/document-audit/SKILL.md:151-154` — already applied

The tree reads (verbatim):

```markdown
2. Append it with
   `.\scripts\queue-control.ps1 -AddTask .\.local\audit-queue\<id>.json`.
   `-AddTask` refuses an existing id, a non-pending status, and a branch that
   is not `feat/` or `fix/`.
```

## 4b. `.claude/skills/document-audit/SKILL.md:155-156` — already applied

The tree reads (verbatim):

```markdown
3. If the queue file does not exist, `-AddTask` creates the default skeleton
   under the queue lock; that is the only supported first create.
```
