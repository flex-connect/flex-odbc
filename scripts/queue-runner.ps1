#requires -Version 7
<#
.SYNOPSIS
Durable, out-of-process driver for the flex-odbc task queue.

Each task runs in a fresh `claude -p` process, so the model starts with an
empty context window. That process holds the architect role for one task and
spawns only odbc-tester, odbc-coder, and odbc-reviewer: one subagent level,
never grand-subagents. A task that hangs or times out is killed, recorded, and
retried from its last checkpoint. The queue file is the only state.

.EXAMPLE
.\scripts\queue-runner.ps1 -Plan
.\scripts\queue-runner.ps1
.\scripts\queue-runner.ps1 -Once
.\scripts\queue-runner.ps1 -Status
.\scripts\queue-runner.ps1 -Unblock 5-sqlgetcursornamew
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) '.claude\queue\tasks.json'),
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$ClaudePath = '',
    [int]$TaskTimeoutMinutes = 50,
    [int]$MaxTasks = 0,
    [switch]$Plan,
    [switch]$Once,
    [switch]$Status,
    [string]$Unblock
)

$ErrorActionPreference = 'Stop'

function Get-UtcNow { [DateTime]::UtcNow.ToString('o') }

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

function Save-Queue($queue) {
    $queue.updated_at = Get-UtcNow
    $queue | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $QueuePath -Encoding utf8
}

function Get-Tasks($queue) { @($queue.tasks) }

function Find-Task($queue, [string]$Id) {
    Get-Tasks $queue | Where-Object { $_.id -eq $Id } | Select-Object -First 1
}

function Get-MaxAttempts($queue) {
    if ($queue.PSObject.Properties['max_attempts'] -and $queue.max_attempts) { [int]$queue.max_attempts } else { 3 }
}

function Get-ClaudePath {
    $cmd = Get-Command claude -ErrorAction SilentlyContinue
    if (-not $cmd) { throw 'claude was not found on PATH.' }
    $cmd.Source
}

function Invoke-Claude([string]$Brief, [int]$TimeoutMinutes) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $script:ClaudePath
    foreach ($arg in @('-p', $Brief, '--permission-mode', 'acceptEdits')) {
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
    $finished = $proc.WaitForExit($TimeoutMinutes * 60 * 1000)
    if (-not $finished) { try { $proc.Kill($true) } catch { } }
    $proc.WaitForExit()

    [pscustomobject]@{
        TimedOut = -not $finished
        ExitCode = $proc.ExitCode
        Stdout   = $stdout.GetAwaiter().GetResult()
        Stderr   = $stderr.GetAwaiter().GetResult()
    }
}

function Reset-StaleClaims($queue) {
    $lease = if ($queue.PSObject.Properties['lease_minutes'] -and $queue.lease_minutes) { [int]$queue.lease_minutes } else { 60 }
    $now = [DateTime]::UtcNow
    $changed = $false
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -ne 'claimed' -or -not $task.claimed_at) { continue }
        $claimed = [DateTime]::Parse([string]$task.claimed_at, $null, [System.Globalization.DateTimeStyles]::RoundtripKind)
        if (($now - $claimed.ToUniversalTime()).TotalMinutes -ge $lease) {
            $task.status = 'pending'
            $task.claimed_at = $null
            $task.last_error = 'reclaimed after lease'
            $changed = $true
        }
    }
    if ($changed) { Save-Queue $queue }
}

function Get-RunnableTask($queue) {
    $done = @{}
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -eq 'done') { $done[[string]$task.id] = $true }
    }
    $maxAttempts = Get-MaxAttempts $queue
    foreach ($task in (Get-Tasks $queue)) {
        if ($task.status -ne 'pending') { continue }
        if ([int]$task.attempts -ge $maxAttempts) { continue }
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
    $queue = Read-Queue
    $current = Find-Task $queue $task.id
    if (-not $current -or $current.status -eq 'done' -or $current.status -eq 'blocked') { return }
    $current.claimed_at = $null
    $current.last_error = $Message
    if ([int]$current.attempts -ge (Get-MaxAttempts $queue)) {
        $current.status = 'blocked'
    } else {
        $current.status = 'pending'
    }
    Save-Queue $queue
}

function Write-Tail($text, [int]$Lines = 8) {
    if (-not $text) { return }
    ($text -split "`r?`n" | Where-Object { $_ } | Select-Object -Last $Lines) | ForEach-Object { Write-Host "    $_" }
}

$script:RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$script:ClaudePath = if ($ClaudePath) { $ClaudePath } else { Get-ClaudePath }

