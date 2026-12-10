# Queue lanes

The task queue can run in two parallel lanes so a Phase 5 ODBC function and a
Phase 6 setup or Driver Manager task make progress at the same time. A lane is
a number on each task record; a lane runner claims only its own lane.

## Lane model

Every task record carries an integer `queue` field. Its value is `1` or `2`;
an absent field means lane 1, so older queue files keep working. Assign lanes
when planning:

- lane 1 — implementation work (Phases 5, 7, and 8 code);
- lane 2 — Phase 6 setup-dialog and Driver Manager work, plus Phase 8
  documentation and test-spec tasks.

`depends_on` is evaluated against the whole queue, not the lane. A lane-2 task
whose dependency is an unfinished lane-1 task stays unrunnable until that task
is `done`.

## Hotfix and tooling tasks

A task branch is `feat/<slug>` for feature work or `fix/<slug>` for a tooling
hotfix (the queue runner, CI, or docs tooling). Claim and delivery accept both
prefixes and reject every other one. The runner is the only automated merge
path, so an out-of-queue PR on a rejected prefix has no owner and stays open —
the prefix gate is why a hotfix must be a task on `feat/` or `fix/`.

To hand an already-open hotfix PR to the runner, add a pending task whose
`branch` is the PR's `fix/<slug>` branch and whose `stage` is `pr_open`. The
runner claims it, checks the branch out in the lane, finds the open PR with
`gh pr list --head <branch> --state open`, waits for its checks, and
squash-merges it. Make sure no other worktree has the branch checked out.

## Rebalancing

When a lane runner finds no runnable task of its own, it may move one runnable
pending task from the other lane and claim it, so an idle lane picks up work
instead of exiting. A task is eligible only when:

- it carries a non-empty `touches` array of repo-relative files or directory
  prefixes;
- every other unfinished task in the source lane carries `touches` disjoint
  from the candidate's (a directory prefix covers its subtree; separators and
  case are normalized);
- every unfinished task in the target lane is likewise disjoint.

A move records a `rebalanced` progress event, sets the task's `queue` to the
target lane, and claims it in the same locked write. Tasks without `touches`,
or whose siblings do not declare them, are never moved: the runner cannot prove
they are conflict-free. The planner emits `touches` for every task, and `-Plan`
warns when one is missing.

## Idle watching

