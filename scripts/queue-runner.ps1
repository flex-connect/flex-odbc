<#
.SYNOPSIS
Durable, out-of-process driver for the flex-odbc task queue, in one or two
lanes.

Each task runs in a fresh `claude -p` process, so the model starts with an
empty context window. That process holds the architect role for one task and
spawns only odbc-tester, odbc-coder, and odbc-reviewer: one subagent level,
never grand-subagents. It stops at `stage: reviewed`; the runner then performs
the mechanical delivery (push, PR, CI, squash merge).

Every task record carries an integer `queue` lane (1 or 2; an absent field is
lane 1). A run claims only pending tasks in its own lane and still evaluates
`depends_on` against the whole queue. An idle lane may move one runnable
pending task from the other lane when the task's declared `touches` are
disjoint from every other unfinished task there. Lane N always runs in its own
linked worktree, `.worktrees\lane<N>`, created detached at `origin/main` when
missing; the primary checkout is never used for lane work. Both lanes take the
same absolute `-QueuePath`, because each worktree has its own `target/`. Every
queue read-modify-write the runner performs takes `Enter-QueueLock`, so the
lanes and the architect's `-Checkpoint` calls cannot lose an update. A run
with nothing runnable sleeps `-IdlePollSeconds` (default 30) and re-reads the
queue, so a lane stays up until it is stopped and picks up tasks that become
runnable later (a dependency completing, an `-Unblock`, a `-SetLane` move, or
a newly planned task); `-Once` and `-MaxTasks` still exit at their limit. A run
stops cleanly with `-StopAfterCurrent`, a lane-scoped `lane<N>.stop` sentinel
beside the queue file, or Ctrl+C: it finishes the in-flight task and its
delivery before exiting. See docs/queue-lanes.md.

The queue lives under `target/queue/` because the harness guards `.claude/`
against writes. A task is killed at `task_timeout_minutes`; a stage that makes
no queue checkpoint for `stage_timeout_minutes` is killed earlier. Each attempt
writes a log under `target/queue/logs/`.

Progress is published through each task's optional `progress` array: the
architect appends an event after every stage transition through `-Checkpoint`,
odbc-coder appends its sub-stage events the same way, and the runner prints new
entries during its 15-second poll and appends its own delivery events. See
docs/queue-progress.md.

`-Progress` prints an offline timing report: every interval between consecutive
progress events, the fixture/coder/review/delivery totals, and whether the
task's merged commit touched `samples/`. It reads the local queue and local git
history only; no network or `gh`.

.NOTES
`-QueueNumber 1|2` is required for a run and for `-SetLane`; `-Plan`,
`-Status`, `-Progress`, `-Unblock`, `-Remove`, `-CompleteTask`, `-Checkpoint`,
and `-AddTask` work without it.
A run ignores `-RepoRoot`: lane N always resolves `.worktrees\lane<N>` under
the primary checkout.
`-Status` lists unfinished tasks (pending, claimed, blocked); add `-All` to
include finished tasks. `-Status -QueueNumber N` filters to one lane;
`-Progress -QueueNumber N` filters the report the same way. Add `-Diagram` to
draw each lane as a vertical dependency chain with status badges, plus a
cross-lane edge list; without `-All` it shows unfinished tasks and the
dependencies they transitively wait on.

`-Remove <task-id>` takes the queue lock and drops a task record, refusing a
claimed task and printing the removed status. It is the locked alternative to
hand-editing `tasks.json`; use `-Unblock` to retry or `-SetLane` to move a task.

`-CompleteTask <task-id> [-Pr <url>]` takes the queue lock and closes
a `claimed` or `blocked` task whose PR was merged outside the runner, such as a
task at stage `pr_open` or a blocked task. It refuses an unknown id and any
other status. It resolves the PR from `-Pr` when given and otherwise from the
task's `pr` field, reads the state with `gh pr view <n> --json state`, and
proceeds only when it is `MERGED`; an `OPEN` or `CLOSED` PR is refused. When
`gh` cannot be read, it proceeds only when `-Pr` was supplied as an explicitly
verified URL. It sets `status` to `done` and `stage` to `merged`, records the
PR, clears the claim and `last_error`, stamps `finished_at`, and appends a
`merged` progress event. The lock is released before the `gh` call and re-taken
before the write.

`-AddTask <file>` reads one JSON task record and appends it under the queue
lock, refusing an existing id, any status other than `pending`, and a `branch`
that is neither `feat/<slug>` nor `fix/<slug>`. It applies
the new-task defaults (`stage` fixture, zero attempts, no claim, no PR) and
saves through the same normalizer, so the record lands at the bottom of its
lane unless a `depends_on` moves it. A record without `touches` is never
rebalanced.

When an attempt ends, the runner prints its wall-clock runtime and the same
setup/fixture/coder/review/delivery totals as `-Progress`, computed by one
shared helper.

Use `-Checkpoint <task-id> [-Event <slug>] [-Detail <text>] [-Stage <stage>]`
for every queue write outside a run: it takes the shared lock, re-reads the
queue, updates only that task, and saves atomically. Do not hand-edit
`tasks.json`.

Pass the same absolute `-QueuePath` from every lane worktree. It selects the
shared queue file, its `tasks.json.lock`, and its `logs/` directory; a relative
path would resolve inside each worktree's own `target/`. Start both lanes
concurrently from the primary checkout, one in each PowerShell window:

    .\scripts\queue-runner.ps1 -QueueNumber 1 -QueuePath '.\target\queue\tasks.json'
    .\scripts\queue-runner.ps1 -QueueNumber 2 -QueuePath '.\target\queue\tasks.json'

The runner may be launched from either checkout (lane N is resolved from the
primary checkout via `git rev-parse --git-common-dir`), but an omitted
`-QueuePath` defaults to the queue beside the script, which in a lane worktree
is that worktree's own `target/`. Always pass the absolute primary-checkout
path so both lanes and every `-Checkpoint` see one queue.

Delivery waits for CI in two sequential budgets: first for a queued check run
to register, then a fresh budget for it to finish. Each is
`check_wait_minutes` (default 15) from the queue; `-CheckWaitMinutes N`
overrides it for one run. Only completed non-success conclusions fail; a check
still IN_PROGRESS or QUEUED when the completion budget expires keeps waiting
under a hard cap of one more `check_wait_minutes`, then fails with the pending
names. The rollup verdict, not the watch exit code, decides the merge.

A failed rollup is not counted immediately: each delivery reruns the failing
workflow runs with `gh run rerun <id> --failed` up to `check_rerun_attempts`
(default 1, 0 disables) or `-CheckRerunAttempts N` (used when N is greater than
0), records a `checks-rerun` event naming the run ids, and waits a bounded
budget for the rerun to start before judging the rollup again. Only an exhausted
budget or an unextractable run id records `checks-failed`.

Blocked-task recovery runs in three layers. (1) The bounded CI rerun above.
(2) After attempt exhaustion the runner fingerprints each blocked `last_error`,
normalizing timestamps, temp paths, and hashes, and auto-unblocks a task only
when the error is a known transient class (CI flake, gh/network, killed stage
timeout, dirty worktree), at most once per distinct fingerprint; it records an
`auto-unblock` event with the class and fingerprint. (3) With `-TriageOnBlock`,
a read-only `claude -p` (plan permission mode; no Write/Edit) returns a strict
JSON verdict `{"action":"retry|skip|defer|escalate","reason":"...","evidence":"..."}`
and the runner, the sole mutator, applies it under a fresh queue lock: retry
resets attempts with a hard budget of two per task, skip keeps the task blocked
with the reason, defer keeps it blocked and prints a ready-to-paste
docs/deferred.md entry, and escalate pauses the lane without killing it. The
default run stays deterministic because triage runs only when requested.

While checks are waited for, the runner polls PR mergeability. GitHub reports
`mergeable: UNKNOWN` while it recomputes after a push, so the runner polls that
state for a bounded fixed window (60 seconds at 10-second intervals, not a
queue setting) and never treats it as a conflict. A CONFLICTING PR stops the
wait immediately, but only a conflict verified with a refreshed local
`git merge-tree` (which changes no worktree) spends an attempt: the runner
records a `pr-conflict` event naming the paths and repairs the branch. A report
with no local paths is not a conflict and records nothing; a conflict seen
between that check and the repair records `pr-conflict-unverified`, waits one
poll interval, and re-samples without consuming `conflict_repair_attempts`. A
fresh `claude -p` repair agent then replays the reviewed branch commits onto
`origin/main`, reports the new tip, and does not push (the agent's allowlist
does not cover the force-push form). Before spawning it, the runner records
the reviewed commit subjects and the current remote tip
(`git rev-parse origin/<branch>` after a fetch); after a zero exit it requires a non-empty replay that still contains
every recorded subject, then force-pushes with that tip as an explicit lease.
A failed lease is a failed repair, never a plain push. Repair is bounded by
`conflict_repair_attempts` (default 1, per delivery attempt) or
`-ConflictRepairAttempts N`. If repair is exhausted or fails, the attempts
policy chooses pending or blocked.

`-SelfTestCheckWait` runs the ten check-wait self-tests (no queue file or
network) and exits 0 on success, 1 on failure. `-SelfTestRebalance` runs the
lane-rebalance self-tests the same way, `-SelfTestLaneWorktree` runs the
lane-worktree self-tests against a throwaway repo under `%TEMP%`,
`-SelfTestTooling` covers the diagram, attempt-summary, conflict-path,
conflict-state, task-branch-gate, and replay-subject-gate helpers.
`-SelfTestTriage` runs the blocked-task-recovery self-tests (error
fingerprinting, transient
classification, the CI rerun setting, the triage budget guard, verdict parsing,
the triage log path, and the auto-unblock decision) the same way, and
`-SelfTestGracefulStop` covers the pure drain decision and the lane-scoped
sentinel path.

A run stops in three ways. `-StopAfterCurrent` exits after the current task's
delivery (or immediately when nothing is runnable). A `lane<N>.stop` file
beside the queue — `Join-Path (Split-Path -Parent $QueuePath) 'lane1.stop'` —
is checked every iteration, including while idle; the runner prints that it is
draining, removes the file, and exits after the in-flight task and its delivery
complete. The other lane's file is ignored and left in place. Ctrl+C drains the
same way: the first press prints `finishing <task-id> then exiting; press
Ctrl+C again to abort` and the second press aborts. The handler never kills the
architect process or abandons a claimed task, and delivery always completes
before exit. A hard-killed claim is reclaimed after `lease_minutes` or once the
owner PID is gone; a clean drain leaves no claim.

A lane runner creates its branch from `origin/main` (`git fetch origin` then
`git checkout -b <branch> origin/main`) and never checks out local `main`.
A task branch is `feat/<slug>` for feature work or `fix/<slug>` for a tooling
hotfix; claim and delivery reject every other prefix, so a hotfix PR can be
delivered by the queue instead of being left open outside it. Delivery merges
from the task branch, then fetches; it leaves the worktree on the task branch,
so two worktrees can deliver safely.

The per-machine, git-ignored `.claude/settings.local.json` must allow Agent,
Skill, repo-scoped Write/Edit, and git add/commit/checkout/fetch/pull. The
runner itself runs in the user's shell, so its git push and gh calls need no
model permission. `claude -p` denies anything else. A lane worktree is seeded,
and kept in sync, from the primary checkout's copy.

The progress event contract is docs/queue-progress.md; the runner brief carries
it to the task architect.

.EXAMPLE
.\scripts\queue-runner.ps1 -Plan
.\scripts\queue-runner.ps1 -QueueNumber 1
.\scripts\queue-runner.ps1 -QueueNumber 2 -Once
.\scripts\queue-runner.ps1 -QueueNumber 1 -StopAfterCurrent
New-Item -ItemType File -Path 'C:\src\flex-odbc\target\queue\lane1.stop'
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Status -All
.\scripts\queue-runner.ps1 -Status -QueueNumber 2
.\scripts\queue-runner.ps1 -Status -Diagram
.\scripts\queue-runner.ps1 -Progress
.\scripts\queue-runner.ps1 -Progress -QueueNumber 1
.\scripts\queue-runner.ps1 -Unblock 5-sqlgetcursornamew
.\scripts\queue-runner.ps1 -Remove 5-sqlgetcursornamew
.\scripts\queue-runner.ps1 -CompleteTask 5-sqlgetcursornamew
.\scripts\queue-runner.ps1 -SetLane 5-sqlgetcursornamew -QueueNumber 2
.\scripts\queue-runner.ps1 -Checkpoint 5-sqlgetcursornamew -Event coder-start -Detail 'spawned odbc-coder'
.\scripts\queue-runner.ps1 -AddTask .\new-task.json
.\scripts\queue-runner.ps1 -QueueNumber 1 -TriageOnBlock
.\scripts\queue-runner.ps1 -QueueNumber 2 -CheckRerunAttempts 2
.\scripts\queue-runner.ps1 -SelfTestCheckWait
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestTriage
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\queue\tasks.json'),
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$ClaudePath = '',
    [int]$TaskTimeoutMinutes = 0,
    [int]$StageTimeoutMinutes = 0,
    [int]$CheckWaitMinutes = 0,
    [int]$CheckRerunAttempts = 0,
    [int]$ConflictRepairAttempts = 0,
    [int]$MaxTasks = 0,
    [ValidateRange(1, 3600)]
    [int]$IdlePollSeconds = 30,
    [int]$QueueNumber = 0,
    [switch]$Plan,
    [switch]$SelfTestCheckWait,
    [switch]$SelfTestRebalance,
    [switch]$SelfTestLaneWorktree,
    [switch]$SelfTestTooling,
    [switch]$SelfTestTriage,
    [switch]$SelfTestGracefulStop,
    [switch]$TriageOnBlock,
    [switch]$StopAfterCurrent,
    [switch]$Once,
    [switch]$Status,
    [switch]$All,
    [switch]$Diagram,
    [switch]$Progress,
    [string]$Unblock,
    [string]$Remove,
    [string]$CompleteTask,
    [string]$Pr,
    [string]$SetLane,
    [string]$AddTask,
    [string]$Checkpoint,
    [string]$Event,
    [string]$Detail,
    [string]$Stage
)

#requires -Version 7

$ErrorActionPreference = 'Stop'
$script:LogPath = ''
$script:PrCommitCache = @{}
$script:LanePaused = $false
$script:LanePauseReason = ''
$script:DrainRequested = $false
$script:InterruptCount = 0
$script:CurrentTaskId = ''
# Resolve against the caller's PowerShell location, not the process working
# directory (where the shell was started), so a relative -QueuePath or
# -RepoRoot works. .NET's GetFullPath uses the process CWD and would resolve
# '.\target\queue\tasks.json' outside the repository.
$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($QueuePath)
$RepoRoot = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($RepoRoot)
$script:QueueNumberSet = $PSBoundParameters.ContainsKey('QueueNumber')

function Assert-QueueNumber([int]$Number) {
    if ($Number -ne 1 -and $Number -ne 2) {
        throw "-QueueNumber must be 1 or 2 (got '$Number')."
    }
}

function Get-TaskLane($Task) {
    if (-not $Task.PSObject.Properties['queue'] -or $null -eq $Task.queue) { return 1 }
    $value = $Task.queue
    if ($value -is [bool] -or ($value -isnot [int] -and $value -isnot [long])) {
        throw "Task '$($Task.id)' has invalid queue '$value'; expected 1 or 2."
    }
    $lane = [int]$value
    if ($lane -ne 1 -and $lane -ne 2) {
        throw "Task '$($Task.id)' has invalid queue '$value'; expected 1 or 2."
    }
    $lane
}

# A task branch is feat/<slug> for feature work or fix/<slug> for a tooling
# hotfix. The claim and delivery gates reject every other prefix, so the
# runner never pushes or merges a branch that is not a queued task's. Returns
# $null when the branch is acceptable, otherwise the message to record.
function Get-TaskBranchError([string]$Branch) {
    if (-not $Branch) { return 'task has no branch' }
    if ($Branch -match '^(feat|fix)/.') { return $null }
    "branch '$Branch' is not a feat/ or fix/ branch"
}

function Get-UtcNow { [DateTime]::UtcNow.ToString('o') }

function Get-Stamp { '[' + (Get-Date).ToString('HH:mm:ss') + ']' }

function Write-Stamped([string]$Text) { Write-Host ("{0} {1}" -f (Get-Stamp), $Text) }

function Get-LaneStopPath([string]$Path, [int]$Lane) {
    # The sentinel lives beside the queue file and names one lane, so a drain
    # for lane 1 never stops lane 2.
    Join-Path (Split-Path -Parent $Path) ("lane{0}.stop" -f $Lane)
}

function Get-GracefulStopDecision {
    param(
        [bool]$StopSignal,
        [bool]$StopAfterCurrent,
        [bool]$TaskInFlight,
        [int]$InterruptCount
    )
    # continue: keep claiming; drain: finish the in-flight task and its delivery
    # before exiting; exit: stop now, nothing is in flight; abort: the second
    # interruption falls through to the default console abort.
    if ($InterruptCount -ge 2) { return 'abort' }
    $stop = $StopSignal -or $StopAfterCurrent -or ($InterruptCount -ge 1)
    if (-not $stop) { return 'continue' }
    if ($TaskInFlight) { return 'drain' }
    return 'exit'
}

function Sync-LocalSettings([string]$MainRoot, [string]$LaneRoot) {
    # A linked worktree is its own Claude Code project root, so the git-ignored
    # .claude/settings.local.json of the primary checkout is absent there, and
    # `claude -p` denies anything the local allow rules do not cover.
    $source = Join-Path $MainRoot '.claude\settings.local.json'
    $target = Join-Path $LaneRoot '.claude\settings.local.json'
    if (-not (Test-Path -LiteralPath $source)) { return }
    if ([System.IO.Path]::GetFullPath($source) -eq [System.IO.Path]::GetFullPath($target)) { return }
    if ((Test-Path -LiteralPath $target) -and
        (Get-FileHash -LiteralPath $source).Hash -eq (Get-FileHash -LiteralPath $target).Hash) { return }
    $dir = Split-Path -Parent $target
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    Copy-Item -LiteralPath $source -Destination $target -Force
    Write-Stamped ("synced .claude/settings.local.json from {0}" -f $MainRoot)
}

function Use-LaneWorktree([int]$Lane) {
    # Lane N always runs in .worktrees\lane<N> under the primary checkout,
    # created detached at origin/main when missing. The primary checkout is
    # never used for lane work.
    $common = & git -C $script:RepoRoot rev-parse --path-format=absolute --git-common-dir 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $common) { throw "not a git worktree: $script:RepoRoot" }
    $primary = Split-Path -Parent ([string]$common).Trim()
    $lanePath = Join-Path $primary ('.worktrees\lane{0}' -f $Lane)
    if (-not (Test-Path -LiteralPath $lanePath)) {
        & git -C $primary worktree add --detach --quiet $lanePath origin/main
        if ($LASTEXITCODE -ne 0) { throw "could not create the lane $Lane worktree '$lanePath' from origin/main" }
        Write-Stamped ("created lane {0} worktree {1}" -f $Lane, $lanePath)
    }
    $script:RepoRoot = (Resolve-Path -LiteralPath $lanePath).Path
    Sync-LocalSettings $primary $script:RepoRoot
}

