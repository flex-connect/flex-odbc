<#
.SYNOPSIS
Durable, out-of-process driver for the flex-odbc task queue, in one or two
lanes.

Each task runs in a fresh `claude -p` process, so the model starts with an
empty context window. That process holds the architect role for one task and
spawns only task-tester, task-coder, and task-reviewer: one subagent level,
never grand-subagents. It stops at `stage: reviewed`; the runner then performs
the mechanical delivery (push, PR, CI, squash merge).

Every task record carries an integer `queue` lane (1 or 2; an absent field is
lane 1). A run claims only pending tasks in its own lane and still evaluates
`depends_on` against the whole queue. An idle lane may move one runnable
pending task from the other lane when the task's declared `touches` are
disjoint from every other unfinished task there. Lane N always runs in its own
linked worktree, `.worktrees\lane<N>`, created detached at `origin/main` when
missing; the primary checkout is never used for lane work. Both lanes take the
same absolute `-QueuePath`, because the default resolves under the checkout the
script is run from. Every
queue read-modify-write the runner performs takes `Enter-QueueLock`, so the
lanes and the architect's `scripts/queue-control.ps1 -Checkpoint` calls cannot
lose an update. A run with nothing runnable sleeps 10 seconds and re-reads the
queue, so a lane stays up until it is stopped and picks up tasks that become
runnable later (a dependency completing, an unblock or lane move from
`scripts/queue-control.ps1`, or a newly proposed and applied task); `-Once`
exits after one task. A run
stops cleanly with a lane-scoped `lane<N>.stop` sentinel beside the queue file
(written from another shell by `-StopAfterCurrent` or `-GracefullyStop`) or
Ctrl+C: it finishes the in-flight task and its delivery before exiting. See
docs/developer/queue-lanes.md.

The queue lives under `.local/queue/` at the repository root: git-ignored,
outside `target/` so `cargo clean` leaves it alone, and not under `.claude/`,
which the harness guards against writes. A task is killed at
`task_timeout_minutes`; a stage that makes no queue checkpoint for
`stage_timeout_minutes` is killed earlier. Each attempt writes a log under
`.local/queue/logs/`.

Progress is published through each task's optional `progress` array: the
architect appends an event after every stage transition through
`scripts/queue-control.ps1 -Checkpoint`, task-coder appends its sub-stage events
the same way, and the runner prints new entries during its 10-second poll and
appends its own delivery events. See docs/developer/queue-progress.md.

`-Progress` prints an offline timing report: every interval between consecutive
progress events, the fixture/coder/review/delivery totals, and whether the
task's merged commit touched `samples/`. It reads the local queue and local git
history only; no network or `gh`. A task with a `checks-failed` event also gets
one `checks:` line that classifies each delivery failure as `real` (a recorded
fix recovered it), `retried` (a rerun or flake recovered it), `check-wait` (a
pending or no-rollup event the old runner treated as failed), `superseded` (an
unresolved failure on a retired check context), or `open` (an unresolved
current-context failure), plus a `checks summary:` line that separates
first-run real failures from retries and flakes.

.NOTES
`-QueueNumber 1|2` is required for a run and for `-StopAfterCurrent` and
`-GracefullyStop`; `-Status` and `-Progress` work without it. Propose work with
`scripts/queue-proposer.ps1` and mutate the queue with
`scripts/queue-control.ps1`.
A run resolves lane N under `.worktrees\lane<N>` of the primary checkout.
`-Status` lists unfinished tasks (pending, claimed, blocked); add `-All` to
include finished tasks. `-Status -QueueNumber N` filters to one lane;
`-Progress -QueueNumber N` filters the report the same way. Add `-Diagram` to
draw lane 1 and lane 2 as side-by-side columns on one shared row grid: each lane
keeps its dependency order, a cross-lane dependent that would otherwise sit above
its provider is pushed down to the provider's row when that row is free in its
own lane, otherwise to the nearest free row below (one already below stays
below), so its ASCII connector is a short run or bend (only `|`, `+`, `-`, `<`,
and `>`); a within-lane dependency keeps the `|`/`v` connector. Status badges
stay on each task. A cross-lane edge implied by another dependency path is not
drawn, so only the nearest provider on each path is linked. A cross-lane edge is
listed as text only when one endpoint is not rendered. Without `-All` it shows
unfinished tasks and the unfinished dependencies they transitively wait on.

Every operator queue write outside a run lives in `scripts/queue-control.ps1`:
`-AddTask`, `-ApplyProposal`, `-Remove`, `-SetLane`, `-Block`, `-Unblock`,
`-Done`, and `-Checkpoint`. Each takes the shared lock, re-reads the queue,
updates only what it owns, and saves atomically. `-AddTask` and
`-ApplyProposal` create the default queue skeleton when the file is missing.
Do not hand-edit `tasks.json`.

When an attempt ends, the runner prints its wall-clock runtime and the same
setup/fixture/coder/review/delivery totals as `-Progress`, computed by one
shared helper.

Pass the same absolute `-QueuePath` from every lane worktree. It selects the
shared queue file, its `tasks.json.lock`, and its `logs/` directory; a relative
path would resolve inside each worktree's own checkout. The runner may be
launched from either checkout (lane N is resolved from the primary checkout via
`git rev-parse --git-common-dir`), but an omitted `-QueuePath` defaults to the
queue beside the script, which in a lane worktree is that worktree's own
`.local/queue/`. Always pass the absolute primary-checkout path so both lanes
and every `scripts/queue-control.ps1` write see one queue.

Start each lane in its own standalone `pwsh` or Windows Terminal window from
the primary checkout, outside VS Code and the Claude Code session:

    .\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath <absolute queue path>
    .\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath <absolute queue path>

Do not start a lane as a Claude Code background shell: the harness tracks it,
and its memory-pressure reaper can stop the runner and the in-flight `claude -p`
architect with it, leaving the task claimed. Start Claude Code itself with
`CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1` if the reaper fires anyway. A
claim orphaned by a killed architect needs no hand-edit: every lane iteration's
`Reset-StaleClaims` resets it once the runner PID in `claimed_by_pid` is gone
(or after `lease_minutes`), returning the task to `pending`; a task left
`blocked` is retried with `scripts/queue-control.ps1 -Unblock <id>`.

