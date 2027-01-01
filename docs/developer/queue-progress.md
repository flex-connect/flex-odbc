# Queue progress events

`scripts/queue-runner.ps1` starts each task as a fresh `claude -p` process and
can only read that process's stdout when it exits, so a task that runs for an
hour shows nothing until it finishes. Progress is therefore published through
the task record: the architect appends an event after each step, and the
runner's 10-second poll prints every new event with a timestamp.

Decision ids D1–D21 are in `docs/adr/0045-development-decisions.md`.

## Contract

A task record may carry an optional `progress` array. A record without the
field, or with `null`, is valid; the runner treats it as empty and creates the
array on the next claim. The queue's `version` does not change.

Every entry is one object:

```json
{
  "at": "2026-12-06T05:18:27.5814899Z",
  "event": "coder-start",
  "detail": "spawned task-coder at stage fixture_committed"
}
```

- `at` is UTC ISO-8601 (`Get-Date -AsUTC -Format o`). The runner stamps the
  printed line with local time in `HH:mm:ss`.
- `event` is one of the slugs below.
- `detail` is one human-readable line without newlines.

## Log format

The lane console and the attempt log use a log4j-style line. The timestamp is
time-only; the actor column is padded, and the status follows immediately, so
there is no gap before the message:

```text
14:02:32 runner   : task - ====== begin task 0-perf-core attempt 1 (full, stage fixture) ======
14:02:32 architect: start - task 0-perf-core in .worktrees/lane1, branch feat/perf-core
14:02:50 tester   : start - start writing test fixtures
14:05:00 tester   : done - test fixtures committed
14:06:00 coder    : start - start coding
14:10:00 coder    : done - implementation committed
14:18:00 reviewer : start - start reviewing
14:19:00 reviewer : done - review provided: 2 finding(s)
14:19:30 coder    : fix - start fixing finding 1
14:24:00 coder    : done - fix committed; gate pass
14:25:00 architect: pr - PR #559 submitted
14:40:00 architect: merged - PR #559 merged
14:40:01 runner   : summary - setup 00:02 | fixture 00:03 | coder 00:08 | review 00:09 | delivery 00:15 | coder-events 7/7
14:40:01 runner   : total - total elapsed 00:37:29
14:40:01 runner   : task - ====== end task 0-perf-core attempt 1 (done, PR #559, 00:37:29) ======
```

The status is an action or state (`start`, `done`, `step`, `gate`, `fix`,
`pr`, `merged`, `claim`, `checks`, `blocked`, `summary`, `total`, `task`, ...),
not a duplicate of the message. The task record keeps the event slugs in the
table below; the runner maps them to the actor and status. A `claimed` event at
a delivery stage logs `runner: start`. Lane-level messages use `runner: lane`.

Every attempt is bracketed by two wide `======` boundary lines naming the task
id, the attempt number, and either the mode and stage (begin) or the outcome,
PR, and elapsed time (end). The begin line is printed right after the attempt
is claimed, so a delivery-only attempt resumed at `reviewed` or `pr_open` still
opens with a visible task line; the end line follows `runner: total` and is the
last line of the attempt.

The runner also records model usage. Every `claude -p` invocation runs with
`--output-format json`; the runner unwraps the agent's `result` text for the
log and the tails, and writes one `usage` line per invocation, one
`usage-model` line per model in the CLI `modelUsage` object, one `usage-meta`
line with `num_turns` and `duration_ms`, and one `usage-total` line per
attempt:

```
14:05:12 runner   : usage - usage-model architect model=deepseek-standard in=4120 cache_read=182000 cache_write=900 out=640 thinking=210 cli_cost_usd=0.041000
14:05:12 runner   : usage - usage-meta architect turns=12 duration_ms=84000
14:05:12 runner   : usage - usage architect: in=4120 cache_read=182000 cache_write=900 out=640 thinking=210 cli_cost_usd=0.041000
14:21:40 runner   : usage - usage pr-followup: in=900 cache_read=41000 cache_write=0 out=180 thinking=0 cli_cost_usd=0.009000
14:37:30 runner   : usage-total - usage total: calls=2 in=5020 cache_read=223000 cache_write=900 out=820 thinking=210 cli_cost_usd=0.050000
```

Token counts (`in`, `cache_read`, `cache_write`, `out`, `thinking`) are the
provider's counts. `cli_cost_usd` is the CLI's own estimate and can differ from
the provider invoice when a preset carries a custom price, so compare token
counts against the billing dashboard rather than trusting the estimate alone.
Usage lines are diagnostic and never affect routing, the gate, or delivery.

Summarize them per task and lane with:

```powershell
.\scripts\queue-usage.ps1 -Days 30
```