function Ensure-QueueDirectory {
    $dir = Split-Path -Parent $QueuePath
    if ($dir -and -not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
}

function Get-LogDirectory { Join-Path (Split-Path -Parent $QueuePath) 'logs' }

function Ensure-LogDirectory {
    $dir = Get-LogDirectory
    if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
}

function Start-TaskLog([string]$TaskId, [int]$Attempt) {
    Ensure-LogDirectory
    $stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
    $script:LogPath = Join-Path (Get-LogDirectory) ("{0}-attempt{1}-{2}.log" -f $TaskId, $Attempt, $stamp)
    Add-Content -LiteralPath $script:LogPath -Value ("=== {0} attempt {1} started {2} ===" -f $TaskId, $Attempt, (Get-UtcNow)) -Encoding utf8
}

function Write-RunnerLog([string]$Text) {
    Write-Stamped $Text
    if ($script:LogPath) {
        try { Add-Content -LiteralPath $script:LogPath -Value ("{0} {1}" -f (Get-UtcNow), $Text) -Encoding utf8 } catch { }
    }
}

function Add-TaskProgressEvent($Task, [string]$Event, [string]$Detail) {
    $entry = [pscustomobject]@{
        at     = Get-UtcNow
        event  = $Event
        detail = $Detail
    }
    if ($Task.PSObject.Properties['progress'] -and $Task.progress) {
        $Task.progress = @($Task.progress) + $entry
    } else {
        $Task | Add-Member -NotePropertyName progress -NotePropertyValue @($entry) -Force
    }
}

function Add-DeliveryProgress([string]$TaskId, [string]$Event, [string]$Detail) {
    try {
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $TaskId
            if ($task) {
                Add-TaskProgressEvent $task $Event $Detail
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
    } catch { }
    Write-RunnerLog ("{0} - {1}" -f $Event, $Detail)
}

function Write-ProcessOutput($Result) {
    if (-not $script:LogPath -or -not $Result) { return }
    try {
        Add-Content -LiteralPath $script:LogPath -Value '--- stdout ---' -Encoding utf8
        if ($Result.Stdout) { Add-Content -LiteralPath $script:LogPath -Value $Result.Stdout -Encoding utf8 }
        Add-Content -LiteralPath $script:LogPath -Value '--- stderr ---' -Encoding utf8
        if ($Result.Stderr) { Add-Content -LiteralPath $script:LogPath -Value $Result.Stderr -Encoding utf8 }
    } catch { }
}

function Read-Queue {
    if (-not (Test-Path -LiteralPath $QueuePath)) {
        throw "Queue not found: $QueuePath. Run with -Plan first."
    }
    $queue = Get-Content -Raw -LiteralPath $QueuePath | ConvertFrom-Json
    if ($null -eq $queue.tasks) {
        $queue | Add-Member -NotePropertyName tasks -NotePropertyValue @() -Force
    } elseif ($queue.tasks -isnot [System.Array]) {
        $queue.tasks = @($queue.tasks)
    }
    $queue
}

function Get-TaskDependencyIds($Task, $KnownIds) {
    if (-not $Task.PSObject.Properties['depends_on'] -or -not $Task.depends_on) { return @() }
    @(@($Task.depends_on) | ForEach-Object { [string]$_ } | Where-Object { $KnownIds.ContainsKey($_) })
}

# Returns the ids on one dependency cycle (first id not repeated), or $null.
# Nodes are ids; Dependencies maps an id to the ids that must come before it.
# An id that is not a node is ignored. Iterative DFS so a long queue cannot
# exhaust the call stack.
function Find-DependencyCycle($Nodes, $Dependencies) {
    $nodeSet = @{}
    foreach ($node in @($Nodes)) { $nodeSet[[string]$node] = $true }
    $color = @{}
    foreach ($startNode in @($Nodes)) {
        $start = [string]$startNode
        if ($color.ContainsKey($start) -and $color[$start] -eq 2) { continue }
        $stack = [System.Collections.Generic.List[object]]::new()
        $path = [System.Collections.Generic.List[string]]::new()
        [void]$stack.Add([pscustomobject]@{ Id = $start; Index = 0 })
        $color[$start] = 1
        [void]$path.Add($start)
        while ($stack.Count -gt 0) {
            $frame = $stack[$stack.Count - 1]
            $deps = @()
            if ($Dependencies.ContainsKey($frame.Id)) {
                $deps = @($Dependencies[$frame.Id] | ForEach-Object { [string]$_ } | Where-Object { $nodeSet.ContainsKey($_) })
            }
            if ($frame.Index -lt $deps.Count) {
                $next = $deps[$frame.Index]
                $frame.Index++
                if (-not $color.ContainsKey($next)) {
                    $color[$next] = 1
                    [void]$path.Add($next)
                    [void]$stack.Add([pscustomobject]@{ Id = $next; Index = 0 })
                } elseif ($color[$next] -eq 1) {
                    $cycleStart = $path.IndexOf($next)
                    if ($cycleStart -ge 0) { return @($path[$cycleStart..($path.Count - 1)]) }
                }
            } else {
                $color[$frame.Id] = 2
                [void]$stack.RemoveAt($stack.Count - 1)
                [void]$path.RemoveAt($path.Count - 1)
            }
        }
    }
    $null
}

# Pure queue normalizer: queue object in, task order and finished_at values out,
# no file IO and no mutation. Unfinished tasks are grouped by lane, the lane
# groups are ordered by their cross-lane depends_on edges (lane number as the
# tie-break), and each lane is in stable topological order. Done tasks follow as
# one finished section, oldest derivable finish time first. A dependency cycle
# throws with the cycle ids, so the caller refuses the write.
function Get-NormalizedTaskOrder($queue) {
    $tasks = @($queue.tasks)
    $unfinished = @($tasks | Where-Object { $_.status -ne 'done' })
    $finished = @($tasks | Where-Object { $_.status -eq 'done' })

    $unfinishedById = @{}
    foreach ($task in $unfinished) {
        if ($task.PSObject.Properties['id'] -and $task.id) { $unfinishedById[[string]$task.id] = $task }
    }

    $laneOf = @{}
    $laneTasks = @{}
    foreach ($task in $unfinished) {
        $id = [string]$task.id
        $lane = Get-TaskLane $task
        $laneOf[$id] = $lane
        if (-not $laneTasks.ContainsKey($lane)) { $laneTasks[$lane] = [System.Collections.Generic.List[object]]::new() }
        [void]$laneTasks[$lane].Add($task)
    }

    $allDeps = @{}
    $sameLaneDeps = @{}
    $laneDeps = @{}
    foreach ($task in $unfinished) {
        $id = [string]$task.id
        $taskLane = $laneOf[$id]
        $deps = @(Get-TaskDependencyIds $task $unfinishedById)
        if ($deps.Count -gt 0) { $allDeps[$id] = $deps }
        $localDeps = @($deps | Where-Object { $laneOf[$_] -eq $taskLane })
        if ($localDeps.Count -gt 0) { $sameLaneDeps[$id] = $localDeps }
        foreach ($depId in $deps) {
            $depLane = $laneOf[$depId]
            if ($depLane -eq $taskLane) { continue }
            $taskKey = [string]$taskLane
            $depKey = [string]$depLane
            if (-not $laneDeps.ContainsKey($taskKey)) { $laneDeps[$taskKey] = @() }
            if ($laneDeps[$taskKey] -notcontains $depKey) { $laneDeps[$taskKey] = @($laneDeps[$taskKey]) + $depKey }
        }
    }

    # A genuine dependency cycle among tasks is a queue error, whether the edges
    # stay inside one lane or cross lanes.
    $taskCycle = Find-DependencyCycle @($unfinished | ForEach-Object { [string]$_.id }) $allDeps
    if ($taskCycle) {
        throw ('queue dependency cycle among tasks: {0}' -f (@($taskCycle | Select-Object -Unique) -join ', '))
    }

    # Lane groups: a lane that some unfinished task depends on comes first. When
    # independent chains point both ways between lanes no lane order satisfies
    # every edge; the lane number is the tie-break so the queue still writes
    # (the task graph itself is acyclic).
    $laneNodes = @($laneTasks.Keys | Sort-Object)
    $laneOrder = [System.Collections.Generic.List[int]]::new()
    $remainingLanes = [System.Collections.Generic.List[int]]::new()
    foreach ($lane in $laneNodes) { [void]$remainingLanes.Add([int]$lane) }
    $emittedLanes = @{}
    while ($remainingLanes.Count -gt 0) {
        $picked = $null
        foreach ($lane in $remainingLanes) {
            $ready = $true
            if ($laneDeps.ContainsKey([string]$lane)) {
                foreach ($depLane in $laneDeps[[string]$lane]) {
                    if (-not $emittedLanes.ContainsKey([string]$depLane)) { $ready = $false; break }
                }
            }
            if ($ready) { $picked = $lane; break }
        }
        if ($null -eq $picked) { $picked = $remainingLanes[0] }
        [void]$laneOrder.Add($picked)
        $emittedLanes[[string]$picked] = $true
        [void]$remainingLanes.Remove($picked)
    }

    # Within a lane: stable topological order, dependencies first.
    $orderedUnfinished = [System.Collections.Generic.List[object]]::new()
    foreach ($lane in $laneOrder) {
        $inLane = @($laneTasks[$lane])
        $remaining = [System.Collections.Generic.List[object]]::new()
        foreach ($task in $inLane) { [void]$remaining.Add($task) }
        $emitted = @{}
        while ($remaining.Count -gt 0) {
            $picked = $null
            foreach ($task in $remaining) {
                $ready = $true
                if ($sameLaneDeps.ContainsKey([string]$task.id)) {
                    foreach ($depId in $sameLaneDeps[[string]$task.id]) {
                        if (-not $emitted.ContainsKey([string]$depId)) { $ready = $false; break }
                    }
                }
                if ($ready) { $picked = $task; break }
            }
            if ($null -eq $picked) {
                $cycle = Find-DependencyCycle @($remaining | ForEach-Object { [string]$_.id }) $sameLaneDeps
                $ids = if ($cycle) { @($cycle | Select-Object -Unique) } else { @($remaining | ForEach-Object { [string]$_.id }) }
                throw ('queue dependency cycle among tasks: {0}' -f ($ids -join ', '))
            }
            [void]$orderedUnfinished.Add($picked)
            $emitted[[string]$picked.id] = $true
            [void]$remaining.Remove($picked)
        }
    }

    # Finished section: oldest derivable finish time first, so the task that just
    # finished is appended at the end. A done record with no finished_at migrates
    # from the last progress entry's timestamp; one with no derivable time keeps
    # its relative order at the front of the section.
    $finishedAt = @{}
    $untimed = [System.Collections.Generic.List[object]]::new()
    $timed = [System.Collections.Generic.List[object]]::new()
    $index = 0
    foreach ($task in $finished) {
        $time = $null
        if ($task.PSObject.Properties['finished_at'] -and $task.finished_at) {
            # Keep an existing value verbatim; only sort by its instant.
            try { $time = ConvertTo-UtcDateTime $task.finished_at } catch { $time = $null }
        } else {
            $entries = @(Get-TaskProgress $task)
            if ($entries.Count -gt 0) {
                try {
                    $time = ConvertTo-UtcDateTime $entries[$entries.Count - 1].at
                    $finishedAt[[string]$task.id] = $time.ToString('o')
                } catch { $time = $null }
            }
        }
        if ($null -eq $time) {
            [void]$untimed.Add($task)
        } else {
            [void]$timed.Add([pscustomobject]@{ Task = $task; Time = $time; Index = $index })
        }
        $index++
    }
    $orderedTimed = @($timed | Sort-Object -Property Time, Index | ForEach-Object { $_.Task })
    $orderedFinished = @($untimed) + @($orderedTimed)

    [pscustomobject]@{
        Tasks      = @($orderedUnfinished) + @($orderedFinished)
        FinishedAt = $finishedAt
    }
}

function Save-Queue($queue) {
    # Normalize and validate before touching the file, so a dependency cycle
    # refuses the write and leaves tasks.json unchanged.
    $normalized = Get-NormalizedTaskOrder $queue
    foreach ($task in $normalized.Tasks) {
        $id = if ($task.PSObject.Properties['id']) { [string]$task.id } else { '' }
        if ($id -and $normalized.FinishedAt.ContainsKey($id)) {
            $task | Add-Member -NotePropertyName finished_at -NotePropertyValue $normalized.FinishedAt[$id] -Force
        }
    }
    $queue.tasks = @($normalized.Tasks)
    Ensure-QueueDirectory
    $queue.updated_at = Get-UtcNow
    $json = $queue | ConvertTo-Json -Depth 20
    $temp = "$QueuePath.tmp"
    [System.IO.File]::WriteAllText($temp, $json, [System.Text.UTF8Encoding]::new($false))
    [System.IO.File]::Move($temp, $QueuePath, $true)
}

function Get-Tasks($queue) { @($queue.tasks) }

function Find-Task($queue, [string]$Id) {
    Get-Tasks $queue | Where-Object { $_.id -eq $Id } | Select-Object -First 1
}

function Add-QueueTaskRecord($queue, $record) {
    # Validate and normalize one new task record, then append it. Save-Queue
    # owns ordering, so the caller only needs the lock and a re-read.
    if ($null -eq $record -or $record -is [array]) {
        throw '-AddTask expects one JSON task object, not an array or an empty file.'
    }
    $id = if ($record.PSObject.Properties['id']) { [string]$record.id } else { '' }
    if (-not $id) { throw '-AddTask task record has no id.' }
    [void](Get-TaskLane $record)
    if ($record.PSObject.Properties['branch'] -and $record.branch) {
        $branchError = Get-TaskBranchError ([string]$record.branch)
        if ($branchError) { throw "-AddTask $branchError." }
    }
    if (Find-Task $queue $id) {
        throw "Task '$id' already exists; use -Checkpoint to update it or -Remove first."
    }
    $status = if ($record.PSObject.Properties['status']) { [string]$record.status } else { 'pending' }
    if ($status -ne 'pending') {
        throw "-AddTask adds a pending task (got '$status')."
    }
    foreach ($default in @(
            @('status', 'pending'), @('stage', 'fixture'), @('pr', $null),
            @('attempts', 0), @('claimed_at', $null),
            @('claimed_by_pid', $null), @('last_error', $null))) {
        $name = [string]$default[0]
        if (-not $record.PSObject.Properties[$name]) {
            $record | Add-Member -NotePropertyName $name -NotePropertyValue $default[1]
        }
    }
    $record.status = 'pending'
    $record.attempts = 0
    $record.claimed_at = $null
    $record.claimed_by_pid = $null
    $record.last_error = $null
    $record.pr = $null
    $queue.tasks = @(Get-Tasks $queue) + $record
    $record
}

# A merged-outside-the-runner close only applies to a task a runner or architect
# still holds: blocked (including stage pr_open) or a claimed task at any stage.
function Test-CompleteTaskStatus([string]$Status) {
    $Status -eq 'claimed' -or $Status -eq 'blocked'
}

# Accept a full pull-request URL and return the number gh uses.
function ConvertTo-PrNumber([string]$Value) {
    $text = if ($null -eq $Value) { '' } else { ([string]$Value).Trim() }
    if ($text -match '^https?://\S+/pull/([0-9]+)(?:$|[/?#])') { return $Matches[1] }
    throw "Could not read a PR number from '$Value'; pass a full pull request URL like https://github.com/owner/repo/pull/123."
}

# -Pr wins over the task's stored PR; the stored value is trimmed and recorded.
function Resolve-CompleteTaskPr($Task, [string]$ExplicitPr) {
    $supplied = -not [string]::IsNullOrWhiteSpace($ExplicitPr)
    $value = if ($supplied) {
        $ExplicitPr.Trim()
    } elseif ($Task -and $Task.PSObject.Properties['pr'] -and $Task.pr) {
        ([string]$Task.pr).Trim()
    } else {
        ''
    }
    if (-not $value) {
        $id = if ($Task -and $Task.PSObject.Properties['id']) { [string]$Task.id } else { '' }
        throw "Task '$id' has no PR; pass -Pr with the merged pull request URL."
    }
    [pscustomobject]@{
        Number   = ConvertTo-PrNumber $value
        Value    = $value
        Supplied = $supplied
    }
}

# Returns $null when the PR state allows the close, otherwise a refusal message.
# Any non-empty state other than MERGED refuses, regardless of gh's exit code;
# an unreadable (empty) state proceeds only for an explicit -Pr.
function Get-CompleteTaskStateRefusal([string]$PrNumber, [string]$PrState, [bool]$PrSupplied) {
    if ($PrState -eq 'MERGED') { return $null }
    if ($PrState) {
        return "PR #$PrNumber is $PrState; only a MERGED pull request completes a task."
    }
    if ($PrSupplied) { return $null }
    return "Could not verify PR #$PrNumber with gh; pass -Pr with the merged pull request URL to proceed."
}

# Apply the close to one task record. The caller owns the queue lock and save.
function Set-CompleteTaskRecord($Task, [string]$PrValue, [string]$PrNumber) {
    $detail = "PR #$PrNumber was merged outside the runner"
    $Task.status = 'done'
    $Task.stage = 'merged'
    $Task | Add-Member -NotePropertyName pr -NotePropertyValue $PrValue -Force
    $Task | Add-Member -NotePropertyName claimed_at -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName claimed_by_pid -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName last_error -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName finished_at -NotePropertyValue (Get-UtcNow) -Force
    Add-TaskProgressEvent $Task 'merged' $detail
    $detail
}

# The -CompleteTask command. The probes exist so the self-tests can drive the
# real lock/read/validate/resolve/state/apply/save sequence in memory: no gh,
# no queue file, and no filesystem lock.
function Invoke-CompleteTaskCommand {
    param(
        [string]$TaskId,
        [string]$ExplicitPr,
        [scriptblock]$LockProbe = { Enter-QueueLock },
        [scriptblock]$ReadProbe = { Read-Queue },
        [scriptblock]$SaveProbe = { param($q) Save-Queue $q },
        [scriptblock]$StateProbe = {
            param([string]$Number)
            $state = ''
            Push-Location $script:RepoRoot
            try {
                $state = ([string](& gh pr view $Number --json state --jq '.state' 2>$null)).Trim()
            } catch {
                $state = ''
            } finally {
                Pop-Location
            }
            $state
        }
    )

    # Phase 1: validate the id, status, and PR under the lock, then release it
    # before gh so a slow network call never blocks the other lane.
    $lock = & $LockProbe
    try {
        $queue = & $ReadProbe
        $target = Find-Task $queue $TaskId
        if (-not $target) { throw "No task with id '$TaskId'." }
        $targetStatus = [string]$target.status
        if (-not (Test-CompleteTaskStatus $targetStatus)) {
            throw "Task '$TaskId' is $targetStatus/$($target.stage); -CompleteTask closes only a claimed or blocked task."
        }
        $resolvedPr = Resolve-CompleteTaskPr $target $ExplicitPr
    } finally {
        $lock.Dispose()
    }

    # gh runs with no queue lock held. A non-zero exit is not special: any
    # non-empty state other than MERGED refuses. Only an exception or an empty
    # stdout is an unreadable state, and only an explicit -Pr may proceed then.
    $prState = ''
    try {
        $prState = ([string](& $StateProbe $resolvedPr.Number)).Trim()
    } catch {
        $prState = ''
    }
    $refusal = Get-CompleteTaskStateRefusal $resolvedPr.Number $prState $resolvedPr.Supplied
    if ($refusal) { throw $refusal }

    # Phase 2: re-read and re-validate because the task may have changed while
    # gh was running, then apply and save.
    $lock = & $LockProbe
    try {
        $queue = & $ReadProbe
        $target = Find-Task $queue $TaskId
        if (-not $target) { throw "No task with id '$TaskId'." }
        $targetStatus = [string]$target.status
        if (-not (Test-CompleteTaskStatus $targetStatus)) {
            throw "Task '$TaskId' is now $targetStatus/$($target.stage); -CompleteTask closes only a claimed or blocked task."
        }
        $detail = Set-CompleteTaskRecord $target $resolvedPr.Value $resolvedPr.Number
        & $SaveProbe $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host ("{0} - done/merged - {1}" -f $TaskId, $detail)
}

function Get-TaskTouches($Task) {
    if (-not $Task.PSObject.Properties['touches'] -or $null -eq $Task.touches) { return @() }
    @($Task.touches | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
}

function Test-PathPrefixOverlap([string]$Left, [string]$Right) {
    $leftPath = $Left.Replace('\', '/').TrimEnd('/')
    $rightPath = $Right.Replace('\', '/').TrimEnd('/')
    if (-not $leftPath -or -not $rightPath) { return $false }
    if ($leftPath -eq $rightPath) { return $true }
    ($leftPath.StartsWith($rightPath + '/', [StringComparison]::OrdinalIgnoreCase) -or
        $rightPath.StartsWith($leftPath + '/', [StringComparison]::OrdinalIgnoreCase))
}

function Test-TouchesDisjoint($Left, $Right) {
    foreach ($leftPath in @($Left)) {
        foreach ($rightPath in @($Right)) {
            if (Test-PathPrefixOverlap $leftPath $rightPath) { return $false }
        }
    }
    $true
}

function Test-TaskRunnable($queue, $Task) {
    if ($Task.status -ne 'pending') { return $false }
    if ($Task.PSObject.Properties['depends_on'] -and $Task.depends_on) {
        foreach ($dependency in @($Task.depends_on)) {
            $depTask = Find-Task $queue ([string]$dependency)
            if (-not $depTask -or $depTask.status -ne 'done') { return $false }
        }
    }
    $true
}

# A lane with no runnable task of its own may move one runnable pending task
# from the other lane. The move is allowed only when the candidate declares
# `touches` and every other unfinished task in the source lane, and every
# unfinished task in the target lane, declares touches disjoint from it.
function Get-StealableTask($queue, [int]$Lane) {
    $otherLane = if ($Lane -eq 1) { 2 } else { 1 }
    $sourceOpen = @(Get-Tasks $queue | Where-Object { $_.status -ne 'done' -and (Get-TaskLane $_) -eq $otherLane })
    $targetOpen = @(Get-Tasks $queue | Where-Object { $_.status -ne 'done' -and (Get-TaskLane $_) -eq $Lane })
    foreach ($candidate in (Get-Tasks $queue)) {
        if ((Get-TaskLane $candidate) -ne $otherLane) { continue }
        if (-not (Test-TaskRunnable $queue $candidate)) { continue }
        $touches = @(Get-TaskTouches $candidate)
        if ($touches.Count -eq 0) { continue }
        $safe = $true
        foreach ($other in $sourceOpen) {
            if ($other.id -eq $candidate.id) { continue }
            $otherTouches = @(Get-TaskTouches $other)
            if ($otherTouches.Count -eq 0 -or -not (Test-TouchesDisjoint $touches $otherTouches)) {
                $safe = $false
                break
            }
        }
        if ($safe) {
            foreach ($other in $targetOpen) {
                $otherTouches = @(Get-TaskTouches $other)
                if ($otherTouches.Count -eq 0 -or -not (Test-TouchesDisjoint $touches $otherTouches)) {
                    $safe = $false
                    break
                }
            }
        }
        if ($safe) { return $candidate }
    }
    $null
}

function Get-MaxAttempts($queue) {
    if ($queue.PSObject.Properties['max_attempts'] -and $queue.max_attempts) { [int]$queue.max_attempts } else { 3 }
}

function Get-TaskTimeout($queue) {
    if ($TaskTimeoutMinutes -gt 0) { return $TaskTimeoutMinutes }
    if ($queue.PSObject.Properties['task_timeout_minutes'] -and $queue.task_timeout_minutes) { return [int]$queue.task_timeout_minutes }
    return 90
}

function Get-StageTimeout($queue) {
    if ($StageTimeoutMinutes -gt 0) { return $StageTimeoutMinutes }
    if ($queue.PSObject.Properties['stage_timeout_minutes'] -and $queue.stage_timeout_minutes) { return [int]$queue.stage_timeout_minutes }
    return 40
}

function Get-CheckWaitMinutes($queue) {
    if ($CheckWaitMinutes -gt 0) { return $CheckWaitMinutes }
    if ($queue.PSObject.Properties['check_wait_minutes'] -and [int]$queue.check_wait_minutes -gt 0) {
        return [int]$queue.check_wait_minutes
    }
    return 15
}

function Get-ConflictRepairAttempts($queue) {
    if ($ConflictRepairAttempts -gt 0) { return $ConflictRepairAttempts }
    if ($queue.PSObject.Properties['conflict_repair_attempts'] -and $null -ne $queue.conflict_repair_attempts) {
        return [Math]::Max(0, [int]$queue.conflict_repair_attempts)
    }
    return 1
}

function Get-CheckRerunAttempts($queue) {
    if ($CheckRerunAttempts -gt 0) { return $CheckRerunAttempts }
    if ($queue.PSObject.Properties['check_rerun_attempts'] -and $null -ne $queue.check_rerun_attempts) {
        return [Math]::Max(0, [int]$queue.check_rerun_attempts)
    }
    return 1
}

function Get-LeaseMinutes($queue) {
    if ($queue.PSObject.Properties['lease_minutes'] -and $queue.lease_minutes) { [int]$queue.lease_minutes } else { 120 }
}

function ConvertTo-UtcDateTime($value) {
    if ($value -is [DateTime]) { return $value.ToUniversalTime() }
    if ($value -is [DateTimeOffset]) { return $value.UtcDateTime }
    [DateTimeOffset]::Parse([string]$value, [System.Globalization.CultureInfo]::InvariantCulture).UtcDateTime
}

function Get-ClaudePath {
    $cmd = Get-Command claude -ErrorAction SilentlyContinue
    if (-not $cmd) { throw 'claude was not found on PATH. Pass -ClaudePath.' }
    $cmd.Source
}

function Enter-QueueLock([int]$TimeoutSeconds = 30) {
    Ensure-QueueDirectory
    $lockPath = "$QueuePath.lock"
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    do {
        try {
            return [System.IO.File]::Open(
                $lockPath,
                [System.IO.FileMode]::OpenOrCreate,
                [System.IO.FileAccess]::ReadWrite,
                [System.IO.FileShare]::None)
        } catch [System.IO.IOException] {
            Start-Sleep -Milliseconds 200
        }
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Another queue runner holds $lockPath."
}

function Invoke-Claude([string]$Brief, [int]$TimeoutMinutes, [string]$TaskId = '', [int]$StageTimeoutMinutes = 0, [string]$PermissionMode = 'acceptEdits') {
    if (-not $script:ClaudePath) { $script:ClaudePath = Get-ClaudePath }
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $script:ClaudePath
    foreach ($arg in @('-p', $Brief, '--permission-mode', $PermissionMode)) {
        $psi.ArgumentList.Add($arg)
    }
    $psi.WorkingDirectory = $script:RepoRoot
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true

    $proc = [System.Diagnostics.Process]::Start($psi)
    $stdout = $proc.StandardOutput.ReadToEndAsync()
    $stderr = $proc.StandardError.ReadToEndAsync()
    $started = [DateTime]::UtcNow
    $timedOut = $false
    $reason = ''
    $progressSeen = 0
    if ($TaskId) {
        try {
            $initial = Find-Task (Read-Queue) $TaskId
            if ($initial -and $initial.PSObject.Properties['progress'] -and $initial.progress) {
                $progressSeen = @($initial.progress).Count
            }
        } catch { }
    }

    while (-not $proc.HasExited) {
        Start-Sleep -Seconds 15
        $now = [DateTime]::UtcNow
        if (($now - $started).TotalMinutes -ge $TimeoutMinutes) {
            $timedOut = $true
            $reason = "task timeout after $TimeoutMinutes minutes"
            break
        }
        if ($TaskId) {
            $current = $null
            try { $current = Find-Task (Read-Queue) $TaskId } catch { }
            if ($current) {
                $progress = @()
                if ($current.PSObject.Properties['progress'] -and $current.progress) {
                    $progress = @($current.progress)
                }
                if ($progress.Count -lt $progressSeen) { $progressSeen = $progress.Count }
                for ($i = $progressSeen; $i -lt $progress.Count; $i++) {
                    $entry = $progress[$i]
                    Write-RunnerLog ("{0} - {1}" -f ([string]$entry.event), ([string]$entry.detail))
                }
                $progressSeen = $progress.Count

                if ($StageTimeoutMinutes -gt 0 -and $current.claimed_at) {
                    try {
                        $lastCheckpoint = ConvertTo-UtcDateTime $current.claimed_at
                        if (($now - $lastCheckpoint).TotalMinutes -ge $StageTimeoutMinutes) {
                            $timedOut = $true
                            $reason = "stage timeout after $StageTimeoutMinutes minutes without a queue checkpoint"
                            break
                        }
                    } catch { }
                }
            }
        }
    }

    if ($timedOut) { try { $proc.Kill($true) } catch { } }
    $proc.WaitForExit()

    [pscustomobject]@{
        TimedOut = $timedOut
        Reason   = $reason
        ExitCode = $proc.ExitCode
        Stdout   = $stdout.GetAwaiter().GetResult()
        Stderr   = $stderr.GetAwaiter().GetResult()
    }
}

function Reset-StaleClaims($queue) {
    $lease = Get-LeaseMinutes $queue
    $maxAttempts = Get-MaxAttempts $queue
    $now = [DateTime]::UtcNow
    $changed = $false
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -ne 'claimed') { continue }

        $ownerKnown = $false
        $ownerAlive = $false
        if ($task.PSObject.Properties['claimed_by_pid'] -and $task.claimed_by_pid) {
            $ownerKnown = $true
            $ownerAlive = $null -ne (Get-Process -Id ([int]$task.claimed_by_pid) -ErrorAction SilentlyContinue)
        }

        $expired = $true
        if ($task.claimed_at) {
            $expired = ($now - (ConvertTo-UtcDateTime $task.claimed_at)).TotalMinutes -ge $lease
        }

        if ($ownerAlive -and -not $expired) { continue }
        if (-not $ownerKnown -and -not $expired) { continue }

        $task.claimed_at = $null
        $task.claimed_by_pid = $null
        if ([int]$task.attempts -ge $maxAttempts) {
            $task.status = 'blocked'
            $task.last_error = 'attempts exhausted after a stale claim'
        } else {
            $task.status = 'pending'
            $task.last_error = 'reclaimed after a stale claim'
        }
        $changed = $true
    }
    if ($changed) { Save-Queue $queue }
}

function Block-Exhausted($queue) {
    $maxAttempts = Get-MaxAttempts $queue
    $changed = $false
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -eq 'pending' -and [int]$task.attempts -ge $maxAttempts) {
            $task.status = 'blocked'
            $task.last_error = 'attempts exhausted'
            $changed = $true
        }
    }
    if ($changed) { Save-Queue $queue }
}

function Get-RunnableTask($queue, [int]$Lane) {
    $done = @{}
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -eq 'done') { $done[[string]$task.id] = $true }
    }
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -ne 'pending') { continue }
        if ((Get-TaskLane $task) -ne $Lane) { continue }
        if ($task.PSObject.Properties['depends_on'] -and $task.depends_on) {
            $blocked = $false
            foreach ($dep in @($task.depends_on)) {
                if (-not $done.ContainsKey([string]$dep)) { $blocked = $true; break }
            }
            if ($blocked) { continue }
        }
        return $task
    }
    return $null
}