Delivery waits for CI in two sequential budgets: first for a queued check run
to register, then a fresh budget for it to finish. Each is
`check_wait_minutes` (default 15) from the queue. Only completed non-success
conclusions fail; a check still IN_PROGRESS or QUEUED when the completion
budget expires keeps waiting under a hard cap of one more
`check_wait_minutes`, then fails with the pending names. The rollup verdict,
not the watch exit code, decides the merge.

Blocked-task recovery is a triage first response by default. A
`claude -p --agent task-triage` in acceptEdits mode returns a strict JSON verdict
`{"action":"fix|retry|skip|defer|escalate|repair|tooling","reason":"...",
"evidence":"...","commit":"...","gate":"...","substantive":false}` and the
runner, the sole mutator, applies it under a fresh queue lock. The child also
gets a `--disallowedTools` list for push, `gh pr`, branch rewrites, worktrees,
and queue-control/runner calls. Triage receives the task record, progress
timeline, attempt-log tail, git state, current tip, and the failed CI log
excerpt; for a delivery-stage block it may repair a mechanical failure itself,
commit, and return `fix` (the runner verifies the commit descends from the
pre-triage tip, is the branch tip, the worktree is on the branch, the tracked
tree is clean, and the paths are allowed, then runs the full gate itself and
delivers). It may also
return `retry` (hard budget of two), `skip`, `defer` (prints a ready-to-paste
docs/tracking/items/<YYYY-MM>/<id>.md entry), `escalate` (operator note; the lane continues),
`repair` (routes a delivery-stage block with a recorded `pr-conflict` event
or delivery-failure fingerprint back to the architect with the diagnosis and
context; the architect fixes it itself or spawns subagents; without such a
signal it is refused), or `tooling` (queues one fix/ task). The architect
repair budget is one per
distinct failure signature with a hard cap of three, independent of
`conflict_repair_attempts`; the same fingerprint is refused, and a verdict
naming a substantive spec, baseline, or protocol item is refused unless the
verdict explicitly marks it non-substantive. A retry is refused when the last
two `checks-failed` entries share a deterministic fingerprint on the current
tip; the runner also blocks such a task before claiming it, without spending
an attempt. Triage runs after a delivery or architect block and at the top of
each iteration. `-NoTriageOnBlock` opts out for a deterministic run. Two
consecutive invalid verdicts settle the task without spawning another triage
child. The runner kills the child when the task stops needing triage, and
records a settling `triage escalate` event instead of spawning when an
`operator-fixed` commit is an ancestor of a moved tip on a reviewer-tree
violation.

