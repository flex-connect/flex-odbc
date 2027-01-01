# Queue lanes

The task queue can run in two parallel lanes so a Phase 5 ODBC function and a
Phase 6 setup or Driver Manager task make progress at the same time. A lane is
a number on each task record; a lane runner claims only its own lane.

## Task queue

`.local/queue/tasks.json` is local, git-ignored scheduler state under the
repository-root `.local/` directory (outside `target/`, so `cargo clean` and
`cleanup-local.ps1` leave it alone). A task is a coherent unit of work, not
necessarily one backlog item or one ODBC function: group related backlog items
and existing queue tasks by root cause or shared component when one fix covers
them (for example, SQLGetData/SQL_C_DEFAULT data-type mappings, or a converter
bug affecting several functions). A small, simple fix related to a larger task
rides along with it (a free ride) to share its branch, gate, and CI overhead
instead of paying for its own task. D18 still governs the branch/PR boundary:
one function per branch/PR, except an intake batch of at most 5 functions in
one PR (D18 exception) or a single root-cause fix that spans functions; the
branch is `feat/<slug>` for feature work or `fix/<slug>` for a tooling hotfix,
and the runner refuses any other prefix. The main session never implements: it
proposes with `.\scripts\queue-proposer.ps1`, applies the proposal and every
mutation with
`.\scripts\queue-control.ps1`, and runs lanes with `.\scripts\queue-runner.ps1`
(`/queue init|next|status|unblock`), relaying the result. The runner starts a
fresh `claude -p` process per task with `--agent task-architect`, so
the model context resets every task; that process is the task's architect and
spawns only `task-tester`, `task-coder`, `task-reviewer`, `task-triage`,
`task-pr-watcher`, and (for an ADR task) `adr-griller`. Depth stops there —
`task-triage`, `task-pr-watcher`, and `adr-griller` are leaves. The architect
stops at `stage: reviewed`; the runner performs the
mechanical push, PR, checks, and squash merge, and after PR submission starts
the architect again with the PR number to direct follow-up. Every stage
is checkpointed to the queue, a stale claim is reclaimed after
`lease_minutes`, a task is killed after `task_timeout_minutes` (default 150),
a stage with no queue checkpoint for `stage_timeout_minutes` (default 60) is
killed and retried, and a `blocked` task never stops the queue; resume one
with `scripts\queue-control.ps1 -Unblock <id>` or `/queue unblock <id>`. A task
that returns to `pending` after a failed attempt (a timeout, an exit failure,
or a stale claim) is claimed again before a fresh task in the same lane, so it
is retried immediately until its attempts are exhausted instead of waiting
behind the rest of the lane's queue. Each
attempt logs to `.local/queue/logs/`. The per-machine, git-ignored
`.claude/settings.local.json` must allow `Agent`, `Skill`, repo-scoped
`Write`/`Edit`, `git add`/`commit`/`checkout`/`fetch`/`pull`, and the queue
scripts each process calls, named in both spellings Claude Code matches
literally: `PowerShell(.\scripts\queue-control.ps1:*)` and
`PowerShell(scripts\queue-control.ps1:*)` for the architect's checkpoints, and
the primary checkout's rules also list those two plus
`PowerShell(.\scripts\queue-proposer.ps1:*)` and
`PowerShell(scripts\queue-proposer.ps1:*)` for proposals; `claude -p` denies
anything else.

## Lane model

Every task record carries an integer `queue` field. Its value is `1` or `2`;
an absent field means lane 1, so older queue files keep working. Assign lanes
when planning by dependency and file overlap, not by phase: the two lanes run
concurrently, so two unfinished tasks that may be in flight together must have
disjoint `touches`, and overlapping tasks belong on the same lane, where they
run in order. The phase split is only a tie-breaker when the file sets do not
decide — implementation work (Phases 5, 7, and 8 code) on lane 1; Phase 6
setup-dialog and Driver Manager work, plus Phase 8 documentation and test-spec
tasks, on lane 2. A re-plan keeps the recorded lane of any task whose status is
not `pending`, so a claimed task is never reassigned.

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
they are conflict-free. The queue proposer emits `touches` for every task, and
`scripts/queue-proposer.ps1` warns when one is missing.

## Idle watching