function Set-TaskFailure($task, [string]$Message) {
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $current = Find-Task $queue $task.id
        if (-not $current -or $current.status -eq 'done' -or $current.status -eq 'blocked') { return }
        $current.claimed_at = $null
        $current.claimed_by_pid = $null
        $current.last_error = $Message
        if ([int]$current.attempts -ge (Get-MaxAttempts $queue)) {
            $current.status = 'blocked'
        } else {
            $current.status = 'pending'
        }
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
}

# Blocked-task recovery. A normalized error fingerprint plus a class lets the
# runner retry a known-transient block at most once; a read-only triage verdict
# covers the rest when -TriageOnBlock is set.
function Get-ErrorFingerprint([string]$Message) {
    $text = [string]$Message
    if (-not $text) { return [pscustomobject]@{ Hash = ''; Text = '' } }
    $text = $text -replace '(?i)\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?', '<timestamp>'
    $text = $text -replace '(?i)\b\d{4}-\d{2}-\d{2}\b', '<date>'
    $text = $text -replace '(?i)%TEMP%(?:[\\/][^\s''"]*)?', '<temp>'
    $text = $text -replace '(?i)(?:[A-Za-z]:)?(?:[\\/][^\\/\s''"]+)*[\\/](?:Temp|tmp)(?=[\\/]|\s|$)(?:[\\/][^\s''"]*)?', '<temp>'
    $text = $text -replace '(?i)\b(?:PR|pull\s+request|pull)\s*#?\d+', '<pr>'
    $text = $text -replace '(?i)\bruns?[/ ]#?\d+', '<run>'
    $text = $text -replace '#\d+', '#<n>'
    $text = $text -replace '(?i)\b[0-9a-f]{7,64}\b', '<hash>'
    $text = ($text -replace '\s+', ' ').Trim()
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $digest = $sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($text))
    } finally {
        $sha.Dispose()
    }
    $hash = -join ($digest[0..5] | ForEach-Object { $_.ToString('x2') })
    [pscustomobject]@{ Hash = $hash; Text = $text }
}

function Get-TransientClass([string]$Message) {
    if (-not $Message) { return $null }
    if ($Message -match '(?i)(checks?\s+failed|checks?\s+still\s+pending|still\s+pending|no\s+checks\s+in\s+rollup|no\s+checks\s+reported)') {
        return 'ci-flake'
    }
    if ($Message -match '(?i)(\bgh\b|github|network|connection\s+(?:reset|refused|timed\s+out|closed|aborted)|\bcould\s+not\s+connect\b|tls|\b50[23]\b|could\s+not\s+read\s+(?:the\s+)?(?:check\s+)?rollup)') {
        return 'gh-network'
    }
    if ($Message -match '(?i)(timed\s+out|time\s*out|stage\s+timeout|no\s+queue\s+checkpoint|killed)') {
        return 'killed-stage-timeout'
    }
    if ($Message -match '(?i)(dirty|worktree|local\s+changes|uncommitted|would\s+be\s+overwritten)') {
        return 'dirty-worktree'
    }
    return $null
}

function Get-TransientReason([string]$Class) {
    switch ($Class) {
        'ci-flake' { return 'transient CI check failure' }
        'gh-network' { return 'transient GitHub/network error' }
        'killed-stage-timeout' { return 'stage or task timeout' }
        'dirty-worktree' { return 'dirty worktree left by a killed process' }
        default { return 'transient error' }
    }
}

function Test-AutoUnblockRecorded($Task, [string]$Fingerprint) {
    if (-not $Fingerprint) { return $false }
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    foreach ($entry in @($Task.progress)) {
        if ([string]$entry.event -ne 'auto-unblock') { continue }
        if (([string]$entry.detail) -match 'fingerprint=([0-9a-f]+)' -and $Matches[1] -eq $Fingerprint) {
            return $true
        }
    }
    $false
}

function Get-TransientRecoveryDecision($Task) {
    $message = [string]$Task.last_error
    if (-not $message) { return $null }
    $class = Get-TransientClass $message
    if (-not $class) { return $null }
    $fingerprint = Get-ErrorFingerprint $message
    if (-not $fingerprint.Hash) { return $null }
    if (Test-AutoUnblockRecorded $Task $fingerprint.Hash) { return $null }
    [pscustomobject]@{
        Class       = $class
        Fingerprint = $fingerprint.Hash
        Reason      = Get-TransientReason $class
    }
}

function Test-LastProgressTriage($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    $entries = @($Task.progress)
    if ($entries.Count -eq 0) { return $false }
    $last = $entries[$entries.Count - 1]
    ([string]$last.event) -eq 'triage'
}

function Test-TaskNeedsTriage($Task) {
    if ([string]$Task.status -ne 'blocked') { return $false }
    -not (Test-LastProgressTriage $Task)
}

function Get-TriageRetryCount($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return 0 }
    @($Task.progress | Where-Object {
            ([string]$_.event -eq 'triage') -and (([string]$_.detail) -match '^triage retry')
        }).Count
}

function Invoke-TransientRecovery($queue) {
    $changed = $false
    foreach ($task in (Get-Tasks $queue)) {
        if ([string]$task.status -ne 'blocked') { continue }
        if ((Get-TaskLane $task) -ne $QueueNumber) { continue }
        # A recorded triage verdict is authoritative; do not override it.
        if (Test-LastProgressTriage $task) { continue }
        $decision = Get-TransientRecoveryDecision $task
        if ($null -eq $decision) { continue }
        $task.status = 'pending'
        $task.attempts = 0
        $task.claimed_at = $null
        $task.claimed_by_pid = $null
        Add-TaskProgressEvent $task 'auto-unblock' ('class={0} fingerprint={1}: {2}' -f $decision.Class, $decision.Fingerprint, $decision.Reason)
        Write-Stamped ('auto-unblock {0}: {1} failure cleared for one retry' -f $task.id, $decision.Class)
        $changed = $true
    }
    if ($changed) { Save-Queue $queue }
}

function Get-TaskCompact($Task) {
    $fields = [ordered]@{}
    foreach ($name in @('id', 'title', 'goal', 'phase', 'status', 'stage', 'attempts', 'last_error', 'touches', 'depends_on', 'branch', 'pr', 'notes')) {
        if ($Task.PSObject.Properties[$name]) { $fields[$name] = $Task.$name }
    }
    $fields | ConvertTo-Json -Depth 10 -Compress
}

function Get-TriageTimeline($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return '(no progress events)' }
    $entries = @($Task.progress)
    if ($entries.Count -gt 40) { $entries = @($entries | Select-Object -Last 40) }
    (@($entries | ForEach-Object { '{0} {1} - {2}' -f ([string]$_.at), ([string]$_.event), ([string]$_.detail) }) -join "`n")
}

function Get-TaskAttemptLogPath([string]$TaskId) {
    if (-not $TaskId) { return '' }
    try {
        $dir = Get-LogDirectory
        if (-not (Test-Path -LiteralPath $dir)) { return '' }
        $log = Get-ChildItem -LiteralPath $dir -Filter ("{0}-attempt*.log" -f $TaskId) -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime | Select-Object -Last 1
        if ($log) { return $log.FullName }
    } catch { }
    ''
}

function Get-TriageLogPath([string]$TaskId) {
    $attempt = Get-TaskAttemptLogPath $TaskId
    if ($attempt) { return $attempt }
    if (-not $TaskId) { return '' }
    Join-Path (Get-LogDirectory) ("{0}-triage.log" -f $TaskId)
}

function Get-LastCiConclusion($Task) {
    if ($Task.PSObject.Properties['progress'] -and $Task.progress) {
        $last = ''
        foreach ($entry in @($Task.progress)) {
            if ([string]$entry.event -in @('checks-failed', 'checks-rerun')) {
                $last = '{0}: {1}' -f ([string]$entry.event), ([string]$entry.detail)
            }
        }
        if ($last) { return $last }
    }
    if ($Task.last_error) { return [string]$Task.last_error }
    '(none)'
}

function ConvertFrom-TriageVerdict([string]$Text) {
    if (-not $Text) { return $null }
    $start = $Text.IndexOf('{')
    if ($start -lt 0) { return $null }
    $depth = 0
    $end = -1
    $inString = $false
    $escaped = $false
    for ($i = $start; $i -lt $Text.Length; $i++) {
        $ch = $Text[$i]
        if ($inString) {
            if ($escaped) {
                $escaped = $false
            } elseif ($ch -eq [char]'\') {
                $escaped = $true
            } elseif ($ch -eq [char]'"') {
                $inString = $false
            }
            continue
        }
        if ($ch -eq [char]'"') {
            $inString = $true
        } elseif ($ch -eq [char]'{') {
            $depth++
        } elseif ($ch -eq [char]'}') {
            $depth--
            if ($depth -eq 0) { $end = $i; break }
        }
    }
    if ($end -lt 0) { return $null }
    $json = $Text.Substring($start, $end - $start + 1)
    try { $obj = $json | ConvertFrom-Json } catch { return $null }
    if ($null -eq $obj -or -not $obj.PSObject.Properties['action']) { return $null }
    $action = ([string]$obj.action).Trim().ToLowerInvariant()
    if ($action -notin @('retry', 'skip', 'defer', 'escalate')) { return $null }
    $reason = if ($obj.PSObject.Properties['reason']) { [string]$obj.reason } else { '' }
    $evidence = if ($obj.PSObject.Properties['evidence']) { [string]$obj.evidence } else { '' }
    [pscustomobject]@{ Action = $action; Reason = $reason; Evidence = $evidence }
}

function Add-AttemptLogLine([string]$Path, [string]$Text) {
    if (-not $Path) { return }
    try { Add-Content -LiteralPath $Path -Value ("{0} {1}" -f (Get-UtcNow), $Text) -Encoding utf8 } catch { }
}

function Add-TriageOutputToLog([string]$Path, $Result) {
    if (-not $Path -or -not $Result) { return }
    try {
        Add-Content -LiteralPath $Path -Value '--- triage stdout ---' -Encoding utf8
        if ($Result.Stdout) { Add-Content -LiteralPath $Path -Value $Result.Stdout -Encoding utf8 }
        Add-Content -LiteralPath $Path -Value '--- triage stderr ---' -Encoding utf8
        if ($Result.Stderr) { Add-Content -LiteralPath $Path -Value $Result.Stderr -Encoding utf8 }
    } catch { }
}

function Build-TriageBrief($Task, [string]$LogPath) {
    $compact = Get-TaskCompact $Task
    $timeline = Get-TriageTimeline $Task
    $logTail = ''
    if ($LogPath -and (Test-Path -LiteralPath $LogPath)) {
        try { $logTail = (@(Get-Content -LiteralPath $LogPath -Tail 80) -join "`n") } catch { }
    }
    $gitStatus = (@(& git -C $script:RepoRoot status --short 2>$null) -join "`n")
    $gitLog = (@(& git -C $script:RepoRoot log --oneline -8 2>$null) -join "`n")
    $ci = Get-LastCiConclusion $Task
    @"
You are a read-only triage agent for a blocked queued task in flex-odbc.
You cannot change anything: do not edit code, specs, or baselines; do not run
git mutations (commit, push, checkout, switch, reset, merge, rebase); do not
kill processes or start long builds. Inspect the material below and decide the
next action.

Return strict JSON only, with no prose and no code fence:
{"action":"retry|skip|defer|escalate","reason":"one line","evidence":"short"}

Meaning:
- retry: the block is a transient or fixable environment problem; the runner may
  retry up to a hard budget of two.
- skip: the task should stay blocked; its reason is recorded and it does not
  satisfy dependents.
- defer: the issue is real but must be recorded in docs/deferred.md first.
- escalate: an operator must decide; the lane pauses and stays paused.

Task record (JSON):
$compact

Progress timeline:
$timeline

Attempt log tail:
$logTail

Lane git status --short:
$gitStatus

Lane git log --oneline -8:
$gitLog

Last CI conclusion:
$ci
"@
}

function Invoke-TriageVerdict([string]$TaskId, $Verdict, [string]$LogPath) {
    $reason = if ($Verdict.Reason) { [string]$Verdict.Reason } else { '(no reason)' }
    $detail = ''
    $deferred = $null
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if (-not $task -or -not (Test-TaskNeedsTriage $task)) { return }
        switch ($Verdict.Action) {
            'retry' {
                $prior = Get-TriageRetryCount $task
                if ($prior -lt 2) {
                    $task.status = 'pending'
                    $task.attempts = 0
                    $task.claimed_at = $null
                    $task.claimed_by_pid = $null
                    $detail = 'triage retry {0}/2: {1}' -f ($prior + 1), $reason
                } else {
                    $detail = 'triage retry budget exhausted: {0}' -f $reason
                    $task.last_error = $detail
                }
            }
            'skip' {
                $task.status = 'blocked'
                $task.last_error = 'triage skip: {0}' -f $reason
                $detail = 'triage skip: {0}' -f $reason
            }
            'defer' {
                $detail = 'triage defer: {0}' -f $reason
                $deferred = [pscustomobject]@{
                    Title     = [string]$task.title
                    Body      = ('Task {0} is blocked at {1}/{2}: {3}' -f $task.id, $task.stage, $task.status, $task.last_error)
                    Rationale = ('Triage deferred with evidence: {0}' -f $(if ($Verdict.Evidence) { [string]$Verdict.Evidence } else { '(none)' }))
                }
            }
            'escalate' {
                $task.status = 'blocked'
                $task.last_error = 'triage escalate: {0}' -f $reason
                $detail = 'triage escalate: {0}' -f $reason
            }
        }
        Add-TaskProgressEvent $task 'triage' $detail
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    if (-not $detail) { return }

    Write-Stamped ('triage {0}: {1}' -f $TaskId, $detail)
    Add-AttemptLogLine $LogPath $detail
    if ($deferred) {
        $block = @(
            ('--- docs/deferred.md entry for {0} ---' -f $TaskId),
            ('## {0}' -f $deferred.Title),
            '',
            $deferred.Body,
            '',
            ('Rationale: {0}' -f $deferred.Rationale),
            '--- end deferred entry ---'
        ) -join "`n"
        Write-Host $block
        Add-AttemptLogLine $LogPath $block
    }
    if ($Verdict.Action -eq 'escalate') {
        $script:LanePaused = $true
        $script:LanePauseReason = $reason
        $note = ('operator note: triage escalated {0}; lane {1} pauses' -f $TaskId, $QueueNumber)
        Write-Host $note
        Add-AttemptLogLine $LogPath $note
    }
}

function Register-InvalidTriageVerdict([string]$TaskId, [string]$Detail, [string]$LogPath) {
    $line = 'triage invalid: {0}' -f $Detail
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if ($task -and (Test-TaskNeedsTriage $task)) {
            Add-TaskProgressEvent $task 'triage-invalid' $line
            Save-Queue $queue
        }
    } finally {
        $lock.Dispose()
    }
    Write-Stamped ('triage {0}: {1}' -f $TaskId, $line)
    Add-AttemptLogLine $LogPath $line
}

function Invoke-TriageTask([string]$TaskId) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task -or -not (Test-TaskNeedsTriage $task)) { return }
    $logPath = Get-TriageLogPath $TaskId
    $timeout = Get-StageTimeout $queue
    $brief = Build-TriageBrief $task $logPath
    $result = Invoke-Claude $brief $timeout '' 0 'plan'
    Add-TriageOutputToLog $logPath $result
    if ($result.TimedOut) {
        Register-InvalidTriageVerdict $TaskId ('triage timed out after {0} minutes' -f $timeout) $logPath
        return
    }
    $verdict = ConvertFrom-TriageVerdict $result.Stdout
    if ($null -eq $verdict) {
        $first = ($result.Stdout -split "`r?`n" | Where-Object { $_ } | Select-Object -First 1)
        if (-not $first) { $first = 'no verdict returned' }
        Register-InvalidTriageVerdict $TaskId $first $logPath
        return
    }
    Invoke-TriageVerdict $TaskId $verdict $logPath
}

function Get-TriageCandidates($queue) {
    @(Get-Tasks $queue | Where-Object { (Get-TaskLane $_) -eq $QueueNumber -and (Test-TaskNeedsTriage $_) })
}

function Invoke-TriageCycle {
    if ($script:LanePaused) { return }
    $queue = Read-Queue
    foreach ($candidate in (Get-TriageCandidates $queue)) {
        if ($script:LanePaused) { break }
        $fresh = Find-Task (Read-Queue) $candidate.id
        if (-not $fresh -or -not (Test-TaskNeedsTriage $fresh)) { continue }
        Write-Stamped ('triage {0}: spawning read-only triage (last error: {1})' -f $candidate.id, $fresh.last_error)
        Invoke-TriageTask $candidate.id
    }
}

function Get-CheckRunId($Check) {
    foreach ($name in @('detailsUrl', 'link')) {
        if (-not $Check.PSObject.Properties[$name]) { continue }
        $value = [string]$Check.$name
        if ($value -match '/runs/(\d+)') { return $Matches[1] }
    }
    ''
}

function Get-CheckVerdict($Rollup) {
    if ($null -eq $Rollup) {
        return [pscustomobject]@{ Ok = $false; Pending = @('no checks in rollup'); Failures = @(); FailingRuns = @() }
    }
    $checks = @($Rollup)
    if ($checks.Count -eq 0) {
        return [pscustomobject]@{ Ok = $false; Pending = @('no checks in rollup'); Failures = @(); FailingRuns = @() }
    }
    $pending = @()
    $failures = @()
    $failingRuns = @()
    foreach ($check in $checks) {
        if ($null -eq $check) {
            $failures += 'null check in rollup'
            continue
        }
        $name = if ($check.name) { [string]$check.name } else { [string]$check.context }
        if (-not $name) { $name = '(unnamed)' }
        switch ([string]$check.__typename) {
            'CheckRun' {
                $conclusion = [string]$check.conclusion
                if ([string]$check.status -ne 'COMPLETED') {
                    $status = if ($check.status) { $check.status } else { 'status missing' }
                    $pending += ('{0} {1}' -f $name, $status)
                } elseif ($conclusion -notin @('SUCCESS', 'SKIPPED', 'NEUTRAL')) {
                    $failures += ('{0} {1}' -f $name, $(if ($conclusion) { $conclusion } else { 'conclusion missing' }))
                    $runId = Get-CheckRunId $check
                    if ($runId) { $failingRuns += $runId }
                }
            }
            'StatusContext' {
                $state = [string]$check.state
                if ($state -eq 'PENDING' -or $state -eq 'EXPECTED') {
                    $pending += ('{0} {1}' -f $name, $state)
                } elseif ($state -ne 'SUCCESS') {
                    if ($state -eq 'ERROR' -or $state -eq 'FAILURE') {
                        $failures += ('{0} {1}' -f $name, $state)
                    } else {
                        $pending += ('{0} {1}' -f $name, $(if ($state) { $state } else { 'state missing' }))
                    }
                }
            }
            default {
                $failures += ('{0} unknown check type {1}' -f $name, [string]$check.__typename)
            }
        }
    }
    return [pscustomobject]@{
        Ok          = ($failures.Count -eq 0 -and $pending.Count -eq 0)
        Pending     = @($pending)
        Failures    = @($failures)
        FailingRuns = @($failingRuns | Where-Object { $_ } | Select-Object -Unique)
    }
}

function Wait-ForCheckRegistration {
    param(
        [string]$PrNumber,
        [int]$WaitMinutes,
        [scriptblock]$Probe,
        [scriptblock]$Sleep,
        [scriptblock]$UtcNow,
        [scriptblock]$MergeableProbe = $null
    )
    $deadline = (& $UtcNow).AddMinutes($WaitMinutes)
    while ((& $UtcNow) -lt $deadline) {
        if ($MergeableProbe -and (& $MergeableProbe)) {
            return [pscustomobject]@{ Conflict = $true; Output = @(); Code = 0 }
        }
        $result = & $Probe
        if ($null -eq $result -or -not (@($result.Output) -match 'no checks reported')) {
            return $result
        }
        $remaining = ($deadline - (& $UtcNow)).TotalSeconds
        if ($remaining -le 0) { break }
        & $Sleep ([Math]::Min(10, $remaining))
    }
    return $null
}

# GitHub reports mergeable UNKNOWN while it recomputes after a push. These are
# fixed script constants, not queue settings.
$script:MergeConflictWaitSeconds = 60
$script:MergeConflictPollSeconds = 10

function Get-MergeConflictState($Json) {
    if (-not $Json) { return 'UNKNOWN' }
    try { $view = $Json | ConvertFrom-Json } catch { return 'UNKNOWN' }
    $mergeable = [string]$view.mergeable
    if ($mergeable -eq 'CONFLICTING') { return 'CONFLICTING' }
    if ([string]$view.mergeStateStatus -eq 'DIRTY' -and $mergeable -and $mergeable -ne 'UNKNOWN') { return 'CONFLICTING' }
    if ($mergeable -eq 'MERGEABLE') { return 'MERGEABLE' }
    'UNKNOWN'
}