While checks are waited for, the runner polls PR mergeability. GitHub reports
`mergeable: UNKNOWN` while it recomputes after a push, so the runner polls that
state for a bounded fixed window (60 seconds at 10-second intervals, not a
queue setting) and never treats it as a conflict. A CONFLICTING PR stops the
wait immediately, but only a conflict verified with a refreshed local
`git merge-tree` (which changes no worktree) spends an attempt: the runner
records a `pr-conflict` event naming the paths and repairs the branch. A report
with no local paths is not a conflict and records nothing; a conflict seen
between that check and the repair records `pr-conflict-unverified`, waits one
poll interval, and re-samples without consuming `conflict_repair_attempts`. The
local check merges `origin/<branch>` (falling back to the local branch) with
`git merge-tree --write-tree --name-only --no-messages`, so diagnostics are
never mistaken for paths. A fresh `claude -p` repair agent then replays the
reviewed branch commits onto `origin/main`, reports the new tip, and does not
push (the agent's allowlist does not cover the force-push form). Before
spawning it, the runner resolves the remote tip (`git rev-parse origin/<branch>`
after a fetch), records the reviewed commit subjects from that tip, and tells
the agent to replay from it rather than from the local branch tip, so a commit
that exists only on the remote branch is never dropped. Merge commits are not
reviewed commits: a triage conflict-resolution merge commit is excluded from
the recorded subjects and skipped by the replay
(`git rev-list --reverse --no-merges origin/main..<replay source>`). When the
task also has a known deterministic `checks-failed` fingerprint and a bounded
CI excerpt (and the evidence is not substantive), the agent adds one fix commit
on top of the replay; the runner validates that single commit, its paths, and
the worktree, runs the full gate, and the same force-push carries the replay
plus the fix. After a zero exit it requires a non-empty replay that still
contains every recorded subject, then re-fetches `origin` and verifies with
`git merge-tree --write-tree --name-only --no-messages` (UTF-8,
`core.quotepath=false`) that the replayed local branch still merges cleanly
with the refreshed `origin/main`. A conflict means `origin/main` advanced
during the repair: the replay agent re-runs within the same repair cycle,
rebuilding the plan and brief from the refreshed `origin/main` (the remote
branch tip lease source stays the fetched `origin/<branch>`), up to two race
retries (three replay attempts). Exhausted retries fail naming the
still-conflicting paths; a merge-tree exit above 1 fails closed. It then
force-pushes with the remote tip as an explicit lease. A failed lease is a
failed repair, never a plain push. A conflict seen during the check wait after
a successful repair is a race when `origin/main` advanced since the repair's
verified base tip: the replay re-runs without spending an attempt up to the
same two-retry bound and records a distinct race-retry progress/log detail.
Repair is bounded by `conflict_repair_attempts` (default 3, per delivery
attempt). An exhausted or failed repair blocks the task immediately, regardless
of remaining attempts, and the triage pass decides what happens next.

Delivery also tolerates a reviewed tip rewritten after the early PR push. The
architect amends the implementation commit when a review fix lands, so the
local reviewed tip can be ahead of and behind `origin/<branch>` at once. A
plain push stays the fast path; when it is rejected the runner fetches and
classifies the divergence: a local branch behind its remote ref is
fast-forwarded; a rewritten tip (every remote-only commit has a local
counterpart with the same parents and subject) is replayed onto `origin/main`
and force-pushed with the fetched remote tip as the lease; any remote-only
commit without that counterpart is never dropped and fails the delivery. A
replay that conflicts with `origin/main` is abandoned and the amended tip is
pushed unchanged, leaving main integration to conflict repair. Every
replacement records a `tip-replayed` event.

`-SelfTestCheckWait` runs the thirteen check-wait self-tests (no queue file or
network) and exits 0 on success, 1 on failure. `-SelfTestRebalance` runs the
lane-rebalance self-tests the same way, `-SelfTestLaneWorktree` runs the
lane-worktree self-tests against a throwaway repo under `%TEMP%`,
`-SelfTestRepair` runs the repair-replay and delivery-push self-tests against a
throwaway repo under `%TEMP%`, including a remote-only commit ahead of the
local branch, an amended reviewed tip, a genuine divergence, a stale lease, and
a triage-style merge commit excluded from the reviewed commits,
`-SelfTestTooling` covers the diagram, attempt-summary, claude usage parsing
and accumulation, delivery-checks
classification, CodeQL test-alert dismissal, delivery follow-up repair routing
(`Invoke-ArchitectRepairRoute`, the parser's `substantive` flag, and the
brief's repair route), the path-scoped triage gate (`Get-TriageGatePlan`), the
triage fix refusal detail (`Format-TriageFixRefusalDetail`), conflict-path,
conflict-state, conflict-repair race budget and detection, task-branch-gate,
replay-subject-gate, architect-repair distinct-signature budget and
failure-signal precondition,
triage-fix gate, identical-delivery guard, runner-script reload,
save-queue retry, sensitive-deliverable, credential-hygiene, and
normal-mode-denylist helpers.
`-SelfTestTriage` runs the blocked-task-recovery and PR-follow-up self-tests
(the triage budget guard, verdict parsing, repair and fix routing, the
follow-up brief and verdict, the recovery and repair brief role boundaries,
and the triage log path) the same way,
and `-SelfTestGracefulStop` covers the pure drain decision and the lane-scoped
sentinel path. `-SelfTestProcessReap` covers the architect job object (a
grandchild that outlives its parent and dies when the handle closes) and the
lane preflight sweep against throwaway `%TEMP%` directories.

A run stops in two ways. A `lane<N>.stop` file beside the queue —
`Join-Path (Split-Path -Parent $QueuePath) 'lane1.stop'` — is checked every
iteration, including while idle; the runner prints that it is draining, removes
the file, and exits after the in-flight task and its delivery complete. Write
it from another shell with `-QueueNumber N -StopAfterCurrent` (or
`-GracefullyStop`); those switches only write the sentinel and exit. The other
lane's file is ignored and left in place. Ctrl+C drains the same way: the first
press prints `finishing <task-id> then exiting; press Ctrl+C again to abort`
and the second press aborts. The handler never kills the architect process or
abandons a claimed task, and delivery always completes before exit. A
hard-killed claim is reclaimed after `lease_minutes` or once the owner PID is
gone; a clean drain leaves no claim. Use `-Once` for a bounded one-task run.

A lane runner creates its branch from `origin/main` (`git fetch origin` then
`git checkout -b <branch> origin/main`) and never checks out local `main`.
A task branch is `feat/<slug>` for feature work or `fix/<slug>` for a tooling
hotfix; claim and delivery reject every other prefix, so a hotfix PR can be
delivered by the queue instead of being left open outside it. Delivery merges
from the task branch, then fetches; it leaves the worktree on the task branch,
so two worktrees can deliver safely. Before merging, delivery compares the base
branch's required check contexts with the checks the PR reports. A branch cut
before a `ci.yml` job rename reports the old names, so the required contexts
never appear and GitHub holds the PR BLOCKED while every reported check passes;
delivery then updates the branch once, waits for the new run, and fails with
the absent context names if they still never report. Separately, when a check
fails on a branch that does not contain `origin/main` (its merge-ref run
predates a main fix), delivery updates the branch once, fast-forwards the lane
worktree, and waits for the fresh run; an update that fails, or a failure
after the update, still fails the delivery.

The per-machine, git-ignored `.claude/settings.local.json` must allow Agent,
Skill, repo-scoped Write/Edit, and git add/commit/checkout/fetch/pull. The
runner itself runs in the user's shell, so its git push and gh calls need no
model permission. `claude -p` denies anything else. A lane worktree is seeded,
and kept in sync, from the primary checkout's copy.

A long-running lane keeps itself current without an operator restart. At
startup, after every task, and periodically while idle, it fast-forwards the
primary checkout's `main` branch to `origin/main` (when the primary is clean
and on `main`, or updates the local `main` ref without touching the working
tree when the primary is on another branch), refreshes the lane worktree's
`.claude/settings.local.json` from the primary, and reloads the runner in
place when the hash of `scripts/queue-runner.ps1`, `scripts/harness-invocation.ps1`,
or any `scripts/queue-runner/*.ps1` submodule changed. A dirty primary or one
on another branch is left alone and logs once that a restart is due. OS
environment variables of the lane window are still fixed at process start;
restart the window to change them.

The progress event contract is docs/developer/queue-progress.md; the runner brief carries
it to the task architect.

The runner is split into this entry point (help, param block, state setup,
dot-sources, `Invoke-QueueRunnerMain`, and the final guard) plus nine
dot-sourced function submodules under `scripts/queue-runner/`:
`queue-store.ps1`, `task-state.ps1`, `claude-invoke.ps1`, `lane-loop.ps1`,
`delivery.ps1`, `triage.ps1`, `briefs.ps1`, `progress.ps1`, and
`selftest.ps1`. `scripts/queue-control.ps1`, `scripts/queue-proposer.ps1`,
`scripts/queue-monitor.ps1`, and `scripts/audit.ps1` dot-source this entry
point and still receive every function. `-SelfTestSplit` verifies the split
structure, dot-source contract, and reload coverage.

.EXAMPLE
.\scripts\queue-runner.ps1 -QueueNumber 1
.\scripts\queue-runner.ps1 -QueueNumber 2 -Once
.\scripts\queue-runner.ps1 -QueueNumber 1 -StopAfterCurrent
.\scripts\queue-runner.ps1 -QueueNumber 1 -GracefullyStop
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Status -All
.\scripts\queue-runner.ps1 -Status -QueueNumber 2
.\scripts\queue-runner.ps1 -Status -Diagram
.\scripts\queue-runner.ps1 -Progress
.\scripts\queue-runner.ps1 -Progress -QueueNumber 1
.\scripts\queue-runner.ps1 -QueueNumber 1 -NoTriageOnBlock
.\scripts\queue-runner.ps1 -SelfTestCheckWait
.\scripts\queue-runner.ps1 -SelfTestRepair
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestTriage
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
.\scripts\queue-runner.ps1 -SelfTestProcessReap
.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze
.\scripts\queue-runner.ps1 -SelfTestSplit
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) '.local\queue\tasks.json'),
    [string]$ClaudePath = '',
    [int]$QueueNumber = 0,
    [switch]$SelfTestCheckWait,
    [switch]$SelfTestRebalance,
    [switch]$SelfTestLaneWorktree,
    [switch]$SelfTestRepair,
    [switch]$SelfTestTooling,
    [switch]$SelfTestTriage,
    [switch]$SelfTestGracefulStop,
    [switch]$SelfTestProcessReap,
    [switch]$SelfTestFixtureFreeze,
    [switch]$SelfTestSplit,
    [switch]$NoTriageOnBlock,
    [switch]$StopAfterCurrent,
    [switch]$GracefullyStop,
    [switch]$Once,
    [switch]$Status,
    [switch]$All,
    [switch]$Diagram,
    [switch]$Progress
)