`-Lane 1|2` filters to one lane, `-Task <id>` to one task (an exact id or a
unique prefix), and `-Json` emits the per-task rows for further analysis. The
table output prints one table per task, one per lane, a total, and, when the
logs contain them, per-label and per-model tables. `-Json` keeps the
historical per-task row shape. The script only reads the logs, so it adds no
work to a lane. An attempt killed before it wrote its `usage-total` line is
summed from its `usage` lines instead; a log that has only `usage-model`
lines still contributes a model row, and its call count comes from the
`usage-meta` lines when present. An attempt from a runner that predates
the capture contributes no row.

| Event | Written by | When |
|---|---|---|
| `claimed` | runner | the runnable task is claimed for an attempt |
| `rebalanced` | runner | an idle lane moved the task from the other lane and claimed it |
| `tester-start` | architect | right after spawning `task-tester` |
| `fixture-committed` | architect | after the tester's fixture is reviewed and committed; may be recorded again after a coder-raised spec/test revision |
| `coder-start` | architect | right after spawning `task-coder` |
| `sdk-implemented` | task-coder | host FFI, proto/dispatch, and replay wiring are done |
| `mock-implemented` | task-coder | the mock handler and its failure modes are done |
| `sample-rust` | task-coder | the Rust sample dispatcher is updated |
| `sample-csharp` | task-coder | the C# sample dispatcher is updated |
| `sample-java` | task-coder | the Java sample dispatcher is updated |
| `gate-start` | task-coder | right before the D3 gate (`.\scripts\gate.ps1`) |
| `gate-done` | task-coder | the D3 gate is green |
| `implemented` | architect | the implementation commit is ready for review; `-Checkpoint -Stage implemented` records it and the runner may open the PR early |
| `reviewer-start` | architect | right after spawning `task-reviewer` |
| `reviewer-done` | architect | when `task-reviewer` returns; `detail` is `review provided: clean` or `review provided: <n> finding(s)` |
| `review-fix-start` | architect | right after respawning a coder or reviewer to resolve findings; `detail` names the fixer (`task-coder` or `architect`) |
| `review-fix-done` | architect | after the fix commit and gate; `detail` names the fixer and the gate result; the event carries `commit` (HEAD) |
| `reviewed` | architect | review findings are resolved or deferred and the gate is green; `-Checkpoint -Stage reviewed` records it and delivery may start |
| `pr-submitted` | runner | the PR number is known (created or already open) |
| `pr-followup` | runner | the architect's PR follow-up verdict after submission; `detail` is `PR #<n> architect follow-up: <action>[ - <reason>]`. A missing verdict records the fallback to the mechanical wait |
| `pr-conflict` | runner | the PR conflicts with `origin/main`; `detail` names the paths |
| `pr-conflict-unverified` | runner | mergeability reported a conflict but a refreshed local `git merge-tree` found no paths; `detail` is `PR #<n> mergeability reported a conflict but no local paths were found`. The runner waits one poll interval and re-samples without spending a repair attempt |
| `pr-repair` | runner | the bounded architect-led `task-coder` delivery-repair pass succeeded, failed, or was exhausted; when the task had a known deterministic failure and a CI excerpt, the success detail says it pushed a replay plus the known failure fix |
| `checks-passed` | runner | every PR check completed successfully |
| `checks-failed` | runner | a check completed with a failure, or checks were still pending at the hard cap; `detail` names them. Also carries `fingerprint`, `tip`, `kind` (`deterministic`, `check-wait`, `stale-base`, `unknown`), and `scheme` (`distinct-v1`) |
| `codeql-dismissed` | runner | delivery dismissed a test-only `rust/cleartext-logging` or `rust/hard-coded-cryptographic-value` code-scanning alert under the standing 2026-12-12 approval; `detail` is `alert #<number> <rule> <path>:<line>` |
| `branch-updated` | runner | a required check context never reported (a branch cut before a CI job rename); `detail` names it and the runner updates the PR branch |
| `tip-replayed` | runner | the delivery push was rejected because the reviewed tip was behind or rewritten after the early PR push; `detail` says whether it was fast-forwarded, replayed onto `origin/main`, or left to conflict repair |
| `codeowners-merge-refused` | runner | delivery refused to auto-merge a PR that touches a CODEOWNERS path, or could not read CODEOWNERS or the changed-file list; `detail` is the refusal reason (`CODEOWNERS path touched: <paths>`, `CODEOWNERS could not be read or has no patterns; refusing to auto-merge`, or `the changed-file list is empty or could not be read; refusing to auto-merge`); the task is blocked with `operator block: <reason>` and the claim is cleared |
| `triage` | runner | a triage verdict or retry-budget outcome; `detail` starts with `triage <action>` (or `triage retry budget exhausted`). Also records the operator-settlement refusal `triage escalate: operator-fixed commit <sha> is an ancestor of tip <sha>; re-run -MarkReady <id> with the current tip` instead of spawning a child |
| `triage-fix` | runner | triage returned a verified `fix` verdict; `detail` is `triage fix <sha>: <reason> (gate: <result>)`; the event also carries `commit`, `gate`, `paths`, and `diagnosis` |
| `triage-fix-abandoned` | runner | a `fix` verdict was dropped because the task stopped needing triage: the task state changed while the runner gate ran (`detail` names the commit left on the branch), or the child finished after the task left `blocked` (`detail` is `task is <status>; fix dropped (commit <sha>)`) |
| `triage-abandoned` | runner | a non-`fix` verdict was dropped because the child finished after the task left `blocked`; `detail` is `task is <status>; <action> verdict dropped` |
| `triage-invalid` | runner | a triage child timed out or returned no parseable verdict; `detail` starts with `triage invalid:`, the status is unchanged, and the task stays eligible for triage; credential-shaped text is scrubbed |
| `delivery-blocked-identical` | runner | before claiming, two trailing `checks-failed` events had the same deterministic fingerprint on the unchanged branch tip; the task is blocked and no attempt is spent |
| `fixture-freeze-blocked` | runner | the delivery guard found a frozen-path change after the recorded fixture commit without a `Fixture-Revision:` trailer; `detail` is the guard message (`fixture freeze: ...`); the task is blocked and the claim is cleared |
| `reviewer-tree-violation` | runner | the delivery guard found the branch tip or working tree changed after the recorded `reviewer-start` snapshot; `detail` is the guard message (`reviewer tree changed during review: ...`); the task is blocked and the claim is cleared |
| `architect-repair` | runner | a triage `repair` verdict routed a delivery-stage block back to the architect; `detail` is `architect repair <n>/3: <reason>`; the event may carry `fingerprint`, `tip`, `kind`, `diagnosis`, and `substantive` |
| `repair-no-fix` | runner | a repair run exited without reaching `reviewed`/`done` (no change committed); the runner blocks the task once with an operator marker instead of retrying the same brief |
| `operator-fixed` | queue-control | `-MarkReady` recorded that an operator (or the queue monitor's mechanical pre-repair path) fixed the branch outside the queue; `detail` is the operator note (`monitor: re-recorded replayed SHAs after replay onto origin/main` for a replay-induced fixture-freeze block, `monitor: accepted clean branch after reviewer-tree violation` for a clean reviewer-tree block) and the event carries `commit` (the branch tip). The task returns to `pending` at stage `reviewed` so the runner delivers |
| `sub-item-excluded` | queue-control | `-ExcludeSubItem` removed a sub-item from a grouped task's `closes`; `detail` is `excluded <item-id>: <reason>` or `excluded <item-id>`. The task stays at its stage and the item stays open for a later task |
| `architect-blocked` | architect | the architect needs a human decision; `detail` is the one-line question. The runner turns a trailing event into an operator block (`operator block: architect needs human input: ...`) |
| `tooling-fix-queued` | runner | a triage `tooling` verdict queued a `fix/` hotfix task; `detail` names the fix task id and the original task stays blocked |
| `tooling-fix-merged` | runner | a tooling hotfix merged and its original task was reset to `pending`; `detail` names the fix PR and original task id |
| `blocked` | queue-control and runner | `-Block` records an operator block; `detail` is `operator: <reason>`. The runner writes it with the same `operator: <reason>` detail when it blocks a task before claiming it (a sensitive `.claude/` deliverable) and when it converts a trailing `architect-blocked` (`operator: architect needs human input: <question>`). An attempts-exhausted block (`Block-Exhausted`, a stale-claim reclaim, `Set-TaskFailure`, or the delivery failure path) sets `status` and `last_error` and writes no progress event |
| `done` | queue-control | `-Done` marks a task merged; `detail` is `marked done by operator` |
| `merged` | runner | the squash merge succeeded |

The runner still recognizes one legacy slug that no current writer emits:
`Get-IdenticalDeliveryBlock` treats `runner-reloaded` as a boundary before
which `checks-failed` entries are ignored. It remains for older task records;
the table lists only slugs with a current writer.

The architect appends an entry after every stage transition and subagent
spawn through `scripts/queue-control.ps1 -Checkpoint`. It updates only this
task's record and never reorders or drops another task's entries. The queue is
shared by two lane runners, so every write takes the queue lock; see
`docs/developer/queue-lanes.md`.

The queue monitor's mechanical pre-repair path (a replay-induced
`fixture-freeze-blocked` block whose recorded SHAs map onto the tip, or a
clean `reviewer-tree-violation` block) records its outcome in the monitor pass
line and `logs/queue-monitor.log` as `mechanical: marked ready <id>`. It calls
`scripts/queue-control.ps1 -MarkReady`, which appends the `operator-fixed`
event with the monitor detail and returns the task to `pending` at stage
`reviewed`; a refused mechanical attempt makes no queue change and falls
through to queue-repair with the cooldown and budget unchanged.

