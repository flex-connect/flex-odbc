<#
.SYNOPSIS
Plan the flex-odbc task queue with a fresh queue-planner agent.

.DESCRIPTION
Starts one `claude -p` process that reads `.claude/agents/queue-planner.md` and
writes the queue file, then validates the result: every task must have a valid
lane, a `feat/` or `fix/` branch when it has one, and `touches` for
rebalancing. It creates the queue file with the default settings when none
exists.

The planner writes the live queue directly, so run this only while no lane
runner is active. The runner and the architect's `-Checkpoint` calls take the
same queue lock, but the planner does not hold it for the whole run.

.EXAMPLE
.\scripts\queue-planner.ps1
.\scripts\queue-planner.ps1 -QueuePath '.\target\queue\tasks.json'
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\queue\tasks.json'),
    [string]$ClaudePath = ''
)

#requires -Version 7

$ErrorActionPreference = 'Stop'
$plannerQueuePath = $QueuePath
$plannerClaudePath = $ClaudePath

# Load the queue and IPC helpers from the runner. Its main entrypoint does not
# run when the file is dot-sourced.
. (Join-Path $PSScriptRoot 'queue-runner.ps1')

$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($plannerQueuePath)
$script:RepoRoot = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
$script:ClaudePath = $plannerClaudePath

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
Assign lanes by dependency and file overlap, not by phase. The two lanes run concurrently, so two unfinished tasks that may be in flight together must have disjoint touches; overlapping tasks belong on the same lane, where they run in order. Use the phase split only as a tie-breaker when the file sets do not decide: implementation on lane 1, docs/specs on lane 2. A task with no queue field means lane 1; always emit the field.
When merging with an existing queue, never change queue for a task whose status is not pending: keep its recorded lane so an in-flight claim is not reassigned.
Every task must carry accurate touches: a JSON array of repo-relative files or directory prefixes the slice will change (for example ["sdk/src/config.rs"]). The runner moves a pending task to the other lane only when its touches are disjoint from every other unfinished task in both lanes; a missing or inaccurate list prevents rebalancing and can put two lanes on the same file.
Do not implement, commit, push, or run builds.
"@
Write-RunnerLog '==> planning'
$timeout = 90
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