#requires -Version 7

$ErrorActionPreference = 'Stop'
# A caller (for example an agent harness) may export GIT_DIR or GIT_WORK_TREE;
# git -C would then ignore -C and operate on the caller's repository instead of
# the repository selected by -RepoRoot.
foreach ($gitEnvName in @('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_COMMON_DIR', 'GIT_PREFIX')) {
    Remove-Item -Path "Env:$gitEnvName" -ErrorAction SilentlyContinue
}
# The bounded pipe drain is shared with the harness launcher: both read a
# redirected pipe whose write end a descendant can keep open after exit.
. (Join-Path $PSScriptRoot 'harness-invocation.ps1')
$script:LogPath = ''
$script:PrCommitCache = @{}
$script:CiExcerptCache = @{}
$script:DrainRequested = $false
$script:InterruptCount = 0
$script:CurrentTaskId = ''
$script:TriageEnabled = -not [bool]$NoTriageOnBlock
# A delivery-stage block whose branch merges origin/main cleanly but whose
# merged tree fails to build or test is repaired by the architect. The budget
# is per distinct failure signature, with a hard cap so a repeated failure
# cannot loop. It is independent of `conflict_repair_attempts`.
$script:ArchitectRepairLimit = 3
# A checks-failed event records a fingerprint of the failing checks and the
# first failing assertion, plus the tip that produced it. Two consecutive
# identical fingerprints on an unchanged tip mean a retry would only repeat the
# same failure, so the runner blocks the task and lets triage/repair handle it.
$script:IdenticalDeliveryFingerprints = 2
# Bounded CI excerpt attached to triage and repair briefs.
$script:CiExcerptMaxChars = 3000
# A delivery-stage block whose failure is in the queue runner's own tooling
# queues at most one fix/ task, independent of the architect and conflict
# repair budgets.
$script:ToolingRepairLimit = 1
$script:ReloadCheckPending = $false
# The lane syncs the primary checkout's main branch, its own settings, and the
# runner script hash after every task, at startup, and periodically while idle.
$script:EnvironmentSyncPending = $true
$script:LastEnvironmentSync = [DateTime]::MinValue
$script:EnvironmentSyncIntervalSeconds = 60
$script:LastRestartNoticeHash = ''
$script:LastSyncFailure = ''
# Set when the architect job-object P/Invoke type has been added; the type is
# loaded lazily so dot-sourcing this file does not compile it.
$script:FlexJobObjectTypeLoaded = $false

# GitHub reports mergeable UNKNOWN while it recomputes after a push. These are
# fixed script constants, not queue settings.
$script:MergeConflictWaitSeconds = 60
$script:MergeConflictPollSeconds = 10
# A conflict repair replay is re-run within the same repair cycle when
# origin/main advanced during the replay or the check wait. Fixed constant, not
# a queue setting; the race retry does not spend a conflict_repair_attempts
# attempt until the bound is exhausted.
$script:ConflictRepairRaceRetries = 2

# Delivery-check classification for `-Progress`. It reads only the task's
# progress events (no network, no gh). Each checks-failed event falls into one
# category, in this precedence:
#   check-wait  - the detail is a pending outcome (no rollup, or IN_PROGRESS/
#                 QUEUED/PENDING/EXPECTED); the old runner treated the
#                 completion-cap pending state as a failure.
#   real        - a recorded remediation event (coder/architect/review/gate/
#                 fixture/ci-fix/resume/operator-handback) follows the failure
#                 and a later checks-passed or merged recovers the PR.
#   retried     - a later checks-passed or merged recovers the PR with no
#                 recorded remediation between: a flake or a plain rerun.
#   superseded  - no recovery, and every failing context is retired by a CI
#                 layout change (build-test split by #304; the rust/csharp/java
#                 sample job ids renamed by #346).
#   open        - no recovery and a current context: a real failure still open.
# A remediation that is not recorded in the progress log cannot be seen, so a
# fixed defect without a progress event reports `retried`; the analysis table
# in docs/developer/queue-progress.md is authoritative for the historical delivery.
$script:RetiredCheckContexts = @('build-test', 'rust-sample', 'csharp-sample', 'java-sample')
$RepoRoot = Split-Path -Parent $PSScriptRoot
$script:PrimaryRoot = Split-Path -Parent $PSScriptRoot
$script:ScriptRoot = $PSScriptRoot
$script:RunnerScriptPath = $PSCommandPath
# Resolve against the caller's PowerShell location, not the process working
# directory (where the shell was started), so a relative -QueuePath works.
# .NET's GetFullPath uses the process CWD and would resolve
# '.\.local\queue\tasks.json' outside the repository.
$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($QueuePath)
$script:QueueNumberSet = $PSBoundParameters.ContainsKey('QueueNumber')
. (Join-Path $PSScriptRoot 'tracking\lib.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\queue-store.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\task-state.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\claude-invoke.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\lane-loop.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\delivery.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\triage.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\briefs.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\progress.ps1')
. (Join-Path $PSScriptRoot 'queue-runner\selftest.ps1')
$script:RunnerScriptHash = Get-RunnerScriptHash