A lane runner with no runnable task does not exit. It sleeps 10 seconds,
re-reads the queue, and claims the next task that becomes runnable — a
dependency reaching `done`, a `-SetLane` move into the lane, an `-Unblock`, or
a task `scripts/queue-control.ps1` adds. It logs the lane's own counts (not the whole queue)
whenever done, blocked, pending, or running changes, so the idle line stays
short and a change is never missed. When the lane has nothing running, the line
ends with `checking every 10 seconds`. `-Once` runs at most one task and exits;
use `-StopAfterCurrent` or `-GracefullyStop`, the lane sentinel, or Ctrl+C to
stop a lane without abandoning work (see
[Graceful stop and draining](#graceful-stop-and-draining)).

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
  README index, this file, and the `docs/deferred/open.md` entry;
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

- **`-StopAfterCurrent` or `-GracefullyStop`** against a lane that is already
  running: a second invocation with `-QueueNumber N` writes the lane sentinel
  and exits immediately; it does not start a run. The lane process sees the
  file on its next loop check:

  ```powershell
  .\scripts\queue-runner.ps1 -QueueNumber 1 -StopAfterCurrent
  # requested lane 1 to stop after its current task: ...\.local\queue\lane1.stop
  ```

  The two switches are the same request. Use `-Once` for a bounded run you
  start yourself.
- **A lane sentinel** written directly: create `lane<N>.stop` beside the queue
  file, where `<N>` is the lane number:

  ```powershell
  New-Item -ItemType File -Path 'C:\src\flex-odbc\.local\queue\lane1.stop'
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
is never used for lane work. Both lanes take the same absolute `-QueuePath`.
Start each lane in its own standalone console window (see
[Starting the lanes](#starting-the-lanes)); the commands are:

```powershell
# runs in .worktrees\lane1, creating it on first use
.\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'

# runs in .worktrees\lane2, creating it on first use
.\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'
```

The lane worktree is seeded with the primary checkout's
`.claude/settings.local.json`, because a linked worktree is its own Claude Code
project root and `claude -p` denies anything the local allow rules do not
cover; a stale copy is overwritten from the primary at startup, after every
task, and periodically while idle. The rules must name both
spellings Claude Code matches literally,
`PowerShell(.\scripts\queue-control.ps1:*)` and
`PowerShell(scripts\queue-control.ps1:*)`, because the architect checkpoints
through `queue-control.ps1`; the primary copy also carries those two for
operator mutations and `PowerShell(.\scripts\queue-proposer.ps1:*)` with
`PowerShell(scripts\queue-proposer.ps1:*)` for proposals. Logs and the lock
file live beside that queue (`logs/`, `tasks.json.lock`), so both lanes share
them.

### Ad-hoc worktrees

Agents outside the queue create a temporary worktree under `.worktrees\<slug>`
with `git worktree add .worktrees\<slug> -b <feat|fix>/<slug>` from
`origin/main`; never edit files in the primary checkout. `.worktrees\lane1` and
`.worktrees\lane2` belong to the runner and are not ad-hoc. The agent that
creates an ad-hoc worktree owns its cleanup: after its PR merges (or is
closed), remove it with `git worktree remove .worktrees\<slug>` and delete the
branch. `scripts\cleanup-local.ps1` removes merged, clean ad-hoc worktrees and
their branches as a backstop, and skips a merged worktree with uncommitted
changes.

A long-running lane keeps itself current without an operator restart. At
startup, after every task, and periodically while idle (every 60 seconds), it
fast-forwards the primary checkout's `main` branch to `origin/main`: when the
primary is clean and on `main` it merges `origin/main` into the working tree,
and when the primary is on another branch it fast-forwards the local `main`
ref without touching the working tree. A dirty primary on `main`, local commits
ahead of `origin/main`, or a failed fetch leaves `main` as it is and logs once.
The same sync refreshes the lane worktree's `.claude/settings.local.json` and
reloads the runner in place when the hash of `scripts/queue-runner.ps1`,
`scripts/harness-invocation.ps1`, or any `scripts/queue-runner/*.ps1`
submodule changed. A dirty primary or one on another branch is left alone and
logs once that a restart is due; the loaded hash is kept so the change is still
detected once the primary is clean. OS environment variables of the lane window
are fixed at process start, so changing them still requires restarting the
window.

## Starting the lanes

Run each lane in its own standalone console window, outside VS Code and
outside any Claude Code session. A lane started as a Claude Code background
shell is tracked by the harness: its memory-pressure reaper can stop the
runner and the in-flight `claude -p` architect with it, leaving the task
claimed even when physical memory is not exhausted. Start one window per lane
from the primary checkout:

```powershell
# lane 1, in its own standalone pwsh window
.\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'

# lane 2, in its own standalone pwsh window
.\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath 'C:\src\flex-odbc\.local\queue\tasks.json'
```

- Pass the same absolute `-QueuePath` to both lanes, so both lanes and every
  `scripts/queue-control.ps1` write share one queue. The file must already
  exist; run `scripts/queue-proposer.ps1` and apply its proposal with
  `scripts/queue-control.ps1 -ApplyProposal`, or use `/queue init`.
- Each window is a new console, not a job, a runspace, or a tracked background
  shell. Keep it open after the lane drains so the output stays readable.

If the reaper fires anyway, start Claude Code with
`CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1`, free commit by closing unused
VS Code windows, Edge, Docker's WSL VM, or idle agent sessions, and serialise
the two lanes' heavy gates.

### Recovering a claim orphaned by a killed architect

A killed lane window can leave its task `claimed`. Every lane iteration calls
`Reset-StaleClaims` before it claims the next task, so recovery needs no
hand-edit:

- the claim is reset as soon as the lane runner's PID recorded in
  `claimed_by_pid` is gone: the task returns to `pending` and is picked up
  again, or to `blocked` with `attempts exhausted after a stale claim` when
  its attempts are used up;
- a recycled PID delays that until `lease_minutes` has elapsed from
  `claimed_at`;
- `-Status` shows the claimed task with its lane, attempt count, and last
  error. Restarting the lane window, or waiting for an already-running lane's
  10-second idle poll, applies the reset; a task left `blocked` is retried with
  `-Unblock <id>`.

A killed architect can also leave a descendant alive: a hung `cargo test` keeps
its lib-test binary running after the architect dies, and that binary holds an
artifact under the lane's `target\`. Two mechanisms cover it. The architect runs
in a Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so closing
its handle on timeout or normal exit kills the whole descendant tree. Before
spawning the next architect the lane also runs a preflight sweep that stops
stale `flex_odbc-*`/`flex-odbc-*` processes whose image path is under its own
`target\`, logging each PID and path; it never touches another lane's processes
and no match is a no-op. A running lane runner picks up either change after its
next task through the runner-script reload; a primary checkout that is dirty or
on another branch logs that a restart is due instead.

## Commands

Each script has one job: `scripts/queue-runner.ps1` runs lanes and reports,
`scripts/queue-control.ps1` performs every operator queue mutation,
`scripts/queue-proposer.ps1` proposes work without writing the live queue,
and `scripts/queue-monitor.ps1` watches the lanes, repairs settled blocked
tasks through `queue-repair`, and tops up a drained lane through that proposal
path.

### Runner

`-QueueNumber 1|2` is required for a run, `-StopAfterCurrent`, and
`-GracefullyStop`; `-Status` and `-Progress` work without it.
`-Progress -QueueNumber N` filters the report to one lane. The stop sentinels
write only that lane's sentinel; they do not start a run.

`scripts/queue-runner.ps1` is the entry point: comment-based help, the
`[CmdletBinding()]` param block, `#requires`, state setup, the dot-sources of
`harness-invocation.ps1` and the nine function submodules under
`scripts/queue-runner/`, `$script:RunnerScriptHash = Get-RunnerScriptHash`,
`Invoke-QueueRunnerMain`, and the final
`if ($MyInvocation.InvocationName -ne '.') { Invoke-QueueRunnerMain }` guard.
The submodules hold only top-level function definitions and comments:
`queue-store.ps1` (queue I/O, locking, task lookup, settings),
`task-state.ps1` (task status, progress events, failure fingerprints),
`claude-invoke.ps1` (the `claude -p` child and job object),
`lane-loop.ps1` (lane worktree, claim/rebalance, reload and script hash),
`delivery.ps1` (checks, PR, conflict repair, push, delivery),
`triage.ps1` (blocked-task triage and repair routing),
`briefs.ps1` (architect and triage briefs),
`progress.ps1` (progress reports, summaries, status diagram), and
`selftest.ps1` (the `-SelfTest*` cases, including `-SelfTestSplit`).
`scripts/queue-control.ps1`, `scripts/queue-proposer.ps1`,
`scripts/queue-monitor.ps1`, and `scripts/audit.ps1` dot-source
`scripts/queue-runner.ps1` and still receive every function. Reload coverage
matches `scripts/queue-runner.ps1`, `scripts/harness-invocation.ps1`, and any
`scripts/queue-runner/*.ps1` submodule (`Test-RunnerScriptChanged`), and
`$script:RunnerScriptHash` hashes the entry point, the shared harness helper,
and every submodule. Lane runners are persistent shells, but they reload the
runner in place after a task (or while idle) when that hash changes on a clean
primary `main`; the operator only restarts a lane when the primary checkout is
dirty or on another branch, or to change the window's OS environment.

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

### Queue control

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
(default: the worktree containing the script): `fixture-committed` /
`fixture_committed` and `review-fix-done` record `commit` (HEAD), and
`reviewer-start` records `tip` (HEAD) and `status` (`git status --porcelain`,
normalized to `\n` line endings). Run the checkpoint from the task worktree so
the captured HEAD is the task branch tip, not the primary checkout's HEAD. The
runner's fixture-freeze and reviewer-tree guards read these fields.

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
shared row grid. Each lane keeps its dependency order and places its tasks on
the grid: a lane's first task at row 0, each next task one row below the
previous one, or three rows below when it transitively depends on it. Placement
is monotonic: a cross-lane dependent that would otherwise sit above its
provider is pushed down to the provider's row when that row is free in its own
lane, otherwise to the nearest free row below; one already below stays below. So
no dependent ever sits above a dependency and a multi-row edge keeps a free row
between its endpoints. Every task carries a
`[done]`/`[claimed]`/`[pending]`/`[blocked]` badge with the stage and attempt
count. A same-lane `|`/`v` connector appears
only between consecutive entries where the later task transitively depends on
the earlier one; independent tasks are listed with no connector, so adjacency
alone never implies a dependency. A cross-lane dependency is drawn in the
gutter between the columns: a `+` branch on the provider row, `|` risers
through the rows between, and a `+` corner with a `>`/`<` arrowhead beside the
dependent; when both endpoints share one row it is a single bare `-` run with
no riser. Only non-redundant cross-lane edges are drawn: when a dependent lists
both a provider and another dependency that already waits on that provider, the
implied edge is dropped and only the nearest provider on the path is linked.
The drawing uses only ASCII `|`, `+`, `-`, `<`, and `>`. The
`CROSS-LANE` text section survives only for an edge whose other endpoint is not
rendered, for example a dependency that `-QueueNumber` left out of the chains.
By default the diagram shows unfinished tasks plus the unfinished dependencies
they transitively wait on; a finished dependency is satisfied and hidden.
`-All` includes finished tasks and their edges, and `-QueueNumber N` keeps
the single-column lane N chain.

### Queue proposer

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

### Backlog audit (grooming)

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
surface is `docs/tracking/items/*/*.md`, `docs/tracking/items.csv`,
`docs/deferred/open.md`, `docs/deferred/archive/*.md`, `docs/deferred.md`, and
`docs/roadmap.md`; the
queue is add-only through `scripts/queue-control.ps1 -AddTask`. The wrapper
snapshots the write surface, runs `scripts/check-tracking.ps1 -RequireAllOpen`,
restores the snapshot on a lost prior id or broken invariant, commits only the
allowlisted paths on the audit branch, and never pushes. When the current
checkout is the primary checkout or on `main`, it runs in
`.worktrees/backlog-audit-run` on branch `feat/backlog-audit-run`. The backlog
dashboard's **Groom** button runs the scan, then this script, and shows the
status and log.

`docs/tracking/items/<YYYY-MM>/<id>.md` is the canonical store; `docs/tracking/README.md`
is the model. `docs/deferred/open.md` and `docs/deferred/archive/*.md`
are generated views: edit the item, then run `.\scripts\update-tracking.ps1`.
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
`scripts/check-backlog.ps1` keeps the deferred-view consistency checks.

```powershell
.\scripts\backlog-audit.ps1
.\scripts\backlog-audit.ps1 -WhatIf
.\scripts\audit.ps1 -Kind backlog
.\scripts\update-tracking.ps1
.\scripts\check-tracking.ps1
.\scripts\check-tracking.ps1 -SkipQueue
.\scripts\check-tracking.ps1 -SelfTest
.\scripts\check-backlog.ps1
.\scripts\check-backlog.ps1 -SkipQueue
.\scripts\check-backlog.ps1 -SelfTest
```

### Queue monitor

`scripts/queue-monitor.ps1` watches the managed lanes (both by default) and
does two things per pass:

- **Repair.** A task is a repair candidate when its status is `blocked` and the
  runner's triage has already settled it (`Test-TaskNeedsTriage` is false): an
  operator block, a triage `escalate`/`skip`/`defer`, an exhausted retry
  budget, or a settled `triage-invalid`. A task the runner is still triaging is
  never touched.
- **Mechanical pre-repair.** Before the queue-repair decision, the monitor
  looks backward for the candidate's last guard-block event.
  - A `fixture-freeze-blocked` block is replay-induced when the guard event's
    `detail` matches `fixture freeze: fixture commit <sha> is not an ancestor of
    <tip>`. A settled block's `last_error` is the triage escalate message, so
    the monitor reads the raw guard message from the progress event detail, not
    `last_error`. The
    monitor maps every recorded fixture commit, reviewer-start tip, triage-fix,
    and review-fix-done SHA through `Get-TaskReplayCommitMap` /
    `Get-ReplayedCommit`: each must be an ancestor of the branch tip or have a
    unique same-subject commit in `origin/main..<tip>`. When the map is
    complete it runs `scripts/check-fixture-freeze.ps1 -FixtureCommit <mapped
    fixture> -Head <tip> -RepoRoot <repo>`; only when that exits 0 does it call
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
  JSON verdict. On `fixed` it verifies the commit is a new commit on top of the
  task branch tip, touches no forbidden path (`.claude/`,
  `test-data/expected/`, `docs/test-specs/`, `proto/`, `.github/workflows/`),
  and leaves the worktree clean, then fast-forwards the task branch (or moves
  the ref when the branch is not checked out) and calls
  `scripts/queue-control.ps1 -Unblock <id>`. When the worktree is dirty after
  the commit (any tracked modification or untracked non-ignored file from
  `git status --porcelain`), the monitor refuses with
  `repair left uncommitted changes at <worktree path> (commit <short>;
  kept worktree and branch <temp branch>): <dirty paths>`, names every dirty
  path joined with `, ` and the first eight characters of the repair commit
  SHA, writes the refusal to `logs/queue-repair.log` and the pass line, and
  keeps the repair worktree and its temp branch for inspection (the task
  branch name when the repair ran directly on it). The monitor does not move
  the task branch: on the temp-branch path the task branch tip is unchanged,
  while on the `OnTaskBranch` path (no temp branch; the worktree was created
  directly on the task branch) the kept worktree holds the repair commit on
  the task branch. The queue is untouched, `-Unblock` is not called, and the
  repair attempt still counts against the budget. On `escalate`, `skip`, an
  invalid verdict, a timeout, or a failed verification the task stays blocked,
  the worktree and temp branch are removed, and the monitor backs off.
- **Refill.** Unless `-NoRefill` is passed, the pass tops up a lane whose
  runnable pending depth has drained. A lane's depth is the number of its
  `pending` tasks that `Test-TaskRunnable` accepts, so claimed, blocked, done,
  and dependency-blocked records do not count. When a lane's depth is at or
  below `-Threshold` (default `2`), the monitor runs
  `scripts/queue-proposer.ps1 -Lane <n> -Count <count>` and applies the result
  with `scripts/queue-control.ps1 -ApplyProposal <proposal> -AddsOnly` under
  the queue lock. It detects and applies; it never plans. The cooldown and
  zero-gain backoff state lives in the monitor process, so a watch-mode monitor
  does not rerun the proposer every pass.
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
  `{ pid, token, started_at }`. The monitor acquires it before the mechanical
  pre-repair path and before the queue-repair decision/attempt, re-reads the
  queue to confirm the candidate is still blocked, settled, and has the same
  fingerprint, and holds it across worktree creation, the `queue-repair` agent
  run, the task branch update, and the `queue-control.ps1 -MarkReady` or
  `-Unblock` call. It is released in `finally` on success, failure, skip, and
  dry-run paths, so no lock file remains. A second monitor that cannot acquire
  a lock whose owner pid is alive skips the candidate and logs
  `lane <n>: repair skipped <id> (repair lock held by pid <pid>)` without
  attempting a repair or changing the owner's lock file. A lock whose owner pid
  is dead, or whose `started_at` is older than the repair timeout plus five
  minutes (a reused pid), is stale: reclaiming takes the lock exclusively,
  verifies the stale pid/started_at under that handle, deletes only the verified
  lock, and retries acquisition, so two monitors cannot reclaim each other's
  fresh lock. An unreadable or empty lock is treated as held until it ages past
  that threshold. The repair cooldown and budget and the mechanical pre-repair
  path are unchanged.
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
  `.claude/agents/queue-proposer.md` (the rename in
  `docs/agent-changes/queue-proposer-agent.md` is applied) and fails before
  starting `claude -p` when the brief is missing.

### Proposals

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

### Grouped tasks and `closes`

A queue task's id is its tracking item id; do not invent a synthetic task id.
When grooming, group related tracking items into one parent item and submit
only the parent task. The parent carries an optional `closes` array of tracking
item ids of any kind (for example `["F34", "G5-12"]`). The parent item and its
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

### Script self-tests

The CI jobs `queue_runner_selftest` (name `Queue runner self-tests`) and
`scripts_selftest` (name `Script self-tests`, kept as a required check) run
in parallel on `windows-latest` with PowerShell 7 when the `changes` job
reports `scripts=true`: a pull request or push that touches `scripts/*`, and
the weekly schedule. `queue_runner_selftest` discovers
every `-SelfTest*` switch declared in `scripts/queue-runner.ps1`'s param block
(including `-SelfTestSplit`) and requires `-SelfTestFixtureFreeze` among them,
then runs every switch. `scripts_selftest` runs
`scripts/test.ps1 -SelfTestJobTimeout`, `scripts/queue-proposer.ps1 -SelfTest`,
`scripts/queue-control.ps1 -SelfTest`, `scripts/check-fixture-freeze.ps1
-SelfTest`, `scripts/pr-state.ps1 -SelfTest`,
`scripts/build-dev-bundle.ps1 -SelfTest`, and
`scripts/test-dev-bundle.ps1 -SelfTest`. It installs PSScriptAnalyzer
when absent and runs `Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity
Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1`; the settings
file sets `Severity = @('Error','Warning')` and lists each excluded rule with
a reason comment. The job must return no analyzer findings.

`scripts_selftest` is a required check on `main`, added to branch protection
after its first green run. The local gate runs the same queue-runner and
script self-tests; run
the commands in `docs/ai-assisted-development.md` §10.2 or the job's list
directly.

## CI check wait

Delivery waits for checks in two sequential budgets. Both default to the
queue-level `check_wait_minutes` (integer minutes, `15` when absent), so the
registration-plus-watch worst case is `2 x n` minutes:

1. **registration** — poll `gh pr checks <pr>` every 10 seconds until a check
   run appears; on expiry the task fails with
   `CI checks did not register for PR #<pr> within <n> minute(s)`;
2. **completion** — a fresh `n`-minute budget bounds
   `gh pr checks <pr> --watch --interval 10`; then `gh pr view <pr> --json
   statusCheckRollup` decides, and only an `Ok` rollup is merged. A timed-out
   watch is logged and is not treated as success by itself.

The rollup is the final verdict. A check that is still `IN_PROGRESS` or
`QUEUED` when the completion budget expires is pending, not failed: the runner
keeps polling the rollup every 10 seconds under a hard cap of **one more**
`n`-minute budget. Only a `COMPLETED` check with a non-success conclusion (or a
StatusContext `ERROR`/`FAILURE`) is a failure. If checks are still pending at
the hard cap, the task records `checks-failed` naming the pending checks and
the attempts policy chooses pending or blocked. This is what prevents a
green-in-progress build from losing an attempt.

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
re-samples without spending an attempt; the repair cycle reports an
unverified conflict as its own sentinel so the wait keeps polling rather than
failing. A verified conflict records a `pr-conflict` event naming the paths and
repairs the branch. When `origin/main`
advanced since the last successful repair's verified base tip, the conflict is
a race: the runner re-runs the replay without consuming a `conflict_repair_attempts`
attempt, up to the fixed race-retry bound of two, and records a distinct
race-retry progress and log detail (not `repair i/limit`). A mergeability
sample that stays UNKNOWN can add up to the fixed poll window of latency; the
configured `check_wait_minutes` budgets are unchanged. This check wait is the
backstop for a conflict that appears after the early PR probe or after review;
the early conflict probe below uses the same repair cycle and progress events.

Conflicting paths are computed locally with
`git merge-tree --write-tree --name-only --no-messages origin/main
origin/<branch>` after a `git fetch`, falling back to the local `<branch>` when
the remote ref does not exist; it writes tree objects but changes no worktree.
The output is read with `core.quotepath=false` and decoded as UTF-8 so a
non-ASCII conflicting path is not quoted, and merge-tree's non-zero conflict
exit still yields its stdout. `--no-messages` keeps `Auto-merging` and
`CONFLICT` diagnostics out of the path list. Repair is bounded by the queue
setting `conflict_repair_attempts`
(integer, `3` when absent, `0` disables), counted per delivery attempt. A
conflict that is a race — `origin/main` advanced during the check wait since the
last successful repair, or during a replay before the push — is re-run within
the same repair cycle without spending a normal attempt, bounded by the fixed
race-retry bound of two. A failed or exhausted repair blocks the task
immediately instead of retrying; the blocked-task recovery pass then decides
what to do. Each repair attempt works like this:

- before spawning the architect, the runner records the reviewed commit subjects
  and the current remote tip of the branch (`git rev-parse origin/<branch>`,
  after a fetch);
- the runner first tries `git merge origin/main` on the lane branch. A clean
  merge keeps every existing SHA, including the recorded fixture commit, as an
  ancestor. The runner pushes that merge when the reviewed subjects survive;
- when the merge conflicts, the runner leaves the merge in progress
  (`MERGE_HEAD` present) and starts `task-architect` in
  delivery-conflict-repair mode with the task record, the conflicting paths,
  and the rule that `git rebase`, `git merge`, `git cherry-pick`, `git reset`,
  `git update-ref`, `git checkout -B`, `git branch -f`, `git switch -c`,
  `git checkout -b`, and `git push` are denied;
- the architect spawns `task-coder` in its delivery-conflict-repair mode and
  passes the same steps. The coder runs `git fetch origin`, checks out the
  task branch, resolves each conflict in the in-progress merge keeping the
  reviewed slice content plus main's changes, runs `git add` on the resolved
  files, commits the merge, verifies with `cargo fmt --all -- --check` and a
  targeted `cargo check` for the touched crates, and reports the new branch
  tip. Neither agent runs `git merge` or pushes: the runner started the merge
  and owns the push;
- the architect (or the coder it spawned) never edits `test-data` baselines or
  changes specs or expectations
  so a check can pass, and never resolves a conflict by dropping reviewed
  code. A substantive conflict (spec, baseline, or protocol change) is reported
  instead of resolved;
- the runner verifies the replay before it pushes: the range
  `git rev-list --cherry-pick --right-only --no-merges origin/main...<branch>`
  must be non-empty and contain every recorded subject (cherry-pick preserves
  subjects). Merge commits are never reviewed commits: a triage
  conflict-resolution merge commit is excluded from the recorded subjects and
  skipped by the replay (`git rev-list --reverse --no-merges
  origin/main..<replay source>`), and a merge record is never reported missing.
  The same patch-equivalent range records the subjects before the
  repair, so a reviewed commit whose patch already landed upstream is not
  required: its replay is an empty pick that drops it. A reviewed commit whose
  changes `origin/main` already carries is upstream-subsumed: every line the
  commit removed is absent from `origin/main` and every line it added is
  present, allowing an upstream extension of the same added line. Its
  cherry-pick resolves to main's version (empty or already applied) and it is
  not required after replay. A zero agent exit
  whose branch lost a reviewed commit that is neither already upstream nor
  upstream-subsumed is treated as a failed repair, "reviewed commits missing
  after replay";
- when the task also carries a known deterministic `checks-failed` fingerprint
  and a bounded failed-CI excerpt, and the evidence is not substantive, the
  same architect/coder pass fixes that failure: it adds exactly one fix
  commit on top of the replayed commits, never amends a reviewed commit, and
  the runner runs the path-scoped gate on the final tip. The runner additionally
  verifies that the fix commit descends from the replay parent, is the only
  commit on top of it, touches no forbidden path, the worktree is on the task
  branch, and the tree is clean. The fix's changed paths are read raw
  (`core.quotepath=false`, NUL-delimited, `--no-renames`, UTF-8 decoded) so a
  non-ASCII or renamed forbidden path is refused. The single force-push then carries the replay
  plus the fix, saving one full CI round. A failed combined fix or gate leaves
  the task blocked for triage and is not pushed;
- before the leased push, the runner re-fetches `origin` and verifies with
  `git merge-tree --write-tree --name-only --no-messages` (UTF-8,
  `core.quotepath=false`) that the replayed local branch still merges cleanly
  with the refreshed `origin/main`. A conflict means `origin/main` advanced
  during the repair: the runner re-runs the replay agent within the same repair
  cycle, rebuilding the plan and brief from the refreshed `origin/main` (the
  remote branch tip lease source stays the fetched `origin/<branch>`), up to
  two race retries (three replay attempts). Exhausted retries fail naming the
  still-conflicting paths; a merge-tree exit above 1 fails closed. A successful
  repair records the verified `origin/main` tip as its base;
- only after that verification does the runner push, with the recorded remote
  tip as an explicit lease:
  `git push --force-with-lease=refs/heads/<branch>:<recorded tip> origin <branch>`.
  A remote branch that moved since the runner recorded it fails the lease
  instead of being overwritten; a failed lease is a failed repair and never
  drops reviewed code;
- a successful repair appends a `pr-repair` event and the attempt log, and the
  runner re-polls checks. A race retry records a distinct `pr-repair` detail
  (not `repair i/limit`); only non-race conflicts, or races past the bound,
  consume a `conflict_repair_attempts` attempt. An exhausted or failed repair
  records the reason and blocks the task.

Delivery also tolerates a reviewed tip that was rewritten after the early PR
push. The architect amends the implementation commit when a review fix lands,
so the local reviewed tip can be ahead of and behind `origin/<branch>` at the
same time. The delivery push is the fast path; when it is rejected the runner
fetches and classifies the divergence:

- local behind `origin/<branch>`: the lane fast-forwards with
  `git pull --ff-only origin <branch>` and retries the push;
- rewritten tip: every commit that exists only on the remote branch must have
  a local counterpart with the same parents and subject, the signature of an
  amended commit. The runner merges `origin/main` into the amended tip so
  existing SHAs stay ancestors, and force-pushes with the fetched remote tip
  as an explicit lease;
- replayed tip: a conflict-repair replay changes every parent, so the amend
  signature cannot match. Every remote-only commit must instead have a
  local-only counterpart with the same subject (the identity the replay
  verification uses), a patch that already landed on `origin/main` (the
  `git cherry` patch-equivalence check; an empty pick the replay drops), or be
  upstream-subsumed (every removed line absent from `origin/main`, every added
  line present, allowing an upstream extension of the same line). The runner
  confirms the replay still carries every reviewed subject and force-pushes it
  with the fetched remote tip as an explicit lease;
- any remote-only commit without one of these counterparts: the runner never
  forces and the delivery fails naming the commit it would drop.

The signatures recognize a tip amend and a cherry-pick replay. A
`gh pr update-branch` merge commit has neither a same-parents nor a
same-subject local counterpart and is classified as a divergence, which fails
safe rather than forcing.

A merge of `origin/main` that conflicts is aborted and the amended tip is
force-pushed unchanged, so the task-coder delivery-repair path above integrates main.
Each replacement records a `tip-replayed` delivery event.

GitHub does not re-run a pull request's merge-ref checks when its base branch
moves, so a PR cut or pushed before a `main` fix keeps the old failing run.
When checks fail on a branch that does not contain `origin/main`, delivery runs
`gh pr update-branch` once for the delivery, fast-forwards the lane worktree
with `git pull --ff-only origin <branch>`, records a `branch-updated` event,
and waits for the fresh run. An update that fails, or a genuine branch failure
after the update, still fails the delivery; the update is never retried within
the same delivery, and a missing remote branch or a failed fetch is treated as
up to date rather than as an update attempt.

The skeleton created by `scripts/queue-control.ps1 -AddTask` or
`-ApplyProposal` writes `check_wait_minutes = 15` and
`conflict_repair_attempts = 3`; an absent `conflict_repair_attempts` means `3`.
There is no per-run CLI override; change the queue settings instead. The
deterministic helper self-tests need no queue file or network:

```powershell
.\scripts\queue-runner.ps1 -SelfTestCheckWait
# thirteen PASS lines, then: all check-wait self-tests passed
.\scripts\queue-runner.ps1 -SelfTestTooling
# one PASS line per case, then: all tooling self-tests passed
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
# one PASS line per case, then: all graceful-stop self-tests passed
.\scripts\queue-runner.ps1 -SelfTestTriage
# one PASS line per case, then: all triage self-tests passed
```

### CodeQL test-only alerts

The standing operator approval of 2026-12-12 lets delivery auto-dismiss CodeQL
`rust/cleartext-logging` and `rust/hard-coded-cryptographic-value` alerts that
are provably test-only. The 2026-12-13 approval adds one shipped-code false
positive: `rust/cleartext-logging` at `tools/perf/src/lib.rs`, whose `serve()`
error path logs an internal error message, not a credential. It is dismissed
with reason `false positive`; any other rule or path in the perf tool still
needs human triage, and a test is never weakened to silence the scanner. The
path engages only when
the rollup's only failure is the code-scanning `CodeQL` check (the check run
named `CodeQL` with no Actions
workflow; the workflow's `Analyze Rust` job is a different check). Delivery then
lists the PR's open alerts with
`gh api --paginate 'repos/{owner}/{repo}/code-scanning/alerts?state=open&pr=<pr>'`
and dismisses nothing unless every listed alert:

- is attributable to this PR (`refs/pull/<pr>/merge` or `refs/pull/<pr>/head` in
  `most_recent_instance.ref`; anything else is ambiguous and refused);
- has rule id exactly `rust/cleartext-logging` or
  `rust/hard-coded-cryptographic-value`;
- is test-only: a path under `test-harness/tests/` or `sdk/abi-tests/tests/`, or
  a `sdk/` line inside an enclosing `#[cfg(test)] mod ... { ... }` block resolved
  conservatively from the lane worktree, or the 2026-12-13 exception
  `rust/cleartext-logging` at `tools/perf/src/lib.rs`.

A missing file, line 0 or a line past the end of the file, brace tracking that
cannot be resolved (an open string or comment, unbalanced braces), a path in
neither category, another rule, or another PR's ref refuses the whole set. Each
qualifying alert is dismissed with reason `used in tests` (or `false positive`
for the perf-tool exception) and a comment naming the standing approval; each
writes a `codeql-dismissed` progress event with the
alert number, rule, and `path:line`. The approved rule/path classes are listed
in `docs/security-review.md`; the per-alert audit trail is that progress event
plus the GitHub dismissal comment. Delivery then restarts the CodeQL analysis
(`gh run rerun --failed`, falling back to a full rerun) and resumes the check
wait instead of failing. A refusal, a failed listing or dismissal, or a failed
restart writes a `triage` event with the reason and keeps the existing behavior:
`checks-failed` and stop. `scripts/codeql-alerts.ps1` stays read-only.

## PR follow-up

After the PR is submitted, the runner starts `task-architect` in follow-up mode
with the PR number, the task record, the last CI conclusion, and a bounded
failed-CI excerpt. The follow-up is capped at 10 minutes. The architect runs
`scripts/pr-state.ps1` once (and `gh pr diff --name-only` only when asked for
changed paths), spawns `task-pr-watcher`, a read-only leaf with no shell, and
passes it that output; the watcher returns strict JSON:

```json
{"action":"merge|pending|repair|blocked|escalate",
 "reason":"...","evidence":"short","substantive":false}
```

The runner applies the verdict:

- `merge` and `pending` continue to the mechanical check wait, which re-reads
  the rollup and is the only path to the merge;
- `repair` runs the mechanical check wait first: the wait owns the CodeQL-only
  dismissal and the stale-base refresh, and a passing wait continues to the
  merge. When the failure survives, the runner routes the task to the architect
  repair brief (`pending` at stage `implemented`, one trailing
  `architect-repair` event) with the repair budget of one per distinct
  fingerprint and a hard cap of three, and returns a requeued delivery result
  that is neither done nor blocked. A refused route blocks with
  `PR follow-up requested repair for PR #<n>; repair refused: <reason>`;
- `blocked` and `escalate` block the task with
  `PR follow-up blocked/escalate ...`;
- a missing or unparseable verdict records a `pr-followup` event and falls back
  to the mechanical wait.

The follow-up child cannot edit files, push, create/merge/comment on the PR,
rewrite the branch, or mutate the queue. The runner still performs the merge.

### PR state helper

`scripts/pr-state.ps1` is the read-only helper for the PR watcher. Parameters:
`-PrNumber <n>` (required, positive), `-BudgetSeconds <n>` (default `300`),
`-IntervalSeconds <n>` (default `15`), `-GhPath <path>` (default `gh`), and
`-SelfTest`. It runs `gh pr checks <n> --watch --interval <interval>` under the
budget, then `gh pr view <n> --json
state,mergeable,mergeStateStatus,statusCheckRollup,url`, and prints one compact
JSON object:

```json
{"state":"green|pending|failed|conflict|closed|merged","mergeable":"MERGEABLE|CONFLICTING|UNKNOWN","failing":["check name"],"pending":["check name"],"url":"<url>"}
```

State precedence is `merged > closed > conflict > failed > pending > green`.
`failing` and `pending` are sorted unique check names. Exit codes: `0` for a
terminal state (`green`, `failed`, `conflict`, `closed`, `merged`), `3` when
the budget expires while checks are still pending, `1` when `gh` fails or its
output cannot be parsed, and `2` for invalid arguments. Exit code `3` still
prints the pending JSON line. `task-pr-watcher` has no shell
(`docs/agent-changes/reviewer-readonly-hooks.md`, applied in PR #1191); the
architect runs the helper once and passes its JSON to the watcher.

## G3-3 runner reliability

Queue agents do not rebase, replay, cherry-pick onto `origin/main`,
`git update-ref`, or recreate the branch. If the gate fails only because of
drift on `main`, they stop and report it. Low review findings are fixed in one
batch and do not start another reviewer pass; medium or higher findings, and
`security:` findings, still re-review. `scripts/gate.ps1` runs its docs
pre-checks concurrently with the Rust build (the test suite runs after the docs
checks finish), skips the Rust gate for
a docs-only or scripts-only diff (scripts-only runs the CI script self-tests;
`-Full` forces the full gate), runs the fixture-freeze check among its docs
checks, and reuses a prior green Rust tier when only
documentation or scripts changed since that green tree, and logs the reuse.
The cache `.local/gate-last-green.json` records per-tier results under
`tiers.rust` (with the top-level fields as a fallback); any Rust-surface path
(`sdk/`, `crates/`, `proto/`, `test-harness/`, `samples/rust-sample/`,
`test-data/`, `config/`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`,
and Rust-read docs) forces the full gate.


The G3-3 investigation, the five reliability changes landed from it, and the
remaining open items are in
`docs/agent-changes/g3-3-runner-reliability-followup.md`.

## Fixture freeze and reviewer tree check

`scripts/check-fixture-freeze.ps1` guards the frozen fixture surface
(`test-data/expected/`, `docs/test-specs/`, and
`tools/sqlserver-baseline/Scenarios/`). It has two modes and `-SelfTest`:

- `-FixtureCommit <sha>` checks the commits after the fixture commit up to
  `-Head <ref>` (default `HEAD`). An empty, missing, or unresolvable SHA fails
  closed. When the recorded SHA is not an ancestor of the head, the check
  remaps it by `git patch-id --stable` or by the frozen fixture files'
  contents on an ancestor commit, logs `fixture freeze: remapped fixture
  commit <old> to <new>`, and continues. A missing equivalent still fails
  closed. A changed frozen path
  is a violation unless every offending commit carries a `Fixture-Revision:`
  trailer line matching `^Fixture-Revision:[ \t]*\S`; a trailer on a different
  commit does not exempt the path. Commits reachable from `origin/main` are
  upstream, not the task's fixture revisions: a merge of `origin/main` brings
  upstream frozen-path changes into the range without a trailer, and a merge
  commit that takes an upstream parent's tree entry for the path unchanged is
  exempt. A merge resolution that changes the path relative to every upstream
  parent is the task's own change and still needs the trailer. Without a
  resolvable `origin/main` nothing is excluded (fail closed). Violations print
  `fixture freeze: <path> changed after fixture commit <short-sha> without a Fixture-Revision trailer`
  (short SHA is the first 12 characters), sorted ordinal, and exit 1. A clean
  run prints `fixture freeze passed (<n> files checked)` and exits 0.
- `-PrBase <ref>` is the CI rule. A changed `test-data/expected/*.json`
  requires either a scenario change under `tools/sqlserver-baseline/Scenarios/`
  or an added or removed `# query:` line in the diff of
  `test-data/expected/*.csv`; a `# name:` change alone does not satisfy it. An
  unresolvable base fails closed.
- `-SelfTest` runs the deterministic cases in temp repositories.

`queue-control.ps1 -Checkpoint` records `commit` at `fixture-committed` /
`fixture_committed` and `review-fix-done`, and `tip` and `status` at
`reviewer-start` (see the checkpoint fields above). The runner reads them in
two guards:

- `Test-FixtureFreezeForTask` resolves the task branch tip and runs
  `check-fixture-freeze.ps1 -FixtureCommit <recorded> -Head <task-branch-tip>`.
  A missing recorded commit fails with
  `no recorded fixture commit (fixture-committed event has no commit)`; an
  unresolvable task branch fails with `cannot resolve task branch '<branch>'`.
  A tooling fix task (`tooling_fix_for` set) skips the tester and fixture
  stages, so it has no fixture commit; the guard returns skipped/ok. Its diff
  is restricted to `scripts/` and `docs/` by the delivery guard. A task whose
  declared `touches` overlap no frozen path (for example an ADR task touching
  only `docs/adr/`) and that has no recorded fixture commit also skips the
  freeze; the guard returns skipped/ok with reason `task touches no frozen
  path`. Missing or empty `touches` fail closed, and a recorded fixture commit
  always runs the freeze check.
- `Test-ReviewerTreeUnchanged` compares the recorded `tip` with the task branch
  tip, and compares the recorded `status` with `git status --porcelain` when the
  worktree is at that tip. No `reviewer-start` event is skipped; missing fields
  fail with `reviewer-start has no recorded tip/status`; a tip change reports
  `tip <recorded> -> <branch-tip>`; a status change reports
  `working tree changed during review`. A `triage-fix` event recorded after the
  last `reviewer-start` whose `commit` is the task branch tip is accepted only
  when that commit differs from the recorded `tip` and the recorded `tip` is an
  ancestor of it (an amend or rebase is refused): the runner gated that commit
  and it advances the tip past the reviewed snapshot. When the recorded commit
  equals the recorded `tip`, the event does not bypass the working-tree status
  check.
  A `review-fix-done` or `operator-fixed` event recorded after the last
  `reviewer-start` is also accepted: when it records a `commit`, the branch tip
  must equal that commit, the commit must differ from the recorded `tip`, and
  the recorded `tip` must be an ancestor of it (an amend or rebase is refused);
  a legacy `review-fix-done` without a `commit` accepts only an immediate child
  of the recorded `tip` (one commit, not a later unrelated commit). An
  `operator-fixed` event (recorded by `-MarkReady` when an operator or the
  monitor's mechanical pre-repair path fixed the branch outside the queue)
  carries the branch tip as `commit` and is accepted like a `review-fix-done`
  with a `commit`. An unchanged tip, including a recorded commit equal to the
  recorded `tip`, still runs the working-tree status check.
  A `pr-link` event recorded by the runner after the last `reviewer-start`
  carries the docs-only commit that records the PR link in the closed tracking
  items; the branch tip must equal that commit and the recorded `tip` must be
  an ancestor of it. A later fix commit or catch-up merge on top of it is
  accepted by the same rules as above.
  A `review-fix-done` or `operator-fixed` before the last `reviewer-start` is
  ignored.
  The reviewer must use `$env:TEMP` for scratch files or clean them up, because
  untracked files count.

Both guards evaluate the task branch, not the lane worktree's current HEAD, so
a lane worktree left on another branch does not produce a false
`not an ancestor of HEAD` or tip-mismatch block. The status snapshot is only
compared when the worktree is at the task branch tip; the post-checkout guard
inside `Invoke-Delivery` verifies it after the branch is checked out.

Both guards run before the runner accepts `reviewed` or `pr_open` in the
post-architect path and the resumed delivery-stage path, and inside
`Invoke-Delivery` before any push, PR, or merge. On failure the runner blocks
the task with `last_error = 'fixture freeze: <reason>'` (a single
`fixture freeze: ` prefix, even though `check-fixture-freeze.ps1` output
already starts with it) or
`last_error = 'reviewer tree changed during review: <Reason>'` and appends a
`fixture-freeze-blocked` or `reviewer-tree-violation` progress event.

When the runner itself rewrites the branch — a delivery-time amended-tip
replay, a `replayed` push-state replacement, or a conflict-repair replay — it
re-records the progress: a conflict-repair replay re-records the replayed SHAs
after verification and the combined-fix gate pass but before the force-push, so
a failed push or retry does not leave stale SHAs. A retried delivery also
re-records them before the delivery guards run when the local branch is a
`replayed` tip of the pushed branch, when either the last `reviewer-start` tip
equals the branch tip (the reviewer reviewed the current tip) or the task
progress carries a runner-recorded replay marker (`pr-conflict`, `pr-repair`,
or `tip-replayed`) after the last `reviewer-start`; a manual rebase or amend
after review has no marker and is not re-recorded. `Sync-DeliveryBranch` records `tip-replayed` and
`Invoke-Delivery` re-records whenever it reports a replay/fast-forward detail
(amended-tip replay, `replayed` push state, behind fast-forward). Each
`fixture-committed` / `fixture_committed` `commit`, `triage-fix` `commit`,
`review-fix-done` `commit`, and `pr-link` `commit` that is no longer an ancestor of the branch tip is
matched by subject, then by `git patch-id --stable`, against the commits in
`origin/main..<branch-tip>` and updated to its rewritten counterpart when
exactly one commit matches. The last
`reviewer-start` `tip` moves to the new branch tip only when its recorded SHA
was rewritten and uniquely mapped; earlier `reviewer-start` snapshots are left
untouched. A missing or ambiguous subject match is left stale, so the guards
fail closed. A manual rebase or amend after review (the branch tip advanced
past the last `reviewer-start` tip) is not re-recorded; the architect must
re-checkpoint `fixture-committed` after a rebase/amend. Existing in-flight
tasks without the recorded fields fail closed
and block until the operator re-checkpoints or unblocks them.

## ADR grill

For an ADR task, the task architect runs `.claude/skills/adr-grill/SKILL.md`
and may spawn up to three read-only `adr-griller` children in parallel, one per
lens (`reference`, `code-impact`, `adversarial`). This is the one exception to
the one-child-at-a-time rule; the grillers are leaves and never edit, commit,
push, or merge. The architect answers the challenges, runs one counter-round,
writes `docs/adr/NNNN-...-grill-notes.md`, and runs
`.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`. An `open` challenge
is reported to the owner; it never blocks the task or the lane. The rule is
`.claude/rules/adr-process.md`.

## Triage and first response on block

Triage is on by default; `-NoTriageOnBlock` opts out for a deterministic run.
The runner starts one `claude -p --agent task-triage` per blocked task, in the
lane worktree, one child at a time, before the runner claims the next task, and
again right after a delivery or architect outcome leaves a task blocked. The
triage agent is the first responder: it may fix a mechanical failure itself, or
return `repair` for the runner to route to the architect. An operator block — a
task whose `last_error` starts with `operator block:` — is never triaged: only
`-Unblock <id>` returns it to the queue, and `-Done <id>` can finish it.

The triage child runs with
`--permission-mode acceptEdits` and may edit code, run builds/tests, and commit
on the task branch. The runner also passes a `--disallowedTools` list that
denies `git push`, mutating `gh pr` commands (`create`, `merge`, `comment`,
`ready`), branch rewrites (`reset`, `checkout -B`, `branch -f`), worktree
changes, and `queue-control`/`queue-runner` calls, so the child cannot push,
open/merge a PR, or mutate the queue even if it ignores the
brief. It may not hand-edit `.local/queue/tasks.json`, kill processes, or write
under `.claude/`. It may not change specs, baselines, protocol definitions, or
the CodeQL dismissal policy. Direct triage repair is limited to
`scripts/`, `docs/`, and configuration: a fix under `sdk/`, `proto/`,
`test-harness/src/bin/` (the mock), or `samples/` is implemented by
`task-coder`. `task-triage` is a leaf for mechanical/tooling diagnosis, never
for driver, mock, or sample code. The runner remains the sole mutator of the task
record and the gate authority; it applies the verdict under a fresh queue lock
after re-checking that the task is still blocked and still needs triage. The
verdict is strict JSON:

```json
{"action":"fix|retry|skip|defer|escalate|repair|tooling",
 "reason":"...","evidence":"short","commit":"<sha or empty>",
 "gate":"<one-line gate result>","substantive":false}
```

The runner is the information authority. The brief carries the compact task
record, the progress timeline, the tail of the task's attempt log,
`git status --short` and `git log --oneline -8` from the lane worktree, the
current branch tip, the last CI conclusion, and a bounded excerpt of the actual
failed CI log (fetched once by the runner with `gh run view --log-failed`).
When the block came from a merge conflict, it also carries the PR number and
branch, the latest `pr-conflict` paths and `pr-repair` detail, and the locally
detected conflicting paths.

While the child runs, the runner polls the task every 10 seconds and kills the
child's process tree as soon as the task no longer needs triage (an operator
`-MarkReady`, another verdict, or removal). A verdict that arrives after that
is dropped: when the task is no longer blocked, the drop is recorded as
`triage-abandoned` (or `triage-fix-abandoned` for a `fix`, naming the commit);
a blocked-but-settled task is logged only so its settling `triage` event stays
last. Before spawning, the runner checks whether the last `operator-fixed`
commit is an ancestor of a branch tip that moved after it on a reviewer-tree
violation; it records a settling
`triage escalate: operator-fixed commit <sha> is an ancestor of tip <sha>; re-run -MarkReady <id> with the current tip`
event instead of spawning another child.

- `fix` — the triage child repaired a mechanical failure
  itself. Only for a
  delivery-stage block (`reviewed` or `pr_open`). It must commit on the task
  branch and report the commit SHA; it may run narrow tests, but the runner is
  the gate authority and runs the gate on the committed tip in a child process.
  The gate is scoped to the fix's changed paths: a docs change gets 5 minutes
  and `gate.ps1 -Base origin/main` (its docs-only self-detection skips Rust), a
  scripts-only change (only `scripts/` and non-Rust-read `docs/`, with at least
  one `scripts/` path) gets 10 minutes and the same
  `gate.ps1 -Base origin/main` command (its scripts-only self-detection skips
  Rust and runs the CI script self-tests), a Java sample change gets 12 minutes
  and the CI test step
  `mvn -B -f samples/java-sample/pom.xml verify`, and anything else, including
  an empty or mixed list, gets the full D3 gate with 20 minutes. The runner
  also verifies that the commit exists, descends from the
  pre-triage tip (or is a pure commit-message amend of the tip: same tree and
  single parent, different message), is the branch tip, the worktree is on the
  task branch, the tracked tree is clean, and no forbidden path was touched
  (`.claude/`, `test-data/expected/`, `docs/test-specs/`, `proto/`,
  `.github/workflows/`). A workflow change is refused with a pointer to
  `repair`, so the architect/coder owns it. A `scripts/` path is allowed only when it overlaps the
  task's declared `touches` (so a tooling task can fix its own script), never
  for a normal task. A pure commit-message amend of the tip is accepted so a
  missing `Fixture-Revision:` trailer can be added without rewriting the tree;
  the runner scopes the gate to the amended commit's own paths (its diff
  against its parent) and re-records the `fixture-committed`,
  `review-fix-done`, `triage-fix`, and `reviewer-start` SHAs that pointed at
  the pre-amend tip, so the fixture-freeze and reviewer-tree guards pass. The
  `triage-fix` event carries `amend: true`. A triage fix may merge `origin/main` and then commit the
  fix on top, so the merge commit is not necessarily the tip. The runner
  fetches `origin` first and finds the newest merge commit on the first-parent
  chain in `OldTip..commit`; it treats only a non-first parent of that merge
  that is `origin/main` or an ancestor of it as the merged upstream base. Paths
  the merge brings in unchanged from that parent are excluded from the
  forbidden-path and `scripts/` checks, while the fix's own changes remain
  subject to them. A parent ahead of `origin/main` is not upstream, and a range
  with no merge commit (a non-merge or fast-forward commit) treats every path
  as its own. The fix's own paths are the net diff `OldTip..commit` plus paths
  in `mainParent..commit` that are also upstream, so a merge resolution that
  deletes an upstream path (or keeps a path upstream deleted) is still checked
  even when `OldTip..commit` is empty; the empty-change refusal applies only
  when both the net diff and the fix's own paths are empty and the fix is not
  a pure commit-message amend of the tip. A path is excluded
  only when it is upstream and its full tree entry (content and mode) is
  identical to the current `origin/main` tip, not merely to the merged parent:
  merging an old ancestor of `origin/main` cannot hide a path `origin/main` has
  since deleted. Without `origin/main`, every candidate path is the fix's own.
  A diff that cannot be read fails closed: an unreadable upstream diff excludes
  nothing, and an unreadable merge-changed diff treats every upstream path as
  the fix's own. Changed paths are read raw (`core.quotepath=false`,
  NUL-delimited, `--no-renames`, with git's stdout decoded as UTF-8 rather than
  the OEM console code page) so non-ASCII paths reach the checks and both sides
  of a rename are listed; a mode-only change, addition, or deletion is the
  fix's own. The runner gate is scoped to the union of the net changed paths
  and the fix's own paths, so it sees merge-resolution changes to upstream
  paths too.
  A green runner gate then sets the task to
  `pending` at stage `reviewed` with `attempts = 0` and records a `triage-fix`
  event; delivery pushes, opens/updates the PR, and merges. A refused fix
  records `triage escalate: fix refused: <reason>` with a settling `triage`
  event, so it is not respawned on every poll; a gate timeout or gate failure
  instead records `triage escalate: fix refused: <reason>; fix commit
  <full-sha> remains on <branch>`, so the queue never leaves the gated commit
  unnamed. If the task
  state changes while the gate runs, the runner records
  `triage-fix-abandoned` instead of applying the fix. The runner gates the
  committed tip and delivers it at stage `reviewed`.
- `retry` — reset to `pending` with `attempts = 0` and record
  `triage retry <n>/2: <reason>`. The runner counts prior `triage retry`
  entries and stops at two per task; a third draw records
  `triage retry budget exhausted: <reason>` and leaves the task blocked. A
  retry is refused when the last two `checks-failed` entries share a
  deterministic fingerprint on the current tip: the same tree and checks would
  only repeat the same failure.
- `skip` — keep the task blocked, set `last_error` to `triage skip: <reason>`,
  and record the verdict. A skipped task does not satisfy dependents.
- `defer` — leave it blocked, record `triage defer: <reason>`, and print a
  ready-to-paste `docs/deferred/open.md` entry (title, body, rationale) to stdout
  and the attempt log. The runner does not edit `docs/deferred/open.md`.
- `escalate` — leave it blocked, record the verdict, and print an operator
  note. The lane keeps running on the other queued tasks; the escalated task
  stays blocked until an operator unblocks it with `-Unblock <id>`. An
  escalation never kills a lane or child.
- `repair` — return a delivery-stage block to the architect for a dedicated
  repair run with the diagnosis, the CI excerpt, and the full task context.
  Allowed only
  when the task is blocked at `reviewed` or `pr_open` and records a
  machine-checkable failure signal: a `pr-conflict` event (the branch does not
  merge `origin/main` cleanly) or a delivery-failure fingerprint from a
  `checks-failed` event (the merged tree fails to build or test). A verdict
  with neither signal is refused, so a bogus `repair` spends no budget.
  The runner resets the task to `pending` at stage `implemented` with
  `attempts = 0`, clears the claim and `last_error`, and records an
  `architect-repair` event with detail
  `architect repair <n>/3: <reason>`; it does not append a trailing `triage`
  event. The repair architect is the authority: it may fix the failure itself
  or spawn `task-tester`, `task-coder`, and `task-reviewer`; it fast-forwards
  the branch, merge-forwards `origin/main`, runs the full D3 gate, commits the
  fix, checkpoints `review-fix-done` (recording the fix commit so the
  reviewer-tree guard accepts the repair tip), and checkpoints `reviewed` with
  `-Notes`. It does not push, open a PR, or merge. The budget is one repair per distinct failure signature, with a
  hard cap of three, counted only from `architect-repair` events and
  independent of `conflict_repair_attempts` and `pr-repair`. The same
  fingerprint is refused (`this failure signature was already repaired`), so a
  newly revealed, distinct CI failure gets a new repair while a loop cannot.
  A `repair` verdict whose evidence names a substantive spec, baseline, or
  protocol item (`test-data/expected/`, `function-baselines.json`,
  `query-baselines.json`, `docs/test-specs/`, `proto/`, or a spec/baseline/
  protocol conflict) is refused unless the verdict carries
  `"substantive": false`; marker matching ignores a marker inside a negated
  clause ("not a protocol conflict"). A refusal keeps the task blocked with
  `triage escalate: architect repair refused: <reason>` and a settling
  `triage` event.
  A repair run that exits without reaching `reviewed`/`done` (no change
  committed) or exits non-zero blocks the task once with an operator marker
  (`repair-no-fix` plus `blocked`, `last_error` starting `operator block:`)
  instead of retrying the same brief. The operator fixes the branch outside
  the queue and runs `-MarkReady <id>` to resume delivery from the marker.
- `tooling` — queue a runner or tooling hotfix and leave the blocked task for
  it to unblock. Allowed only when the task is blocked at `reviewed` or
  `pr_open`, the failure is in the runner or its tooling rather than the task's
  driver code, and no earlier `tooling-fix-queued` event spent the budget. The
  runner appends a `fix/tooling-<slug>-<n>` task whose `tooling_fix_for` is the
  blocked task's id, records `tooling-fix-queued`, and leaves the blocked task
  blocked. When that fix merges, delivery resets the original task to
  `pending` with `attempts = 0`, clears its claim and `last_error`, and
  records `tooling-fix-merged`. Delivery also sets the reload flag when any
  merged PR changed `scripts/queue-runner.ps1`, `scripts/harness-invocation.ps1`,
  or any `scripts/queue-runner/*.ps1` submodule, so a runner fix merged by a
  normal feature task is picked up too; the lane reloads from the primary
  checkout only when that checkout is clean and on `main` and the script hash
  actually changed. The same sync runs after every task and periodically while
  idle, so a merge by a human or another lane is picked up without waiting for
  a delivery. A `tooling` verdict whose evidence names a substantive spec,
  baseline, test-spec, protocol, or security-policy item
  (`test-data/expected/`, `function-baselines.json`, `query-baselines.json`,
  `docs/test-specs/`, `proto/`, a CodeQL dismissal, or a standing approval) is
  refused: the task stays blocked with
  `triage escalate: tooling repair refused: <reason>` and a settling `triage`
  event. Marker matching ignores a marker inside a negated clause ("not a
  `test-data/expected/` change"), as for `repair`. The fix task is limited to
  `scripts/` and `docs/`; delivery refuses
  its PR when the diff touches anything else, is empty, or edits a dismissed
  rule list or the standing approval, and a task that is itself a tooling fix
  never queues another. The hard budget is one tooling fix per task, counted
  only from `tooling-fix-queued` events.

### Delivery failure fingerprints

Every `checks-failed` event records a `fingerprint` (a hash of the sorted
failing check names and the normalized first failing assertion), the branch
`tip` that produced it, and a `kind` (`deterministic`, `check-wait`,
`stale-base`, or `unknown`). The task record mirrors `failure_signature`,
`failure_tip`, and `failure_kind`. The fingerprint excludes the branch tip, so
a repair that changes the tip but not the failure is recognized as the same
failure.

Before claiming a `pr_open` task, the runner compares the trailing two
`checks-failed` entries with the current tip. When both carry the same
`deterministic` fingerprint and the tip is unchanged, the runner records
`delivery-blocked-identical`, blocks the task, and does **not** spend another
attempt: re-running the same tree would only reproduce the same checks. The
task then goes to triage (or `fix`/`repair`). A different tip, a different
fingerprint, or a `check-wait`/`unknown` outcome does not trigger the guard.
`checks-failed` entries recorded before the last `tooling-fix-merged` event are
ignored: a runner fix changes the checks without changing the branch tip, so the
failures from before the fix no longer predict the next run. The guard also
treats a legacy `runner-reloaded` event as the same boundary; no current writer
emits it.

### Sensitive deliverables

A task whose `touches` overlap `.claude/` cannot run in a non-interactive lane:
the harness denies the write, and `Edit(**)` does not override it. Queue intake
(`queue-control.ps1 -AddTask` and `-ApplyProposal`) refuses such a task; pass
`-AllowSensitiveDeliverable` only to record an operator-applied task, which
stamps `sensitive_deliverable` and is still blocked by the runner's pre-claim
guard with an `operator block:`. The queue planner and proposer are told never
to schedule a `.claude/` deliverable; if the change is required, it goes in
the task's `notes` (or `docs/agent-changes/`) for the main session to apply.

An invalid or missing verdict is recorded as a `triage-invalid` progress event
with detail `triage invalid: ...` and changes no status, so a bad response
cannot move a task. Credential-shaped text is scrubbed from `last_error` and
triage details, and the `[claude-code:unrecognized_model]` banner is never used
as a failure reason. It is not a settled verdict, so a later poll may triage
the task again; after two consecutive `triage-invalid` events the runner
records a settling `triage` event so a persistently bad child is not respawned
on every poll. The guard that skips a blocked task whose latest progress entry
is `triage` keeps `skip`, `defer`, `escalate`, a refused `repair`/`fix`, and an
accepted `tooling` from spawning a child on every poll; a `retry`, an allowed
`repair`, or a `fix` re-claims the task, so its next block is triaged again.
Every verdict and triage stdout is appended to the task's attempt log, or to
`<task>-triage.log` in the queue logs directory when no attempt log exists.

## Locking contract

`.local/queue/tasks.json` is one file shared by both lane runners and every
operator or architect write through `scripts/queue-control.ps1`. Every
read-modify-write takes
`Enter-QueueLock`, an exclusive lock file (`tasks.json.lock`) beside the
queue, and re-reads the file after acquiring it:

- the claim loop (stale-claim reset, attempt exhaustion, lane selection, claim);
- every `scripts/queue-control.ps1` mutation: `-AddTask`, `-ApplyProposal`,
  `-Checkpoint`, `-SetLane`, `-Unblock`, `-MarkReady`, `-Block`, `-Done`, and
  `-Remove`;
- the delivery writes (`pr-submitted`, `stage: pr_open`, merged, delivery
  failure);
- `Set-TaskFailure` and the delivery progress events.

Task ids are slugs: letters, digits, `.`, `_`, and `-`. `-AddTask` and
`-ApplyProposal` reject `/` and other path separators because the attempt and
triage log filenames are derived from the id; the runner sanitizes that name as
a backstop.

`scripts/queue-proposer.ps1` reads the live queue without the lock and never
writes it.

The lock is never held across `git`, `gh`, or a `claude -p` call. Functions
called with the lock already held do not take it again. Every `Save-Queue`
write is temp-file-plus-move, so a reader sees either the previous or the next
complete file; with the lock, a lost update between the lanes is not possible.
The initial empty-queue skeleton is created under the lock by
`scripts/queue-control.ps1`.

Do not hand-edit `tasks.json`; use `scripts/queue-control.ps1 -Checkpoint`,
`-SetLane`, `-Unblock`, `-MarkReady`, `-Block`, `-Done`, `-Remove`, `-AddTask`,
or `-ApplyProposal`.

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
worktrees can deliver without contending for local `main`. The next task
branches from the freshly fetched `origin/main`, and the lane's environment
sync keeps the primary checkout's local `main` current as well (see
[Two worktrees, one queue](#two-worktrees-one-queue)).

The runner auto-merges everything else (queued tasks not touching
CODEOWNERS paths); a PR that touches a CODEOWNERS path waits for a human merge.
Outside the queue, the agent that opened the PR opens it and watches its checks
and does not merge; a human merges PRs that touch CODEOWNERS paths. An
out-of-band PR merged by an agent at the user's request uses the same
`gh pr merge --squash --delete-branch` method.

## Delivery overlap

The runner polls the task record every 10 seconds during the architect's run.
When the record reaches `stage: implemented`, the runner pushes the branch and
opens (or finds) the PR itself, records `pr` and a `pr-submitted` event, and
leaves the stage at `implemented`. Review then runs while CI works, instead of
after it. Right after recording the PR, the runner probes for a merge conflict
immediately with the local `git merge-tree` against the refreshed `origin/main`
(no GitHub mergeability poll in the architect poll loop). A probe error after
the PR is recorded is logged and reported as a clean early PR; the check-wait
backstop still catches the conflict later. If conflicting paths are found, the
runner stops the architect child (the kill-on-close job object and pipes are
cleaned up like a timeout abort), runs the same bounded conflict repair cycle
as the check wait (which re-probes with the local merge-tree rather than waiting
on GitHub mergeability), and, when the repair succeeds, the re-probe confirms
no conflict, or the repair cycle reports the `conflict-unverified` sentinel,
restarts the architect with the same brief and arguments so it resumes at
`stage: implemented` with the PR already set and spawns the reviewer on the
repaired branch. Only a confirmed conflict whose repair fails with any other
reason returns a failed result with that reason instead of restarting the child. The runner does
not merge early: `reviewed` is still the only stage that enters delivery, which
re-pushes any review fix, waits for the checks of that tip, repairs a conflict,
updates a stale branch, and waits again before the squash merge; the check-wait
conflict detection remains the backstop for conflicts that appear later. A
failed early submission is logged and retried on the next poll; delivery
repeats the push and PR lookup, so a missed or late submission costs only the
overlap.

The early event keeps the stage unchanged on purpose: a task that dies during
review stays at `implemented` and can never be merged without reaching
`reviewed`. `queue-control.ps1 -Checkpoint -Stage reviewed` refuses a task that
has not reached `implemented` (or `reviewed`/`pr_open`), so the architect cannot
skip the early PR submit by jumping from `fixture_committed` to `reviewed`.

Delivery records the PR link in the tracking items the task closes. The
architect closes the items before the PR exists and must not add a `- PR:`
line or a PR number to `status_text`. After the PR is open, `Update-TrackingPrLink`
adds `- PR: #NNNN` (and `- Task: <id>` for grouped children) to each terminal
item, appends `PR #NNNN` to `status_text`, sets `updated:`, regenerates the
views with `update-tracking.ps1`, validates with `check-tracking.ps1 -SkipQueue`,
and commits `Record PR #NNNN in tracking items` on the task branch before the
check wait; the runner pushes that commit so the checks run on the final tip.
A failed update or check restores the files and delivery continues without the
link. The `pr-link` progress event carries the commit SHA; the reviewer-tree
guard, catch-up merge, replay map, and amend records accept it. A PR merged
outside the runner skips delivery; `scripts/backfill-tracking-pr-links.ps1`
records the link for those items (`-Pr`, `-PrJson`, `-FromQueue`, `-DryRun`).

## Proposer and architect instructions

The proposer assigns `queue: 1` to implementation work (Phases 5, 7, and 8
code) and `queue: 2` to Phase 6 setup or Driver Manager work and Phase 8
documentation/test-spec tasks. It also emits `touches` for every task: the
repo-relative files or directory prefixes the slice will change. A task without
`touches`, or with a sibling that lacks them, is never rebalanced. The run-mode
architect brief carries the task's lane, the branch-from-`origin/main` rule,
the `scripts/queue-control.ps1 -Checkpoint` command against the absolute
queue path, and the fixture-freeze rule: a commit after the recorded fixture
commit that touches a frozen path must carry a `Fixture-Revision:` trailer or
the architect resumes the tester and re-checkpoints `fixture-committed`.

`.claude/agents/queue-proposer.md` (the rename in
`docs/agent-changes/queue-proposer-agent.md`, applied 2026-12-24),
`.claude/agents/task-architect.md`, and `.claude/commands/queue.md` are
harness-guarded. The proposer file carries the lane and `touches` rules; the
progress, lane/worktree, and `/queue next <lane>` edits in
`docs/agent-changes/agent-progress-contract.md` (applied 2026-12-11) and the
checkpoint, `-AddTask`, and `-Unblock` retargeting in
`docs/agent-changes/queue-checkpoint-command.md` (applied 2026-12-24) are in
`.claude/`. Only the remaining drafts are pending; a main session applies them
under `.claude/`. The runner briefs and this file carry the contract until
then.