A lane runner with no runnable task does not exit. It sleeps
`-IdlePollSeconds` (default 30), re-reads the queue, and claims the next task
that becomes runnable — a dependency reaching `done`, a `-SetLane` move into
the lane, an `-Unblock`, or a task the planner adds. It logs the lane's own
counts (not the whole queue) whenever done, blocked, pending, or running
changes, so the idle line stays short and a change is never missed. When the
lane has nothing running, the line ends with `checking every <n> seconds` so
the poll interval is visible. `-Once` and `-MaxTasks` keep their one-shot exit
behavior; use `-StopAfterCurrent`, the lane sentinel, or Ctrl+C to stop a lane
without abandoning work (see [Graceful stop and draining](#graceful-stop-and-draining)).

### Phase 8 auth policy

The Phase 8 data-source authentication chain mixes documentation and code, so
it is split across lanes by kind:

- lane 2 — `8-auth-adr`, `8-auth-test-spec`, and `8-auth-docs-status` (the
  ADR, the frozen specs, and the status/docs pass);
- lane 1 — `8-auth-wire-static`, `8-oauth-engine`, `8-oauth-interactive`, and
  `8-oauth-host` (proto, `sdk/`, mock sidecar, and sample changes).

The code tasks share `proto/`, `sdk/`, the mock, and the samples, so they run
sequentially on lane 1. `depends_on` spans the lanes (`8-auth-wire-static`
depends on `8-auth-test-spec`), so the runner holds the code task until the
lane-2 spec is `done`.

### Phase 8 follow-up lane policy

The follow-up chain after the Phase 8 implementation (device authorization
grant, custom CA and proxy, cancel-during-connect) repeats the same split:

- lane 2 — one docs/contract task per follow-up, which owns the ADR
  amendment, the frozen spec under `docs/test-specs/phase-8/`, the phase
  README index, this file, and the `docs/deferred.md` entry;
- lane 1 — the matching implementation task, which owns `proto/`, `sdk/`, the
  mock, and the samples and must not edit `docs/`;
- the lane-1 task `depends_on` the lane-2 contract, so the contract is `done`
  and frozen before code starts;
- exactly one docs writer per contract: the lane-2 architect. A lane-1
  implementation that finds a spec gap routes the question through the
  architect; it never edits a spec, baseline, or deferred entry.

An out-of-range `queue` value is a queue error: the runner stops with a message
naming the task, and `-Status` reports it instead of guessing a lane.

## Graceful stop and draining

A lane stops without abandoning a claimed task. In every mode the runner
finishes the in-flight architect and its delivery (push, PR, checks, merge, or
the recorded failure or block) before it exits; only then does the loop exit.
There are three ways to ask for that:

- **`-StopAfterCurrent`** on a run: the run claims at most one task; after that
  task's delivery finishes, the loop exits without claiming or stealing
  another task. If nothing is runnable in the lane when the run starts, it
  exits at the first loop check instead of idle-watching, and it does not
  steal from the other lane.
- **A lane sentinel** for a run that is already up: create
  `lane<N>.stop` beside the queue file, where `<N>` is the lane number:

  ```powershell
  New-Item -ItemType File -Path 'C:\src\flex-odbc\target\queue\lane1.stop'
  ```

  The loop checks the file on every iteration, including while idle, prints
  `lane 1 stop file detected; draining`, removes the file, and exits after the
  in-flight task and its delivery complete. The signal is lane-scoped: lane 1
  ignores and leaves `lane2.stop` in place, so one lane drains while the other
  keeps working. Nothing is claimed or stolen once a drain is requested.
- **Ctrl+C** while a run is in the console: the first press cancels the
  interruption, sets the drain flag, and prints
  `finishing <task-id> then exiting; press Ctrl+C again to abort` (or a
  no-task variant while idle). The handler never kills the architect child,
  never exits the process, and never takes the queue lock, so the claimed task
  still completes its delivery. A second press restores the default behavior
  and aborts the process immediately.

A clean drain exits with no claim recorded: the task either reached `done` or
recorded a delivery failure or block. If the runner is hard-killed anyway (for
example TaskStop or a second Ctrl+C during the architect), the remaining claim
is recovered by the next lane iteration: `Reset-StaleClaims` reclaims it once
the owner PID is gone, or after `lease_minutes` has elapsed (which also covers
an unknown owner PID). A reclaimed task returns to `pending` (or `blocked`
when its attempts are exhausted) and is picked up again.

## Two worktrees, one queue

Each worktree has its own `target/`, so the queue does not follow the
worktree. Lane N always runs in `.worktrees\lane<N>` under the primary
checkout, created detached at `origin/main` when missing; the primary checkout
is never used for lane work. Both lanes take the same absolute `-QueuePath`:

```powershell
# runs in .worktrees\lane1, creating it on first use
.\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath 'C:\src\flex-odbc\target\queue\tasks.json'

# runs in .worktrees\lane2, creating it on first use
.\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath 'C:\src\flex-odbc\target\queue\tasks.json'
```

The lane worktree is seeded with the primary checkout's
`.claude/settings.local.json`, because a linked worktree is its own Claude Code
project root and `claude -p` denies anything the local allow rules do not
cover; a stale copy is overwritten from the primary. Logs and the lock file
live beside that queue (`logs/`, `tasks.json.lock`), so both lanes share them.

## Commands

`-QueueNumber 1|2` is required for a run and for `-SetLane`. `-Plan`,
`-Status`, `-Progress`, `-Unblock`, `-Remove`, `-AddTask`, `-CompleteTask`, and
`-Checkpoint` work without it. `-Progress -QueueNumber N` filters the report to
one lane.
`-StopAfterCurrent` is a run-mode switch and needs `-QueueNumber`.

```powershell
# Run one lane (all runnable tasks) or a single task.
.\scripts\queue-runner.ps1 -QueueNumber 1
.\scripts\queue-runner.ps1 -QueueNumber 2 -Once

# Drain after the task that is currently in flight.
.\scripts\queue-runner.ps1 -QueueNumber 1 -StopAfterCurrent

# Bound CI reruns for one run, or opt into read-only triage on a block.
.\scripts\queue-runner.ps1 -QueueNumber 1 -CheckRerunAttempts 2
.\scripts\queue-runner.ps1 -QueueNumber 1 -TriageOnBlock

# Plan: the planner assigns queue per the policy above.
.\scripts\queue-runner.ps1 -Plan

# Show unfinished tasks with their lane; -All includes finished tasks.
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Status -All
.\scripts\queue-runner.ps1 -Status -QueueNumber 2

# Draw the lane dependency flow after the task list.
.\scripts\queue-runner.ps1 -Status -Diagram
.\scripts\queue-runner.ps1 -Status -Diagram -All

# Retry a blocked task.
.\scripts\queue-runner.ps1 -Unblock 5-sqlgetcursornamew

# Drop a task record under the queue lock. A claimed task is refused.
.\scripts\queue-runner.ps1 -Remove 5-sqlgetcursornamew
# removed 5-sqlgetcursornamew (was pending/fixture)

# Close a claimed or blocked task whose PR was merged outside the runner.
.\scripts\queue-runner.ps1 -CompleteTask 5-sqlgetcursornamew
# 5-sqlgetcursornamew - done/merged - PR #282 was merged outside the runner

# Supply the PR URL when the record has none, for example after a manual merge.
.\scripts\queue-runner.ps1 -CompleteTask 5-sqlgetcursornamew -Pr 'https://github.com/flex-connect/flex-odbc/pull/282'

# Move one task to the other lane; prints the old and new value.
.\scripts\queue-runner.ps1 -SetLane 5-sqlgetcursornamew -QueueNumber 2
# 5-sqlgetcursornamew: queue 1 (absent) -> 2

# Locked checkpoint used by the architect; prints a one-line summary.
.\scripts\queue-runner.ps1 -Checkpoint 5-sqlgetcursornamew -Event coder-start -Detail 'spawned odbc-coder at stage fixture_committed'
# 5-sqlgetcursornamew - claimed - stage fixture_committed - claimed_at 2026-12-06T...

# Deterministic recovery self-tests (no queue file, network, gh, or claude).
.\scripts\queue-runner.ps1 -SelfTestTriage
```

`-Remove <id>` takes the queue lock, refuses a `claimed` task with an error
and writes nothing, otherwise drops the record and saves through the same
temp-file-plus-move path as every other write. It is the locked alternative to
hand-editing `tasks.json`; it does not check dependents, so re-plan or re-add a
needed task rather than removing one an open task waits on.

`-CompleteTask <task-id> [-Pr <url>]` takes the queue lock and closes a
`claimed` or `blocked` task whose pull request was merged outside the runner.
It sets `status` to `done` and `stage` to `merged`, records the PR, clears the
claim and `last_error`, stamps `finished_at`, and appends a `merged` progress
event through `Save-Queue`. It refuses an unknown id and any other status. The
PR URL comes from `-Pr` when given and otherwise from the task's `pr` field;
`gh pr view <n> --json state` must report `MERGED`. An `OPEN` or `CLOSED` PR is
refused, so only a merged PR closes a task. When `gh` cannot be read, the
command proceeds only if the caller supplied `-Pr` as an explicitly verified
URL; without `-Pr` it refuses. The lock is released before the `gh` call and
re-taken before the write.

`-Status -Diagram` draws each lane as a vertical chain in `depends_on` order,
with a `[done]`/`[claimed]`/`[pending]`/`[blocked]` badge carrying the stage
and attempt count. A `|`/`v` connector appears only between consecutive entries
where the later task transitively depends on the earlier one; independent tasks
are listed with no connector, so adjacency alone never implies a dependency.
A `CROSS-LANE` section lists every dependency edge whose endpoints are in
different lanes, including an edge to an endpoint that `-QueueNumber` left out
of the chains. By default the diagram shows unfinished tasks plus the
dependencies they transitively wait on; `-All` includes finished tasks, and
`-QueueNumber N` draws only lane N's chains.

`-Plan` is a single planner pass: it instructs the planner to assign lanes and
validates them afterwards, but it does not select or run a lane. Do not run it
while a lane is running.

## CI check wait

Delivery waits for checks in two sequential budgets. Both default to the
queue-level `check_wait_minutes` (integer minutes, `15` when absent), so the
registration-plus-watch worst case is `2 x n` minutes:

1. **registration** — poll `gh pr checks <pr>` every 10 seconds until a check
   run appears; on expiry the task fails with
   `CI checks did not register for PR #<pr> within <n> minute(s)`;
2. **completion** — a fresh `n`-minute budget bounds
   `gh pr checks <pr> --watch --interval 30`; then `gh pr view <pr> --json
   statusCheckRollup` decides, and only an `Ok` rollup is merged. A timed-out
   watch is logged and is not treated as success by itself.

The rollup is the final verdict. A check that is still `IN_PROGRESS` or
`QUEUED` when the completion budget expires is pending, not failed: the runner
keeps polling the rollup every 30 seconds under a hard cap of **one more**
`n`-minute budget. Only a `COMPLETED` check with a non-success conclusion (or a
StatusContext `ERROR`/`FAILURE`) is a failure. If checks are still pending at
the hard cap, the task records `checks-failed` naming the pending checks and
the attempts policy chooses pending or blocked. This is what prevents a
green-in-progress build from losing an attempt.

### CI rerun

A failed rollup is rerun once before it costs an attempt. Each delivery reruns
the failing workflow runs with `gh run rerun <run-id> --failed`, one call per
unique run id extracted from a failed CheckRun's `detailsUrl` or `link`
(`/runs/(\d+)`; a StatusContext has no run id), bounded by the queue setting
`check_rerun_attempts` (integer, `1` when absent, `0` disables) or the
`-CheckRerunAttempts N` override (used when `N` is greater than `0`). The
runner records a `checks-rerun` event naming the run ids and the attempt count,
logs it, and waits a bounded `check_wait_minutes` budget for the stale
pre-rerun failure to clear before judging the rollup again; a genuinely new
failure ends the wait early. Reruns are per delivery attempt, and a run id is
rerun at most once. When the rerun budget is exhausted, or no run id can be
extracted, the task records `checks-failed` as before.

While both waits run, the runner also polls PR mergeability with
`gh pr view --json mergeable,mergeStateStatus`. GitHub reports
`mergeable: UNKNOWN` while it recomputes after a push, so the runner polls that
state for a bounded window (a fixed script constant, 60 seconds at 10-second
intervals, not a queue setting) and never treats it as a conflict. Only
`mergeable: CONFLICTING` (or `mergeStateStatus: DIRTY` with a known mergeable
state) can stop the wait instead of spending `check_wait_minutes` on checks
GitHub will not start, and even then only after a refreshed local
`git merge-tree` reports at least one conflicting path. A report with no local
paths is not a conflict and keeps waiting, so it never consumes
`conflict_repair_attempts`. A conflict seen between that check and the repair
records a `pr-conflict-unverified` event, waits one poll interval, and
re-samples without spending an attempt. A verified conflict records a
`pr-conflict` event naming the paths and repairs the branch. A mergeability
sample that stays UNKNOWN can add up to the fixed poll window of latency; the
configured `check_wait_minutes` budgets are unchanged.

Conflicting paths are computed locally with
`git merge-tree --write-tree --name-only origin/main <branch>`, which writes
tree objects but changes no worktree. Repair is bounded by the queue setting
`conflict_repair_attempts` (integer, `1` when absent, `0` disables) or the
`-ConflictRepairAttempts N` override (used when `N` is greater than `0`),
counted per delivery attempt:

- before spawning the agent, the runner records the reviewed commit subjects
  and the current remote tip of the branch (`git rev-parse origin/<branch>`,
  after a fetch);
- the runner spawns one fresh `claude -p` repair agent in the lane worktree,
  bounded by `stage_timeout_minutes`, with the task record, the conflicting
  paths, and the rule that `git rebase`, `git merge`, `git reset`, and
  `git push` are denied;
- the agent runs `git fetch origin`, runs `git checkout -B <branch> origin/main`,
  cherry-picks the reviewed commits oldest first, resolves each conflict keeping
  the reviewed slice content plus main's changes, verifies with
  `cargo fmt --all -- --check` and a targeted `cargo check` for the touched
  crates, and reports the new branch tip. It does not push: the agent's
  allowlist does not cover the force-push form, so the push is the runner's job;
- the agent never edits `test-data` baselines or changes specs or expectations
  so a check can pass, and never resolves a conflict by dropping reviewed
  code. A substantive conflict (spec, baseline, or protocol change) is reported
  instead of resolved;
- the runner verifies the replay before it pushes: the range
  `git rev-list origin/main..<branch>` must be non-empty and contain every
  recorded subject (cherry-pick preserves subjects). A zero agent exit whose
  branch lost a reviewed commit is treated as a failed repair, "reviewed
  commits missing after replay";
- only after that verification does the runner push, with the recorded remote
  tip as an explicit lease:
  `git push --force-with-lease=refs/heads/<branch>:<recorded tip> origin <branch>`.
  A remote branch that moved since the runner recorded it fails the lease
  instead of being overwritten; a failed lease is a failed repair and never
  drops reviewed code;
- a successful repair appends a `pr-repair` event and the attempt log, and the
  runner re-polls checks. An exhausted or failed repair records the reason and
  lets the attempts policy choose pending or blocked.

`-CheckWaitMinutes N` overrides `check_wait_minutes` for one run, and
`-CheckRerunAttempts N` overrides `check_rerun_attempts` for one run. The
`-Plan` skeleton writes `check_wait_minutes = 15`,
`check_rerun_attempts = 1`, and `conflict_repair_attempts = 1`; an absent
`check_rerun_attempts` or `conflict_repair_attempts` means `1`. The
deterministic helper self-tests need no queue file or network:

```powershell
.\scripts\queue-runner.ps1 -SelfTestCheckWait
# ten PASS lines, then: all check-wait self-tests passed
.\scripts\queue-runner.ps1 -SelfTestTooling
# one PASS line per case, then: all tooling self-tests passed
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
# one PASS line per case, then: all graceful-stop self-tests passed
.\scripts\queue-runner.ps1 -SelfTestTriage
# one PASS line per case, then: all triage self-tests passed
```

## Automatic transient recovery

After `Block-Exhausted`, the runner looks at each blocked task in its own lane
and classifies `last_error` into one known-transient class:

- `ci-flake` — checks failed, checks still pending, no checks in rollup;
- `gh-network` — gh, network, TLS, 502/503, a connection
  reset/refused/timed-out/closed/aborted, a could-not-connect failure, or a
  rollup that could not be read;
- `killed-stage-timeout` — timed out, stage timeout, no queue checkpoint, killed;
- `dirty-worktree` — dirty, worktree, local changes, uncommitted, or would be
  overwritten.

`Get-ErrorFingerprint` normalizes the message first — ISO timestamps, temp
paths (`%TEMP%`, `AppData\Local\Temp`, `tmp`), long hex hashes, PR/run numbers,
and whitespace — then hashes the normalized text. A classified task is reset
to `pending` with `attempts = 0` and an `auto-unblock` progress event carrying
`class=<cls> fingerprint=<fp>: <reason>`, so the runner retries it once. A
second block with the same normalized fingerprint is left blocked: the
fingerprint de-duplicates recovery and hands the task to triage. Non-transient
or unknown errors are never auto-unblocked, and a task whose latest progress
entry is already a triage verdict is left to that verdict.

## Read-only triage on block

`-TriageOnBlock` (off by default, so a normal run stays deterministic) spawns
one read-only `claude -p` per blocked task, in the lane worktree, one child at
a time, before the runner claims the next task. It uses
`--permission-mode plan`, so the child can read but cannot Write or Edit. The
brief states that the agent must not edit code, specs, or baselines, must not
run git mutations or kill processes, and must return only strict JSON:

```json
{"action":"retry|skip|defer|escalate","reason":"...","evidence":"..."}
```

The brief carries the compact task record, the progress timeline, the tail of
the task's attempt log, `git status --short` and `git log --oneline -8` from
the lane worktree, and the last CI conclusion. The runner is the sole mutator
and applies each verdict in a fresh queue lock after re-checking that the task
is still blocked and still needs triage:

- `retry` — reset to `pending` with `attempts = 0` and record
  `triage retry <n>/2: <reason>`. The runner counts prior `triage retry`
  entries and stops at two per task; a third draw records
  `triage retry budget exhausted: <reason>` and leaves the task blocked.
- `skip` — keep the task blocked, set `last_error` to `triage skip: <reason>`,
  and record the verdict. A skipped task does not satisfy dependents.
- `defer` — leave it blocked, record `triage defer: <reason>`, and print a
  ready-to-paste `docs/deferred.md` entry (title, body, rationale) to stdout
  and the attempt log. The runner does not edit `docs/deferred.md`.
- `escalate` — leave it blocked, record the verdict, print an operator note,
  and pause the lane. The run loop prints `lane <n> paused by triage: <reason>`
  and exits; it never kills a lane or child.

An invalid or missing verdict is recorded as a `triage-invalid` progress event
with detail `triage invalid: ...` and changes no status, so a bad response
cannot move a task. It is not a settled verdict, so a later poll may triage the
task again. The guard that skips a blocked task whose latest progress entry is
`triage` keeps `skip`, `defer`, and `escalate` from spawning a child on every
poll; a `retry` re-claims the task, so its next block is triaged again. Every
verdict and triage stdout is appended to the task's attempt log, or to
`<task>-triage.log` in the queue logs directory when no attempt log exists.

## Locking contract

`target/queue/tasks.json` is one file shared by both lane runners, the
architect's checkpoints, and `-Plan`. Every read-modify-write takes
`Enter-QueueLock`, an exclusive lock file (`tasks.json.lock`) beside the
queue, and re-reads the file after acquiring it:

- the claim loop (stale-claim reset, attempt exhaustion, lane selection, claim);
- `-Checkpoint`, `-SetLane`, `-Unblock`, and `-Remove`;
- the delivery writes (`pr-submitted`, `stage: pr_open`, merged, delivery
  failure);
- `Set-TaskFailure` and the delivery progress events;
- the initial skeleton create and the post-plan read in `-Plan`.

The lock is never held across `git`, `gh`, or a `claude -p` call. Functions
called with the lock already held do not take it again. Every `Save-Queue`
write is temp-file-plus-move, so a reader sees either the previous or the next
complete file; with the lock, a lost update between the lanes is not possible.
(The one direct write is the initial empty-queue skeleton in `-Plan`, which
runs under the lock.)

Do not hand-edit `tasks.json`; use `-Checkpoint`, `-SetLane`, `-Unblock`, and
`-Remove`.

## Task order

Every write through `Save-Queue` normalizes the `tasks` array in memory before
the temp-file-plus-move write, so insert, update, claim, checkpoint, unblock,
remove, set-lane, and delivery all leave the same order. The normalization
changes no task field other than `finished_at`, and a second pass changes
nothing.

1. **Unfinished tasks first.** Records whose status is not `done` are grouped
   by their `queue` lane.
2. **Lane groups follow their cross-lane dependencies.** If a lane's
   unfinished tasks depend on unfinished tasks in another lane, the dependency's
   lane group comes first; the lane number breaks ties between independent
   lanes (lane 1, then lane 2). A dependency on a record not in the queue, or on
   a task that is already `done`, does not constrain the order. Two independent
   chains can point both ways between the lanes, so no lane order satisfies
   every edge; that is not a task cycle, and the lane number breaks the tie so
   the queue still writes.
3. **Inside a lane, dependencies come first.** The lane is in stable
   topological order from `depends_on`: a dependency precedes its dependent,
   and tasks that are independent keep their current relative order.
4. **One finished section last.** Records with status `done` follow every
   unfinished task, ordered by finish time only, oldest first, so the task that
   just finished is appended at the end.

When the runner transitions a task to `done` in delivery it writes
`finished_at` (UTC ISO 8601). A done record that predates the field migrates
its value from the last `progress` entry's `at`. A done record with no
derivable time keeps its current relative order at the front of the finished
section, before the timed records.

A genuine dependency cycle among tasks is a queue error: whether the edges
stay inside one lane or cross between lanes (for example `x` depends on `y`
and `y` depends on `x`), `Save-Queue` refuses the write and names the cycle's
task ids instead of guessing an order. Nothing is written, so `tasks.json`
stays as it was. The lane-number tie-break above is not a cycle: it resolves
two independent chains, so the queue keeps writing.

## Branch and delivery

A lane worktree must not check out local `main`: the other worktree may have
it checked out, and a merged feature branch leaves stale state. Create or
resume the feature branch from the remote tip:

```powershell
git fetch origin
git checkout -b <branch> origin/main   # or: git checkout <branch>
```

Delivery pushes the feature branch, opens or finds the PR, waits for checks,
runs `gh pr merge --squash --delete-branch` from the feature branch, and then
`git fetch origin`. It leaves the worktree on the feature branch, so both
worktrees can deliver without contending for local `main`. Nothing in the
runner needs local `main` to be current; the next task branches from the
freshly fetched `origin/main`.

## Planner and architect instructions

The planner assigns `queue: 1` to implementation work (Phases 5, 7, and 8
code) and `queue: 2` to Phase 6 setup or Driver Manager work and Phase 8
documentation/test-spec tasks. It also emits `touches` for every task: the
repo-relative files or directory prefixes the slice will change. A task without
`touches`, or with a sibling that lacks them, is never rebalanced. The run-mode
architect brief carries the task's lane, the branch-from-`origin/main` rule,
and the `-Checkpoint` command against the absolute queue path.

`.claude/agents/queue-planner.md` and `.claude/agents/task-architect.md` are
harness-guarded, so their planned lane edits are recorded in
`docs/deferred.md`; the runner briefs and this file carry the contract until
writes under `.claude/` are permitted.