A per-task repair lock beside the queue
(`<QueuePath>.repair-<safe-id>.lock`, JSON `{ pid, token, started_at }`) keeps
two monitor processes from repairing the same task: the monitor acquires it
before the mechanical pre-repair path and before the queue-repair decision or
attempt, holds it across worktree creation, the `queue-repair` agent run, the
branch update, and the `-MarkReady`/`-Unblock` call, and releases it in
`finally` on success, failure, skip, and dry-run paths. A second monitor that
finds a live owner skips the candidate and logs
`lane <n>: repair skipped <id> (repair lock held by pid <pid>)` in the pass
line and `logs/queue-monitor.log`; a lock whose owner pid is dead, or whose
`started_at` is older than the repair timeout plus five minutes (a reused pid),
is stale and is reclaimed under an exclusive open that verifies the stale
pid/started_at before deleting it, so it never blocks repair forever. An
unreadable or empty lock is treated as held until it ages past that threshold.

A queue-repair run whose worktree is still dirty after the repair commit (a
tracked modification or an untracked non-ignored file from
`git status --porcelain`) is refused with
`repair left uncommitted changes at <worktree path> (commit <short>; kept
worktree and branch <temp branch>): <dirty paths>`, naming the worktree path,
the first eight characters of the repair commit SHA, the kept branch (the task
branch when the repair ran on it), and every dirty path joined with `, `. The
refusal is the pass line's repair text (`<timestamp> lane <n>: repair <text>`)
and is written to `logs/queue-repair.log`. The monitor keeps the repair
worktree and temp branch for inspection and does not move the task branch: on
the temp-branch path the task branch tip is unchanged, while on the
`OnTaskBranch` path (the worktree was created directly on the task branch) the
kept worktree holds the repair commit on the task branch. The queue is
untouched, `-Unblock` is not called, and the repair attempt is still spent. The
monitor copies `.claude/agents/queue-repair.md` into the scratch worktree only
when the worktree lacks it and removes only its own untracked copy, so a brief
tracked by the task branch is never deleted.

