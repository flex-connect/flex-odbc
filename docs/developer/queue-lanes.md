# Queue lanes

The task queue can run in two parallel lanes so two independent tasks make
progress at the same time. A lane is a number on each task record; a lane
runner claims only its own lane.

Decision ids D1–D21 are in `docs/adr/0045-development-decisions.md`.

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
run in order. When the file sets do not decide, put implementation work on
lane 1 and documentation or test-spec tasks on lane 2. A re-plan keeps the
recorded lane of any task whose status is not `pending`, so a claimed task is
never reassigned.

`depends_on` is evaluated against the whole queue, not the lane. A lane-2 task
whose dependency is an unfinished lane-1 task stays unrunnable until that task
is `done`. The archived Phase 8 lane split is in
[queue-lanes-phase8-policy.md](../archive/queue-lanes-phase8-policy.md).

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

A lane runner with no runnable task sleeps 10 seconds, re-reads the queue,
and claims the next runnable task; `-Once` runs at most one task and exits.
See [queue-progress.md](queue-progress.md#idle-watching) for the idle line
and stop behavior.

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
Start each lane in its own standalone console window; the commands are in
[Starting the lanes](#starting-the-lanes).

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

Command reference, flags, self-tests, proposals, grouped tasks, and script
self-tests are in [queue-commands.md](./queue-commands.md).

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

### Conflict repair

A verified conflict during the check wait is repaired by a bounded cycle
(`conflict_repair_attempts`, default 3, 0 disables; a race retry is bounded
at two and spends no attempt). A failed or exhausted repair blocks the task.
The detection, repair steps, and divergence handling are in
[queue-triage.md](./queue-triage.md#conflict-repair).

### Delivery divergence and stale base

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
force-pushed unchanged, so the task-coder delivery-repair path in
[queue-triage.md](./queue-triage.md#conflict-repair) integrates main.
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

### Settings and self-tests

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
in `docs/developer/security-review.md`; the per-alert audit trail is that progress event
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
(`docs/archive/agent-changes/reviewer-readonly-hooks.md`, applied in PR #1191); the
architect runs the helper once and passes its JSON to the watcher.

## G3-3 runner reliability

The G3-3 investigation, the five reliability changes landed from it, and the
remaining open items are in
`docs/archive/agent-changes/g3-3-runner-reliability-followup.md`.

## Checkpoint fields

`queue-control.ps1 -Checkpoint` records `commit` at `fixture-committed` /
`fixture_committed` and `review-fix-done`, and `tip` and `status` at
`reviewer-start` (`git status --porcelain`, normalized to `\n` line
endings). The runner's fixture-freeze and reviewer-tree guards read these
fields; see
[queue-triage.md](./queue-triage.md#fixture-freeze-and-reviewer-tree-check).

## Fixture freeze and reviewer tree check

`scripts/check-fixture-freeze.ps1` guards the frozen fixture surface
(`test-data/expected/`, `docs/test-specs/`, and
`tools/sqlserver-baseline/Scenarios/`): a changed frozen path after the
recorded fixture commit needs a `Fixture-Revision:` trailer, and a changed
`test-data/expected/*.json` needs a scenario change or a `# query:` line. The
runner's `Test-FixtureFreezeForTask` and `Test-ReviewerTreeUnchanged` guards
block delivery with `fixture-freeze-blocked` or `reviewer-tree-violation`.
The check modes, guard rules, and re-recording behavior are in
[queue-triage.md](./queue-triage.md#fixture-freeze-and-reviewer-tree-check).

## ADR grill

For an ADR task, the task architect runs `.claude/skills/adr-grill/SKILL.md`
and may spawn up to three read-only `adr-griller` children in parallel, one per
lens (`reference`, `code-impact`, `adversarial`). This is the one exception to
the one-child-at-a-time rule; the grillers are leaves and never edit, commit,
push, or merge. The architect answers the challenges, runs one counter-round,
writes `docs/adr/grill-notes/NNNN-...-grill-notes.md`, and runs
`.\scripts\check-adr-grill.ps1 -BaselineRef origin/main`. An `open` challenge
is reported to the owner; it never blocks the task or the lane. The rule is
`.claude/rules/adr-process.md`.

## Triage and first response on block

Triage is on by default; `-NoTriageOnBlock` opts out for a deterministic run.
The runner starts one `claude -p --agent task-triage` per blocked task as the
first responder: it may fix a mechanical failure itself or return `repair` for
the runner to route to the architect. An operator block (`operator block:`) is
never triaged; only `-Unblock <id>` returns it to the queue. The verdicts
(`fix`, `retry`, `skip`, `defer`, `escalate`, `repair`, `tooling`), the fix
verification rules, failure fingerprints, and triage-invalid handling are in
[queue-triage.md](./queue-triage.md#triage-and-first-response-on-block).

## Locking contract

`.local/queue/tasks.json` is one file shared by both lane runners and every
operator or architect write through `scripts/queue-control.ps1`. Every
read-modify-write takes
`Enter-QueueLock`, an exclusive lock file (`tasks.json.lock`) beside the
queue, and re-reads the file after acquiring it:

- the claim loop (stale-claim reset, attempt exhaustion, lane selection, claim);
- every `scripts/queue-control.ps1` mutation: `-AddTask`, `-ApplyProposal`,
  `-Checkpoint`, `-SetLane`, `-Unblock`, `-MarkReady`, `-Block`, `-Done`,
  `-Remove`, and `-ExcludeSubItem`;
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

A lane worktree must not check out local `main`; create or resume the feature
branch from the remote tip:

```powershell
git fetch origin
git checkout -b <branch> origin/main   # or: git checkout <branch>
```

Delivery pushes the feature branch, opens or finds the PR, waits for checks,
and squash-merges with `gh pr merge --squash --delete-branch`. The runner
auto-merges queued tasks not touching CODEOWNERS paths; a CODEOWNERS PR waits
for a human merge. See [ai-assisted-development.md §8 Safety rails](./ai-assisted-development.md#8-safety-rails)
and [Delivery overlap](#delivery-overlap).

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

The proposer assigns lanes and emits `touches`; the architect brief carries
the lane, branch-from-`origin/main` rule, checkpoint command, and
fixture-freeze rule. The rules live in `.claude/agents/queue-proposer.md`,
`.claude/agents/task-architect.md`, and `.claude/commands/queue.md`.