# The runner entrypoint. scripts/queue-control.ps1 and scripts/queue-proposer.ps1
# dot-source this file for the queue and IPC helpers and rely on this function
# not running on a dot-source.
function Invoke-QueueRunnerMain {
$script:RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$script:ClaudePath = $ClaudePath

# Self-tests create throwaway git repos. Commit identity and line endings come
# from the environment so the repos need no git config spawns; restore the
# prior values when the self-test exits.
$selfTestRun = $SelfTestCheckWait -or $SelfTestRebalance -or $SelfTestLaneWorktree -or
    $SelfTestRepair -or $SelfTestTooling -or $SelfTestTriage -or
    $SelfTestGracefulStop -or $SelfTestProcessReap -or $SelfTestFixtureFreeze -or
    $SelfTestSplit
$savedSelfTestGitEnv = @{}
if ($selfTestRun) {
    $selfTestGitEnv = @{
        GIT_AUTHOR_NAME = 'selftest'; GIT_AUTHOR_EMAIL = 'selftest@example.invalid'
        GIT_COMMITTER_NAME = 'selftest'; GIT_COMMITTER_EMAIL = 'selftest@example.invalid'
        GIT_CONFIG_COUNT = '1'; GIT_CONFIG_KEY_0 = 'core.autocrlf'; GIT_CONFIG_VALUE_0 = 'false'
    }
    foreach ($name in $selfTestGitEnv.Keys) {
        $savedSelfTestGitEnv[$name] = [Environment]::GetEnvironmentVariable($name)
        [Environment]::SetEnvironmentVariable($name, $selfTestGitEnv[$name])
    }
}

if ($SelfTestCheckWait) {
    try {
        Invoke-CheckWaitSelfTests
        Write-Host 'all check-wait self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestRebalance) {
    try {
        Invoke-RebalanceSelfTests
        Write-Host 'all rebalance self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestLaneWorktree) {
    try {
        Invoke-LaneWorktreeSelfTests
        Write-Host 'all lane-worktree self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestRepair) {
    try {
        Invoke-RepairSelfTests
        Write-Host 'all repair self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestTooling) {
    try {
        Invoke-ToolingSelfTests
        Write-Host 'all tooling self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestGracefulStop) {
    try {
        Invoke-GracefulStopSelfTests
        Write-Host 'all graceful-stop self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestProcessReap) {
    try {
        Invoke-ProcessReapSelfTests
        Write-Host 'all process-reap self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestFixtureFreeze) {
    try {
        Invoke-FixtureFreezeSelfTests
        Write-Host 'all fixture-freeze self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($SelfTestSplit) {
    try {
        Invoke-SplitSelfTests
        Write-Host 'all split self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}
if ($SelfTestTriage) {
    try {
        Invoke-TriageSelfTests
        Write-Host 'all triage self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    } finally {
        foreach ($name in $savedSelfTestGitEnv.Keys) {
            [Environment]::SetEnvironmentVariable($name, $savedSelfTestGitEnv[$name])
        }
    }
}

if ($script:QueueNumberSet) { Assert-QueueNumber $QueueNumber }

if ($Status) {
    $laneFilter = 0
    if ($script:QueueNumberSet) { $laneFilter = $QueueNumber }
    $queue = Read-Queue
    $tasks = Get-Tasks $queue
    if ($tasks.Count -eq 0) { Write-Host '(queue is empty)'; return }
    $printed = $false
    foreach ($task in $tasks) {
        $lane = Get-TaskLane $task
        if ($laneFilter -and $lane -ne $laneFilter) { continue }
        if (-not $All -and $task.status -eq 'done') { continue }
        $printed = $true
        $laneText = if ($task.PSObject.Properties['queue'] -and $null -ne $task.queue) { [string]$lane } else { "$lane (absent)" }
        $pr = if ($task.pr) { $task.pr } else { 'none' }
        $display = Get-TaskDisplayState $task
        $line = ('lane {0} - {1} - {2}/{3} - attempts {4} - pr {5} - {6}' -f $laneText, $task.id, $display, $task.stage, $task.attempts, $pr, $task.last_error).TrimEnd(' -')
        $color = Get-TaskStatusColor $task
        if ($color) { Write-Host $line -ForegroundColor $color } else { Write-Host $line }
    }
    if (-not $printed) {
        if ($All) { Write-Host '(no tasks in the selected lane)' } else { Write-Host '(no unfinished tasks)' }
    }
    if ($Diagram) { Write-StatusDiagram $tasks $laneFilter ([bool]$All) }
    return
}

if ($Progress) {
    $laneFilter = 0
    if ($script:QueueNumberSet) { $laneFilter = $QueueNumber }
    $queue = Read-Queue
    Write-Host ('Queue progress: {0}' -f $QueuePath)
    Write-ProgressReport (Get-Tasks $queue) $laneFilter
    return
}

if ($StopAfterCurrent -or $GracefullyStop) {
    if (-not $script:QueueNumberSet) {
        throw '-QueueNumber 1 or 2 is required with -StopAfterCurrent or -GracefullyStop.'
    }
    $stopPath = Get-LaneStopPath $QueuePath $QueueNumber
    New-Item -ItemType File -Path $stopPath -Force | Out-Null
    Write-Host ("requested lane {0} to stop after its current task: {1}" -f $QueueNumber, $stopPath)
    return
}

if (-not $script:QueueNumberSet) {
    throw '-QueueNumber 1 or 2 is required to run a lane. Use -Status or -Progress for a read-only report; use scripts/queue-control.ps1 for queue mutations and checkpoints.'
}

# A first Ctrl+C drains and a second aborts. The handler only sets flags and
# writes one message: it never kills the architect process, never exits, and
# never takes the queue lock, so a claimed task always finishes its delivery.
$stopPath = Get-LaneStopPath $QueuePath $QueueNumber
$cancelHandler = [ConsoleCancelEventHandler] {
    param($cancelSender, $e)
    $script:InterruptCount++
    if ($script:InterruptCount -ge 2) {
        $e.Cancel = $false
        return
    }
    $e.Cancel = $true
    $script:DrainRequested = $true
    $taskId = [string]$script:CurrentTaskId
    if ($taskId) {
        Write-Stamped ("finishing {0} then exiting; press Ctrl+C again to abort" -f $taskId)
    } else {
        Write-Stamped "finishing the current queue check then exiting; press Ctrl+C again to abort"
    }
}
[Console]::add_CancelKeyPress($cancelHandler)

try {
    Use-LaneWorktree $QueueNumber

    $queue = Read-Queue
    if ((Get-Tasks $queue).Count -eq 0) { throw 'Queue is empty. Run scripts/queue-proposer.ps1 and apply its proposal, or /queue init.' }
    foreach ($task in (Get-Tasks $queue)) { [void](Get-TaskLane $task) }
    $timeout = Get-TaskTimeout $queue
    $stageTimeout = Get-StageTimeout $queue
    $lease = Get-LeaseMinutes $queue
    if ($stageTimeout -ge $timeout) {
        Write-Warning "stage_timeout_minutes ($stageTimeout) should be below task_timeout_minutes ($timeout)."
    }
    if ($lease -le $timeout) {
        Write-Warning "lease_minutes ($lease) should exceed task_timeout_minutes ($timeout)."
    }

    $ran = 0
    $lastIdleSignature = $null
    $runTimer = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $task = $null
        $attemptStarted = $null

        # The sentinel is lane-scoped and is checked every iteration, including
        # while idle. A drain never claims or steals another task.
        if (Test-Path -LiteralPath $stopPath) {
            Remove-Item -LiteralPath $stopPath -Force -ErrorAction SilentlyContinue
            $script:DrainRequested = $true
            Write-Stamped ("lane {0} stop file detected; draining" -f $QueueNumber)
        }
        # A drain (sentinel or Ctrl+C) stops the loop before the claim attempt.
        $decision = Get-GracefulStopDecision -StopSignal $script:DrainRequested -TaskInFlight $false -InterruptCount $script:InterruptCount
        if ($decision -eq 'abort') { break }
        if ($decision -eq 'exit') {
            Write-Stamped ("lane {0} drained; exiting" -f $QueueNumber)
            break
        }

        # Sync the primary checkout's main branch, refresh the lane worktree's
        # .claude/settings.local.json, and reload the runner when its script
        # changed. This runs after every task, at startup, and periodically
        # while idle, so a long-running lane picks up merged runner changes and
        # settings without an operator restart. A primary checkout that is
        # dirty or on another branch only logs that a restart is due.
        $now = [DateTime]::UtcNow
        if (-not $script:EnvironmentSyncPending -and
            ($now - $script:LastEnvironmentSync).TotalSeconds -ge $script:EnvironmentSyncIntervalSeconds) {
            $script:EnvironmentSyncPending = $true
        }
        if ($script:ReloadCheckPending -or $script:EnvironmentSyncPending) {
            $script:ReloadCheckPending = $false
            $script:EnvironmentSyncPending = $false
            $script:LastEnvironmentSync = [DateTime]::UtcNow
            if ((Sync-LaneEnvironment) -eq 'reload') {
                $reloadParams = @{ QueueNumber = $QueueNumber; QueuePath = $QueuePath }
                if ($script:ClaudePath) { $reloadParams.ClaudePath = $script:ClaudePath }
                if (-not $script:TriageEnabled) { $reloadParams.NoTriageOnBlock = $true }
                & $script:RunnerScriptPath @reloadParams
                break
            }
        }

        if ($script:TriageEnabled) {
            Invoke-TriageCycle
        }

        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            foreach ($queued in (Get-Tasks $queue)) { [void](Get-TaskLane $queued) }
            Reset-StaleClaims $queue
            $queue = Read-Queue
            Block-Exhausted $queue
            $queue = Read-Queue
            $task = Get-RunnableTask $queue $QueueNumber
            if (-not $task) {
                $task = Get-StealableTask $queue $QueueNumber
                if ($task) {
                    $fromLane = Get-TaskLane $task
                    $task.queue = $QueueNumber
                    Add-TaskProgressEvent $task 'rebalanced' ('moved from lane {0} to lane {1}: touches disjoint from the unfinished tasks there' -f $fromLane, $QueueNumber)
                    Write-Stamped ('rebalanced {0}: lane {1} -> {2}' -f $task.id, $fromLane, $QueueNumber)
                }
            }
            if ($task) {
                $branchError = if ($task.branch) { Get-TaskBranchError ([string]$task.branch) } else { $null }
                if ($branchError) {
                    $task.status = 'blocked'
                    $task.last_error = $branchError
                    Save-Queue $queue
                    Write-Stamped ('<== {0} blocked: invalid branch {1}' -f $task.id, $task.branch)
                    $task = $null
                    continue
                }
                # A .claude/ deliverable can never run in a non-interactive
                # lane. Block it as an operator block so triage is not wasted.
                # Only touches are authoritative at claim time; a task may
                # mention .claude/ in its notes without delivering there. An
                # operator override still records sensitive_deliverable and
                # must never reach the lane.
                $sensitive = if ($task.PSObject.Properties['sensitive_deliverable'] -and $task.sensitive_deliverable) {
                    'the task is marked sensitive_deliverable; apply it outside the lane'
                } else {
                    $reason = Get-SensitiveDeliverableReason $task -TouchesOnly
                    # Legacy text-only task: no touches to check. Scan the
                    # planning text once rather than let it fail in the lane.
                    if (-not $reason -and @(Get-TaskTouches $task).Count -eq 0) {
                        $reason = Get-SensitiveDeliverableReason $task
                    }
                    $reason
                }
                if ($sensitive) {
                    $task.status = 'blocked'
                    $task.last_error = 'operator block: {0}' -f $sensitive
                    Add-TaskProgressEvent $task 'blocked' ('operator: {0}' -f $sensitive)
                    Save-Queue $queue
                    Write-Stamped ('<== {0} blocked: {1}' -f $task.id, $sensitive)
                    $task = $null
                    continue
                }
                # Do not spend another attempt re-running the same deterministic
                # failure on the same commit. Block it and let triage/repair act.
                $deliveryTip = Get-TaskBranchTip ([string]$task.branch)
                if (Get-IdenticalDeliveryBlock $task $deliveryTip) {
                    $task.status = 'blocked'
                    $task.last_error = 'identical delivery failure on unchanged tip {0}' -f $deliveryTip
                    Add-TaskProgressEvent $task 'delivery-blocked-identical' $task.last_error
                    Save-Queue $queue
                    Write-Stamped ('<== {0} blocked: {1}' -f $task.id, $task.last_error)
                    $task = $null
                    continue
                }
                $task.status = 'claimed'
                $task.claimed_at = Get-UtcNow
                $task.claimed_by_pid = $PID
                $task.attempts = [int]$task.attempts + 1
                $task.last_error = $null
                $attemptStarted = [DateTime]::UtcNow
                Add-TaskProgressEvent $task 'claimed' ('attempt {0} at stage {1}' -f $task.attempts, $task.stage)
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }

        # Keep mailbox messages across retries, resumes, and -Unblock.
        # A fresh empty mailbox is used only when this task has never
        # initialized one and no leftover folder exists. Existing in-flight
        # folders from before mailbox_initialized stay intact.
        if ($task) {
            try {
                $mailboxDir = Get-TaskMailboxDirectory ([string]$task.id)
                $alreadyInit = $false
                if ($task.PSObject.Properties['mailbox_initialized'] -and $task.mailbox_initialized) {
                    $alreadyInit = $true
                }
                $folderExists = $mailboxDir -and (Test-Path -LiteralPath (Split-Path -Parent $mailboxDir))
                if (-not $alreadyInit -and -not $folderExists) {
                    [void](Initialize-TaskMailbox ([string]$task.id) -Fresh)
                } else {
                    [void](Initialize-TaskMailbox ([string]$task.id))
                }
                try {
                    $lock = Enter-QueueLock
                    try {
                        $queue = Read-Queue
                        $claimed = Find-Task $queue ([string]$task.id)
                        if ($claimed) {
                            $claimed | Add-Member -NotePropertyName mailbox_initialized -NotePropertyValue $true -Force
                            Save-Queue $queue
                            $task.mailbox_initialized = $true
                        }
                    } finally {
                        $lock.Dispose()
                    }
                } catch {
                    Write-Stamped ('mailbox_initialized flag was not recorded for {0}: {1}' -f $task.id, $_.Exception.Message)
                }
            } catch {
                $mailboxError = 'mailbox init failed for {0}: {1}' -f $task.id, $_.Exception.Message
                Write-Stamped $mailboxError
                try {
                    $lock = Enter-QueueLock
                    try {
                        $queue = Read-Queue
                        $claimed = Find-Task $queue ([string]$task.id)
                        if ($claimed) {
                            Add-TaskProgressEvent $claimed 'mailbox-init-failed' $mailboxError
                            Save-Queue $queue
                        }
                    } finally {
                        $lock.Dispose()
                    }
                } catch {
                    Write-Stamped ('mailbox init failure was not recorded for {0}: {1}' -f $task.id, $_.Exception.Message)
                }
            }
        }

        # A task's branch can be left checked out in another worktree (for
        # example after a rebalance); release it so this lane can check it out.
        if ($task -and $task.branch) {
            $released = @(Release-BranchFromOtherWorktrees ([string]$task.branch))
            if ($released.Count -gt 0) {
                Write-Stamped ('released {0} from {1}' -f $task.branch, ($released -join ', '))
            }
        }

        if (-not $task) {
            $queue = Read-Queue
            $tasks = @(Get-Tasks $queue | Where-Object { (Get-TaskLane $_) -eq $QueueNumber })
            $pending = @($tasks | Where-Object { $_.status -eq 'pending' }).Count
            $blocked = @($tasks | Where-Object { $_.status -eq 'blocked' }).Count
            $done = @($tasks | Where-Object { $_.status -eq 'done' }).Count
            $running = @($tasks | Where-Object { $_.status -eq 'claimed' }).Count
            $idleMessage = "lane $QueueNumber idle: $done done, $blocked blocked, $pending pending, $running running (check depends_on or attempts)"
            $idleDecision = Get-GracefulStopDecision -StopSignal $script:DrainRequested -TaskInFlight $false -InterruptCount $script:InterruptCount
            if ($Once -or $idleDecision -eq 'exit' -or $idleDecision -eq 'abort') {
                Write-Stamped $idleMessage
                break
            }
            $watchMessage = if ($running -eq 0) {
                "$idleMessage; checking every 10 seconds"
            } else {
                $idleMessage
            }
            $idleSignature = "$done/$blocked/$pending/$running"
            if ($idleSignature -ne $lastIdleSignature) {
                Write-Stamped $watchMessage
            }
            $lastIdleSignature = $idleSignature
            Start-Sleep -Seconds 10
            continue
        }
        $lastIdleSignature = $null
        $script:CurrentTaskId = [string]$task.id

        Start-TaskLog $task.id ([int]$task.attempts)

        # Fallback for a descendant that outlived its architect (the job
        # object is primary): stop stale test/mock images under this lane's
        # target before the next architect can collide with them.
        [void](Invoke-LanePreflightSweep -LaneRoot $script:RepoRoot)

        $deliveryStage = ([string]$task.stage) -in @('reviewed', 'pr_open')
        $mode = if ($deliveryStage) { 'delivery' } else { 'full' }
        Write-Host ''
        Write-TaskBoundary 'begin' $task.id ([int]$task.attempts) ('{0}, stage {1}' -f $mode, $task.stage)
        if ($deliveryStage) {
            Write-RunnerLog ('task {0}: delivering at stage {1}' -f $task.id, $task.stage) 'runner' 'delivery'
            $guard = Test-DeliveryGuard $task.id
            if (-not $guard.Ok) {
                Write-RunnerLog ('blocked: {0} (log: {1})' -f $guard.Message, $script:LogPath) 'runner' 'blocked'
                Write-CompletionSummary $task.id $attemptStarted
                $ran++
                Invoke-TriageForTask $task.id
                $script:CurrentTaskId = ''
                $script:EnvironmentSyncPending = $true
                if ($Once) { break }
                if ($script:DrainRequested) { break }
                continue
            }
            $delivery = Invoke-Delivery $task.id
            if ($delivery.Ok) {
                Write-RunnerLog ('done: {0} (log: {1})' -f $delivery.Message, $script:LogPath) 'runner' 'delivery'
            } elseif ($delivery.PSObject.Properties['Requeued'] -and $delivery.Requeued) {
                Write-RunnerLog ('requeued: {0} (log: {1})' -f $delivery.Message, $script:LogPath) 'runner' 'repair'
            } else {
                Write-RunnerLog ('delivery failed: {0} (log: {1})' -f $delivery.Message, $script:LogPath) 'runner' 'blocked'
            }
            Write-CompletionSummary $task.id $attemptStarted
            $ran++
            Invoke-TriageForTask $task.id
            $script:CurrentTaskId = ''
            $script:EnvironmentSyncPending = $true
            if ($Once) { break }
            if ($script:DrainRequested) { break }
            continue
        }

        Write-RunnerLog ("task {0} start in {1}, branch {2}" -f $task.id, $script:RepoRoot, $task.branch) 'architect' 'start'
        $briefKind = Get-ArchitectBriefKind $task
        if ($briefKind -eq 'repair') {
            Write-RunnerLog ('triage repair for {0}: delivery repair brief' -f $task.id) 'architect' 'repair'
            $brief = Build-ArchitectRepairBrief $task $QueuePath $QueueNumber
        } else {
            $brief = Build-ArchitectBrief $task $QueuePath $QueueNumber
        }
        $result = Invoke-Claude $brief $timeout $task.id $stageTimeout 'acceptEdits' @(Get-BaseDeniedTools) 'task-architect'
        Write-ProcessOutput $result
        $ran++

        $after = Find-Task (Read-Queue) $task.id
        $architectBlock = if ($after) { Get-ArchitectBlockReason $after } else { '' }
        if ($architectBlock) {
            $reason = Format-ArchitectBlockReason $architectBlock
            $lock = Enter-QueueLock
            try {
                $queue = Read-Queue
                $current = Find-Task $queue $task.id
                if ($current -and $current.status -eq 'claimed') {
                    $current.status = 'blocked'
                    $current | Add-Member -NotePropertyName last_error -NotePropertyValue ('operator block: {0}' -f $reason) -Force
                    $current.claimed_at = $null
                    $current.claimed_by_pid = $null
                    Add-TaskProgressEvent $current 'blocked' ('operator: {0}' -f $reason)
                    Save-Queue $queue
                }
            } finally {
                $lock.Dispose()
            }
            Write-RunnerLog $reason 'architect' 'blocked'
            Write-Tail $result.Stdout
        } elseif ($after -and $after.status -eq 'done') {
            Write-RunnerLog ('done; pr {0} (log: {1})' -f $after.pr, $script:LogPath) 'runner' 'delivery'
        } elseif ($after -and $after.status -eq 'blocked') {
            Write-RunnerLog ('blocked: {0} (log: {1})' -f $after.last_error, $script:LogPath) 'runner' 'blocked'
            Write-Tail $result.Stdout
        } elseif ($after -and (([string]$after.stage) -in @('reviewed', 'pr_open')) -and $after.status -ne 'done') {
            Write-RunnerLog ('task {0}: delivering at stage {1}' -f $task.id, $after.stage) 'runner' 'delivery'
            $guard = Test-DeliveryGuard $task.id
            if (-not $guard.Ok) {
                Write-RunnerLog ('blocked: {0} (log: {1})' -f $guard.Message, $script:LogPath) 'runner' 'blocked'
            } else {
                $delivery = Invoke-Delivery $task.id
                if ($delivery.Ok) {
                    Write-RunnerLog ('done: {0} (log: {1})' -f $delivery.Message, $script:LogPath) 'runner' 'delivery'
                } elseif ($delivery.PSObject.Properties['Requeued'] -and $delivery.Requeued) {
                    Write-RunnerLog ('requeued: {0} (log: {1})' -f $delivery.Message, $script:LogPath) 'runner' 'repair'
                } else {
                    Write-RunnerLog ('delivery failed: {0} (log: {1})' -f $delivery.Message, $script:LogPath) 'runner' 'blocked'
                }
            }
        } elseif ($result.TimedOut) {
            Set-TaskFailure $task $result.Reason
            Write-RunnerLog ('<== {0} {1} (log: {2})' -f $task.id, $result.Reason, $script:LogPath)
            Write-Tail $result.Stdout
        } elseif ($result.ExitCode -ne 0) {
            $firstError = Get-MeaningfulError $result.Stderr
            if ($briefKind -eq 'repair') {
                $reason = 'architect repair failed: {0}; fix the branch outside the queue and run -MarkReady {1}' -f $firstError, $task.id
                Set-TaskRepairBlock $task.id $reason ('architect repair exited {0}: {1}' -f $result.ExitCode, $firstError)
                Write-RunnerLog ('<== {0} blocked: {1} (log: {2})' -f $task.id, $reason, $script:LogPath)
            } else {
                Set-TaskFailure $task "claude exit $($result.ExitCode): $firstError"
                Write-RunnerLog ('<== {0} failed: {1} (log: {2})' -f $task.id, $firstError, $script:LogPath)
            }
            Write-Tail $result.Stdout
        } else {
            $stage = if ($after) { $after.stage } else { 'unknown' }
            if ($briefKind -eq 'repair') {
                $reason = 'architect repair made no change; fix the branch outside the queue and run -MarkReady {0}' -f $task.id
                Set-TaskRepairBlock $task.id $reason ('architect repair exited without a change at stage {0}' -f $stage)
                Write-RunnerLog ('<== {0} blocked: {1} (log: {2})' -f $task.id, $reason, $script:LogPath)
            } else {
                Set-TaskFailure $task "clean exit without reaching reviewed/done (stage $stage)"
                Write-RunnerLog ('<== {0} stopped at {1} (log: {2})' -f $task.id, $stage, $script:LogPath)
            }
            Write-Tail $result.Stdout
        }
        # One summary per attempt, after the final outcome (including delivery
        # when the architect reached reviewed/pr_open).
        Write-CompletionSummary $task.id $attemptStarted
        Invoke-TriageForTask $task.id
        $script:CurrentTaskId = ''
        $script:EnvironmentSyncPending = $true
        if ($Once) { break }
        if ($script:DrainRequested) { break }
    }

    $runTimer.Stop()
    Write-Host ("total elapsed {0} ({1} tasks processed)" -f $runTimer.Elapsed.ToString('hh\:mm\:ss'), $ran)
} finally {
    [Console]::remove_CancelKeyPress($cancelHandler)
}
}

if ($MyInvocation.InvocationName -ne '.') { Invoke-QueueRunnerMain }