## Coder sub-stage events

task-coder writes the seven sub-stage events through the same locked command as
each sub-stage completes (pass `-QueuePath` with the absolute shared queue path
when the coder runs in a lane worktree):

```powershell
.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event <slug> `
    -Detail '<one-line text>' -QueuePath '<absolute queue path>'
```

The order is `coder-start` -> `sdk-implemented` -> `mock-implemented` ->
`sample-rust` -> `sample-csharp` -> `sample-java` -> `gate-start` ->
`gate-done`. Each slug marks completion of that sub-stage, so the interval from
the previous event is that sub-stage's duration. Every checkpoint refreshes
`claimed_at`, so frequent events also keep the stage watchdog alive.

- A host-local function skips the three sample events; it has no sample
  dispatcher change.
- A wide form normally reuses the ANSI implementation, mock, and dispatchers, so
  it skips `mock-implemented` and the three sample events. It still writes
  `sdk-implemented` for the wide flag and its tests.
- A sub-stage that does not apply writes nothing. Missing events are valid;
  the report treats the interval as unavailable rather than zero.

## Architect checkpoint

```powershell
.\scripts\queue-control.ps1 -Checkpoint <task-id> -Event coder-start `
    -Detail 'spawned task-coder at stage fixture_committed' `
    -Stage fixture_committed -QueuePath '<absolute queue path>'