# Poll a mergeability probe while GitHub reports UNKNOWN and return the first
# CONFLICTING or MERGEABLE state, or UNKNOWN once the bounded window expires.
function Resolve-MergeConflictState {
    param(
        [scriptblock]$Probe,
        [int]$WaitSeconds,
        [int]$IntervalSeconds,
        [scriptblock]$Sleep,
        [scriptblock]$UtcNow
    )
    $deadline = (& $UtcNow).AddSeconds($WaitSeconds)
    while ((& $UtcNow) -lt $deadline) {
        $json = & $Probe
        # A failed probe (gh error, no output) is not a reported state: stop
        # instead of spending the poll window on it.
        if (-not $json) { return 'UNKNOWN' }
        $state = Get-MergeConflictState $json
        if ($state -ne 'UNKNOWN') { return $state }
        $remaining = ($deadline - (& $UtcNow)).TotalSeconds
        if ($remaining -le 0) { break }
        & $Sleep ([Math]::Min($IntervalSeconds, $remaining))
    }
    'UNKNOWN'
}

function Test-PrConflicting {
    param(
        [string]$PrNumber,
        [string]$Branch,
        [scriptblock]$StateProbe = $null,
        [scriptblock]$PathProbe = $null
    )
    if (-not $StateProbe) {
        $StateProbe = { gh pr view $PrNumber --json mergeable,mergeStateStatus 2>$null }.GetNewClosure()
    }
    if (-not $PathProbe) {
        # No GetNewClosure() here: it would bind the probe to a new module
        # where this script's functions are not visible when the runner is
        # invoked with & (the documented launch form), and the probe would
        # fail to resolve Get-ConflictingPaths. The probe runs in this
        # function's scope, so it sees $Branch without a closure.
        $PathProbe = { Get-ConflictingPaths $Branch }
    }
    $sleep = { param($Seconds) Start-Sleep -Milliseconds ([int][Math]::Ceiling(1000 * [double]$Seconds)) }
    $utcNow = { [DateTime]::UtcNow }
    $state = Resolve-MergeConflictState -Probe $StateProbe -WaitSeconds $script:MergeConflictWaitSeconds `
        -IntervalSeconds $script:MergeConflictPollSeconds -Sleep $sleep -UtcNow $utcNow
    if ($state -ne 'CONFLICTING') { return $false }
    $paths = @(& $PathProbe | Where-Object { $_ })
    $paths.Count -gt 0
}

function Get-ConflictPathsFromMergeTree($Output, [int]$ExitCode) {
    if ($ExitCode -eq 0) { return @() }
    $lines = @($Output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
    if ($lines.Count -le 1) { return @() }
    # The first line is the written tree OID; with --name-only the rest are paths.
    @($lines | Select-Object -Skip 1)
}

function Get-ConflictingPaths([string]$Branch) {
    if (-not $Branch) { return @() }
    try {
        # A stale origin/main would hide a conflict; refresh it, but fall back
        # to the local refs when the fetch fails.
        & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
        $output = @(& git -C $script:RepoRoot merge-tree --write-tree --name-only origin/main $Branch 2>$null)
        if ($LASTEXITCODE -eq 0) { return @() }
        Get-ConflictPathsFromMergeTree $output $LASTEXITCODE
    } catch { @() }
}

# Commit subjects on the branch that origin/main does not have. A repair replay
# preserves subjects (cherry-pick keeps the message), so these identify the
# reviewed commits before and after a force-push.
function Get-BranchCommitSubjects([string]$Branch) {
    if (-not $Branch) { return @() }
    try {
        $output = @(& git -C $script:RepoRoot rev-list --format=%s origin/main..$Branch 2>$null)
        if ($LASTEXITCODE -ne 0) { return @() }
        @($output | ForEach-Object { ([string]$_).Trim() } |
            Where-Object { $_ -and $_ -notmatch '^commit [0-9a-f]{7,64}$' })
    } catch { @() }
}

# Reviewed subjects the replay no longer carries. An empty replayed range has
# lost every reviewed subject. Pure; the runner uses it before it pushes.
function Get-MissingReplaySubjects {
    param([string[]]$Reviewed = @(), [string[]]$Replayed = @())
    $reviewedSet = @($Reviewed | Where-Object { $_ } | Select-Object -Unique)
    $replayedSet = @($Replayed | Where-Object { $_ })
    if ($replayedSet.Count -eq 0) { return $reviewedSet }
    @($reviewedSet | Where-Object { $replayedSet -notcontains $_ })
}

function Invoke-ConflictRepair([string]$TaskId, [string]$PrNumber, [string[]]$Paths) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) { return [pscustomobject]@{ Ok = $false; Reason = 'task missing' } }
    $timeout = Get-StageTimeout $queue
    $branch = [string]$task.branch
    $pathText = if (@($Paths).Count -gt 0) { @($Paths) -join ', ' } else { '(none reported)' }
    $taskJson = $task | ConvertTo-Json -Depth 10
    $brief = @"
You are the merge-conflict repair agent for queued task '$TaskId' on PR #$PrNumber.
The runner detected that branch '$branch' conflicts with origin/main.
Conflicting paths: $pathText

Task record:
$taskJson

Repo rules. git rebase, git merge, git reset, and git push are denied: do not use
them. Do not push: the runner verifies your replay and pushes the branch.
Do not edit test-data/expected/*, function-baselines.json, query-baselines.json,
specs, or expectations to make a check pass. Never resolve a conflict by dropping
reviewed code; keep the reviewed slice content plus main's changes.
If the conflict is substantive (a spec, baseline, or protocol change), or you
cannot resolve it without dropping reviewed code, stop, do not push, and exit
with a non-zero status and a one-line reason.

In $script:RepoRoot do exactly this:
1. git fetch origin
2. Record the old tip: git rev-parse $branch
3. git checkout -B $branch origin/main
4. Cherry-pick the commits from the recorded tip that origin/main does not have,
   oldest first (git rev-list --reverse origin/main..<old tip>), resolving each
   conflict as above.
5. Verify with: cargo fmt --all -- --check and a targeted cargo check for the
   crates touched by the replay.
6. Report the new branch tip: git rev-parse $branch

Report what you did in one short paragraph, including the new branch tip. Do not
merge the PR.
"@
    # Record the reviewed subjects and the remote tip before the agent runs.
    # The runner pushes with that tip as an explicit lease, so a branch that
    # moved meanwhile fails the lease instead of being overwritten.
    & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
    $reviewedSubjects = @(Get-BranchCommitSubjects $branch)
    $remoteTipOutput = @(& git -C $script:RepoRoot rev-parse --verify "origin/$branch" 2>$null | Where-Object { $_ })
    $remoteTip = if ($remoteTipOutput.Count -gt 0) { ([string]$remoteTipOutput[0]).Trim() } else { '' }
    if (-not $remoteTip) {
        return [pscustomobject]@{ Ok = $false; Reason = ("could not resolve origin/{0} before repair; refusing to push without a lease" -f $branch) }
    }
    $result = Invoke-Claude $brief $timeout $TaskId
    Write-ProcessOutput $result
    Write-Tail $result.Stdout
    if ($result.TimedOut) {
        return [pscustomobject]@{ Ok = $false; Reason = $result.Reason }
    }
    if ($result.ExitCode -ne 0) {
        $firstError = ($result.Stderr -split "`r?`n" | Where-Object { $_ } | Select-Object -First 1)
        return [pscustomobject]@{ Ok = $false; Reason = ("repair agent exited {0}: {1}" -f $result.ExitCode, $firstError) }
    }
    # A zero exit is not proof the replay kept the reviewed commits. Require a
    # non-empty replayed range that still contains every pre-repair subject.
    $replayedSubjects = @(Get-BranchCommitSubjects $branch)
    if ($replayedSubjects.Count -eq 0) {
        return [pscustomobject]@{ Ok = $false; Reason = 'reviewed commits missing after replay (branch has no commits over origin/main)' }
    }
    $missing = @(Get-MissingReplaySubjects -Reviewed $reviewedSubjects -Replayed $replayedSubjects)
    if ($missing.Count -gt 0) {
        return [pscustomobject]@{ Ok = $false; Reason = ('reviewed commits missing after replay: {0}' -f ($missing -join '; ')) }
    }
    $lease = 'refs/heads/{0}:{1}' -f $branch, $remoteTip
    $pushOutput = @(& git -C $script:RepoRoot push "--force-with-lease=$lease" origin $branch 2>&1)
    if ($LASTEXITCODE -ne 0) {
        $firstPushError = ($pushOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ } | Select-Object -First 1)
        return [pscustomobject]@{ Ok = $false; Reason = ('push failed (lease {0}): {1}' -f $remoteTip, $firstPushError) }
    }
    [pscustomobject]@{ Ok = $true; Reason = 'conflict repair succeeded' }
}

function Invoke-ConflictRepairCycle([string]$TaskId, [string]$PrNumber) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) { return 'task missing' }
    $limit = Get-ConflictRepairAttempts $queue
    $paths = @(Get-ConflictingPaths ([string]$task.branch))
    if ($paths.Count -eq 0) {
        $unverified = 'PR #{0} mergeability reported a conflict but no local paths were found' -f $PrNumber
        Add-DeliveryProgress $TaskId 'pr-conflict-unverified' $unverified
        Write-RunnerLog ('    PR #{0}: mergeability reported a conflict but the local merge-tree found no paths; not spending a repair attempt' -f $PrNumber)
        Start-Sleep -Seconds $script:MergeConflictPollSeconds
        return $null
    }
    $pathText = $paths -join ', '
    $detail = 'PR #{0} conflicts with origin/main in: {1}' -f $PrNumber, $pathText
    Add-DeliveryProgress $TaskId 'pr-conflict' $detail
    if ($script:ConflictRepairsUsed -ge $limit) {
        $message = 'conflict repair attempts exhausted ({0}); {1}' -f $limit, $detail
        Add-DeliveryProgress $TaskId 'pr-repair' $message
        Write-RunnerLog ('    PR #{0}: {1}' -f $PrNumber, $message)
        return $message
    }
    $script:ConflictRepairsUsed++
    Write-RunnerLog ('    PR #{0}: conflict repair {1}/{2} for {3}' -f $PrNumber, $script:ConflictRepairsUsed, $limit, $pathText)
    $result = Invoke-ConflictRepair $TaskId $PrNumber $paths
    $summary = if ($result.Ok) { 'pushed a replay of the reviewed commits' } else { $result.Reason }
    Add-DeliveryProgress $TaskId 'pr-repair' ('PR #{0} repair {1}/{2}: {3}' -f $PrNumber, $script:ConflictRepairsUsed, $limit, $summary)
    Write-RunnerLog ('    PR #{0}: repair {1}/{2} - {3} (log: {4})' -f $PrNumber, $script:ConflictRepairsUsed, $limit, $summary, $script:LogPath)
    if ($result.Ok) { return $null }
    return $summary
}

function Wait-ForChecks([string]$PrNumber, [string]$TaskId) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    $branch = if ($task) { [string]$task.branch } else { '' }
    $n = Get-CheckWaitMinutes $queue
    $script:ConflictRepairsUsed = 0
    $rerunLimit = Get-CheckRerunAttempts $queue
    $rerunsUsed = 0
    $rerunRequested = @{}

    $probe = {
        $lines = @(gh pr checks $PrNumber 2>&1)
        [pscustomobject]@{ Output = $lines; Code = $LASTEXITCODE }
    }
    $sleep = { param($Seconds) Start-Sleep -Milliseconds ([int][Math]::Ceiling(1000 * [double]$Seconds)) }
    $utcNow = { [DateTime]::UtcNow }
    $mergeableProbe = { Test-PrConflicting $PrNumber $branch }

    $ghCommand = Get-Command gh -ErrorAction SilentlyContinue
    if (-not $ghCommand) { throw 'gh was not found on PATH.' }

    while ($true) {
        $registration = Wait-ForCheckRegistration -PrNumber $PrNumber -WaitMinutes $n `
            -Probe $probe -Sleep $sleep -UtcNow $utcNow -MergeableProbe $mergeableProbe
        if ($registration -and $registration.PSObject.Properties['Conflict'] -and $registration.Conflict) {
            $reason = Invoke-ConflictRepairCycle $TaskId $PrNumber
            if ($null -ne $reason) { throw "merge conflict repair failed for PR #${PrNumber}: $reason" }
            continue
        }
        if ($null -eq $registration) {
            throw "CI checks did not register for PR #$PrNumber within $n minute(s)"
        }

        $completionDeadline = ([DateTime]::UtcNow).AddMinutes($n)
        $watch = Start-Process -FilePath $ghCommand.Source `
            -ArgumentList @('pr', 'checks', $PrNumber, '--watch', '--interval', '30') `
            -NoNewWindow -PassThru
        $conflict = $false
        while (-not $watch.HasExited) {
            $remainingMs = ($completionDeadline - [DateTime]::UtcNow).TotalMilliseconds
            if ($remainingMs -le 0) { break }
            $sliceMs = [int][Math]::Min(10000, $remainingMs)
            if ($watch.WaitForExit($sliceMs)) { break }
            if (Test-PrConflicting $PrNumber $branch) { $conflict = $true; break }
        }
        $watchExited = $watch.HasExited
        if (-not $watchExited) {
            try { $watch.Kill() } catch { }
            $watch.WaitForExit()
            Write-RunnerLog ('    PR #{0}: gh pr checks --watch did not finish within {1} minute(s); checking the rollup' -f $PrNumber, $n)
        }
        $watchCode = if ($watchExited) { $watch.ExitCode } else { $null }

        if ($conflict) {
            $reason = Invoke-ConflictRepairCycle $TaskId $PrNumber
            if ($null -ne $reason) { throw "merge conflict repair failed for PR #${PrNumber}: $reason" }
            continue
        }

        if ($watchExited -and $watchCode -ne 0) {
            Write-RunnerLog ('    PR #{0}: gh pr checks --watch exited {1}' -f $PrNumber, $watchCode)
        }

        # The rollup is the final verdict. A check still IN_PROGRESS or QUEUED
        # when the watch budget expires is pending, not failed: keep polling
        # until the hard cap of one more check_wait_minutes.
        $hardDeadline = ([DateTime]::UtcNow).AddMinutes($n)
        while ($true) {
            if (Test-PrConflicting $PrNumber $branch) { $conflict = $true; break }
            $json = gh pr view $PrNumber --json statusCheckRollup 2>$null
            $viewCode = $LASTEXITCODE
            if ($viewCode -ne 0 -or -not $json) {
                $failure = ('could not read the check rollup (gh pr view exit {0})' -f $viewCode)
                Write-RunnerLog ('    PR #{0}: {1}' -f $PrNumber, $failure)
                Add-DeliveryProgress $TaskId 'checks-failed' ('PR #{0} checks failed: {1}' -f $PrNumber, $failure)
                return $false
            }
            $verdict = Get-CheckVerdict (($json | ConvertFrom-Json).statusCheckRollup)
            if ($verdict.Failures.Count -gt 0) {
                $runIds = @($verdict.FailingRuns | Where-Object { $_ -and -not $rerunRequested.ContainsKey([string]$_) } |
                    Select-Object -Unique)
                if ($rerunsUsed -lt $rerunLimit -and $runIds.Count -gt 0) {
                    $rerunsUsed++
                    $requested = @()
                    foreach ($runId in $runIds) {
                        $rerunRequested[[string]$runId] = $true
                        & gh run rerun $runId --failed 2>&1 | Out-Null
                        if ($LASTEXITCODE -eq 0) {
                            $requested += [string]$runId
                        } else {
                            Write-RunnerLog ('    PR #{0}: gh run rerun {1} failed (exit {2})' -f $PrNumber, $runId, $LASTEXITCODE)
                        }
                    }
                    if ($requested.Count -gt 0) {
                        $names = ($requested -join ', ')
                        Add-DeliveryProgress $TaskId 'checks-rerun' ('PR #{0} rerun {1}/{2}: run(s) {3}' -f $PrNumber, $rerunsUsed, $rerunLimit, $names)
                        Write-RunnerLog ('    PR #{0}: rerun {1}/{2} for run(s) {3}; waiting for the rerun to start' -f $PrNumber, $rerunsUsed, $rerunLimit, $names)
                        # Wait bounded for the stale pre-rerun failure to clear so
                        # it is not counted again; a genuinely new failure exits
                        # the wait early.
                        $rerunDeadline = ([DateTime]::UtcNow).AddMinutes($n)
                        while (([DateTime]::UtcNow) -lt $rerunDeadline) {
                            $slice = ($rerunDeadline - [DateTime]::UtcNow).TotalSeconds
                            Start-Sleep -Seconds ([int][Math]::Min(30, [Math]::Max(1, $slice)))
                            $rerunJson = gh pr view $PrNumber --json statusCheckRollup 2>$null
                            if ($LASTEXITCODE -ne 0 -or -not $rerunJson) { break }
                            $rerunVerdict = Get-CheckVerdict (($rerunJson | ConvertFrom-Json).statusCheckRollup)
                            if ($rerunVerdict.Failures.Count -eq 0) { break }
                            $stale = @($rerunVerdict.FailingRuns | Where-Object { $requested -contains [string]$_ })
                            if ($stale.Count -eq 0) { break }
                        }
                        $hardDeadline = ([DateTime]::UtcNow).AddMinutes($n)
                        continue
                    }
                }
                $names = ($verdict.Failures -join ', ')
                Write-RunnerLog ('    PR #{0}: checks failed - {1}' -f $PrNumber, $names)
                Add-DeliveryProgress $TaskId 'checks-failed' ('PR #{0} checks failed: {1}' -f $PrNumber, $names)
                return $false
            }
            if ($verdict.Ok) {
                Add-DeliveryProgress $TaskId 'checks-passed' ('PR #{0} checks passed' -f $PrNumber)
                return $true
            }
            $remaining = ($hardDeadline - [DateTime]::UtcNow).TotalSeconds
            if ($remaining -le 0) {
                $names = (@($verdict.Pending) -join ', ')
                Write-RunnerLog ('    PR #{0}: checks still pending at the hard cap - {1}' -f $PrNumber, $names)
                Add-DeliveryProgress $TaskId 'checks-failed' ('PR #{0} checks still pending after {1} extra minute(s): {2}' -f $PrNumber, $n, $names)
                return $false
            }
            Start-Sleep -Seconds ([int][Math]::Min(30, [Math]::Max(1, $remaining)))
        }
        if ($conflict) {
            $reason = Invoke-ConflictRepairCycle $TaskId $PrNumber
            if ($null -ne $reason) { throw "merge conflict repair failed for PR #${PrNumber}: $reason" }
            continue
        }
    }
}

function Invoke-Delivery([string]$TaskId) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) { return [pscustomobject]@{ Ok = $false; Message = 'task missing' } }
    $branch = [string]$task.branch
    $branchError = Get-TaskBranchError $branch
    if ($branchError) {
        $message = $branchError
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current) {
                $current.status = 'blocked'
                $current.last_error = $message
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        return [pscustomobject]@{ Ok = $false; Message = $message }
    }

    Push-Location $script:RepoRoot
    try {
        $prNumber = ''
        if ($task.pr) { $prNumber = ([string]$task.pr -replace '^.*/', '') }
        $prState = ''
        if ($prNumber) {
            $prState = ([string](& gh pr view $prNumber --json state --jq '.state' 2>$null)).Trim()
        }
        $alreadyMerged = ($prState -eq 'MERGED')

        if ($prState -eq 'CLOSED') {
            $message = "PR #$prNumber was closed without merging"
            $lock = Enter-QueueLock
            try {
                $queue = Read-Queue
                $current = Find-Task $queue $TaskId
                if ($current) {
                    $current.status = 'blocked'
                    $current.last_error = $message
                    $current.claimed_at = $null
                    $current.claimed_by_pid = $null
                    Save-Queue $queue
                }
            } finally {
                $lock.Dispose()
            }
            throw $message
        }

        if (-not $alreadyMerged) {
            $current = (git rev-parse --abbrev-ref HEAD).Trim()
            if ($current -ne $branch) {
                git checkout $branch
                if ($LASTEXITCODE -ne 0) {
                    $holders = (@(& git -C $script:RepoRoot worktree list) -join '; ')
                    throw "git checkout $branch failed in '$script:RepoRoot'; a branch can be checked out in only one worktree. Worktrees: $holders"
                }
            }

            git push -u origin $branch
            if ($LASTEXITCODE -ne 0) { throw "git push $branch failed" }

            if (-not $prNumber) {
                $existing = gh pr list --head $branch --state open --json number --jq '.[0].number' 2>$null
                if ($LASTEXITCODE -eq 0 -and $existing) { $prNumber = ([string]$existing).Trim() }
            }
            $opened = $false
            $prUrl = ''
            if (-not $prNumber) {
                $body = @"
$($task.goal)

Generated by the task queue.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
"@
                $prUrl = ([string](gh pr create --base main --head $branch --title ([string]$task.title) --body $body)).Trim()
                if ($LASTEXITCODE -ne 0) { throw 'gh pr create failed' }
                $prNumber = ($prUrl -replace '^.*/', '').Trim()
                $opened = $true
            }

            $lock = Enter-QueueLock
            try {
                $queue = Read-Queue
                $current = Find-Task $queue $TaskId
                if ($current) {
                    if ($prUrl) { $current.pr = $prUrl }
                    $current.stage = 'pr_open'
                    Add-TaskProgressEvent $current 'pr-submitted' ('PR #{0} submitted' -f $prNumber)
                    Save-Queue $queue
                }
            } finally {
                $lock.Dispose()
            }
            if ($opened) { Write-RunnerLog ('    PR #{0} opened' -f $prNumber) }
            Write-RunnerLog ('pr-submitted - PR #{0} submitted' -f $prNumber)

            if (-not (Wait-ForChecks $prNumber $TaskId)) { throw "checks failed for PR #$prNumber" }

            gh pr merge $prNumber --squash --delete-branch
            if ($LASTEXITCODE -ne 0) { throw "merge failed for PR #$prNumber" }
        } else {
            Write-RunnerLog ('    PR #{0} is already merged on GitHub' -f $prNumber)
        }

        git fetch origin
        if ($LASTEXITCODE -ne 0) { throw 'git fetch origin failed after merge' }

        $detail = if ($alreadyMerged) { "PR #$prNumber was already merged on GitHub" } else { "PR #$prNumber merged" }
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current) {
                $current.status = 'done'
                $current.stage = 'merged'
                $current.last_error = $null
                $current.claimed_at = $null
                $current.claimed_by_pid = $null
                $current | Add-Member -NotePropertyName finished_at -NotePropertyValue (Get-UtcNow) -Force
                Add-TaskProgressEvent $current 'merged' $detail
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        Write-RunnerLog ('merged - ' + $detail)
        return [pscustomobject]@{ Ok = $true; Message = $detail }
    } catch {
        $message = $_.Exception.Message
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current) {
                $current.last_error = $message
                $current.claimed_at = $null
                $current.claimed_by_pid = $null
                if ([int]$current.attempts -ge (Get-MaxAttempts $queue)) {
                    $current.status = 'blocked'
                } else {
                    $current.status = 'pending'
                }
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        return [pscustomobject]@{ Ok = $false; Message = $message }
    } finally {
        Pop-Location
    }
}

function Write-Tail($text, [int]$Lines = 8) {
    if (-not $text) { return }
    ($text -split "`r?`n" | Where-Object { $_ } | Select-Object -Last $Lines) | ForEach-Object { Write-Host "    $_" }
}

function Format-TimeSpan($Span) {
    if ($null -eq $Span -or $Span.TotalSeconds -lt 0) { return '-' }
    $total = [int][Math]::Round($Span.TotalSeconds)
    $hours = [int][Math]::Floor($total / 3600)
    $minutes = [int][Math]::Floor(($total % 3600) / 60)
    $seconds = $total % 60
    if ($hours -gt 0) { return ('{0}:{1:00}:{2:00}' -f $hours, $minutes, $seconds) }
    ('{0:00}:{1:00}' -f $minutes, $seconds)
}

function Get-TaskProgress($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return @() }
    @($Task.progress |
        Where-Object { $_ -and $_.at -and $_.event } |
        Sort-Object -Property @{ Expression = { try { ConvertTo-UtcDateTime $_.at } catch { [DateTime]::MaxValue } } })
}

