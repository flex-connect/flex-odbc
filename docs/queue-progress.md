# Queue progress events

`scripts/queue-runner.ps1` starts each task as a fresh `claude -p` process and
can only read that process's stdout when it exits, so a task that runs for an
hour shows nothing until it finishes. Progress is therefore published through
the task record: the architect appends an event after each step, and the
runner's 15-second poll prints every new event with a timestamp.

## Contract

A task record may carry an optional `progress` array. A record without the
field, or with `null`, is valid; the runner treats it as empty and creates the
array on the next claim. The queue's `version` does not change.

Every entry is one object:

```json
{
  "at": "2026-12-06T05:18:27.5814899Z",
  "event": "coder-start",
  "detail": "spawned odbc-coder at stage fixture_committed"
}
```

- `at` is UTC ISO-8601 (`Get-Date -AsUTC -Format o`). The runner stamps the
  printed line with local time.
- `event` is one of the slugs below.
- `detail` is one human-readable line without newlines.

| Event | Written by | When |
|---|---|---|
| `claimed` | runner | the runnable task is claimed for an attempt |
| `rebalanced` | runner | an idle lane moved the task from the other lane and claimed it |
| `tester-start` | architect | right after spawning `odbc-tester` |
| `coder-start` | architect | right after spawning `odbc-coder` |
| `sdk-implemented` | odbc-coder | host FFI, proto/dispatch, and replay wiring are done |
| `mock-implemented` | odbc-coder | the mock handler and its failure modes are done |
| `sample-rust` | odbc-coder | the Rust sample dispatcher is updated |
| `sample-csharp` | odbc-coder | the C# sample dispatcher is updated |
| `sample-java` | odbc-coder | the Java sample dispatcher is updated |
| `gate-start` | odbc-coder | right before the D3 gate (`.\scripts\gate.ps1`) |
| `gate-done` | odbc-coder | the D3 gate is green |
| `reviewer-start` | architect | right after spawning `odbc-reviewer` |
| `review-fix-start` | architect | right after respawning a coder or reviewer to resolve findings |
| `pr-submitted` | runner | the PR number is known (created or already open) |
| `pr-conflict` | runner | the PR conflicts with `origin/main`; `detail` names the paths |
| `pr-repair` | runner | a bounded conflict-repair agent succeeded, failed, or was exhausted |
| `checks-passed` | runner | every PR check completed successfully |
| `checks-failed` | runner | a check completed with a failure, or checks were still pending at the hard cap; `detail` names them |
| `branch-updated` | runner | a required check context never reported (a branch cut before a CI job rename); `detail` names it and the runner updates the PR branch |
| `triage` | runner | a read-only triage verdict or retry-budget outcome; `detail` starts with `triage <action>` (or `triage retry budget exhausted`) |
| `triage-invalid` | runner | a triage child timed out or returned no parseable verdict; `detail` starts with `triage invalid:`, the status is unchanged, and the task stays eligible for triage |
| `merged` | runner | the squash merge succeeded |

The architect appends an entry after every stage transition and subagent
spawn through the runner's locked checkpoint command. It updates only this
task's record and never reorders or drops another task's entries. The queue is
shared by two lane runners, so every write takes the queue lock; see
`docs/queue-lanes.md`.

## Coder sub-stage events

odbc-coder writes the seven sub-stage events through the same locked command as
each sub-stage completes (pass `-QueuePath` with the absolute shared queue path
when the coder runs in a lane worktree):

```powershell
.\scripts\queue-runner.ps1 -Checkpoint <task-id> -Event <slug> `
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
.\scripts\queue-runner.ps1 -Checkpoint <task-id> -Event coder-start `
    -Detail 'spawned odbc-coder at stage fixture_committed' `
    -Stage fixture_committed