```

`-Checkpoint` takes `tasks.json.lock`, re-reads the shared queue, appends one
`progress` entry when `-Event` is given, refreshes `claimed_at`, sets `stage`
when given, sets `notes` when `-Notes` is given, and saves with the same
temp-file-plus-move as `Save-Queue`. `-Notes` is how the architect records the
gate result in the task record without hand-editing the queue. `-QueuePath`
selects the queue when it is not the default. It prints one line
(`id - status - stage - claimed_at`) and exits; no `-QueueNumber` is needed.
Do not hand-edit `tasks.json`.

On a triage `repair` route the runner claims the task at stage `implemented` and
runs the delivery-repair brief instead of the fixture flow. That architect
merge-forwards `origin/main`, spawns one `task-coder` for the minimal
compile/test fix, runs the full D3 gate once, commits, and checkpoints
`reviewed` with `-Notes` recording the repair and the gate result. It does not
push, open a PR, or merge; the runner delivers after `reviewed`.

## Operator block and done

```powershell
.\scripts\queue-control.ps1 -Block <task-id> -Reason '<one line>'
.\scripts\queue-control.ps1 -Done <task-id>
```

Both take the queue lock, re-read the queue, update only that task, and save;
neither needs `-QueueNumber`. No new task-record field is added.

`-Block` is valid for a `pending` or `blocked` task, so re-blocking updates the
reason. It refuses an empty `-Reason`, a `done` task, and a `claimed` task
before writing anything. It sets `status` to `blocked`, records `last_error` as
`operator block: <reason>`, clears the claim, appends a `blocked` progress
event, and leaves `stage` and `attempts` unchanged. The `operator block:`
prefix makes the block visible to the triage guard, which skips an
operator-blocked task; only `scripts/queue-control.ps1 -Unblock <id>` returns
it to the queue (it also resets attempts and clears `last_error`), and `-Done`
can finish it instead.

`-Done` is valid for a `pending` or `blocked` task, including one an operator
blocked, and refuses a `done` or `claimed` task before writing. It sets
`status` to `done`, `stage` to `merged`, clears `last_error` and the claim,
sets `finished_at`, and appends a `done` progress event.

## Runner behavior

- On claim, the runner appends `claimed` (creating the array if it is absent).
- While `claude -p` runs, `Invoke-Claude` re-reads the queue every 10 seconds
  for the stage watchdog. It also prints each `progress` entry beyond the
  count it saw at start as a `Format-LogLine` log4j line,
  `<time> <actor>: <stage> - <message>`, and appends the line to the attempt
  log. A missing or empty array prints nothing.
- Delivery appends and prints `pr-submitted`, `pr-conflict` or `pr-repair` when
  a conflicting PR is detected or repaired, `checks-passed` or `checks-failed`
  (with the failing or pending check names), `branch-updated` when a required
  check context never reported, `tip-replayed` when the delivery push was not a
  fast-forward, and `merged`. Early PR submission runs the conflict probe as
  soon as the PR is recorded: a conflict stops the architect child, runs the
  same bounded repair cycle (recording `pr-conflict`/`pr-repair`), and restarts
  the architect at stage implemented on the repaired branch when the repair
  succeeds, the local re-probe confirms no conflict, or the repair cycle reports
  the `conflict-unverified` sentinel; it returns a failed result with the reason
  only for a confirmed conflict whose repair failed with any other reason. The
  check-wait conflict path remains the backstop. A repair replays
  from the recorded remote branch tip, never the local tip, so a commit that
  exists only on the remote branch survives the leased force-push; the replay
  must still contain every subject recorded from that remote tip. A triage
  `tooling` verdict appends `tooling-fix-queued` to the blocked task; when the
  queued hotfix merges, delivery records `tooling-fix-merged` on the original
  task and resets it to `pending`.
- Triage is on by default (`-NoTriageOnBlock` opts out). Each read-only verdict
  appends a `triage` event (`triage-invalid` when the child times out or
  returns no parseable verdict); the stdout and detail are also appended to
  that task's attempt log (`.local/queue/logs/<task>-attempt*.log`), or to
  `<task>-triage.log` in the same directory when no attempt log exists. See
  `docs/developer/queue-lanes.md`.
- When an attempt ends, the runner prints exactly one summary line after the
  final outcome — after delivery when the architect reached `reviewed` or
  `pr_open`, otherwise after the done, blocked, timeout, exit, or stop line:
  the attempt's wall-clock runtime and the same
  `setup/fixture/coder/review/delivery` totals and `coder-events` count that
  `-Progress` prints. The runtime starts at the attempt's start time, or at the
  last `claimed` progress event when the runner resumed without one; it prints
  `-` only when no claim is recorded. Both use one shared interval helper, so
  the live line and the report cannot drift.
- `-Status` prints status, stage, lane, attempts, PR, and `last_error`; it
  does not print history. `-Status -Diagram` appends the lane dependency flow.

## Idle watching

A lane runner that finds nothing runnable does not exit. It sleeps 10 seconds,
re-reads the shared queue, and claims the next
task that becomes runnable — a dependency reaching `done`, a `-SetLane` move
into the lane, an `-Unblock`, or a task `scripts/queue-control.ps1` adds. It logs only its own lane's counts, not the whole queue, and only
when one of them changes:

```text
10:04:12 runner   : lane - lane 1 idle: 12 done, 1 blocked, 3 pending, 0 running (check depends_on or attempts); checking every 10 seconds
10:05:42 runner   : lane - lane 1 idle: 12 done, 1 blocked, 3 pending, 1 running (check depends_on or attempts)
```

The line always contains `(check depends_on or attempts)`. The signature is
`done/blocked/pending/running`; a change prints a new line and an unchanged
poll prints nothing. While the lane has nothing running, the line then appends
`; checking every <n> seconds` so the poll interval is visible; while a task
is running there is nothing to poll for and that suffix is omitted. Stop a lane
with `-StopAfterCurrent`, `-GracefullyStop`, the lane sentinel, Ctrl+C, or
TaskStop. `-Once` prints the idle line once, without the trailing
`checking every 10 seconds`, and exits.

## Timing report

`-Progress` prints an offline timing report from the local queue and local git
history. It does not use the network or `gh`:

```powershell
.\scripts\queue-runner.ps1 -Progress
.\scripts\queue-runner.ps1 -Progress -QueueNumber 1
.\scripts\queue-runner.ps1 -Progress -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'
```

For each task it prints status/stage, the PR, `samples=yes|no|unknown`, every
interval between consecutive progress events, and a summary. `samples` comes
from the task's merged commit: the PR number in `task.pr` is matched against
the `(#NNN)` suffix of a local commit subject, and the commit's changed paths
are checked for `samples/`. A task that is not merged yet, or whose merge commit
is not in local history, prints `unknown`.

```text
sample-full  done/merged  pr https://github.com/flex-connect/flex-odbc/pull/149  samples=yes
  12-06 10:00:00Z  claimed
  +02:00  tester-start       spawning task-tester
  +10:00  coder-start        fixture frozen; spawning task-coder
  +10:00  sdk-implemented    host FFI, proto/dispatch, replay wiring
  ...
  summary: setup 02:00 | fixture 10:00 | coder 36:00 | review 15:00 | delivery 17:00 | coder-events 7/7
```

The summary groups `setup` (claim to tester start), `fixture` (tester start to
coder start), `coder` (coder start to `gate-done`, or to reviewer start when
`gate-done` is absent; for older records the coder start falls back to
`fixture-committed` or `coder-implemented` and the coder end to
`coder-implemented`), `review` (reviewer start to `reviewed`, PR submitted, or
merged, whichever comes first), and `delivery` (PR submitted to merged).
`coder-events` counts how many of the seven sub-stage slugs are present. Entries
are sorted by `at`; an absent event or interval prints `-`. Records without a
`progress` array print `(no progress events)`, and older slugs
(`fixture-committed`, `coder-implemented`, `reviewed`) still contribute to the
printed intervals.

A task with a `checks-failed` event also prints one `checks:` line, and the
report ends with a `checks summary:` line; see
[Delivery failure classification](#delivery-failure-classification).

## Delivery failure classification

The `7-dev-flow-timing` analysis (2026-12-10, PR #367) counted 20
`checks-failed` progress events across its 107-delivery window (18.7%). The
queue now holds 109 task records, 101 of them merged; the same 20 events are
18.3% of the 109 records (19.8% of the merged deliveries). The analysis below
classifies every one of them and states whether its category can still occur on
the current workflow. The counts are from the local queue
(`.local/queue/tasks.json`); the attempt logs name the delivery, and the fixing
commit is verified in local git history.

| Task | PR | UTC time | Detail | Classification | Cause and fix |
|---|---|---|---|---|---|
| `9-sql-fetch-scroll` | #246 | 12-08 12:55:19 | `rust-sample`, `csharp-sample`, `java-sample` FAILURE | real defect | `DllDriver` pointer setters called the statically linked `SQLSetStmtAttr`; fixed by `debdad7`, and the gate now runs `--dll --replay` |
| `9-sql-fetch-scroll` | #246 | 12-08 12:55:22 | same | real defect | same |
| `9-sql-fetch-scroll` | #246 | 12-08 12:55:26 | same | real defect | same |
| `9-sql-fetch-scroll` | #246 | 12-08 14:09:21 | no checks in rollup | CI-layout/check-wait | an empty rollup was an immediate failure; `db488db` (#285) makes pending not-failed |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 14:19:28 | `build-test` FAILURE | real defect | the DM tier expected a non-empty DBC diagnostic chain; `32792eb` records an empty/ENV-held chain as observed |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 14:19:32 | same | real defect | same |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 14:19:35 | same | real defect | same |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 15:22:12 | no checks in rollup | CI-layout/check-wait | `db488db` (#285) |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 16:24:06 | `build-test` FAILURE | real defect | the new DM wide-entrypoint test had three successive expectation defects (recordless echo truncation, DM-completed connection string, free the closed DBC); fixed inside `eb8251f` |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 16:24:09 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 16:24:12 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 17:00:36 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 17:00:40 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 17:00:44 | same | real defect | same |
| `5-sql-copy-desc-hy021` | #271 | 12-08 22:57:02 | `java-sample` FAILURE | flaky test | the same commit passed on the user-requested rerun and merged as `1d4199c`; no fixing commit |
| `5-sql-copy-desc-hy021` | #271 | 12-08 22:57:06 | same | flaky test | same |
| `5-sql-copy-desc-hy021` | #271 | 12-08 22:57:10 | same | flaky test | same |
| `7-grpc-only-slice3-fixtures` | #284 | 12-09 04:33:14 | `csharp-sample` IN_PROGRESS, `java-sample` IN_PROGRESS | CI-layout/check-wait | the old runner failed at the completion cap; `db488db` (#285) keeps waiting under the hard cap and the retry passed at 04:55 |
| `8-oauth-custom-scheme` | #357 | 12-10 15:25:36 | Test harness and conformance FAILURE | real defect | the conformance job never built `flex-odbc-oauth-callback`; fixed by `c09e1d5`, squashed in `2860f22` |
| `8-oauth-custom-scheme` | #357 | 12-10 15:25:42 | same | real defect | same |

Totals: **14 real defects, 3 CI-layout/check-wait bugs, 3 flaky tests, 0
superseded events**.

The pre-#304 job ids (`build-test`, `rust-sample`, `csharp-sample`,
`java-sample`) are retired: `#304` split `build-test` into Build, Unit tests,
Client simulator, ABI tests, conformance, and Driver Manager tier, and `#346`
renamed the sample contexts to `Rust sample`, `C# sample`, and `Java sample`.
Sixteen of the twenty events were reported under one of those retired names, so
they cannot recur as written; each also had a real cause above, which is why no
event is classified as superseded here. A future event is `superseded` only
when it is unresolved and every failing context is retired (the runner's rule
below).

### Reproduction verdicts on current `HEAD`

- **Sample job failures (#246, #271).** Not reproducible. `#246`'s
  `SQL_INVALID_HANDLE` root cause was fixed by `debdad7`, and the current gate
  and CI exercise the same path: `scripts/test.ps1` runs `dll-replay-rust`, and
  each sample CI job runs `flex-odbc-test-harness.exe --dll <test dll> --replay
  --queries`. `#271`'s Java failure has no recorded cause (the attempt log
  only names the context) and the same commit passed on rerun; the Java sample
  job is unchanged and no `checks-failed` event occurred after `#357`; the 13
  merged first-run passes are #361-#370, #388, #389, and #393. No defect is
  evidenced, so nothing was changed; the three sample jobs stay parallel
  (`rust-sample`, `csharp-sample`, and `java-sample` each `needs: build` only).
- **Conformance helper/artifact gap (#357).** Fixed and not reproducible.
  `.github/workflows/ci.yml`'s conformance job built
  `flex-odbc-oauth-callback` with the comment that a separate-binary fixture is
  not built by `cargo test`, before the harness tests; the Build job staged
  `flex-odbc-oauth-callback.exe` in the `flex-odbc-binaries` artifact.
  `scripts/test.ps1` also built the crate before the workspace suite. The
  fixing commit is `c09e1d5` (in `2860f22`). The callback helper and
  custom-scheme redirects were removed by `8-remove-oauth-custom-scheme` (owner
  decision 2026-12-17), so the helper build/staging no longer exists.
- **IN_PROGRESS/no-rollup timing (#246, #249, #284).** Fixed and not
  reproducible. `Get-CheckVerdict` classifies a null or empty rollup and any
  non-`COMPLETED` / `PENDING` / `EXPECTED` check as pending, not failed;
  `Wait-ForChecks` keeps polling to a hard cap of one more
  `check_wait_minutes` instead of failing at the completion budget. The
  `-SelfTestCheckWait` cases `pending-is-not-failed`, `missing-rollup-is-pending`,
  and `registration-budget-expires` pin the behavior. The fix is `db488db`
  (#285); the later `#291`/`#326` work added triage on top.
- **`build-test` failures (#249, #252).** The context is superseded by `#304`,
  but the underlying defects were real and are fixed by `32792eb` and the
  commits squashed into `eb8251f`. They cannot reproduce on the current
  workflow because no job reports the `build-test` context.

### `-Progress` summary

`-Progress` stays offline (local queue and local git only). For each task with
a `checks-failed` event it now prints:

```text
  checks: first-run=real | real 1, retried 0, check-wait 0, superseded 0, open 0 | recovered
```

and after the tasks one aggregate line:

```text
checks summary: 1 delivery(s) with a failure | first-run real 1, retried 0, check-wait 0, superseded 0, open 0 | events real 1, retried 0, check-wait 0, superseded 0, open 0 | recovered 1/1
```

The classification is one category per `checks-failed` event, in this
precedence:

1. `check-wait` — the detail is a pending outcome: `no checks in rollup`,
   `could not read the check rollup`, `checks still pending`, or an
   `IN_PROGRESS`/`QUEUED`/`PENDING`/`EXPECTED` status. The old runner recorded
   the completion-cap pending state as a failure; it is not one.
2. `real` — a recorded remediation event follows the failure and a later
   `checks-passed` or `merged` recovers the PR. Remediation events are the
   coder, architect, review, gate, fixture, `ci-fix`, `resume`, `implemented`,
   and `operator-handback` slugs.
3. `retried` — a later `checks-passed` or `merged` recovers the PR with no
   recorded remediation between: a flake or a plain rerun of the same tree.
4. `superseded` — no recovery, and every failing context is one the CI layout
   retired (`build-test`, `rust-sample`, `csharp-sample`, `java-sample`).
5. `open` — no recovery and a current context: a real failure still open.

`first-run` is the category of the first `checks-failed` event for the task;
later events keep their own category. The aggregate separates first-run real
failures from retries, and counts the event categories, so the next analysis
does not hand-parse progress entries. A remediation that the progress log does
not record (a fix committed without a checkpoint event) is indistinguishable
from a retry and reports `retried`; the classification table above is
authoritative for the historical case (`#252` reports `retried` for this
reason). On the 20-event history the classifier prints 6 deliveries with a
failure, first-run real 3 / retried 2 / check-wait 1, and events real 8 /
retried 9 / check-wait 3, all recovered.

The classification is observational: it reruns nothing. A `real` failure is
still fixed and re-gated, never rerun to green; a required check context is
never renamed or relaxed, and the three sample jobs stay parallel.

`-SelfTestTooling` includes the deterministic
`delivery-checks-classification` cases (fake progress arrays, no queue file,
network, or clock).

## Gate timing against c33206e

`c33206e` (#334) added `scripts/gate.ps1`, the docs-only skip, and
`test.ps1 -Parallel`. The progress events measure the result without `gh`:
`gate-start` to `gate-done` is one gate run, and `coder-start` to `gate-done`
is the coding-to-green interval. The run is reproducible with `-Progress`; no
timing is stored outside the task record.

- **Before** (the 2026-12-10 baseline over 88 merged tasks, taken before
  `gate.ps1` existed): gate step median 5.6 min (n=38, p90 7.2 min); coder
  writing median 9-10 min (n=12); 29 of 87 deliveries were docs-only or
  trivial (CI checks at or under 1 min).
- **After** (tasks merged since `c33206e`, full gate runs only; targeted
  affected-tests gates and reviewer events excluded): 10 runs, median 3.3 min,
  range 2:47-5:22. Docs-only deliveries (#342, #349, #351) spent 0:19-0:55 in
  delivery because the gate skipped every stage.
- **Coder to green** has only five complete `coder-start`→`gate-done` records
  in the after window (4:12, 5:43, 6:29, 14:14, and 18:29; median 6:29),
  because docs-only tasks and targeted affected-tests gates have no such
  interval. That small, mixed sample is not comparable to the 9-10 minute
  pre-change median (n=12); treat it as directional and use the direct gate
  split below as the reliable measurement.
- The parallel mode overlaps the independent test tiers and the harness matrix,
  which is where the measured saving sits; `fmt` and `clippy` stay serial in
  `gate.ps1`. The docs-only skip removes the gate entirely for the delivery
  window listed above.

A direct same-commit run on `bba330b` (warm `target/`, so `fmt`, `clippy`, and
the first cargo build were already cached) splits the remaining wall clock:

| Stage | `gate.ps1 -Sequential` | `gate.ps1` (parallel, throttle 4) |
|---|---:|---:|
| `fmt` | 0:01 | 0:01 |
| `clippy` | 0:01 | 0:01 |
| cargo build | 0:01 | 0:02 |
| workspace suite | 2:49 | 1:05 |
| sample builds (C#, Java) | 0:13 | 0:13 |
| replay/queries (harness matrix) | 0:49 | 0:20 |
| export check | 0:01 | 0:01 |
| **`test.ps1` total** | **3:54** | **1:40** |
| **`gate.ps1` total** | **3:56** | **1:42** |

The suite and the harness matrix are 93% of the sequential test phase and 85%
of the parallel one; `fmt`, `clippy`, the cargo build, and the export check are
seconds. Parallel mode cuts the two heavy stages from 169s to 65s and from 49s
to 20s. A cold `target/` moves most of the wall clock into the build and the
first suite target, which is why the cached numbers are a floor, not a budget.

## Why the task record and not a separate progress file

One source of truth, no extra file to create or clean, and the runner already
reads the record every 10 seconds for the stage watchdog. `Save-Queue`'s
temp-file-plus-move keeps each read valid while the architect writes.

## Agent files

`.claude/agents/task-architect.md`, `.claude/agents/queue-proposer.md`,
`.claude/agents/task-coder.md`, and `.claude/commands/queue.md` are
harness-guarded, so the runner brief in `scripts/queue-runner.ps1` and the
coder brief in `docs/developer/agent-briefs.md` carry the instruction to the agents, and this
file is the contract. `docs/archive/agent-changes/agent-progress-contract.md` records
the 2026-12-11 change (the progress checkpoint, the coder sub-stage events, the
lane/worktree rules, and the `/queue next <lane>` invocation);
`docs/archive/agent-changes/queue-checkpoint-command.md` supersedes its command-name
sections and holds the checkpoint, `-AddTask`, and `-Unblock` retargeting; it
and `docs/archive/agent-changes/queue-proposer-agent.md` (the proposer rename) were
applied under `.claude/` on 2026-12-24.