function Get-ProgressTime($Entry) {
    ConvertTo-UtcDateTime $Entry.at
}

function Get-FirstProgressIndex($Entries, [string]$Event) {
    for ($i = 0; $i -lt $Entries.Count; $i++) {
        if ([string]$Entries[$i].event -eq $Event) { return $i }
    }
    -1
}

function Get-LastProgressIndex($Entries, [string]$Event) {
    for ($i = $Entries.Count - 1; $i -ge 0; $i--) {
        if ([string]$Entries[$i].event -eq $Event) { return $i }
    }
    -1
}

function Get-ProgressInterval($Entries, [int]$FromIndex, [int]$ToIndex) {
    if ($FromIndex -lt 0 -or $ToIndex -lt 0 -or $ToIndex -le $FromIndex) { return $null }
    try { return (Get-ProgressTime $Entries[$ToIndex]) - (Get-ProgressTime $Entries[$FromIndex]) } catch { return $null }
}

function Get-PrCommitHash([string]$Pr) {
    if ($Pr -notmatch '(\d+)\s*$') { return '' }
    $number = $Matches[1]
    if ($script:PrCommitCache.ContainsKey($number)) { return [string]$script:PrCommitCache[$number] }
    $hash = ''
    try {
        $found = & git -C $script:RepoRoot log --all --format='%H' --fixed-strings --grep="(#$number)" 2>$null
        if ($LASTEXITCODE -eq 0 -and $found) {
            $hash = [string](@($found | Where-Object { $_ })[0]).Trim()
        }
    } catch { }
    $script:PrCommitCache[$number] = $hash
    $hash
}

function Get-TaskSamplesFlag($Task) {
    if (-not $Task.pr) { return 'unknown' }
    $hash = Get-PrCommitHash ([string]$Task.pr)
    if (-not $hash) { return 'unknown' }
    try {
        $files = & git -C $script:RepoRoot show --pretty=format: --name-only $hash 2>$null
        if ($LASTEXITCODE -ne 0) { return 'unknown' }
        foreach ($file in $files) {
            if ($file -and ([string]$file).StartsWith('samples/')) { return 'yes' }
        }
        return 'no'
    } catch { return 'unknown' }
}

function Get-AttemptSummary($Attempt) {
    $coderEvents = @('sdk-implemented', 'mock-implemented', 'sample-rust', 'sample-csharp', 'sample-java', 'gate-start', 'gate-done')
    if ($null -eq $Attempt -or $Attempt.Count -eq 0) {
        return [pscustomobject]@{ Text = ('setup - | fixture - | coder - | review - | delivery - | coder-events 0/{0}' -f $coderEvents.Count) }
    }
    $last = $Attempt.Count - 1
    $testerIndex = Get-FirstProgressIndex $Attempt 'tester-start'
    $coderIndex = Get-FirstProgressIndex $Attempt 'coder-start'
    if ($coderIndex -lt 0) { $coderIndex = Get-FirstProgressIndex $Attempt 'fixture-committed' }
    if ($coderIndex -lt 0) { $coderIndex = Get-FirstProgressIndex $Attempt 'coder-implemented' }
    $reviewerIndex = Get-FirstProgressIndex $Attempt 'reviewer-start'
    $reviewedIndex = Get-LastProgressIndex $Attempt 'reviewed'
    $gateDoneIndex = Get-LastProgressIndex $Attempt 'gate-done'
    $prIndex = Get-LastProgressIndex $Attempt 'pr-submitted'
    $mergedIndex = Get-LastProgressIndex $Attempt 'merged'
    $coderImplementedIndex = Get-LastProgressIndex $Attempt 'coder-implemented'

    $coderEnd = -1
    foreach ($candidate in @($gateDoneIndex, $reviewerIndex, $coderImplementedIndex, $prIndex, $mergedIndex, $last)) {
        if ($candidate -gt $coderIndex) { $coderEnd = $candidate; break }
    }
    $reviewStart = $reviewerIndex
    $reviewEnd = -1
    foreach ($candidate in @($reviewedIndex, $prIndex, $mergedIndex)) {
        if ($candidate -gt $reviewStart) { $reviewEnd = $candidate; break }
    }
    $deliveryEnd = if ($mergedIndex -gt $prIndex) { $mergedIndex } else { -1 }

    $parts = @()
    $parts += ('setup {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt 0 $testerIndex)))
    $parts += ('fixture {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $testerIndex $coderIndex)))
    $parts += ('coder {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $coderIndex $coderEnd)))
    $parts += ('review {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $reviewStart $reviewEnd)))
    $parts += ('delivery {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $prIndex $deliveryEnd)))
    $present = @($Attempt | Where-Object { $coderEvents -contains ([string]$_.event) } | ForEach-Object { [string]$_.event } | Sort-Object -Unique).Count
    $parts += 'coder-events {0}/{1}' -f $present, $coderEvents.Count
    [pscustomobject]@{ Text = ($parts -join ' | ') }
}

function Write-CompletionSummary([string]$TaskId, $StartedAt) {
    try {
        $task = Find-Task (Read-Queue) $TaskId
        if (-not $task) { return }
        $entries = Get-TaskProgress $task
        $attempt = @()
        if ($entries.Count -gt 0) {
            $start = Get-LastProgressIndex $entries 'claimed'
            if ($start -lt 0) { $start = 0 }
            $attempt = @($entries[$start..($entries.Count - 1)])
        }
        $summary = Get-AttemptSummary $attempt
        $runtimeSpan = $null
        if ($StartedAt) {
            $runtimeSpan = [DateTime]::UtcNow - $StartedAt
        } else {
            # A resumed delivery-only attempt has no start time in memory. The
            # last claimed progress event marks this attempt; claimed_at is not
            # usable because every checkpoint refreshes it.
            $claimedIndex = Get-LastProgressIndex $entries 'claimed'
            if ($claimedIndex -ge 0) {
                try { $runtimeSpan = [DateTime]::UtcNow - (Get-ProgressTime $entries[$claimedIndex]) } catch { }
            }
        }
        Write-RunnerLog ('    runtime {0} | {1}' -f (Format-TimeSpan $runtimeSpan), $summary.Text)
    } catch { }
}

function Write-ProgressReport($Tasks, [int]$LaneFilter) {
    if ($Tasks.Count -eq 0) { Write-Host '(queue is empty)'; return }
    $printed = $false
    foreach ($task in $Tasks) {
        $lane = Get-TaskLane $task
        if ($LaneFilter -and $lane -ne $LaneFilter) { continue }
        $printed = $true
        $entries = Get-TaskProgress $task
        $samples = Get-TaskSamplesFlag $task
        $pr = if ($task.pr) { [string]$task.pr } else { 'none' }
        Write-Host ''
        Write-Host ('{0}  {1}/{2}  pr {3}  samples={4}' -f $task.id, $task.status, $task.stage, $pr, $samples)
        if ($entries.Count -eq 0) { Write-Host '  (no progress events)'; continue }

        for ($i = 0; $i -lt $entries.Count; $i++) {
            $entry = $entries[$i]
            try { $at = Get-ProgressTime $entry } catch { continue }
            if ($i -eq 0) {
                Write-Host ('  {0}Z  {1}' -f $at.ToString('MM-dd HH:mm:ss'), $entry.event)
                continue
            }
            try { $previous = Get-ProgressTime $entries[$i - 1] } catch { continue }
            $detail = ([string]$entry.detail -replace '\s+', ' ')
            if ($detail.Length -gt 60) { $detail = $detail.Substring(0, 57) + '...' }
            Write-Host ('  +{0}  {1,-18} {2}' -f (Format-TimeSpan ($at - $previous)), $entry.event, $detail)
        }

        $start = Get-LastProgressIndex $entries 'claimed'
        if ($start -lt 0) { $start = 0 }
        $attempt = @($entries[$start..($entries.Count - 1)])
        $summary = Get-AttemptSummary $attempt
        Write-Host ('  summary: {0}' -f $summary.Text)
    }
    if (-not $printed) { Write-Host '(no tasks in the selected lane)' }
}

function Get-DependencyOrder($Tasks) {
    $remaining = [System.Collections.Generic.List[object]]::new()
    foreach ($task in @($Tasks)) { [void]$remaining.Add($task) }
    $laneIds = @{}
    foreach ($task in @($Tasks)) { $laneIds[[string]$task.id] = $true }
    $emitted = @{}
    $ordered = [System.Collections.Generic.List[object]]::new()
    while ($remaining.Count -gt 0) {
        $picked = $null
        foreach ($task in $remaining) {
            $ready = $true
            if ($task.PSObject.Properties['depends_on'] -and $task.depends_on) {
                foreach ($dependency in @($task.depends_on)) {
                    $depId = [string]$dependency
                    if ($laneIds.ContainsKey($depId) -and -not $emitted.ContainsKey($depId)) {
                        $ready = $false
                        break
                    }
                }
            }
            if ($ready) { $picked = $task; break }
        }
        if (-not $picked) { $picked = $remaining[0] }
        [void]$ordered.Add($picked)
        $emitted[[string]$picked.id] = $true
        [void]$remaining.Remove($picked)
    }
    $ordered
}

function Test-TransitivelyDepends([string]$DependentId, [string]$AncestorId, $ById) {
    if (-not $DependentId -or -not $AncestorId) { return $false }
    $seen = @{}
    $stack = [System.Collections.Generic.Stack[string]]::new()
    [void]$stack.Push($DependentId)
    while ($stack.Count -gt 0) {
        $id = $stack.Pop()
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        $task = $ById[$id]
        if (-not $task -or -not $task.PSObject.Properties['depends_on'] -or -not $task.depends_on) { continue }
        foreach ($dependency in @($task.depends_on)) {
            $depId = [string]$dependency
            if ($depId -eq $AncestorId) { return $true }
            if ($ById.ContainsKey($depId)) { [void]$stack.Push($depId) }
        }
    }
    $false
}

function Get-DiagramLines($Tasks, [int]$LaneFilter, [bool]$All) {
    $allTasks = @($Tasks)
    $byId = @{}
    foreach ($task in $allTasks) { if ($task.id) { $byId[[string]$task.id] = $task } }

    $selectedIds = [System.Collections.Generic.List[string]]::new()
    $selected = @{}

    if ($All) {
        foreach ($task in $allTasks) {
            if ($LaneFilter -and (Get-TaskLane $task) -ne $LaneFilter) { continue }
            $id = [string]$task.id
            if (-not $id -or $selected.ContainsKey($id)) { continue }
            $selected[$id] = $true
            [void]$selectedIds.Add($id)
        }
    } else {
        foreach ($task in $allTasks) {
            if ($LaneFilter -and (Get-TaskLane $task) -ne $LaneFilter) { continue }
            if ($task.status -eq 'done') { continue }
            $id = [string]$task.id
            if (-not $id -or $selected.ContainsKey($id)) { continue }
            $selected[$id] = $true
            [void]$selectedIds.Add($id)
        }
        $pending = [System.Collections.Generic.Queue[string]]::new()
        foreach ($id in @($selectedIds)) { $pending.Enqueue($id) }
        while ($pending.Count -gt 0) {
            $id = $pending.Dequeue()
            $task = $byId[$id]
            if (-not $task -or -not $task.PSObject.Properties['depends_on'] -or -not $task.depends_on) { continue }
            foreach ($dependency in @($task.depends_on)) {
                $depId = [string]$dependency
                if ($selected.ContainsKey($depId)) { continue }
                if (-not $byId.ContainsKey($depId)) { continue }
                $selected[$depId] = $true
                [void]$selectedIds.Add($depId)
                $pending.Enqueue($depId)
            }
        }
    }

    $lanes = if ($LaneFilter) { @($LaneFilter) } else { @(1, 2) }
    $lines = [System.Collections.Generic.List[string]]::new()
    foreach ($lane in $lanes) {
        $laneTasks = @($selectedIds | ForEach-Object { $byId[$_] } |
            Where-Object { $null -ne $_ -and (Get-TaskLane $_) -eq $lane })
        $lines.Add(('LANE {0}' -f $lane))
        if ($laneTasks.Count -eq 0) {
            $lines.Add('  (no tasks)')
            $lines.Add('')
            continue
        }
        $ordered = Get-DependencyOrder $laneTasks
        for ($i = 0; $i -lt $ordered.Count; $i++) {
            $task = $ordered[$i]
            $status = if ($task.status) { [string]$task.status } else { 'pending' }
            $stage = if ($task.stage) { [string]$task.stage } else { '-' }
            $attempts = if ($null -ne $task.attempts) { [int]$task.attempts } else { 0 }
            $lines.Add(('  [{0}] {1}  stage {2}  attempts {3}' -f $status, $task.id, $stage, $attempts))
            if ($i -lt $ordered.Count - 1) {
                $next = $ordered[$i + 1]
                if (Test-TransitivelyDepends ([string]$next.id) ([string]$task.id) $byId) {
                    $lines.Add('     |')
                    $lines.Add('     v')
                }
            }
        }
        $lines.Add('')
    }

    $lines.Add('CROSS-LANE')
    $edges = 0
    foreach ($id in $selectedIds) {
        $task = $byId[$id]
        if (-not $task.PSObject.Properties['depends_on'] -or -not $task.depends_on) { continue }
        $lane = Get-TaskLane $task
        foreach ($dependency in @($task.depends_on)) {
            $depId = [string]$dependency
            # A selected task's cross-lane dependency is named even when the
            # endpoint was not selected (for example -All with -QueueNumber N);
            # the endpoint is never added to the lane chains.
            if (-not $byId.ContainsKey($depId)) { continue }
            $depTask = $byId[$depId]
            $depLane = Get-TaskLane $depTask
            if ($depLane -eq $lane) { continue }
            $lines.Add(('  {0} (lane {1}) -> {2} (lane {3})' -f $task.id, $lane, $depTask.id, $depLane))
            $edges++
        }
    }
    if ($edges -eq 0) { $lines.Add('  (none)') }
    $lines
}

function Write-StatusDiagram($Tasks, [int]$LaneFilter, [bool]$All) {
    $lines = Get-DiagramLines $Tasks $LaneFilter $All
    Write-Host ''
    foreach ($line in $lines) { Write-Host $line }
}

# Deterministic check-wait cases: no Pester, gh, real sleep, queue file, or
# network. Probe/Sleep/UtcNow are fakes; each case prints PASS and the first
# failure throws.
function Invoke-CheckWaitSelfTests {
    function Assert-CwTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-CwEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function New-CwClock {
        @{
            Now    = [DateTime]::new(2026, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
            Probes = 0
            Sleeps = 0
        }
    }

    # --- first-probe-registers ---------------------------------------------
    $clock = New-CwClock
    $probe = {
        $clock.Probes = $clock.Probes + 1
        [pscustomobject]@{ Output = @('build	pass	1s	https://example.test/1'); Code = 0 }
    }.GetNewClosure()
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    $result = Wait-ForCheckRegistration -PrNumber '42' -WaitMinutes 1 -Probe $probe -Sleep $sleep -UtcNow $utcNow
    Assert-CwTrue ($null -ne $result) 'first-probe-registers' 'expected the first probe result'
    Assert-CwTrue ([bool](@($result.Output) -match 'build')) 'first-probe-registers' 'expected the real check line'
    Assert-CwEqual $clock.Probes 1 'first-probe-registers' 'probe call count'
    Assert-CwEqual $clock.Sleeps 0 'first-probe-registers' 'Sleep must not be called'
    Write-Host 'PASS first-probe-registers'

    # --- registration-succeeds-after-retries -------------------------------
    $clock = New-CwClock
    $base = $clock.Now
    $probe = {
        $clock.Probes = $clock.Probes + 1
        if ($clock.Probes -lt 3) {
            [pscustomobject]@{ Output = @('no checks reported'); Code = 0 }
        } else {
            [pscustomobject]@{ Output = @('build	pass	12s	https://example.test/1'); Code = 0 }
        }
    }.GetNewClosure()
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    $result = Wait-ForCheckRegistration -PrNumber '42' -WaitMinutes 1 -Probe $probe -Sleep $sleep -UtcNow $utcNow
    Assert-CwTrue ($null -ne $result) 'registration-succeeds-after-retries' 'expected a registered result'
    Assert-CwTrue ([bool](@($result.Output) -match 'build')) 'registration-succeeds-after-retries' 'expected the third result'
    Assert-CwEqual $clock.Probes 3 'registration-succeeds-after-retries' 'probe call count'
    $advance = ($clock.Now - $base).TotalSeconds
    Assert-CwEqual ([int]$advance) 20 'registration-succeeds-after-retries' 'clock advance'
    Write-Host 'PASS registration-succeeds-after-retries'

    # --- registration-budget-expires ---------------------------------------
    $clock = New-CwClock
    $base = $clock.Now
    $probe = {
        $clock.Probes = $clock.Probes + 1
        [pscustomobject]@{ Output = @('no checks reported'); Code = 1 }
    }.GetNewClosure()
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    $result = Wait-ForCheckRegistration -PrNumber '42' -WaitMinutes 1 -Probe $probe -Sleep $sleep -UtcNow $utcNow
    Assert-CwTrue ($null -eq $result) 'registration-budget-expires' 'expected $null after the budget'
    Assert-CwEqual $clock.Probes 6 'registration-budget-expires' 'probe call count (t=0,10,20,30,40,50)'
    $advance = ($clock.Now - $base).TotalSeconds
    Assert-CwEqual ([int]$advance) 60 'registration-budget-expires' 'clock at the deadline'
    Write-Host 'PASS registration-budget-expires'

    # --- setting-precedence ------------------------------------------------
    $savedVar = Get-Variable -Name CheckWaitMinutes -Scope Script -ErrorAction SilentlyContinue
    $savedExists = $null -ne $savedVar
    $saved = if ($savedExists) { $savedVar.Value } else { $null }
    try {
        $script:CheckWaitMinutes = 0
        $queue = [pscustomobject]@{ tasks = @() }
        Assert-CwEqual (Get-CheckWaitMinutes $queue) 15 'setting-precedence' 'default when absent'
        $queue = [pscustomobject]@{ tasks = @(); check_wait_minutes = 12 }
        Assert-CwEqual (Get-CheckWaitMinutes $queue) 12 'setting-precedence' 'queue check_wait_minutes'
        $script:CheckWaitMinutes = 20
        Assert-CwEqual (Get-CheckWaitMinutes $queue) 20 'setting-precedence' 'CLI override wins'
    } finally {
        if ($savedExists) {
            $script:CheckWaitMinutes = $saved
        } else {
            Remove-Variable -Name CheckWaitMinutes -Scope Script -ErrorAction SilentlyContinue
        }
    }
    Write-Host 'PASS setting-precedence'

    # --- completed-failure-blocks ------------------------------------------
    $failure = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'COMPLETED'; conclusion = 'FAILURE' }
    $verdict = Get-CheckVerdict -Rollup @($failure)
    Assert-CwTrue (-not $verdict.Ok) 'completed-failure-blocks' 'COMPLETED/FAILURE must block'
    Assert-CwEqual (@($verdict.Failures).Count) 1 'completed-failure-blocks' 'COMPLETED/FAILURE must be a failure'
    $success = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'COMPLETED'; conclusion = 'SUCCESS' }
    $verdict = Get-CheckVerdict -Rollup @($success)
    Assert-CwTrue ($verdict.Ok) 'completed-failure-blocks' 'COMPLETED/SUCCESS must pass'
    Write-Host 'PASS completed-failure-blocks'

    # --- pending-is-not-failed ---------------------------------------------
    $running = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'IN_PROGRESS'; conclusion = $null }
    $queued = [pscustomobject]@{ __typename = 'CheckRun'; name = 'test'; status = 'QUEUED'; conclusion = $null }
    $verdict = Get-CheckVerdict -Rollup @($running, $queued)
    Assert-CwTrue (-not $verdict.Ok) 'pending-is-not-failed' 'a running check must not pass yet'
    Assert-CwEqual (@($verdict.Failures).Count) 0 'pending-is-not-failed' 'IN_PROGRESS/QUEUED must not be failures'
    Assert-CwEqual (@($verdict.Pending).Count) 2 'pending-is-not-failed' 'both checks must be pending'
    $contextPending = [pscustomobject]@{ __typename = 'StatusContext'; context = 'lint'; state = 'PENDING' }
    $contextExpected = [pscustomobject]@{ __typename = 'StatusContext'; context = 'docs'; state = 'EXPECTED' }
    $contextError = [pscustomobject]@{ __typename = 'StatusContext'; context = 'scan'; state = 'ERROR' }
    $verdict = Get-CheckVerdict -Rollup @($contextPending, $contextExpected, $contextError)
    Assert-CwEqual (@($verdict.Pending).Count) 2 'pending-is-not-failed' 'PENDING/EXPECTED contexts are pending'
    Assert-CwEqual (@($verdict.Failures).Count) 1 'pending-is-not-failed' 'an ERROR context is a failure'
    Write-Host 'PASS pending-is-not-failed'

    # --- conflict-stops-registration-wait ----------------------------------
    $clock = New-CwClock
    $probe = {
        $clock.Probes = $clock.Probes + 1
        [pscustomobject]@{ Output = @('no checks reported'); Code = 0 }
    }.GetNewClosure()
    $mergeable = { $true }.GetNewClosure()
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    $result = Wait-ForCheckRegistration -PrNumber '42' -WaitMinutes 1 -Probe $probe -Sleep $sleep -UtcNow $utcNow -MergeableProbe $mergeable
    Assert-CwTrue ($null -ne $result -and $result.Conflict) 'conflict-stops-registration-wait' 'expected a conflict sentinel'
    Assert-CwEqual $clock.Sleeps 0 'conflict-stops-registration-wait' 'no sleep before stopping'
    Write-Host 'PASS conflict-stops-registration-wait'

    # --- unknown-then-clean ------------------------------------------------
    $clock = New-CwClock
    $base = $clock.Now
    $probe = {
        $clock.Probes = $clock.Probes + 1
        if ($clock.Probes -le 2) {
            '{"mergeable":"UNKNOWN","mergeStateStatus":"UNKNOWN"}'
        } else {
            '{"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN"}'
        }
    }.GetNewClosure()
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    $state = Resolve-MergeConflictState -Probe $probe -WaitSeconds 60 -IntervalSeconds 10 -Sleep $sleep -UtcNow $utcNow
    Assert-CwEqual $state 'MERGEABLE' 'unknown-then-clean' 'the resolved state'
    Assert-CwEqual $clock.Probes 3 'unknown-then-clean' 'probe call count'
    $advance = ($clock.Now - $base).TotalSeconds
    Assert-CwEqual ([int]$advance) 20 'unknown-then-clean' 'clock advance'
    Write-Host 'PASS unknown-then-clean'

    # --- unknown-until-timeout ---------------------------------------------
    $clock = New-CwClock
    $base = $clock.Now
    $probe = {
        $clock.Probes = $clock.Probes + 1
        '{"mergeable":"UNKNOWN","mergeStateStatus":"DIRTY"}'
    }.GetNewClosure()
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    Assert-CwEqual $script:MergeConflictWaitSeconds 60 'unknown-until-timeout' 'fixed mergeability wait window'
    Assert-CwEqual $script:MergeConflictPollSeconds 10 'unknown-until-timeout' 'fixed mergeability poll interval'
    $state = Resolve-MergeConflictState -Probe $probe -WaitSeconds 60 -IntervalSeconds 10 -Sleep $sleep -UtcNow $utcNow
    Assert-CwEqual $state 'UNKNOWN' 'unknown-until-timeout' 'the state stays UNKNOWN, never CONFLICTING'
    Assert-CwEqual $clock.Probes 6 'unknown-until-timeout' 'probe call count (t=0,10,20,30,40,50)'
    $advance = ($clock.Now - $base).TotalSeconds
    Assert-CwEqual ([int]$advance) 60 'unknown-until-timeout' 'clock at the deadline'
    $clock = New-CwClock
    $sleep = {
        param($Seconds)
        $clock.Sleeps = $clock.Sleeps + 1
        $clock.Now = $clock.Now.AddSeconds($Seconds)
    }.GetNewClosure()
    $utcNow = { $clock.Now }.GetNewClosure()
    $state = Resolve-MergeConflictState -Probe { $null } -WaitSeconds 60 -IntervalSeconds 10 -Sleep $sleep -UtcNow $utcNow
    Assert-CwEqual $state 'UNKNOWN' 'unknown-until-timeout' 'an unreadable probe is UNKNOWN'
    Assert-CwEqual $clock.Sleeps 0 'unknown-until-timeout' 'an unreadable probe does not poll'
    Write-Host 'PASS unknown-until-timeout'

    # --- missing-rollup-is-pending -----------------------------------------
    $verdict = Get-CheckVerdict -Rollup $null
    Assert-CwTrue (-not $verdict.Ok) 'missing-rollup-is-pending' 'null rollup must not pass'
    Assert-CwEqual (@($verdict.Pending).Count) 1 'missing-rollup-is-pending' 'null rollup is pending, not failed'
    $verdict = Get-CheckVerdict -Rollup @()
    Assert-CwTrue (-not $verdict.Ok) 'missing-rollup-is-pending' 'empty rollup must not pass'
    Assert-CwEqual (@($verdict.Pending).Count) 1 'missing-rollup-is-pending' 'empty rollup is pending, not failed'
    Write-Host 'PASS missing-rollup-is-pending'
}

# Deterministic rebalance cases: no queue file or network.
function Invoke-RebalanceSelfTests {
    function Assert-RbTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-RbEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function New-RbTask([string]$Id, [int]$Lane, [string]$Status, $Touches, [string[]]$DependsOn = @()) {
        $task = [pscustomobject]@{ id = $Id; status = $Status; queue = $Lane; stage = 'fixture'; attempts = 0 }
        if ($null -ne $Touches) { $task | Add-Member -NotePropertyName touches -NotePropertyValue @($Touches) }
        if ($DependsOn.Count -gt 0) { $task | Add-Member -NotePropertyName depends_on -NotePropertyValue @($DependsOn) }
        $task
    }

    function New-RbQueue([object[]]$Tasks) { [pscustomobject]@{ tasks = @($Tasks) } }

    # --- disjoint-files -----------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'busy' 2 'claimed' @('sdk/b.rs'))
    )
    $pick = Get-StealableTask $q 1
    Assert-RbTrue ($null -ne $pick) 'disjoint-files' 'expected a stealable candidate'
    Assert-RbEqual $pick.id 'cand' 'disjoint-files' 'candidate id'
    Write-Host 'PASS disjoint-files'

    # --- same-file ----------------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'busy' 2 'claimed' @('sdk/a.rs'))
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'same-file' 'overlapping files must block'
    Write-Host 'PASS same-file'

    # --- prefix-overlap -----------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/src/config.rs')),
        (New-RbTask 'busy' 2 'claimed' @('sdk'))
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'prefix-overlap' 'a directory prefix must block'
    Write-Host 'PASS prefix-overlap'

    # --- separator-and-case -------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk\src\A.rs')),
        (New-RbTask 'busy' 2 'claimed' @('sdk/src/a.rs'))
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'separator-and-case' 'separators and case must not defeat the check'
    Write-Host 'PASS separator-and-case'

    # --- missing-candidate-touches -----------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' $null),
        (New-RbTask 'busy' 2 'claimed' @('sdk/b.rs'))
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'missing-candidate-touches' 'a task without touches must not move'
    Write-Host 'PASS missing-candidate-touches'

    # --- missing-sibling-touches -------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'busy' 2 'claimed' $null)
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'missing-sibling-touches' 'an unfinished task without touches must block'
    Write-Host 'PASS missing-sibling-touches'

    # --- dependency-blocks --------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/a.rs') @('dep')),
        (New-RbTask 'busy' 2 'claimed' @('sdk/c.rs')),
        (New-RbTask 'dep' 1 'pending' @('sdk/b.rs'))
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'dependency-blocks' 'a non-runnable candidate must not move'
    Write-Host 'PASS dependency-blocks'

    # --- target-overlap-blocks ---------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'busy' 2 'claimed' @('sdk/b.rs')),
        (New-RbTask 'target' 1 'pending' @('sdk/a.rs'))
    )
    Assert-RbTrue ($null -eq (Get-StealableTask $q 1)) 'target-overlap-blocks' 'a target-lane overlap must block'
    Write-Host 'PASS target-overlap-blocks'

    # --- done-source-ignored ------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'cand' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'finished' 2 'done' @('sdk/a.rs'))
    )
    $pick = Get-StealableTask $q 1
    Assert-RbTrue ($null -ne $pick) 'done-source-ignored' 'finished tasks do not conflict'
    Write-Host 'PASS done-source-ignored'
}

