# Queue commands

Command reference for the queue scripts. The lane model, delivery, and
locking contract are in [queue-lanes.md](./queue-lanes.md); triage, conflict
repair, and the fixture-freeze and reviewer-tree guards are in
[queue-triage.md](./queue-triage.md).

Each script has one job: `scripts/queue-runner.ps1` runs lanes and reports,
`scripts/queue-control.ps1` performs every operator queue mutation,
`scripts/queue-proposer.ps1` proposes work without writing the live queue,
and `scripts/queue-monitor.ps1` watches the lanes, repairs settled blocked
tasks through `queue-repair`, and tops up a drained lane through that proposal
path.

## Runner

`-QueueNumber 1|2` is required for a run, `-StopAfterCurrent`, and
`-GracefullyStop`; `-Status` and `-Progress` work without it.
`-Progress -QueueNumber N` filters the report to one lane. The stop sentinels
write only that lane's sentinel; they do not start a run.

`scripts/queue-runner.ps1` is the entry point; the submodule layout is in
[ai-assisted-development.md §10.3](./ai-assisted-development.md#103-source-of-truth-map).
Reload and restart behavior is in
[queue-lanes.md](./queue-lanes.md#two-worktrees-one-queue).

```powershell
# Run one lane (all runnable tasks) or a single task.
.\scripts\queue-runner.ps1 -QueueNumber 1
.\scripts\queue-runner.ps1 -QueueNumber 2 -Once

# Ask a running lane to drain after the task that is currently in flight.
.\scripts\queue-runner.ps1 -QueueNumber 1 -StopAfterCurrent
.\scripts\queue-runner.ps1 -QueueNumber 2 -GracefullyStop

# Run without triage; triage is on by default.
.\scripts\queue-runner.ps1 -QueueNumber 1 -NoTriageOnBlock

# Show unfinished tasks with their lane; -All includes finished tasks.
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Status -All
.\scripts\queue-runner.ps1 -Status -QueueNumber 2

# A blocked task is displayed as `blocked (triaging)` in yellow while
# triage/recovery is still in progress, and `blocked (operator)` in red after
# an escalation, skip, defer, or operator block. The persisted `status` in
# tasks.json remains `blocked`.

# Draw the lane dependency flow after the task list.
.\scripts\queue-runner.ps1 -Status -Diagram
.\scripts\queue-runner.ps1 -Status -Diagram -All

# Deterministic recovery self-tests (no queue file, network, gh, or claude).
.\scripts\queue-runner.ps1 -SelfTestCheckWait
.\scripts\queue-runner.ps1 -SelfTestRebalance
.\scripts\queue-runner.ps1 -SelfTestLaneWorktree
.\scripts\queue-runner.ps1 -SelfTestRepair
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
.\scripts\queue-runner.ps1 -SelfTestTriage
.\scripts\queue-runner.ps1 -SelfTestProcessReap
.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze
.\scripts\queue-runner.ps1 -SelfTestSplit
```

## Queue control

`scripts/queue-control.ps1` is the only operator mutation surface. Every
command takes the shared queue lock, re-reads the queue, and saves through the
same temp-file-plus-move path as the runner. `-QueueNumber` is required only
for `-SetLane`.

```powershell
# Retry a blocked task; a done or claimed task is refused.
.\scripts\queue-control.ps1 -Unblock 5-sqlgetcursornamew

# Block a pending or blocked task with an operator reason; triage skips it.
.\scripts\queue-control.ps1 -Block 5-sqlgetcursornamew -Reason 'waiting on a decision'
# blocked 5-sqlgetcursornamew: waiting on a decision

# Mark a pending or blocked task merged without a delivery.
.\scripts\queue-control.ps1 -Done 5-sqlgetcursornamew
# done 5-sqlgetcursornamew

# Drop a task record under the queue lock. A claimed task is refused.
.\scripts\queue-control.ps1 -Remove 5-sqlgetcursornamew
# removed 5-sqlgetcursornamew (was pending/new)

# Move one task to the other lane; prints the old and new value.
.\scripts\queue-control.ps1 -SetLane 5-sqlgetcursornamew -QueueNumber 2
# 5-sqlgetcursornamew: queue 1 (absent) -> 2

# Add one task record; creates the default queue skeleton when none exists.
.\scripts\queue-control.ps1 -AddTask .\.local\queue\new-task.json

# Locked checkpoint used by the architect; prints a one-line summary.
.\scripts\queue-control.ps1 -Checkpoint 5-sqlgetcursornamew -Event coder-start -Detail 'spawned task-coder at stage fixture_committed'
# 5-sqlgetcursornamew - claimed - stage fixture_committed - claimed_at 2026-12-06T...

# Apply an ordered proposal; -AddsOnly refuses anything but add operations.
.\scripts\queue-control.ps1 -ApplyProposal .\.local\queue\proposals\20261212-101500.json
.\scripts\queue-control.ps1 -ApplyProposal .\.local\queue\proposals\20261212-101500.json -AddsOnly

# Deterministic self-tests (no live queue, network, gh, or claude).
.\scripts\queue-control.ps1 -SelfTest
```

`-Checkpoint <id> -Event <slug> -Detail <text>` takes the queue lock and
appends a progress event. Three events also capture git state from `-RepoRoot`
(default: the worktree containing the script); the captured fields are in
[queue-lanes.md](./queue-lanes.md#checkpoint-fields). Run the checkpoint from
the task worktree so the captured HEAD is the task branch tip, not the primary
checkout's HEAD.

`-Remove <id>` takes the queue lock, refuses a `claimed` task with an error
and writes nothing, otherwise drops the record and saves through the same
temp-file-plus-move path as every other write. It is the locked alternative to
hand-editing `tasks.json`; it does not check dependents, so re-plan or re-add a
needed task rather than removing one an open task waits on.

`-Block <id> -Reason <text>` and `-Done <id>` are the other locked
alternatives to hand-editing `tasks.json`. `-Block` is valid for a `pending` or
`blocked` task (re-blocking updates the reason) and refuses an empty `-Reason`,
a `done` task, and a `claimed` task before writing anything; it sets the status
to `blocked`, records `last_error` as `operator block: <reason>`, clears the
claim, and appends a `blocked` progress event without changing `stage` or
`attempts`. `-Done` is valid for a `pending` or `blocked` task, including one
an operator blocked, and refuses a `done` or `claimed` task before writing; it
sets the status to `done`, the stage to `merged`, clears `last_error` and the
claim, sets `finished_at`, and appends a `done` progress event.

`-Status -Diagram` draws lane 1 and lane 2 as side-by-side columns on one
shared row grid, each lane in dependency order:

- Columns: a lane's first task sits at row 0, each next task one row below the
  previous one, or two rows below when it transitively depends on it.
  Placement is monotonic: a cross-lane dependent that would otherwise sit above
  its provider is pushed down to the provider's row when that row is free in
  its own lane, otherwise to the nearest free row below; one already below
  stays below. So no dependent ever sits above a dependency and a multi-row
  edge keeps a free row between its endpoints.
- Badges: every task carries a `[done]`/`[claimed]`/`[pending]` badge, or
  `[blocked (operator)]`/`[blocked (triaging)]`, with the stage and attempt
  count.
- Connectors: a same-lane `|`/`v` connector appears only between consecutive
  entries where the later task transitively depends on the earlier one;
  independent tasks are listed with no connector, so adjacency alone never
  implies a dependency. A cross-lane dependency is drawn in the gutter between
  the columns: a `+` branch on the provider row, `|` risers through the rows
  between, and a `+` corner with a `>`/`<` arrowhead beside the dependent; when
  both endpoints share one row it is a single bare `-` run with no riser. Only
  non-redundant cross-lane edges are drawn: when a dependent lists both a
  provider and another dependency that already waits on that provider, the
  implied edge is dropped and only the nearest provider on the path is linked.
  The drawing uses only ASCII `|`, `+`, `-`, `<`, and `>`. The `CROSS-LANE`
  text section survives only for an edge whose other endpoint is not rendered,
  for example a dependency that `-QueueNumber` left out of the chains.
- Scope: by default the diagram shows unfinished tasks plus the unfinished
  dependencies they transitively wait on; a finished dependency is satisfied
  and hidden. `-All` includes finished tasks and their edges, and
  `-QueueNumber N` keeps the single-column lane N chain.

## Queue proposer

`scripts/queue-proposer.ps1` is proposal-only. It reads the live queue without
taking the lock, runs one `claude -p` process that follows the queue proposer
agent brief, validates the proposal the agent prints as its final answer (inside
one ```json fenced block), and writes the proposal file itself under
`proposals/`; it prints the proposal path. The brief is
`.claude/agents/queue-proposer.md`; the script throws before starting `claude -p`
when it is missing. It may write `proposals/` but never writes `tasks.json`;
apply the proposal with `scripts/queue-control.ps1 -ApplyProposal`. When the
agent prints no fenced JSON, the run fails with an error naming the log.

```powershell
# Propose the next unlanded work; the wrapper writes one proposal file.
.\scripts\queue-proposer.ps1

# Apply it under one queue lock.
.\scripts\queue-control.ps1 -ApplyProposal (Get-ChildItem .\.local\queue\proposals\*.json |
    Sort-Object Name | Select-Object -Last 1).FullName

# Adds-only mode: propose add operations only for an idle lane.
.\scripts\queue-proposer.ps1 -AddsOnly
.\scripts\queue-control.ps1 -ApplyProposal <proposal> -AddsOnly

# Feeder mode: propose at most two adds for lane 2, then apply them.
.\scripts\queue-proposer.ps1 -Lane 2 -Count 2
.\scripts\queue-control.ps1 -ApplyProposal <proposal> -AddsOnly

# Deterministic self-tests (no claude, no live queue).
.\scripts\queue-proposer.ps1 -SelfTest
```

`-Lane 1|2` with `-Count <n>` is feeder mode: it implies `-AddsOnly`, tells the
agent to top up only that lane with at most `-Count` add operations (default
`2`), and refuses a proposal that names another lane or carries an update or a
remove. The queue monitor's refill pass runs it this way.

`-StrategyText <text>` adds an operator refill strategy to the prompt: the
wrapper trims it, caps it at 4000 characters (marking a truncated strategy),
and inserts an `Operator refill strategy` section after the feeder line. No
strategy file is read. The strategy is advisory — the lane, count, schema, and
safety rules still bind, and a blank strategy adds no section. The wrapper logs
`strategy <hash>` (the first 8 hex characters of the SHA-256 of the full
trimmed text) in its `proposal written` line, or `strategy none` when
`-StrategyText` was given but was blank.

## Backlog audit (grooming)

`scripts/backlog-audit.ps1` is the on-demand backlog audit. It runs the
deterministic scan (`tools/backlog-dashboard/backlog_scan.py`, writing
`.local/queue/backlog-scan.json`), then one `claude -p` process that invokes
the `backlog-audit` skill: the `backlog-cartographer` maps every non-terminal
tracking item and mechanical finding against the code, the
`backlog-evaluator` verifies each against the current code, design, and git
history, and the architect writes a verdict — Priority
(`high`/`medium`/`low`), Effort (`S`/`M`/`L`), a one-line rationale, evidence,
and an action or trigger — onto every non-terminal item in
`docs/tracking/items/` and adds grooming findings (`G<n>`) as items. The write
surface is `docs/tracking/items/*/*.md` and `docs/tracking/items.csv`; the
queue is add-only through `scripts/queue-control.ps1 -AddTask`. The wrapper
snapshots the write surface, runs `scripts/check-tracking.ps1 -RequireAllOpen`,
restores the snapshot on a lost prior id or broken invariant, commits only the
allowlisted paths on the audit branch, and never pushes. When the current
checkout is the primary checkout or on `main`, it runs in
`.worktrees/backlog-audit-run` on branch `feat/backlog-audit-run`. The backlog
dashboard's **Groom** button runs the scan, then this script, and shows the
status and log.

`docs/tracking/items/<YYYY-MM>/<id>.md` is the canonical store; `docs/tracking/README.md`
is the model. `docs/tracking/items.csv` is the generated view: edit the item,
then run `.\scripts\update-tracking.ps1`. Deferred views are archived under
`docs/archive/deferred/`.
`scripts/check-tracking.ps1` enforces the store and view invariants in the
gate and CI: prior ids preserved (`-BaselineRef`), valid verdicts and
Priority/Effort on every non-terminal item, generated views current, and the
queue links (`- Task:` names a live task, a task id equal to the item id is
linked implicitly, `- PR:` is not merged, a done task's `closes` array does not
list a non-terminal item of any kind). `-SkipQueue` runs only the
docs checks (CI has no local queue); `-RequireAllOpen` is wrapper-only.
The handoff gate passes `-TaskId` for the current queue task, so live-queue
and merged-PR checks cover only the items that task owns or changed. Unrelated
rows closed by another lane or PR do not fail that task's gate. CI on `main`
keeps the full docs check.

```powershell
.\scripts\backlog-audit.ps1
.\scripts\backlog-audit.ps1 -WhatIf
.\scripts\audit.ps1 -Kind backlog
.\scripts\update-tracking.ps1
.\scripts\check-tracking.ps1
.\scripts\check-tracking.ps1 -SkipQueue
.\scripts\check-tracking.ps1 -SelfTest
```

## Queue monitor

`scripts/queue-monitor.ps1` watches the managed lanes (both by default) and
does two things per pass: repair and refill.

### Repair

A task is a repair candidate when its status is `blocked` and the runner's
triage has already settled it (`Test-TaskNeedsTriage` is false): an operator
block, a triage `escalate`/`skip`/`defer`, an exhausted retry budget, or a
settled `triage-invalid`. A task the runner is still triaging is never touched.

- **Mechanical pre-repair.** Before the queue-repair decision, the monitor
  looks backward for the candidate's last guard-block event.
  - A `fixture-freeze-blocked` block is replay-induced when the guard event's
    `detail` matches `fixture freeze: fixture commit <sha> is not an ancestor of
    <tip>`. A settled block's `last_error` is the triage escalate message, so
    the monitor reads the raw guard message from the progress event detail, not
    `last_error`. The monitor maps every recorded fixture commit,
    reviewer-start tip, triage-fix, and review-fix-done SHA through
    `Get-TaskReplayCommitMap` / `Get-ReplayedCommit`: each must be an ancestor
    of the branch tip or have a unique same-subject commit in
    `origin/main..<tip>`. When the map is complete it runs
    `scripts/check-fixture-freeze.ps1 -FixtureCommit <mapped fixture> -Head
    <tip> -RepoRoot <repo>`; only when that exits 0 does it call
    `scripts/queue-control.ps1 -MarkReady <id> -Detail 'monitor: re-recorded
    replayed SHAs after replay onto origin/main'`, which re-records the SHAs on
    the task record and appends `operator-fixed` at the tip.
  - A `reviewer-tree-violation` block whose guard event `detail` starts
    `reviewer tree changed during review:` takes the mechanical path when the
    branch tip is clean (no uncommitted changes in the worktree that checks it
    out) and the recorded reviewer-start tip is an ancestor of the branch tip.
    It then calls `scripts/queue-control.ps1 -MarkReady <id> -Detail 'monitor:
    accepted clean branch after reviewer-tree violation'` with the current tip.
  - An incomplete or ambiguous SHA map, a failed freeze check, a dirty branch
    tip, or a non-ancestor recorded reviewer-start tip makes no queue mutation
    and falls through to the queue-repair path below. A mechanical success does
    not spend the repair cooldown or budget.
- **Queue-repair.** For the first eligible candidate in each lane, the monitor
  creates a scratch worktree `.worktrees/queue-repair-<id>` from the task
  branch, runs `claude -p --agent queue-repair` there, and parses its strict
  JSON verdict.
  - On `fixed` it verifies the commit is a new commit on top of the task branch
    tip, touches no forbidden path (`.claude/`, `test-data/expected/`,
    `docs/test-specs/`, `proto/`, `.github/workflows/`), and leaves the
    worktree clean, then fast-forwards the task branch (or moves the ref when
    the branch is not checked out) and calls
    `scripts/queue-control.ps1 -Unblock <id>`.
  - A dirty worktree after the commit (any tracked modification or untracked
    non-ignored file from `git status --porcelain`) is refused with
    `repair left uncommitted changes at <worktree path> (commit <short>; kept
    worktree and branch <temp branch>): <dirty paths>`, naming every dirty path
    joined with `, ` and the first eight characters of the repair commit SHA.
    - The refusal goes to `logs/queue-repair.log` and the pass line; the repair
      worktree and its temp branch are kept for inspection (the task branch
      name when the repair ran directly on it).
    - The monitor does not move the task branch: on the temp-branch path the
      task branch tip is unchanged, while on the `OnTaskBranch` path (no temp
      branch; the worktree was created directly on the task branch) the kept
      worktree holds the repair commit on the task branch.
    - The queue is untouched, `-Unblock` is not called, and the repair attempt
      still counts against the budget.
  - On `escalate`, `skip`, an invalid verdict, a timeout, or a failed
    verification the task stays blocked, the worktree and temp branch are
    removed, and the monitor backs off.

### Refill

Unless `-NoRefill` is passed, the pass tops up a lane whose runnable pending
depth has drained. A lane's depth is the number of its `pending` tasks that
`Test-TaskRunnable` accepts, so claimed, blocked, done, and dependency-blocked
records do not count. When a lane's depth is at or below `-Threshold` (default
`2`), the monitor runs `scripts/queue-proposer.ps1 -Lane <n> -Count <count>`
and applies the result with
`scripts/queue-control.ps1 -ApplyProposal <proposal> -AddsOnly` under the queue
lock. It detects and applies; it never plans. The cooldown and zero-gain
backoff state lives in the monitor process, so a watch-mode monitor does not
rerun the proposer every pass.

- **Refill strategy.** An operator can steer what the refill adds with
  `-RefillStrategy <text>`, a prompt string passed to the proposer. The monitor
  resolves it once at startup and passes it to `queue-proposer.ps1` as
  `-StrategyText` on every top-up. The strategy is advisory text in the
  proposer prompt; the lane, count, adds-only, schema, and safety rules still
  bind, and a blank strategy changes nothing. When a top-up is attempted (or a
  dry run would attempt one), the pass line names the strategy hash
  (`strategy <hash>`, the first 8 hex characters of the SHA-256 of the full
  trimmed text) so the log shows which strategy was applied; a lane above the
  threshold does not name it.

```powershell
# One pass over both lanes.
.\scripts\queue-monitor.ps1 -Once

# Watch one lane and log the decisions, writing nothing.
.\scripts\queue-monitor.ps1 -Lane 2 -Once -DryRun

# Defaults: 600-second pass, repair cooldown 30 minutes, 2 repair attempts per
# block fingerprint, 60-minute repair timeout, refill threshold 2, count 2.
.\scripts\queue-monitor.ps1

# Repair only, or refill only.
.\scripts\queue-monitor.ps1 -Once -NoRefill
.\scripts\queue-monitor.ps1 -Once -NoRepair

# Deterministic self-tests against fixture queues in a temp directory.
.\scripts\queue-monitor.ps1 -SelfTest
```

- `-Lane 1|2` restricts a pass to one lane; the default checks both.
- `-RepairCooldownMinutes <n>` (default `30`) is the minimum wait between repair
  attempts for the same task and block fingerprint. `-RepairMaxAttempts <n>`
  (default `2`) bounds attempts per fingerprint in one monitor process; a
  changed fingerprint (status, `last_error`, or progress count) resets the
  count. `-RepairTimeoutMinutes <n>` (default `60`) bounds one repair child.
- `-NoRepair` skips the repair half; `-NoRefill` skips the refill half.
- `-Threshold <n>` (default `2`) is the refill depth at or below which a lane
  is topped up. `-Count <n>` (default `2`) bounds the adds requested per
  top-up, so a drained lane is topped up rather than re-planned.
- `-CooldownMinutes <n>` (default `15`) is the base refill cooldown. After a
  top-up the monitor re-reads the lane's depth: a runnable gain resets the wait
  to the base, while a top-up that adds no runnable work (its adds are all
  dependency-blocked) doubles it for each consecutive zero-gain top-up
  (`15 -> 30 -> 60 -> 120 -> 240`), so a lane that cannot climb out of the
  threshold stops rerunning the proposer every base cooldown. The cooldown
  starts when a top-up is attempted, including a failed one, so a persistent
  failure is not retried every pass; a depth change since the last attempt also
  resets the wait to the base, and the other lane is unaffected.
  `-MaxCooldownMinutes <n>` (default `240`) caps the doubled zero-gain
  cooldown; a cap below the base never shrinks the wait.
- `-IntervalSeconds <n>` (default `600`) is the delay between passes in watch
  mode; `-Once` runs exactly one pass and exits.
- `-DryRun` logs each lane's repair decision and the refill decision without
  creating a worktree, spawning `claude -p`, or writing the queue.

### Locking and logging

- Each pass appends one timestamped line to `logs/queue-monitor.log` beside the
  queue and prints it. The line names every managed lane's repair decision and
  refill depth and action; a top-up that adds no runnable work is logged as
  `no runnable gain` with the depth after the apply and the resulting backoff,
  and a pass with nothing to do still logs its depths. A mechanical pre-repair
  success appears in the lane's repair slot as `mechanical: marked ready <id>`
  (the output of `queue-control.ps1 -MarkReady`), a candidate skipped because
  another live monitor holds its repair lock appears as `skipped <id> (repair
  lock held by pid <pid>)`, and a dirty refusal appears as the full refusal
  text above (worktree path, short commit, kept branch, and dirty paths).
  The printed line is the one appended to the log. Repair child output and
  dirty refusals go to `logs/queue-repair.log`.
- The stop sentinel lives beside the queue. `monitor.stop` stops every monitor
  instance, and `monitor<N>.stop` stops only the one watching lane `<N>`. The
  monitor checks the sentinel before each pass, logs `stop sentinel detected;
  exiting`, removes it, and exits; a pass already in progress finishes first,
  so a stop request never interrupts an in-flight repair, proposer, or apply.
- The monitor never writes `tasks.json` itself: every mutation goes through
  `scripts/queue-control.ps1` under its lock. It reads the queue without the
  lock and re-reads it before unblocking to confirm the task is still blocked
  with the same fingerprint.
- Repair is serialized per task across processes by a lock file beside the
  queue: `<QueuePath>.repair-<safe-id>.lock`, holding JSON
  `{ pid, token, started_at }`.
  - The monitor acquires it before the mechanical pre-repair path and before
    the queue-repair decision/attempt, re-reads the queue to confirm the
    candidate is still blocked, settled, and has the same fingerprint, and
    holds it across worktree creation, the `queue-repair` agent run, the task
    branch update, and the `queue-control.ps1 -MarkReady` or `-Unblock` call.
    It is released in `finally` on success, failure, skip, and dry-run paths,
    so no lock file remains.
  - A second monitor that cannot acquire a lock whose owner pid is alive skips
    the candidate and logs `lane <n>: repair skipped <id> (repair lock held by
    pid <pid>)` without attempting a repair or changing the owner's lock file.
  - A lock whose owner pid is dead, or whose `started_at` is older than the
    repair timeout plus five minutes (a reused pid), is stale: reclaiming takes
    the lock exclusively, verifies the stale pid/started_at under that handle,
    deletes only the verified lock, and retries acquisition, so two monitors
    cannot reclaim each other's fresh lock. An unreadable or empty lock is
    treated as held until it ages past that threshold.
- The repair child runs with the same disallowed tools as the runner's triage
  child: it cannot push, mutate a PR, rewrite a branch, change worktrees, or
  call `queue-control`/`queue-runner`. The monitor copies
  `.claude/agents/queue-repair.md` into the scratch worktree for the child only
  when the worktree does not already have it, and removes only its own copy
  afterwards; a brief tracked by the task branch is never overwritten or
  deleted.
- Refill never updates, removes, or re-lanes an existing record. `-AddsOnly`
  refuses every operation that is not an add; a proposal carrying any other
  operation is refused whole and the queue is unchanged. It never plans and
  never edits a spec, baseline, shadow file, or `.claude/`. The proposer
  wrapper writes the proposal from the JSON the agent prints; the monitor only
  decides when to ask and then applies it. A failed proposer or apply is logged
  in that pass's line, recorded against that lane's cooldown, and retried on a
  later pass only after the cooldown. The proposer path uses the proposer brief
  `.claude/agents/queue-proposer.md` and fails before starting `claude -p` when
  the brief is missing.

## Proposals

The agent prints the proposal JSON as its final answer (one ```json fenced
block) and the wrapper writes it to one JSON file under
`.local/queue/proposals/`:

```json
{"version":1,"created_at":"2026-12-12T10:15:00Z","mode":"full",
 "operations":[
   {"op":"add","task":{}},
   {"op":"update","id":"5-sqlgetcursornamew","fields":{"queue":2}},
   {"op":"remove","id":"7-stale-task"}
 ]}
```

`add` carries one pending task record whose `id` is the tracking item id,
`update` carries an id and planning fields, and `remove` carries an id. Full
reconciliation and a lane top-up share
the same shape: `mode` is `full` for add, update, and remove, or `adds` for the
monitor's add-only refill. `-AddsOnly` on `-ApplyProposal` refuses every
non-`add` operation.

`-ApplyProposal` validates the whole proposal before writing anything. `add`
skips an id that is already live or repeated earlier in the proposal;
`update` and `remove` refuse an unknown id; `remove` refuses a claimed task.
`update` accepts only `title`, `goal`, `phase`, `reference_url`, `spec`,
`branch`, `depends_on`, `queue`, `touches`, `closes`, and `notes`; it always preserves
`status`, `stage`, `pr`, `attempts`, the claimed fields, `progress`, and
`finished_at`, and it keeps `branch` and `queue` when the live task is not
`pending`. The proposal is applied in order under one queue lock and saved
once.

The proposer never touches the live queue, so it can run while lanes are
active. Apply the proposal with queue-control, which takes the lock.

## Grouped tasks and `closes`

A queue task's id is its tracking item id; do not invent a synthetic task id.
When grooming, group related tracking items into one parent item and submit
only the parent task. The parent carries an optional `closes` array of tracking
item ids of any kind (for example `["ARC034-proto-types-public-fields", "FFI012-param-nul-scan-buffer-length"]`). The parent item and its
`closes` children stay open in the tracking store until the task completes. The
architect brief includes the full text of every listed
`docs/tracking/items/<YYYY-MM>/<id>.md` item and requires the architect to hand
each sub-item to `task-tester`, `task-coder`, and `task-reviewer`; the tester
writes a spec/test case per sub-item and the reviewer verifies every sub-item
against the diff, tests, and closure.

Closing the parent closes every sub-item: the PR sets each item's `state` to
`resolved` or `wontfix`, updates `status_text`, adds a `- Resolved` bullet, and
regenerates the views with `.\scripts\update-tracking.ps1`. The parent item
(the task id) is closed the same way. The runner records the `- PR:` link in
the closed items after it opens the PR. `scripts/check-tracking.ps1` makes a done
task whose `closes` entry is still non-terminal an error, and a `closes` entry
that is not a tracking item id an error. If a sub-item is explicitly excluded
during implementation, remove it from the parent before `reviewed` with
`.\scripts\queue-control.ps1 -ExcludeSubItem <task-id> -DefId <item-id> [-Detail '<reason>']`
(the parameter also accepts `-ItemId`); that records a `sub-item-excluded`
progress event and leaves the item open for a later task.

The backlog dashboard hides `closes` children under the parent row by default,
lists them under the parent's **Covered items** detail, and uses the highest
priority among the parent and its children. **Show covered items** lists them
as rows.

## Script self-tests

The CI jobs `queue_runner_selftest` (name `Queue runner self-tests`) and
`scripts_selftest` (name `Script self-tests`, kept as a required check) run
in parallel on `windows-latest` with PowerShell 7 when the `changes` job
reports `scripts=true`: a pull request or push that touches `scripts/*`, and
the weekly schedule. Both invoke the shared runner
`scripts/run-script-selftests.ps1`, which is the single source of truth for
the command list and queue-runner switches. Its `-Plan` mode exposes the plan
JSON. `queue_runner_selftest` runs `scripts/run-script-selftests.ps1
-QueueRunnerOnly`, which discovers every `-SelfTest*` switch declared in
`scripts/queue-runner.ps1`'s param block (including `-SelfTestSplit`), requires
all ten switches, and runs each in its own `pwsh -NoProfile -NonInteractive
-File` process. `scripts_selftest` installs PSScriptAnalyzer when absent and
runs `scripts/run-script-selftests.ps1 -ScriptsOnly`, which runs 31 commands:
29 PowerShell commands (28 script self-tests plus the runner's own `-SelfTest`)
and the two python self-tests, plus PSScriptAnalyzer as a concurrent job in the
same wave.

The runner defaults to `-Throttle 3` (`-Sequential` forces 1), bounds each job
with a timeout and kills its process tree, writes per-job logs under
`.local/script-selftest-logs/<stamp>-<PID>-<guid>`, runs every job even after a failure,
reports every failure, and exits non-zero if any job failed. PSScriptAnalyzer
runs as a separate process with `Invoke-ScriptAnalyzer -Path scripts -Recurse
-Severity Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1`; the
local gate skips it with a message when the module is absent. The settings
file sets `Severity = @('Error','Warning')` and lists each excluded rule with
a reason comment. The analyzer job must return no findings.

`scripts_selftest` is a required check on `main`. The local gate calls the
same runner (plan derived from the runner's `-Plan` JSON, so the gate plan and
runner command list cannot drift) and honours `-Sequential` by forcing
throttle 1. Run `.\scripts\run-script-selftests.ps1` directly for the full
local wave; the commands are listed in `docs/developer/ai-assisted-development.md` §10.2.