```

`-Checkpoint` takes `tasks.json.lock`, re-reads the shared queue, appends one
`progress` entry when `-Event` is given, refreshes `claimed_at`, sets `stage`
when given, sets `notes` when `-Notes` is given, and saves with the same
temp-file-plus-move as `Save-Queue`. `-Notes` is how the architect records the
gate result in the task record without hand-editing the queue. `-QueuePath`
selects the queue when it is not the default. It prints one line
(`id - status - stage - claimed_at`) and exits; no `-QueueNumber` is needed.
Do not hand-edit `tasks.json`.

## Runner behavior

- On claim, the runner appends `claimed` (creating the array if it is absent).
- While `claude -p` runs, `Invoke-Claude` re-reads the queue every 15 seconds
  for the stage watchdog. It also prints each `progress` entry beyond the
  count it saw at start as `[HH:mm:ss] <event> - <detail>` and appends the line
  to the attempt log. A missing or empty array prints nothing.
- Delivery appends and prints `pr-submitted`, `pr-conflict` or `pr-repair` when
  a conflicting PR is detected or repaired, `checks-passed` or `checks-failed`
  (with the failing or pending check names), `branch-updated` when a required
  check context never reported, and `merged`. A repair replays
  from the recorded remote branch tip, never the local tip, so a commit that
  exists only on the remote branch survives the leased force-push; the replay
  must still contain every subject recorded from that remote tip.
- Triage is on by default (`-NoTriageOnBlock` opts out). Each read-only verdict
  appends a `triage` event (`triage-invalid` when the child times out or
  returns no parseable verdict); the stdout and detail are also appended to
  that task's attempt log (`target/queue/logs/<task>-attempt*.log`), or to
  `<task>-triage.log` in the same directory when no attempt log exists. See
  `docs/queue-lanes.md`.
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

A lane runner that finds nothing runnable does not exit. It sleeps 30 seconds,
re-reads the shared queue, and claims the next
task that becomes runnable — a dependency reaching `done`, a `-SetLane` move
into the lane, an `-Unblock`, or a task the planner adds. It logs only its own lane's counts, not the whole queue, and only
when one of them changes:

```text
[10:04:12] lane 1 idle: 12 done, 1 blocked, 3 pending, 0 running (check depends_on or attempts); checking every 30 seconds
[10:05:42] lane 1 idle: 12 done, 1 blocked, 3 pending, 1 running (check depends_on or attempts)
```

The line always contains `(check depends_on or attempts)`. The signature is
`done/blocked/pending/running`; a change prints a new line and an unchanged
poll prints nothing. While the lane has nothing running, the line then appends
`; checking every <n> seconds` so the poll interval is visible; while a task
is running there is nothing to poll for and that suffix is omitted. Stop a lane
with `-StopAfterCurrent`, `-GracefullyStop`, the lane sentinel, Ctrl+C, or
TaskStop. `-Once` prints the idle line once, without the trailing
`checking every 30 seconds`, and exits.

## Timing report

`-Progress` prints an offline timing report from the local queue and local git
history. It does not use the network or `gh`:

```powershell
.\scripts\queue-runner.ps1 -Progress
.\scripts\queue-runner.ps1 -Progress -QueueNumber 1
.\scripts\queue-runner.ps1 -Progress -QueuePath 'C:\src\flex-odbc\target\queue\tasks.json'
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
  +02:00  tester-start       spawning odbc-tester
  +10:00  coder-start        fixture frozen; spawning odbc-coder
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
reads the record every 15 seconds for the stage watchdog. `Save-Queue`'s
temp-file-plus-move keeps each read valid while the architect writes.

## Agent files

`.claude/agents/task-architect.md`, `.claude/agents/queue-planner.md`, and
`.claude/agents/odbc-coder.md` are harness-guarded, so the runner brief in
`scripts/queue-runner.ps1` and the coder brief in `docs/roadmap.md` carry the
instruction to the agents, and this file is the contract. The pending agent
file updates (the progress checkpoint, the coder sub-stage events, the lane
rules, and the stale `.claude/queue/tasks.json` path) are recorded in
`docs/deferred.md`.