# Deterministic lane-worktree cases: a throwaway repo under %TEMP%, no queue
# file and no network.
function Invoke-LaneWorktreeSelfTests {
    function Assert-LaneTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    $savedRoot = $script:RepoRoot
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-lane-wt-' + [guid]::NewGuid().ToString('N'))
    $repo = Join-Path $temp 'repo'
    $remote = Join-Path $temp 'remote.git'
    $lane = Join-Path $repo '.worktrees\lane1'
    New-Item -ItemType Directory -Path $temp | Out-Null
    try {
        & git init --bare --quiet $remote
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'init-remote' 'git init --bare failed'
        & git init --quiet $repo
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'init' 'git init failed'
        Set-Content -LiteralPath (Join-Path $repo 'README.md') -Value 'test' -Encoding utf8
        & git -C $repo add README.md
        & git -C $repo -c user.name=test -c user.email=test@example.com commit -qm init
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'commit' 'git commit failed'
        & git -C $repo remote add origin $remote
        & git -C $repo push --quiet -u origin HEAD:main
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'push' 'git push failed'

        $script:RepoRoot = $repo
        Use-LaneWorktree 1
        Assert-LaneTrue (Test-Path -LiteralPath (Join-Path $lane '.git')) 'worktree-created' 'lane worktree was not created'
        Assert-LaneTrue (([System.IO.Path]::GetFullPath($script:RepoRoot)) -eq ([System.IO.Path]::GetFullPath($lane))) 'repo-root-switched' 'RepoRoot was not switched to the lane worktree'
        Write-Host 'PASS worktree-created'

        Use-LaneWorktree 1
        Assert-LaneTrue (([System.IO.Path]::GetFullPath($script:RepoRoot)) -eq ([System.IO.Path]::GetFullPath($lane))) 'worktree-reused' 'existing lane worktree was not reused'
        Write-Host 'PASS worktree-reused'

        $settingsDir = Join-Path $repo '.claude'
        New-Item -ItemType Directory -Force -Path $settingsDir | Out-Null
        $primarySettings = Join-Path $settingsDir 'settings.local.json'
        $copiedSettings = Join-Path $lane '.claude\settings.local.json'
        Set-Content -LiteralPath $primarySettings -Value '{"env":{"A":"1"}}' -Encoding utf8
        Use-LaneWorktree 1
        Assert-LaneTrue (Test-Path -LiteralPath $copiedSettings) 'settings-seeded' 'settings.local.json was not copied into the lane worktree'
        Set-Content -LiteralPath $primarySettings -Value '{"env":{"A":"2"}}' -Encoding utf8
        Use-LaneWorktree 1
        Assert-LaneTrue ((Get-Content -LiteralPath $copiedSettings -Raw) -match '"2"') 'settings-refreshed' 'a stale settings.local.json was not refreshed'
        Write-Host 'PASS settings-sync'
    } finally {
        $script:RepoRoot = $savedRoot
        if (Test-Path -LiteralPath $repo) {
            & git -C $repo worktree remove --force $lane 2>$null
        }
        if (Test-Path -LiteralPath $temp) {
            Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

# Deterministic tooling cases: diagram lines, attempt summary, merge-conflict
# classification, and setting precedence. No queue file, gh, git, or network.
function Invoke-ToolingSelfTests {
    function Assert-TlTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-TlEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function New-DgTask([string]$Id, [int]$Lane, [string]$Status, [string]$Stage, [int]$Attempts, [string[]]$DependsOn = @()) {
        $task = [pscustomobject]@{ id = $Id; status = $Status; stage = $Stage; attempts = $Attempts; queue = $Lane }
        if ($DependsOn.Count -gt 0) {
            $task | Add-Member -NotePropertyName depends_on -NotePropertyValue @($DependsOn)
        }
        $task
    }

    function New-NormTask([string]$Id, [int]$Lane, [string]$Status, [string[]]$DependsOn = @(), $Progress = $null, [string]$FinishedAt = '') {
        $task = [pscustomobject]@{ id = $Id; status = $Status; stage = 'fixture'; attempts = 0; queue = $Lane }
        if ($DependsOn.Count -gt 0) {
            $task | Add-Member -NotePropertyName depends_on -NotePropertyValue @($DependsOn)
        }
        if ($null -ne $Progress) {
            $task | Add-Member -NotePropertyName progress -NotePropertyValue @($Progress)
        }
        if ($FinishedAt) {
            $task | Add-Member -NotePropertyName finished_at -NotePropertyValue $FinishedAt
        }
        $task
    }

    function New-NormQueue([object[]]$Tasks) { [pscustomobject]@{ tasks = @($Tasks) } }

    function Get-NormOrder($queue) {
        $tasks = if ($queue.PSObject.Properties['Tasks']) { @($queue.Tasks) } else { @($queue.tasks) }
        (@($tasks | ForEach-Object { $_.id }) -join ',')
    }

    function Apply-NormOrder($queue) {
        $normalized = Get-NormalizedTaskOrder $queue
        foreach ($task in $normalized.Tasks) {
            if ($normalized.FinishedAt.ContainsKey([string]$task.id)) {
                $task | Add-Member -NotePropertyName finished_at -NotePropertyValue $normalized.FinishedAt[[string]$task.id] -Force
            }
        }
        $queue.tasks = @($normalized.Tasks)
        $normalized
    }

    # --- diagram-order-and-badges ------------------------------------------
    $tasks = @(
        (New-DgTask 'dependent' 1 'pending' 'fixture' 0 @('dependency')),
        (New-DgTask 'dependency' 1 'done' 'merged' 1),
        (New-DgTask 'unrelated' 2 'done' 'merged' 1)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text.Contains('[done] dependency  stage merged  attempts 1')) 'diagram-order-and-badges' ('done badge with stage and attempts; got: ' + $text)
    Assert-TlTrue ($text.Contains('[pending] dependent  stage fixture  attempts 0')) 'diagram-order-and-badges' 'pending badge with stage and attempts'
    Assert-TlTrue ($text.IndexOf('dependency  stage merged') -lt $text.IndexOf('dependent  stage fixture')) 'diagram-order-and-badges' 'a dependency must precede its dependent'
    Assert-TlTrue ($text -match '\|\s*\r?\n\s*v') 'diagram-order-and-badges' 'expected | and v arrows between the chain entries'
    Assert-TlTrue (-not $text.Contains('[done] unrelated')) 'diagram-order-and-badges' 'finished tasks with no unfinished dependent are hidden by default'
    Write-Host 'PASS diagram-order-and-badges'

    # --- diagram-cross-lane-and-filters ------------------------------------
    $tasks = @(
        (New-DgTask 'code' 2 'pending' 'fixture' 0 @('spec')),
        (New-DgTask 'spec' 1 'done' 'merged' 1),
        (New-DgTask 'other' 1 'done' 'merged' 1)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text.Contains('code (lane 2) -> spec (lane 1)')) 'diagram-cross-lane-and-filters' 'expected the cross-lane dependency edge'
    Assert-TlTrue (-not $text.Contains('other (lane 1)')) 'diagram-cross-lane-and-filters' 'unrelated done tasks are not selected'
    $text = (@(Get-DiagramLines $tasks 2 $false)) -join "`n"
    Assert-TlTrue (-not $text.Contains('LANE 1')) 'diagram-cross-lane-and-filters' '-QueueNumber 2 draws only lane 2'
    Assert-TlTrue ($text.Contains('LANE 2')) 'diagram-cross-lane-and-filters' 'lane 2 section is present'
    $text = (@(Get-DiagramLines $tasks 0 $true)) -join "`n"
    Assert-TlTrue ($text.Contains('[done] other  stage merged  attempts 1')) 'diagram-cross-lane-and-filters' '-All includes finished tasks'
    Write-Host 'PASS diagram-cross-lane-and-filters'

    # --- diagram-connectors -------------------------------------------------
    $tasks = @(
        (New-DgTask 'alpha' 1 'pending' 'fixture' 0),
        (New-DgTask 'beta' 1 'pending' 'fixture' 0)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue (-not ($text -match '\|\s*\r?\n\s*v')) 'diagram-connectors' 'independent tasks must not draw a connector'
    $tasks = @(
        (New-DgTask 'dependency' 1 'pending' 'fixture' 0),
        (New-DgTask 'dependent' 1 'pending' 'fixture' 0 @('dependency'))
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text -match '\|\s*\r?\n\s*v') 'diagram-connectors' 'a dependency pair must draw a connector'
    Write-Host 'PASS diagram-connectors'

    # --- diagram-cross-lane-unselected -------------------------------------
    $tasks = @(
        (New-DgTask 'consumer' 1 'pending' 'fixture' 0 @('provider')),
        (New-DgTask 'provider' 2 'pending' 'fixture' 0)
    )
    $text = (@(Get-DiagramLines $tasks 1 $true)) -join "`n"
    Assert-TlTrue ($text.Contains('consumer (lane 1) -> provider (lane 2)')) 'diagram-cross-lane-unselected' 'a cross-lane edge is named even when the endpoint is not selected'
    Assert-TlTrue (-not ($text -match '\[pending\] provider')) 'diagram-cross-lane-unselected' 'the unselected endpoint is not added to a lane chain'
    Write-Host 'PASS diagram-cross-lane-unselected'

    # --- attempt-summary----------------------------------------------------
    $t0 = [DateTime]::new(2026, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
    $entries = @(
        [pscustomobject]@{ event = 'claimed'; at = $t0 },
        [pscustomobject]@{ event = 'tester-start'; at = $t0.AddSeconds(120) },
        [pscustomobject]@{ event = 'coder-start'; at = $t0.AddSeconds(600) },
        [pscustomobject]@{ event = 'sdk-implemented'; at = $t0.AddSeconds(900) },
        [pscustomobject]@{ event = 'mock-implemented'; at = $t0.AddSeconds(1000) },
        [pscustomobject]@{ event = 'sample-rust'; at = $t0.AddSeconds(1100) },
        [pscustomobject]@{ event = 'sample-csharp'; at = $t0.AddSeconds(1200) },
        [pscustomobject]@{ event = 'sample-java'; at = $t0.AddSeconds(1300) },
        [pscustomobject]@{ event = 'gate-start'; at = $t0.AddSeconds(1400) },
        [pscustomobject]@{ event = 'gate-done'; at = $t0.AddSeconds(1800) },
        [pscustomobject]@{ event = 'reviewer-start'; at = $t0.AddSeconds(2100) },
        [pscustomobject]@{ event = 'reviewed'; at = $t0.AddSeconds(2700) },
        [pscustomobject]@{ event = 'pr-submitted'; at = $t0.AddSeconds(3000) },
        [pscustomobject]@{ event = 'merged'; at = $t0.AddSeconds(3600) }
    )
    $summary = Get-AttemptSummary $entries
    Assert-TlEqual $summary.Text 'setup 02:00 | fixture 08:00 | coder 20:00 | review 10:00 | delivery 10:00 | coder-events 7/7' 'attempt-summary' 'stage totals'
    $empty = Get-AttemptSummary @()
    Assert-TlEqual $empty.Text 'setup - | fixture - | coder - | review - | delivery - | coder-events 0/7' 'attempt-summary' 'an empty attempt prints dashes'
    Write-Host 'PASS attempt-summary'

    # --- normalizer-lane-order ---------------------------------------------
    $q = New-NormQueue @(
        (New-NormTask 'late' 2 'pending' @('early')),
        (New-NormTask 'early' 1 'pending')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'early,late' 'normalizer-lane-order' 'a lane depending on an earlier lane comes after it'
    $q = New-NormQueue @(
        (New-NormTask 'late' 1 'pending' @('early')),
        (New-NormTask 'early' 2 'pending')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'early,late' 'normalizer-lane-order' 'the opposite cross-lane edge reverses the groups'
    $q = New-NormQueue @(
        (New-NormTask 'lane2a' 2 'pending'),
        (New-NormTask 'lane1a' 1 'pending'),
        (New-NormTask 'lane2b' 2 'pending')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'lane1a,lane2a,lane2b' 'normalizer-lane-order' 'the lane number is the tie-break and within-lane order is kept'
    # Independent chains that point both ways between lanes are not a task
    # cycle: the lane number breaks the tie and the write proceeds.
    $q = New-NormQueue @(
        (New-NormTask 'l1a' 1 'pending' @('l2a')),
        (New-NormTask 'l1b' 1 'pending'),
        (New-NormTask 'l2a' 2 'pending'),
        (New-NormTask 'l2b' 2 'pending' @('l1b'))
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'l1a,l1b,l2a,l2b' 'normalizer-lane-order' 'mutual cross-lane edges fall back to the lane number'
    Write-Host 'PASS normalizer-lane-order'

    # --- normalizer-within-lane --------------------------------------------
    $q = New-NormQueue @(
        (New-NormTask 'b' 1 'pending' @('a')),
        (New-NormTask 'a' 1 'pending'),
        (New-NormTask 'c' 1 'pending')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'a,b,c' 'normalizer-within-lane' 'a dependency precedes its dependent; independent tasks keep relative order'
    $q = New-NormQueue @(
        (New-NormTask 'c' 1 'pending'),
        (New-NormTask 'b' 1 'pending' @('a')),
        (New-NormTask 'a' 1 'pending')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'c,a,b' 'normalizer-within-lane' 'stable order picks the earlier ready task'
    Write-Host 'PASS normalizer-within-lane'

    # --- normalizer-cycle ---------------------------------------------------
    $q = New-NormQueue @(
        (New-NormTask 'a' 1 'pending' @('b')),
        (New-NormTask 'b' 1 'pending' @('a'))
    )
    $before = Get-NormOrder $q
    $threw = $false
    $message = ''
    try { Get-NormalizedTaskOrder $q | Out-Null } catch { $threw = $true; $message = $_.Exception.Message }
    Assert-TlTrue $threw 'normalizer-cycle' 'expected a cycle error'
    Assert-TlTrue ($message.Contains('a') -and $message.Contains('b')) 'normalizer-cycle' ('the error names the cycle ids: ' + $message)
    Assert-TlEqual (Get-NormOrder $q) $before 'normalizer-cycle' 'a refused write leaves the task order unchanged'
    Assert-TlTrue (-not $q.tasks[0].PSObject.Properties['finished_at']) 'normalizer-cycle' 'a refused write adds no finished_at'
    $q = New-NormQueue @(
        (New-NormTask 'x' 1 'pending' @('y')),
        (New-NormTask 'y' 2 'pending' @('x'))
    )
    $threw = $false
    $message = ''
    try { Get-NormalizedTaskOrder $q | Out-Null } catch { $threw = $true; $message = $_.Exception.Message }
    Assert-TlTrue $threw 'normalizer-cycle' 'expected a cross-lane cycle error'
    Assert-TlTrue ($message.Contains('x') -and $message.Contains('y')) 'normalizer-cycle' ('the cross-lane error names the cycle ids: ' + $message)
    Write-Host 'PASS normalizer-cycle'

    # --- normalizer-finished ------------------------------------------------
    $progress = @(
        [pscustomobject]@{ at = '2026-01-01T00:00:00.0000000Z'; event = 'claimed'; detail = 'start' },
        [pscustomobject]@{ at = '2026-01-01T01:00:00.0000000Z'; event = 'merged'; detail = 'done' }
    )
    $q = New-NormQueue @(
        (New-NormTask 'finished' 1 'done' @() $progress),
        (New-NormTask 'open' 1 'pending')
    )
    $normalized = Apply-NormOrder $q
    Assert-TlTrue $normalized.FinishedAt.ContainsKey('finished') 'normalizer-finished' 'finished_at migrates from the last progress entry'
    Assert-TlEqual $normalized.FinishedAt['finished'] '2026-01-01T01:00:00.0000000Z' 'normalizer-finished' 'migrated timestamp'
    Assert-TlEqual (Get-NormOrder $q) 'open,finished' 'normalizer-finished' 'unfinished tasks precede the finished section'
    $q = New-NormQueue @(
        (New-NormTask 'new' 1 'done' @() $null '2026-01-03T00:00:00.0000000Z'),
        (New-NormTask 'old' 1 'done' @() $null '2026-01-01T00:00:00.0000000Z'),
        (New-NormTask 'mid' 1 'done' @() $null '2026-01-02T00:00:00.0000000Z')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'old,mid,new' 'normalizer-finished' 'finished tasks sort oldest first, so the newest is appended last'
    $q = New-NormQueue @(
        (New-NormTask 'timed' 1 'done' @() $null '2026-01-05T00:00:00.0000000Z'),
        (New-NormTask 'u1' 1 'done'),
        (New-NormTask 'u2' 1 'done')
    )
    Assert-TlEqual (Get-NormOrder (Get-NormalizedTaskOrder $q)) 'u1,u2,timed' 'normalizer-finished' 'untimed done records keep their relative order at the front'
    Write-Host 'PASS normalizer-finished'

    # --- normalizer-idempotent ---------------------------------------------
    $q = New-NormQueue @(
        (New-NormTask 'dep' 1 'pending'),
        (New-NormTask 'child' 2 'pending' @('dep')),
        (New-NormTask 'done1' 1 'done' @() $progress),
        (New-NormTask 'done2' 1 'done' @() $null '2026-01-02T00:00:00.0000000Z')
    )
    Apply-NormOrder $q | Out-Null
    $firstOrder = Get-NormOrder $q
    $second = Apply-NormOrder $q
    Assert-TlEqual $second.FinishedAt.Count 0 'normalizer-idempotent' 'a second pass adds no finished_at'
    Assert-TlEqual (Get-NormOrder $q) $firstOrder 'normalizer-idempotent' 'a second pass changes no order'
    Write-Host 'PASS normalizer-idempotent'

    # --- conflict-classification -------------------------------------------
    Assert-TlEqual (Get-MergeConflictState '{"mergeable":"CONFLICTING","mergeStateStatus":"DIRTY"}') 'CONFLICTING' 'conflict-classification' 'CONFLICTING mergeable'
    Assert-TlEqual (Get-MergeConflictState '{"mergeable":"UNKNOWN","mergeStateStatus":"DIRTY"}') 'UNKNOWN' 'conflict-classification' 'a transient UNKNOWN mergeable is not a conflict'
    Assert-TlEqual (Get-MergeConflictState '{"mergeable":"UNKNOWN","mergeStateStatus":"UNKNOWN"}') 'UNKNOWN' 'conflict-classification' 'UNKNOWN mergeable and merge state'
    Assert-TlEqual (Get-MergeConflictState '{"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN"}') 'MERGEABLE' 'conflict-classification' 'mergeable PR'
    Assert-TlEqual (Get-MergeConflictState '{"mergeable":"UNKNOWN","mergeStateStatus":"BLOCKED"}') 'UNKNOWN' 'conflict-classification' 'unknown mergeability'
    Assert-TlEqual (Get-MergeConflictState '{"mergeStateStatus":"DIRTY"}') 'UNKNOWN' 'conflict-classification' 'DIRTY without a mergeable state'
    Assert-TlEqual (Get-MergeConflictState 'not json') 'UNKNOWN' 'conflict-classification' 'invalid JSON'
    $stateProbe = { '{"mergeable":"CONFLICTING","mergeStateStatus":"DIRTY"}' }
    Assert-TlTrue (-not (Test-PrConflicting -PrNumber '42' -Branch 'b' -StateProbe $stateProbe -PathProbe { @() })) 'conflict-classification' 'a conflict with no local paths is not verified'
    Assert-TlTrue (Test-PrConflicting -PrNumber '42' -Branch 'b' -StateProbe $stateProbe -PathProbe { @('docs/a.md') }) 'conflict-classification' 'a conflict with a local path is verified'
    Assert-TlTrue (-not (Test-PrConflicting -PrNumber '42' -Branch '' -StateProbe $stateProbe)) 'conflict-classification' 'the default path probe resolves Get-ConflictingPaths (an empty branch has no paths)'
    $paths = @(Get-ConflictPathsFromMergeTree @('0123456789abcdef', 'docs/a.md', 'sdk/b.rs') 1)
    Assert-TlEqual $paths.Count 2 'conflict-classification' 'two conflicted paths'
    Assert-TlEqual $paths[0] 'docs/a.md' 'conflict-classification' 'first path'
    Assert-TlEqual $paths[1] 'sdk/b.rs' 'conflict-classification' 'second path'
    Assert-TlEqual (@(Get-ConflictPathsFromMergeTree @('0123456789abcdef') 0)).Count 0 'conflict-classification' 'a clean merge has no paths'
    Write-Host 'PASS conflict-classification'

    # --- task-branch-gate --------------------------------------------------
    Assert-TlTrue ($null -eq (Get-TaskBranchError 'feat/oauth-ca-proxy')) 'task-branch-gate' 'a feat/ branch is deliverable'
    Assert-TlTrue ($null -eq (Get-TaskBranchError 'fix/queue-runner-hotfix')) 'task-branch-gate' 'a fix/ hotfix branch is deliverable'
    Assert-TlTrue ($null -ne (Get-TaskBranchError 'test/smoke')) 'task-branch-gate' 'another prefix is refused'
    Assert-TlTrue ($null -ne (Get-TaskBranchError 'feat')) 'task-branch-gate' 'a bare feat is refused'
    Assert-TlTrue ($null -ne (Get-TaskBranchError 'feat/')) 'task-branch-gate' 'a prefix with no slug is refused'
    Assert-TlTrue ($null -ne (Get-TaskBranchError '')) 'task-branch-gate' 'an empty branch is refused'
    Write-Host 'PASS task-branch-gate'

    # --- conflict-repair-setting -------------------------------------------
    $savedVar = Get-Variable -Name ConflictRepairAttempts -Scope Script -ErrorAction SilentlyContinue
    $savedExists = $null -ne $savedVar
    $saved = if ($savedExists) { $savedVar.Value } else { $null }
    try {
        $script:ConflictRepairAttempts = 0
        $queue = [pscustomobject]@{ tasks = @() }
        Assert-TlEqual (Get-ConflictRepairAttempts $queue) 1 'conflict-repair-setting' 'default when absent'
        $queue = [pscustomobject]@{ tasks = @(); conflict_repair_attempts = 2 }
        Assert-TlEqual (Get-ConflictRepairAttempts $queue) 2 'conflict-repair-setting' 'queue conflict_repair_attempts'
        $queue = [pscustomobject]@{ tasks = @(); conflict_repair_attempts = 0 }
        Assert-TlEqual (Get-ConflictRepairAttempts $queue) 0 'conflict-repair-setting' 'an explicit zero disables repair'
        $script:ConflictRepairAttempts = 3
        Assert-TlEqual (Get-ConflictRepairAttempts $queue) 3 'conflict-repair-setting' 'CLI override wins'
    } finally {
        if ($savedExists) {
            $script:ConflictRepairAttempts = $saved
        } else {
            Remove-Variable -Name ConflictRepairAttempts -Scope Script -ErrorAction SilentlyContinue
        }
    }
    Write-Host 'PASS conflict-repair-setting'

    # --- replay-subject-gate -----------------------------------------------
    $missing = @(Get-MissingReplaySubjects -Reviewed @('feat: one', 'fix: two') -Replayed @('feat: one', 'fix: two', 'other'))
    Assert-TlEqual $missing.Count 0 'replay-subject-gate' 'a replay that keeps every reviewed subject has none missing'
    $missing = @(Get-MissingReplaySubjects -Reviewed @('feat: one', 'fix: two') -Replayed @('feat: one'))
    Assert-TlEqual $missing.Count 1 'replay-subject-gate' 'a replay that dropped a reviewed subject reports one missing'
    Assert-TlEqual $missing[0] 'fix: two' 'replay-subject-gate' 'the missing subject is named'
    $missing = @(Get-MissingReplaySubjects -Reviewed @('feat: one', 'fix: two') -Replayed @())
    Assert-TlEqual $missing.Count 2 'replay-subject-gate' 'an empty replayed range loses every reviewed subject'
    Write-Host 'PASS replay-subject-gate'

    # --- add-task-record ---------------------------------------------------
    $q = New-NormQueue @(
        (New-NormTask 'existing' 2 'pending')
    )
    $added = Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'audit'; queue = 2 })
    Assert-TlEqual $added.status 'pending' 'add-task-record' 'a new task defaults to pending'
    Assert-TlEqual $added.stage 'fixture' 'add-task-record' 'a new task defaults to the fixture stage'
    Assert-TlEqual $added.attempts 0 'add-task-record' 'a new task starts at zero attempts'
    Assert-TlEqual $added.pr $null 'add-task-record' 'a new task has no PR'
    Assert-TlEqual (@($q.tasks).Count) 2 'add-task-record' 'the record is appended'
    Apply-NormOrder $q | Out-Null
    Assert-TlEqual (Get-NormOrder $q) 'existing,audit' 'add-task-record' 'the appended task stays last in its lane'
    $addedHotfix = Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'hotfix'; queue = 2; branch = 'fix/tooling' })
    Assert-TlEqual $addedHotfix.branch 'fix/tooling' 'add-task-record' 'a fix/ task branch is accepted'
    $threw = $false
    try { Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'bad-branch'; queue = 2; branch = 'test/smoke' }) } catch { $threw = $true }
    Assert-TlTrue $threw 'add-task-record' 'a branch that is neither feat/ nor fix/ must be refused'
    $threw = $false
    try { Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'existing'; queue = 2 }) } catch { $threw = $true }
    Assert-TlTrue $threw 'add-task-record' 'a duplicate id must be refused'
    $threw = $false
    try { Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'bad'; queue = 2; status = 'claimed' }) } catch { $threw = $true }
    Assert-TlTrue $threw 'add-task-record' 'a non-pending status must be refused'
    $threw = $false
    try { Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'bad-lane'; queue = 3 }) } catch { $threw = $true }
    Assert-TlTrue $threw 'add-task-record' 'an invalid lane must be refused'
    Write-Host 'PASS add-task-record'

    # --- complete-task -----------------------------------------------------
    $claimed = [pscustomobject]@{ id = 'claimed'; status = 'claimed'; stage = 'pr_open'; pr = 'https://github.com/flex-connect/flex-odbc/pull/282' }
    $blocked = [pscustomobject]@{ id = 'blocked'; status = 'blocked'; stage = 'pr_open'; pr = 'https://github.com/flex-connect/flex-odbc/pull/283' }
    $pending = [pscustomobject]@{ id = 'pending'; status = 'pending'; stage = 'fixture' }
    Assert-TlTrue (Test-CompleteTaskStatus 'claimed') 'complete-task' 'a claimed task may complete'
    Assert-TlTrue (Test-CompleteTaskStatus 'blocked') 'complete-task' 'a blocked task may complete'
    Assert-TlTrue (-not (Test-CompleteTaskStatus 'pending')) 'complete-task' 'a pending task is refused'
    Assert-TlTrue (-not (Test-CompleteTaskStatus 'done')) 'complete-task' 'a done task is refused'

    $resolved = Resolve-CompleteTaskPr $claimed ''
    Assert-TlEqual $resolved.Number '282' 'complete-task' 'the stored URL yields the PR number'
    Assert-TlEqual $resolved.Value 'https://github.com/flex-connect/flex-odbc/pull/282' 'complete-task' 'the stored URL is recorded'
    Assert-TlEqual $resolved.Supplied $false 'complete-task' 'a stored PR is not an explicit -Pr'
    $resolved = Resolve-CompleteTaskPr $claimed 'https://github.com/flex-connect/flex-odbc/pull/999'
    Assert-TlEqual $resolved.Number '999' 'complete-task' '-Pr overrides the stored PR'
    Assert-TlEqual $resolved.Supplied $true 'complete-task' 'an explicit -Pr is marked supplied'
    $resolved = Resolve-CompleteTaskPr $blocked ''
    Assert-TlEqual $resolved.Number '283' 'complete-task' 'the stored URL of a second task yields its number'
    Assert-TlEqual (ConvertTo-PrNumber 'https://github.com/flex-connect/flex-odbc/pull/123') '123' 'complete-task' 'a URL yields a number'
    $threw = $false
    try { ConvertTo-PrNumber '456' | Out-Null } catch { $threw = $true }
    Assert-TlTrue $threw 'complete-task' 'a bare number is not a pull request URL'
    $threw = $false
    try { Resolve-CompleteTaskPr $pending '' | Out-Null } catch { $threw = $true }
    Assert-TlTrue $threw 'complete-task' 'a task with no PR and no -Pr is refused'
    $threw = $false
    try { Resolve-CompleteTaskPr $pending '456' | Out-Null } catch { $threw = $true }
    Assert-TlTrue $threw 'complete-task' 'an explicit -Pr must be a pull request URL'

    Assert-TlTrue ($null -eq (Get-CompleteTaskStateRefusal '1' 'MERGED' $false)) 'complete-task' 'a MERGED PR is accepted'
    Assert-TlTrue ($null -ne (Get-CompleteTaskStateRefusal '1' 'OPEN' $false)) 'complete-task' 'an OPEN PR is refused'
    Assert-TlTrue ((Get-CompleteTaskStateRefusal '1' 'OPEN' $false) -match 'OPEN') 'complete-task' 'a refusal names the PR state'
    Assert-TlTrue ($null -ne (Get-CompleteTaskStateRefusal '1' 'CLOSED' $false)) 'complete-task' 'a CLOSED PR is refused'
    Assert-TlTrue ($null -eq (Get-CompleteTaskStateRefusal '1' '' $true)) 'complete-task' 'an unreadable gh result proceeds with -Pr'
    Assert-TlTrue ($null -ne (Get-CompleteTaskStateRefusal '1' '' $false)) 'complete-task' 'an unreadable gh result without -Pr is refused'
    Assert-TlTrue ((Get-CompleteTaskStateRefusal '1' '' $false) -match 'Could not verify PR #1') 'complete-task' 'an unreadable refusal names the PR'

    $apply = [pscustomobject]@{
        id = 'apply'; status = 'blocked'; stage = 'pr_open'; attempts = 2
        claimed_at = '2026-01-01T00:00:00Z'; claimed_by_pid = 42; last_error = 'boom'; pr = $null
    }
    $detail = Set-CompleteTaskRecord $apply 'https://github.com/flex-connect/flex-odbc/pull/282' '282'
    Assert-TlEqual $apply.status 'done' 'complete-task' 'the completing record is done'
    Assert-TlEqual $apply.stage 'merged' 'complete-task' 'the completing record is at stage merged'
    Assert-TlEqual $apply.pr 'https://github.com/flex-connect/flex-odbc/pull/282' 'complete-task' 'the resolved PR is recorded'
    Assert-TlEqual $apply.claimed_at $null 'complete-task' 'the claim timestamp is cleared'
    Assert-TlEqual $apply.claimed_by_pid $null 'complete-task' 'the claim PID is cleared'
    Assert-TlEqual $apply.last_error $null 'complete-task' 'the error is cleared'
    Assert-TlTrue ($null -ne $apply.finished_at) 'complete-task' 'finished_at is stamped'
    Assert-TlEqual (@($apply.progress).Count) 1 'complete-task' 'one progress event is appended'
    Assert-TlEqual $apply.progress[0].event 'merged' 'complete-task' 'the progress event is merged'
    Assert-TlEqual $apply.progress[0].detail 'PR #282 was merged outside the runner' 'complete-task' 'the detail names the PR'
    Assert-TlEqual $detail 'PR #282 was merged outside the runner' 'complete-task' 'the returned detail matches the event'

    # Drive the real dispatch with in-memory seams: no gh, no queue file, and
    # no filesystem lock. Each case replaces the shared fixture.
    function Invoke-CompleteTaskCase {
        param([object[]]$Tasks, [string]$TaskId, [string]$ExplicitPr, [string]$State)
        $script:CtQueue = [pscustomobject]@{ tasks = @($Tasks) }
        $script:CtSaved = $null
        $script:CtState = $State
        $script:CtError = $null
        try {
            Invoke-CompleteTaskCommand -TaskId $TaskId -ExplicitPr $ExplicitPr `
                -LockProbe { [System.IO.MemoryStream]::new() } `
                -ReadProbe { $script:CtQueue } `
                -SaveProbe { param($q) $script:CtSaved = $q } `
                -StateProbe { param($n) $script:CtState } 6>$null
        } catch {
            $script:CtError = $_.Exception.Message
        }
    }

    $claimedTask = [pscustomobject]@{ id = 'dispatch-merged'; status = 'claimed'; stage = 'pr_open'; attempts = 1; pr = 'https://github.com/flex-connect/flex-odbc/pull/282' }
    Invoke-CompleteTaskCase @($claimedTask) 'dispatch-merged' '' 'MERGED'
    Assert-TlEqual $script:CtError $null 'complete-task' 'a claimed MERGED task completes through the dispatch'
    $savedTask = @($script:CtSaved.tasks)[0]
    Assert-TlEqual $savedTask.status 'done' 'complete-task' 'dispatch sets status done'
    Assert-TlEqual $savedTask.stage 'merged' 'complete-task' 'dispatch sets stage merged'
    Assert-TlTrue ($null -ne $savedTask.finished_at) 'complete-task' 'dispatch stamps finished_at'
    Assert-TlEqual $savedTask.pr 'https://github.com/flex-connect/flex-odbc/pull/282' 'complete-task' 'dispatch records the PR URL'
    Assert-TlEqual (@($savedTask.progress).Count) 1 'complete-task' 'dispatch appends one progress event'
    Assert-TlEqual $savedTask.progress[0].event 'merged' 'complete-task' 'dispatch appends the merged event'

    Invoke-CompleteTaskCase @() 'unknown' '' 'MERGED'
    Assert-TlTrue ($script:CtError -match "No task with id 'unknown'") 'complete-task' 'dispatch refuses an unknown id'
    Assert-TlTrue ($null -eq $script:CtSaved) 'complete-task' 'dispatch does not save an unknown id'

    Invoke-CompleteTaskCase @([pscustomobject]@{ id = 'dispatch-pending'; status = 'pending'; stage = 'fixture' }) 'dispatch-pending' '' 'MERGED'
    Assert-TlTrue ($script:CtError -match 'closes only a claimed or blocked task') 'complete-task' 'dispatch refuses a pending task'
    Assert-TlTrue ($null -eq $script:CtSaved) 'complete-task' 'dispatch does not save a pending task'

    Invoke-CompleteTaskCase @([pscustomobject]@{ id = 'dispatch-closed'; status = 'claimed'; stage = 'pr_open'; pr = 'https://github.com/flex-connect/flex-odbc/pull/284' }) 'dispatch-closed' '' 'CLOSED'
    Assert-TlTrue ($script:CtError -match 'CLOSED') 'complete-task' 'dispatch refuses a CLOSED PR'
    Assert-TlTrue ($null -eq $script:CtSaved) 'complete-task' 'dispatch does not save a CLOSED PR'

    Invoke-CompleteTaskCase @([pscustomobject]@{ id = 'dispatch-unreadable'; status = 'claimed'; stage = 'pr_open'; pr = 'https://github.com/flex-connect/flex-odbc/pull/285' }) 'dispatch-unreadable' '' ''
    Assert-TlTrue ($script:CtError -match 'Could not verify PR #285') 'complete-task' 'dispatch refuses an unreadable state without -Pr'
    Assert-TlTrue ($null -eq $script:CtSaved) 'complete-task' 'dispatch does not save an unreadable state without -Pr'

    Invoke-CompleteTaskCase @([pscustomobject]@{ id = 'dispatch-explicit'; status = 'blocked'; stage = 'pr_open' }) 'dispatch-explicit' 'https://github.com/flex-connect/flex-odbc/pull/286' ''
    Assert-TlEqual $script:CtError $null 'complete-task' 'dispatch completes an unreadable state with -Pr'
    $savedTask = @($script:CtSaved.tasks)[0]
    Assert-TlEqual $savedTask.status 'done' 'complete-task' 'dispatch completes the explicit-PR record'
    Assert-TlEqual $savedTask.pr 'https://github.com/flex-connect/flex-odbc/pull/286' 'complete-task' 'dispatch records the explicit -Pr'
    Write-Host 'PASS complete-task'
}