if ($Plan) {
    if (-not (Test-Path -LiteralPath $QueuePath)) {
        [pscustomobject]@{
            version = 1; updated_at = (Get-UtcNow); lease_minutes = 60
            task_timeout_minutes = 50; max_attempts = 3; tasks = @()
        } | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $QueuePath -Encoding utf8
    }
    $brief = @'
Read .claude/agents/queue-planner.md and follow it exactly.
Produce .claude/queue/tasks.json for the next unlanded work in docs/roadmap.md.
Do not implement, commit, push, or run builds.
'@
    Write-Host '==> planning'
    $result = Invoke-Claude $brief $TaskTimeoutMinutes
    Write-Tail $result.Stdout
    if ($result.TimedOut) { throw "planner timed out after $TaskTimeoutMinutes minutes." }
    if ($result.ExitCode -ne 0) { throw "planner failed (exit $($result.ExitCode))." }
    return
}

if ($Status) {
    $queue = Read-Queue
    $tasks = Get-Tasks $queue
    if ($tasks.Count -eq 0) { Write-Host '(queue is empty)'; return }
    foreach ($task in $tasks) {
        $pr = if ($task.pr) { $task.pr } else { 'none' }
        $line = ('{0} - {1}/{2} - attempts {3} - pr {4} - {5}' -f $task.id, $task.status, $task.stage, $task.attempts, $pr, $task.last_error).TrimEnd(' -')
        Write-Host $line
    }
    return
}

if ($Unblock) {
    $queue = Read-Queue
    $task = Find-Task $queue $Unblock
    if (-not $task) { throw "No task with id '$Unblock'." }
    $task.status = 'pending'
    $task.attempts = 0
    $task.claimed_at = $null
    $task.last_error = $null
    Save-Queue $queue
    Write-Host "unblocked $Unblock"
    return
}

$queue = Read-Queue
if ((Get-Tasks $queue).Count -eq 0) { throw 'Queue is empty. Run with -Plan or /queue init.' }

$ran = 0
while ($true) {
    Reset-StaleClaims (Read-Queue)
    $queue = Read-Queue
    $task = Get-RunnableTask $queue
    if (-not $task) {
        $tasks = Get-Tasks $queue
        $pending = @($tasks | Where-Object { $_.status -eq 'pending' }).Count
        $blocked = @($tasks | Where-Object { $_.status -eq 'blocked' }).Count
        $done = @($tasks | Where-Object { $_.status -eq 'done' }).Count
        Write-Host "queue idle: $done done, $blocked blocked, $pending pending (check depends_on or attempts)"
        break
    }

    $task.status = 'claimed'
    $task.claimed_at = Get-UtcNow
    $task.attempts = [int]$task.attempts + 1
    $task.last_error = $null
    Save-Queue $queue

    Write-Host ('==> {0} attempt {1} at stage {2}' -f $task.id, $task.attempts, $task.stage)
    $brief = @"
You are the task architect for queued task '$($task.id)'.
Read .claude/agents/task-architect.md and follow it exactly.
Read the task record from .claude/queue/tasks.json and resume at its recorded stage.
Do not redo completed stages. Do not touch another task's record.
Spawn only odbc-tester, odbc-coder, and odbc-reviewer; do not spawn any other agents.
"@
    $result = Invoke-Claude $brief $TaskTimeoutMinutes
    $ran++

    $after = Find-Task (Read-Queue) $task.id
    if ($after -and $after.status -eq 'done') {
        Write-Host ('<== {0} done; pr {1}' -f $task.id, $after.pr)
    } elseif ($after -and $after.status -eq 'blocked') {
        Write-Host ('<== {0} blocked: {1}' -f $task.id, $after.last_error)
        Write-Tail $result.Stdout
    } elseif ($result.TimedOut) {
        Set-TaskFailure $task "timed out after $TaskTimeoutMinutes minutes"
        Write-Host ('<== {0} timed out' -f $task.id)
        Write-Tail $result.Stdout
    } elseif ($result.ExitCode -ne 0) {
        $firstError = ($result.Stderr -split "`r?`n" | Where-Object { $_ } | Select-Object -First 1)
        Set-TaskFailure $task "claude exit $($result.ExitCode): $firstError"
        Write-Host ('<== {0} failed: {1}' -f $task.id, $firstError)
        Write-Tail $result.Stdout
    } else {
        $stage = if ($after) { $after.stage } else { 'unknown' }
        Set-TaskFailure $task "clean exit without reaching done (stage $stage)"
        Write-Host ('<== {0} stopped at {1}' -f $task.id, $stage)
        Write-Tail $result.Stdout
    }

    if ($Once -or ($MaxTasks -gt 0 -and $ran -ge $MaxTasks)) { break }
}