# Deterministic drain cases: the pure decision and the lane-scoped sentinel
# path, with no queue file and no network.
function Invoke-GracefulStopSelfTests {
    function Assert-GsEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function Get-GsDecision([bool]$Signal, [bool]$After, [bool]$InFlight, [int]$Interrupts) {
        Get-GracefulStopDecision -StopSignal $Signal -StopAfterCurrent $After -TaskInFlight $InFlight -InterruptCount $Interrupts
    }

    # --- continue-when-idle -------------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false $false 0) 'continue' 'continue-when-idle' 'no signal and no task keeps claiming'
    Write-Host 'PASS continue-when-idle'

    # --- continue-with-task -------------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false $true 0) 'continue' 'continue-with-task' 'a task in flight does not stop the loop'
    Write-Host 'PASS continue-with-task'

    # --- signal-no-task-exits -----------------------------------------------
    Assert-GsEqual (Get-GsDecision $true $false $false 0) 'exit' 'signal-no-task-exits' 'a stop file with nothing in flight exits at the loop check'
    Write-Host 'PASS signal-no-task-exits'

    # --- signal-in-flight-drains --------------------------------------------
    Assert-GsEqual (Get-GsDecision $true $false $true 0) 'drain' 'signal-in-flight-drains' 'a stop file with a task in flight drains'
    Write-Host 'PASS signal-in-flight-drains'

    # --- stop-after-current-no-task-exits -----------------------------------
    Assert-GsEqual (Get-GsDecision $false $true $false 0) 'exit' 'stop-after-current-no-task-exits' '-StopAfterCurrent with nothing runnable does not idle-watch'
    Write-Host 'PASS stop-after-current-no-task-exits'

    # --- stop-after-current-in-flight-drains --------------------------------
    Assert-GsEqual (Get-GsDecision $false $true $true 0) 'drain' 'stop-after-current-in-flight-drains' '-StopAfterCurrent finishes the in-flight task and its delivery'
    Write-Host 'PASS stop-after-current-in-flight-drains'

    # --- first-interrupt-drains ---------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false $true 1) 'drain' 'first-interrupt-drains' 'the first Ctrl+C drains an in-flight task'
    Write-Host 'PASS first-interrupt-drains'

    # --- first-interrupt-idle-exits -----------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false $false 1) 'exit' 'first-interrupt-idle-exits' 'the first Ctrl+C exits an idle lane'
    Write-Host 'PASS first-interrupt-idle-exits'

    # --- second-interrupt-aborts --------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false $true 2) 'abort' 'second-interrupt-aborts' 'the second Ctrl+C aborts an in-flight task'
    Assert-GsEqual (Get-GsDecision $false $false $false 2) 'abort' 'second-interrupt-aborts' 'the second Ctrl+C aborts an idle lane'
    Write-Host 'PASS second-interrupt-aborts'

    # --- lane-stop-path -----------------------------------------------------
    $queuePath = Join-Path ([System.IO.Path]::GetTempPath()) 'tasks.json'
    $queueDir = Split-Path -Parent $queuePath
    Assert-GsEqual (Get-LaneStopPath $queuePath 1) (Join-Path $queueDir 'lane1.stop') 'lane-stop-path' 'lane 1 sentinel beside the queue'
    Assert-GsEqual (Get-LaneStopPath $queuePath 2) (Join-Path $queueDir 'lane2.stop') 'lane-stop-path' 'lane 2 sentinel beside the queue'
    Assert-GsEqual (Get-LaneStopPath $queuePath 1) (Get-LaneStopPath $queuePath 1) 'lane-stop-path' 'the path is stable'
    Write-Host 'PASS lane-stop-path'
}

function Invoke-TriageSelfTests {
    function Assert-TrTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-TrEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    # --- fingerprint-normalization -----------------------------------------
    $left = 'fatal: CI checks failed at 2026-12-09T14:33:50.1234567Z in C:\Users\alice\AppData\Local\Temp\tmp123\a.log (commit deadbeef1234) for PR #123 run 456'
    $right = 'fatal: CI   checks failed at 2026-12-08T01:02:03Z in C:\Users\bob\AppData\Local\Temp\tmp999\b.log (commit cafe12345678) for PR #999 run 777'
    $fpLeft = Get-ErrorFingerprint $left
    $fpRight = Get-ErrorFingerprint $right
    Assert-TrEqual $fpLeft.Hash $fpRight.Hash 'fingerprint-normalization' 'timestamps, temp paths, hashes, and numbers normalize away'
    Assert-TrEqual $fpLeft.Text $fpRight.Text 'fingerprint-normalization' 'normalized text matches'
    $fpOther = Get-ErrorFingerprint 'disk full while writing the artifact'
    Assert-TrTrue ($fpOther.Hash -ne $fpLeft.Hash) 'fingerprint-normalization' 'distinct messages have distinct fingerprints'
    Assert-TrEqual ($fpLeft.Hash.Length) 12 'fingerprint-normalization' 'short stable hash'
    $fpRunSix = Get-ErrorFingerprint 'workflow run 123456 failed'
    $fpRunSeven = Get-ErrorFingerprint 'workflow run 1234567 failed'
    Assert-TrEqual $fpRunSeven.Text 'workflow <run> failed' 'fingerprint-normalization' 'a pure-digit run id is a run, not a hash'
    Assert-TrEqual $fpRunSix.Hash $fpRunSeven.Hash 'fingerprint-normalization' 'six- and seven-digit run ids fingerprint alike'
    Write-Host 'PASS fingerprint-normalization'

    # --- transient-classification ------------------------------------------
    Assert-TrEqual (Get-TransientClass 'PR #1 checks failed: build FAILURE') 'ci-flake' 'transient-classification' 'checks failed'
    Assert-TrEqual (Get-TransientClass 'checks still pending at the hard cap') 'ci-flake' 'transient-classification' 'checks still pending'
    Assert-TrEqual (Get-TransientClass 'no checks in rollup') 'ci-flake' 'transient-classification' 'no checks in rollup'
    Assert-TrEqual (Get-TransientClass 'could not read the check rollup (gh pr view exit 1)') 'gh-network' 'transient-classification' 'gh/rollup'
    Assert-TrEqual (Get-TransientClass 'connection reset by peer (TLS handshake, HTTP 503)') 'gh-network' 'transient-classification' 'network/TLS/503'
    Assert-TrEqual (Get-TransientClass 'could not connect to github.com (HTTP 502)') 'gh-network' 'transient-classification' 'could not connect/502'
    Assert-TrEqual (Get-TransientClass 'connection failed') $null 'transient-classification' 'a bare connection failure is not transient'
    Assert-TrEqual (Get-TransientClass 'stage timeout after 40 minutes without a queue checkpoint') 'killed-stage-timeout' 'transient-classification' 'stage timeout'
    Assert-TrEqual (Get-TransientClass 'task killed by the runner') 'killed-stage-timeout' 'transient-classification' 'killed'
    Assert-TrEqual (Get-TransientClass 'cannot checkout: local changes would be overwritten') 'dirty-worktree' 'transient-classification' 'dirty worktree'
    Assert-TrEqual (Get-TransientClass 'reviewer found a spec defect') $null 'transient-classification' 'unknown wording stays unclassified'
    Write-Host 'PASS transient-classification'

    # --- check-rerun-setting -----------------------------------------------
    $savedVar = Get-Variable -Name CheckRerunAttempts -Scope Script -ErrorAction SilentlyContinue
    $savedExists = $null -ne $savedVar
    $saved = if ($savedExists) { $savedVar.Value } else { $null }
    try {
        $script:CheckRerunAttempts = 0
        $queue = [pscustomobject]@{ tasks = @() }
        Assert-TrEqual (Get-CheckRerunAttempts $queue) 1 'check-rerun-setting' 'default when absent'
        $queue = [pscustomobject]@{ tasks = @(); check_rerun_attempts = 2 }
        Assert-TrEqual (Get-CheckRerunAttempts $queue) 2 'check-rerun-setting' 'queue check_rerun_attempts'
        $queue = [pscustomobject]@{ tasks = @(); check_rerun_attempts = 0 }
        Assert-TrEqual (Get-CheckRerunAttempts $queue) 0 'check-rerun-setting' 'an explicit zero disables reruns'
        $script:CheckRerunAttempts = 3
        Assert-TrEqual (Get-CheckRerunAttempts $queue) 3 'check-rerun-setting' 'CLI override wins'
    } finally {
        if ($savedExists) {
            $script:CheckRerunAttempts = $saved
        } else {
            Remove-Variable -Name CheckRerunAttempts -Scope Script -ErrorAction SilentlyContinue
        }
    }
    Write-Host 'PASS check-rerun-setting'

    # --- check-run-ids -----------------------------------------------------
    $failed = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'COMPLETED'; conclusion = 'FAILURE'; detailsUrl = 'https://github.com/o/r/actions/runs/12345/job/678' }
    $context = [pscustomobject]@{ __typename = 'StatusContext'; context = 'lint'; state = 'FAILURE' }
    $verdict = Get-CheckVerdict -Rollup @($failed, $context)
    Assert-TrEqual (@($verdict.FailingRuns).Count) 1 'check-run-ids' 'one workflow run id is extracted from detailsUrl'
    Assert-TrEqual $verdict.FailingRuns[0] '12345' 'check-run-ids' 'run id value'
    Assert-TrEqual (@($verdict.Failures).Count) 2 'check-run-ids' 'the human-readable failures are unchanged'
    $success = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'COMPLETED'; conclusion = 'SUCCESS'; detailsUrl = 'https://github.com/o/r/actions/runs/9/job/1' }
    $passVerdict = Get-CheckVerdict -Rollup @($success)
    Assert-TrEqual (@($passVerdict.FailingRuns).Count) 0 'check-run-ids' 'a passing run contributes no id'
    Write-Host 'PASS check-run-ids'

    # --- triage-guard-and-budget -------------------------------------------
    $blocked = [pscustomobject]@{ id = 't'; status = 'blocked'; stage = 'fixture'; attempts = 3; last_error = 'x' }
    Assert-TrTrue (Test-TaskNeedsTriage $blocked) 'triage-guard-and-budget' 'a blocked task with no progress needs triage'
    foreach ($verdict in @('triage skip: permanent', 'triage defer: needs ADR', 'triage escalate: operator')) {
        $settled = [pscustomobject]@{
            id = 's'; status = 'blocked'; stage = 'fixture'; attempts = 3; last_error = 'x'
            progress = @([pscustomobject]@{ event = 'triage'; detail = $verdict })
        }
        Assert-TrTrue (-not (Test-TaskNeedsTriage $settled)) 'triage-guard-and-budget' ('a settled verdict does not re-triage: ' + $verdict)
    }
    $invalid = [pscustomobject]@{
        id = 'i'; status = 'blocked'; stage = 'fixture'; attempts = 3; last_error = 'x'
        progress = @([pscustomobject]@{ event = 'triage-invalid'; detail = 'triage invalid: triage timed out after 40 minutes' })
    }
    Assert-TrTrue (Test-TaskNeedsTriage $invalid) 'triage-guard-and-budget' 'an invalid or timed-out triage stays eligible for triage'
    $pending = [pscustomobject]@{ id = 'p'; status = 'pending'; stage = 'fixture'; attempts = 0 }
    Assert-TrTrue (-not (Test-TaskNeedsTriage $pending)) 'triage-guard-and-budget' 'a non-blocked task is never triaged'
    $retried = [pscustomobject]@{ id = 'r'; status = 'blocked'; stage = 'fixture'; attempts = 3 }
    $retried | Add-Member -NotePropertyName progress -NotePropertyValue @(
        [pscustomobject]@{ event = 'triage'; detail = 'triage retry 1/2: flake' },
        [pscustomobject]@{ event = 'claimed'; detail = 'attempt 1 at stage fixture' },
        [pscustomobject]@{ event = 'blocked'; detail = 'again' }
    )
    Assert-TrEqual (Get-TriageRetryCount $retried) 1 'triage-guard-and-budget' 'one prior retry is counted'
    $retried.progress = @($retried.progress) + [pscustomobject]@{ event = 'triage'; detail = 'triage retry 2/2: flake' }
    Assert-TrEqual (Get-TriageRetryCount $retried) 2 'triage-guard-and-budget' 'two prior retries are counted; the third draws the budget'
    Write-Host 'PASS triage-guard-and-budget'

    # --- verdict-parsing ---------------------------------------------------
    foreach ($action in @('retry', 'skip', 'defer', 'escalate')) {
        $parsed = ConvertFrom-TriageVerdict ('{"action":"' + $action + '","reason":"r","evidence":"e"}')
        Assert-TrEqual $parsed.Action $action 'verdict-parsing' ('valid action ' + $action)
        Assert-TrEqual $parsed.Reason 'r' 'verdict-parsing' 'reason is carried'
    }
    $fenced = @'
Here is my verdict:
```json
{"action":"defer","reason":"needs ADR"}
```
Done.
'@
    $parsed = ConvertFrom-TriageVerdict $fenced
    Assert-TrEqual $parsed.Action 'defer' 'verdict-parsing' 'prose and a code fence are stripped'
    Assert-TrEqual (ConvertFrom-TriageVerdict 'not json at all') $null 'verdict-parsing' 'invalid JSON is rejected'
    Assert-TrEqual (ConvertFrom-TriageVerdict '{"action":"merge","reason":"r"}') $null 'verdict-parsing' 'an action outside the four is rejected'
    Assert-TrEqual (ConvertFrom-TriageVerdict '{"reason":"r"}') $null 'verdict-parsing' 'a missing action is rejected'
    $braceReason = ConvertFrom-TriageVerdict '{"action":"skip","reason":"the { brace } is inside the string","evidence":"e"}'
    Assert-TrEqual $braceReason.Action 'skip' 'verdict-parsing' 'braces inside a JSON string do not truncate the object'
    Assert-TrEqual $braceReason.Reason 'the { brace } is inside the string' 'verdict-parsing' 'the braced reason is carried'
    Write-Host 'PASS verdict-parsing'

    # --- triage-log-path ---------------------------------------------------
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    try {
        $script:QueuePath = Join-Path $script:RepoRoot ('target\selftest-triage-{0}\tasks.json' -f [guid]::NewGuid().ToString('N'))
        $script:LogPath = Join-Path $script:RepoRoot 'target\other-task-attempt1.log'
        $triagePath = Get-TriageLogPath 'task-x'
        Assert-TrTrue ($triagePath -like '*\logs\task-x-triage.log') 'triage-log-path' 'no attempt log falls back to a task-specific triage log'
        Assert-TrTrue ($triagePath -ne $script:LogPath) 'triage-log-path' 'another task''s attempt log is never used'
        Assert-TrEqual (Get-TriageLogPath '') '' 'triage-log-path' 'an empty task id has no log path'
    } finally {
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
    }
    Write-Host 'PASS triage-log-path'

    # --- auto-unblock-decision ---------------------------------------------
    $transient = [pscustomobject]@{ id = 'a'; status = 'blocked'; stage = 'fixture'; attempts = 3; last_error = 'could not read the check rollup (gh pr view exit 1)' }
    $decision = Get-TransientRecoveryDecision $transient
    Assert-TrTrue ($null -ne $decision) 'auto-unblock-decision' 'a transient block is recoverable'
    Assert-TrEqual $decision.Class 'gh-network' 'auto-unblock-decision' 'class'
    $transient | Add-Member -NotePropertyName progress -NotePropertyValue @(
        [pscustomobject]@{ event = 'auto-unblock'; detail = ('class={0} fingerprint={1}: retry' -f $decision.Class, $decision.Fingerprint) }
    )
    Assert-TrEqual (Get-TransientRecoveryDecision $transient) $null 'auto-unblock-decision' 'the same fingerprint is not retried twice'
    $permanent = [pscustomobject]@{ id = 'b'; status = 'blocked'; stage = 'fixture'; attempts = 3; last_error = 'reviewer found a spec defect' }
    Assert-TrEqual (Get-TransientRecoveryDecision $permanent) $null 'auto-unblock-decision' 'non-transient errors are left blocked'
    Write-Host 'PASS auto-unblock-decision'
}

$script:RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$script:ClaudePath = $ClaudePath

if ($SelfTestCheckWait) {
    try {
        Invoke-CheckWaitSelfTests
        Write-Host 'all check-wait self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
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
    }
}

if ($script:QueueNumberSet) { Assert-QueueNumber $QueueNumber }

if ($Plan) {
    $planTimer = [System.Diagnostics.Stopwatch]::StartNew()
    Ensure-QueueDirectory
    Ensure-LogDirectory
    $script:LogPath = Join-Path (Get-LogDirectory) ("plan-{0}.log" -f (Get-Date).ToString('yyyyMMdd-HHmmss'))
    $lock = Enter-QueueLock
    try {
        if (-not (Test-Path -LiteralPath $QueuePath)) {
            [pscustomobject]@{
                version = 1; updated_at = (Get-UtcNow); lease_minutes = 120
                task_timeout_minutes = 90; stage_timeout_minutes = 40
                check_wait_minutes = 15
                conflict_repair_attempts = 1
                max_attempts = 3; tasks = @()
            } | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $QueuePath -Encoding utf8
        }
    } finally {
        $lock.Dispose()
    }
    $brief = @"
Read .claude/agents/queue-planner.md and follow it exactly.
Produce exactly this file and no other: $QueuePath
Do not write under .claude/ or target/queue-planner/; the queue path above is the only output.
Write the tasks for the next unlanded work in docs/roadmap.md.
Assign lanes: every Phase 5 task carries queue: 1; every Phase 6 setup or Driver Manager task carries queue: 2. A task with no queue field means lane 1; always emit the field.
Every task must carry touches: a JSON array of repo-relative files or directory prefixes the slice will change (for example ["sdk/src/config.rs"]). An idle lane moves a task only when its touches are disjoint from every other unfinished task in its lane, so an inaccurate or missing list prevents rebalancing.
Do not implement, commit, push, or run builds.
"@
    Write-RunnerLog '==> planning'
    $timeout = if ($TaskTimeoutMinutes -gt 0) { $TaskTimeoutMinutes } else { 90 }
    $result = Invoke-Claude $brief $timeout
    Write-ProcessOutput $result
    Write-Tail $result.Stdout
    if ($result.TimedOut) { throw "planner timed out after $timeout minutes. Log: $script:LogPath" }
    if ($result.ExitCode -ne 0) { throw "planner failed (exit $($result.ExitCode)). Log: $script:LogPath" }
    $queue = $null
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
    } finally {
        $lock.Dispose()
    }
    $tasks = Get-Tasks $queue
    if ($tasks.Count -eq 0) {
        throw "planner produced no tasks; it may have written elsewhere. Queue: $QueuePath"
    }
    foreach ($task in $tasks) { [void](Get-TaskLane $task) }
    $bad = @($tasks | Where-Object { $_.branch -and (Get-TaskBranchError ([string]$_.branch)) })
    if ($bad) { Write-Warning "Planner emitted branches that are neither feat/ nor fix/: $($bad.id -join ', ')" }
    $untouched = @($tasks | Where-Object { @(Get-TaskTouches $_).Count -eq 0 })
    if ($untouched) { Write-Warning "Planner emitted tasks without touches (they will not be rebalanced): $($untouched.id -join ', ')" }
    Write-Stamped "planned $($tasks.Count) tasks (log: $script:LogPath)"
    $planTimer.Stop()
    Write-Host ("plan elapsed {0}" -f $planTimer.Elapsed.ToString('hh\:mm\:ss'))
    return
}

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
        $line = ('{0} - {1}/{2} - lane {3} - attempts {4} - pr {5} - {6}' -f $task.id, $task.status, $task.stage, $laneText, $task.attempts, $pr, $task.last_error).TrimEnd(' -')
        $color = switch ($task.status) {
            'claimed' { 'Green' }
            'blocked' { 'Red' }
            default {
                if ($task.status -ne 'done' -and $task.last_error) { 'Yellow' } else { $null }
            }
        }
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

if ($Unblock) {
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $Unblock
        if (-not $task) { throw "No task with id '$Unblock'." }
        $task.status = 'pending'
        $task.attempts = 0
        $task.claimed_at = $null
        $task.claimed_by_pid = $null
        $task.last_error = $null
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host "unblocked $Unblock"
    return
}

if ($Remove) {
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $Remove
        if (-not $task) { throw "No task with id '$Remove'." }
        if ($task.status -eq 'claimed') {
            throw "Task '$Remove' is claimed (attempt $($task.attempts)); wait for the runner to release it before removing."
        }
        $removedStatus = [string]$task.status
        $removedStage = [string]$task.stage
        $queue.tasks = @(Get-Tasks $queue | Where-Object { $_.id -ne $Remove })
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host ('removed {0} (was {1}/{2})' -f $Remove, $removedStatus, $removedStage)
    return
}

if ($CompleteTask) {
    Invoke-CompleteTaskCommand -TaskId $CompleteTask -ExplicitPr $Pr
    return
}

if ($SetLane) {
    if (-not $script:QueueNumberSet) {
        throw '-QueueNumber 1 or 2 is required with -SetLane.'
    }
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $SetLane
        if (-not $task) { throw "No task with id '$SetLane'." }
        $old = if ($task.PSObject.Properties['queue'] -and $null -ne $task.queue) { [string]$task.queue } else { '1 (absent)' }
        if ($task.PSObject.Properties['queue']) {
            $task.queue = $QueueNumber
        } else {
            $task | Add-Member -NotePropertyName queue -NotePropertyValue $QueueNumber -Force
        }
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host ("{0}: queue {1} -> {2}" -f $task.id, $old, $QueueNumber)
    return
}

if ($Checkpoint) {
    $now = Get-UtcNow
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $Checkpoint
        if (-not $task) { throw "No task with id '$Checkpoint'." }
        if ($Event) { Add-TaskProgressEvent $task $Event $Detail }
        if ($Stage) { $task.stage = $Stage }
        $task.claimed_at = $now
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host ("{0} - {1} - stage {2} - claimed_at {3}" -f $task.id, $task.status, $task.stage, $task.claimed_at)
    return
}

if ($AddTask) {
    $record = $null
    try {
        $record = Get-Content -LiteralPath $AddTask -Raw | ConvertFrom-Json
    } catch {
        throw "Could not read -AddTask JSON from '$AddTask': $($_.Exception.Message)"
    }
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $added = Add-QueueTaskRecord $queue $record
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host ("added {0} to lane {1} - {2}/{3} in {4}" -f `
            $added.id, (Get-TaskLane $added), $added.status, $added.stage, $QueuePath)
    return
}

if (-not $script:QueueNumberSet) {
    throw '-QueueNumber 1 or 2 is required to run a lane. Use -Plan, -Status, -Progress, -Unblock, -Remove, -CompleteTask, -Checkpoint, -AddTask, or -SetLane for the other modes.'
}

# A first Ctrl+C drains and a second aborts. The handler only sets flags and
# writes one message: it never kills the architect process, never exits, and
# never takes the queue lock, so a claimed task always finishes its delivery.
$stopPath = Get-LaneStopPath $QueuePath $QueueNumber
$cancelHandler = [ConsoleCancelEventHandler] {
    param($sender, $e)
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
    if ((Get-Tasks $queue).Count -eq 0) { throw 'Queue is empty. Run with -Plan or /queue init.' }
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
        # -StopAfterCurrent still has to claim its one task, so only an external
        # drain (sentinel or Ctrl+C) stops the loop before the claim attempt.
        $decision = Get-GracefulStopDecision -StopSignal $script:DrainRequested -StopAfterCurrent $false -TaskInFlight $false -InterruptCount $script:InterruptCount
        if ($decision -eq 'abort') { break }
        if ($decision -eq 'exit') {
            Write-Stamped ("lane {0} drained; exiting" -f $QueueNumber)
            break
        }

        if ($TriageOnBlock) {
            # Settle layer 2 first so only genuinely remaining blocks are triaged.
            $recoveryLock = Enter-QueueLock
            try {
                Invoke-TransientRecovery (Read-Queue)
            } finally {
                $recoveryLock.Dispose()
            }
            Invoke-TriageCycle
            if ($script:LanePaused) {
                Write-Stamped ('lane {0} paused by triage: {1}' -f $QueueNumber, $script:LanePauseReason)
                break
            }
        }

        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            foreach ($queued in (Get-Tasks $queue)) { [void](Get-TaskLane $queued) }
            Reset-StaleClaims $queue
            $queue = Read-Queue
            Block-Exhausted $queue
            Invoke-TransientRecovery $queue
            $queue = Read-Queue
            $task = Get-RunnableTask $queue $QueueNumber
            if (-not $task -and -not $StopAfterCurrent) {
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
                    if ($StopAfterCurrent) { break }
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

        if (-not $task) {
            $queue = Read-Queue
            $tasks = @(Get-Tasks $queue | Where-Object { (Get-TaskLane $_) -eq $QueueNumber })
            $pending = @($tasks | Where-Object { $_.status -eq 'pending' }).Count
            $blocked = @($tasks | Where-Object { $_.status -eq 'blocked' }).Count
            $done = @($tasks | Where-Object { $_.status -eq 'done' }).Count
            $running = @($tasks | Where-Object { $_.status -eq 'claimed' }).Count
            $idleMessage = "lane $QueueNumber idle: $done done, $blocked blocked, $pending pending, $running running (check depends_on or attempts)"
            $idleDecision = Get-GracefulStopDecision -StopSignal $script:DrainRequested -StopAfterCurrent ([bool]$StopAfterCurrent) -TaskInFlight $false -InterruptCount $script:InterruptCount
            if ($Once -or ($MaxTasks -gt 0 -and $ran -ge $MaxTasks) -or $idleDecision -eq 'exit' -or $idleDecision -eq 'abort') {
                Write-Stamped $idleMessage
                break
            }
            $watchMessage = if ($running -eq 0) {
                "$idleMessage; checking every $IdlePollSeconds seconds"
            } else {
                $idleMessage
            }
            $idleSignature = "$done/$blocked/$pending/$running"
            if ($idleSignature -ne $lastIdleSignature) {
                Write-Stamped $watchMessage
            }
            $lastIdleSignature = $idleSignature
            Start-Sleep -Seconds $IdlePollSeconds
            continue
        }
        $lastIdleSignature = $null
        $script:CurrentTaskId = [string]$task.id

        Start-TaskLog $task.id ([int]$task.attempts)

        $deliveryStage = ([string]$task.stage) -in @('reviewed', 'pr_open')
        if ($deliveryStage) {
            Write-RunnerLog ('==> {0} delivering at stage {1}' -f $task.id, $task.stage)
            $delivery = Invoke-Delivery $task.id
            if ($delivery.Ok) {
                Write-RunnerLog ('<== {0} done: {1} (log: {2})' -f $task.id, $delivery.Message, $script:LogPath)
            } else {
                Write-RunnerLog ('<== {0} delivery failed: {1} (log: {2})' -f $task.id, $delivery.Message, $script:LogPath)
            }
            Write-CompletionSummary $task.id $attemptStarted
            $ran++
            $script:CurrentTaskId = ''
            if ($Once -or ($MaxTasks -gt 0 -and $ran -ge $MaxTasks)) { break }
            if ($script:DrainRequested -or $StopAfterCurrent) { break }
            continue
        }

        Write-RunnerLog ('==> {0} attempt {1} at stage {2}' -f $task.id, $task.attempts, $task.stage)
        $brief = @"
You are the task architect for queued task '$($task.id)' on queue lane $QueueNumber.
Read .claude/agents/task-architect.md and follow it, except where this brief overrides it.
Read and checkpoint the task record at: $QueuePath
Checkpoint with: .\scripts\queue-runner.ps1 -Checkpoint '$($task.id)' -QueuePath '$QueuePath' -Event <slug> -Detail '<one-line text>' [-Stage <stage>]
Run that from $script:RepoRoot. It takes the shared queue lock and updates only this task. Do not hand-edit tasks.json.
Create or resume the feature branch without checking out local main: git fetch origin, then git checkout -b '$($task.branch)' origin/main (or git checkout '$($task.branch)' if it already exists). Never run git checkout main or git pull in this worktree.
Publish progress after every stage transition and subagent spawn through -Checkpoint; it also refreshes claimed_at in the same locked write.
Do not write under .claude/; the harness guards it.
Stop at stage 'reviewed'; the runner delivers (push, PR, checks, merge).
Spawn only odbc-tester, odbc-coder, and odbc-reviewer; do not spawn any other agents.
"@
        $result = Invoke-Claude $brief $timeout $task.id $stageTimeout
        Write-ProcessOutput $result
        $ran++

        $after = Find-Task (Read-Queue) $task.id
        if ($after -and $after.status -eq 'done') {
            Write-RunnerLog ('<== {0} done; pr {1} (log: {2})' -f $task.id, $after.pr, $script:LogPath)
        } elseif ($after -and $after.status -eq 'blocked') {
            Write-RunnerLog ('<== {0} blocked: {1} (log: {2})' -f $task.id, $after.last_error, $script:LogPath)
            Write-Tail $result.Stdout
        } elseif ($after -and (([string]$after.stage) -in @('reviewed', 'pr_open')) -and $after.status -ne 'done') {
            Write-RunnerLog ('==> {0} delivering at stage {1}' -f $task.id, $after.stage)
            $delivery = Invoke-Delivery $task.id
            if ($delivery.Ok) {
                Write-RunnerLog ('<== {0} done: {1} (log: {2})' -f $task.id, $delivery.Message, $script:LogPath)
            } else {
                Write-RunnerLog ('<== {0} delivery failed: {1} (log: {2})' -f $task.id, $delivery.Message, $script:LogPath)
            }
        } elseif ($result.TimedOut) {
            Set-TaskFailure $task $result.Reason
            Write-RunnerLog ('<== {0} {1} (log: {2})' -f $task.id, $result.Reason, $script:LogPath)
            Write-Tail $result.Stdout
        } elseif ($result.ExitCode -ne 0) {
            $firstError = ($result.Stderr -split "`r?`n" | Where-Object { $_ } | Select-Object -First 1)
            Set-TaskFailure $task "claude exit $($result.ExitCode): $firstError"
            Write-RunnerLog ('<== {0} failed: {1} (log: {2})' -f $task.id, $firstError, $script:LogPath)
            Write-Tail $result.Stdout
        } else {
            $stage = if ($after) { $after.stage } else { 'unknown' }
            Set-TaskFailure $task "clean exit without reaching reviewed/done (stage $stage)"
            Write-RunnerLog ('<== {0} stopped at {1} (log: {2})' -f $task.id, $stage, $script:LogPath)
            Write-Tail $result.Stdout
        }
        # One summary per attempt, after the final outcome (including delivery
        # when the architect reached reviewed/pr_open).
        Write-CompletionSummary $task.id $attemptStarted
        $script:CurrentTaskId = ''

        if ($Once -or ($MaxTasks -gt 0 -and $ran -ge $MaxTasks)) { break }
        if ($script:DrainRequested -or $StopAfterCurrent) { break }
    }

    $runTimer.Stop()
    Write-Host ("total elapsed {0} ({1} tasks processed)" -f $runTimer.Elapsed.ToString('hh\:mm\:ss'), $ran)
} finally {
    [Console]::remove_CancelKeyPress($cancelHandler)
}
