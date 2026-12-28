<#
.SYNOPSIS
Run the on-demand backlog audit with a cumulative-ledger guard.

.DESCRIPTION
Runs the deterministic backlog scan, then one `claude -p` process that invokes
the backlog-audit skill (backlog-cartographer, backlog-evaluator, and the
architect reconciliation). The audit compares the tracking item store,
generated views, roadmap, and queue against the current code, design, and git
history, and writes a verdict (Priority, Effort, rationale, evidence, and
action) onto every non-terminal item in `docs/tracking/items/`.

The wrapper snapshots the write surface before the run and restores it on a
timeout, a nonzero exit, a lost prior id, or a broken invariant. The write
surface is `docs/tracking/items/*/*.md`, `docs/tracking/items.csv`,
`docs/deferred/open.md`, `docs/deferred/archive/*.md`, `docs/deferred.md`, and
`docs/roadmap.md`. The
wrapper commits only those paths on the audit branch and never pushes.

When the requested checkout is the primary checkout or is on `main`, the audit
runs in the dedicated worktree `.worktrees/backlog-audit-run` on branch
`feat/backlog-audit-run` (created from `origin/main` when missing). A linked
worktree on a feature branch runs in place. The local queue is always the
primary checkout's `.local/queue/tasks.json` unless `-QueuePath` names another.

.PARAMETER Root
The checkout to audit. Default: the checkout containing this script.

.PARAMETER QueuePath
The local queue file. Default: the primary checkout's
`.local/queue/tasks.json`.

.PARAMETER Base
The base ref for roadmap drift and the new audit branch. Default:
`origin/main`.

.PARAMETER TimeoutMinutes
The `claude -p` timeout. Default: 180.

.PARAMETER LogPath
The progress log. Default: `<queue dir>/backlog-groom.log`.

.PARAMETER NoIssues
Skip the `gh issue list` lookup in the scan (offline).

.PARAMETER InPlace
Run in `-Root` even when it is the primary checkout or on `main`. Refused
unless the checkout is on a non-main branch and clean.

.PARAMETER NoCommit
Leave the audit changes uncommitted for review.

.NOTES
`-WhatIf` prints the brief the wrapper would send to `claude -p` and exits. No
audit runs, and no document, log, snapshot, or queue changes.

.EXAMPLE
.\scripts\backlog-audit.ps1
.\scripts\backlog-audit.ps1 -WhatIf
.\scripts\backlog-audit.ps1 -TimeoutMinutes 180
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$Root = '',
    [string]$QueuePath = '',
    [string]$Base = 'origin/main',
    [int]$TimeoutMinutes = 180,
    [string]$ClaudePath = '',
    [string]$LogPath = '',
    [switch]$NoIssues,
    [switch]$InPlace,
    [switch]$NoCommit
)

#requires -Version 7

$ErrorActionPreference = 'Stop'
$auditClaudePath = $ClaudePath
$auditTimeoutMinutes = $TimeoutMinutes
$auditBase = $Base
$auditNoIssues = [bool]$NoIssues
$auditInPlace = [bool]$InPlace
$auditNoCommit = [bool]$NoCommit
$auditRootArg = $Root
$auditQueueArg = $QueuePath
$auditLogArg = $LogPath

# The runner's entrypoint does not run when the file is dot-sourced. Its
# functions are the shared process/logging helpers.
. (Join-Path $PSScriptRoot 'queue-runner.ps1')

$script:ClaudePath = $auditClaudePath
$scriptCheckout = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path

function Get-PrimaryRoot([string]$Start) {
    if (Test-Path -LiteralPath (Join-Path $Start '.local\queue')) { return $Start }
    try {
        $common = & git -C $Start rev-parse --git-common-dir 2>$null
        if ($LASTEXITCODE -eq 0 -and $common) {
            $commonPath = [string]$common
            if (-not [System.IO.Path]::IsPathRooted($commonPath)) {
                $commonPath = Join-Path $Start $commonPath
            }
            $candidate = Split-Path -Parent ([System.IO.Path]::GetFullPath($commonPath))
            if ((Test-Path -LiteralPath (Join-Path $candidate '.local\queue')) -or
                (Test-Path -LiteralPath (Join-Path $candidate 'docs\deferred\open.md'))) {
                return $candidate
            }
        }
    } catch { }
    return $Start
}

function Get-CurrentBranch([string]$Repo) {
    $branch = & git -C $Repo rev-parse --abbrev-ref HEAD 2>$null
    if ($LASTEXITCODE -ne 0) { return '' }
    return ([string]($branch | Select-Object -First 1)).Trim()
}

function Test-LinkedWorktree([string]$Repo) {
    try {
        $gitDir = & git -C $Repo rev-parse --git-dir 2>$null
        $commonDir = & git -C $Repo rev-parse --git-common-dir 2>$null
        if ($LASTEXITCODE -ne 0 -or -not $gitDir -or -not $commonDir) { return $false }
        $gitText = ([string]($gitDir | Select-Object -First 1)).Trim()
        $commonText = ([string]($commonDir | Select-Object -First 1)).Trim()
        $gitPath = if ([System.IO.Path]::IsPathRooted($gitText)) {
            [System.IO.Path]::GetFullPath($gitText)
        } else {
            [System.IO.Path]::GetFullPath((Join-Path $Repo $gitText))
        }
        $commonPath = if ([System.IO.Path]::IsPathRooted($commonText)) {
            [System.IO.Path]::GetFullPath($commonText)
        } else {
            [System.IO.Path]::GetFullPath((Join-Path $Repo $commonText))
        }
        return ($gitPath -ne $commonPath)
    } catch {
        return $false
    }
}

function Test-CleanTree([string]$Repo) {
    $status = @(& git -C $Repo status --porcelain 2>$null)
    return ($status.Count -eq 0)
}

function Resolve-BaseRef([string]$Repo, [string]$Requested) {
    foreach ($candidate in @($Requested, 'origin/main', 'main')) {
        if (-not $candidate) { continue }
        & git -C $Repo rev-parse --verify --quiet $candidate 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { return $candidate }
    }
    return $Requested
}

$primaryRoot = Get-PrimaryRoot $scriptCheckout
$requestedRoot = if ($auditRootArg) { (Resolve-Path -LiteralPath $auditRootArg).Path } else { $scriptCheckout }
$resolvedBase = Resolve-BaseRef $requestedRoot $auditBase

$auditRoot = $requestedRoot
$branch = Get-CurrentBranch $requestedRoot
$isPrimary = -not (Test-LinkedWorktree $requestedRoot)
$needsWorktree = $isPrimary -or $branch -eq 'main' -or -not $branch
if ($auditInPlace) {
    if ($branch -eq 'main' -or -not $branch) {
        throw "refusing to run the backlog audit on '$branch' in place; use a feature branch"
    }
    if (-not $WhatIfPreference -and -not (Test-CleanTree $requestedRoot)) {
        throw 'the working tree is dirty; commit or stash first'
    }
} elseif ($needsWorktree) {
    $worktreePath = Join-Path $primaryRoot '.worktrees\backlog-audit-run'
    $worktreeBranch = 'feat/backlog-audit-run'
    if ($WhatIfPreference) {
        $auditRoot = $worktreePath
        $branch = $worktreeBranch
    } else {
        if (Test-Path -LiteralPath $worktreePath) {
            $existingBranch = Get-CurrentBranch $worktreePath
            if ($existingBranch -ne $worktreeBranch) {
                throw "worktree '$worktreePath' is on '$existingBranch', expected '$worktreeBranch'"
            }
            if (-not (Test-CleanTree $worktreePath)) {
                throw "the audit worktree '$worktreePath' is dirty; commit or clean it first"
            }
        } else {
            & git -C $primaryRoot rev-parse --verify --quiet $worktreeBranch 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) {
                & git -C $primaryRoot worktree add $worktreePath $worktreeBranch
            } else {
                & git -C $primaryRoot worktree add -b $worktreeBranch $worktreePath $resolvedBase
            }
            if ($LASTEXITCODE -ne 0) { throw "could not create the audit worktree '$worktreePath'" }
        }
        $auditRoot = (Resolve-Path -LiteralPath $worktreePath).Path
        $branch = $worktreeBranch
        $settingsSource = Join-Path $primaryRoot '.claude\settings.local.json'
        $settingsTarget = Join-Path $auditRoot '.claude\settings.local.json'
        if ((Test-Path -LiteralPath $settingsSource) -and -not (Test-Path -LiteralPath $settingsTarget)) {
            Copy-Item -LiteralPath $settingsSource -Destination $settingsTarget
        }
    }
} else {
    if (-not $WhatIfPreference -and -not (Test-CleanTree $requestedRoot)) {
        throw 'the working tree is dirty; commit or stash first'
    }
}

$queuePath = if ($auditQueueArg) {
    [System.IO.Path]::GetFullPath($auditQueueArg)
} else {
    Join-Path $primaryRoot '.local\queue\tasks.json'
}
$queueDir = Split-Path -Parent $queuePath
$logPath = if ($auditLogArg) {
    [System.IO.Path]::GetFullPath($auditLogArg)
} else {
    Join-Path $queueDir 'backlog-groom.log'
}
$script:LogPath = $logPath
$script:RepoRoot = $auditRoot

$deliverableRel = 'docs/tracking/items.csv'
$deliverablePath = Join-Path $auditRoot $deliverableRel
$scanReportPath = Join-Path $queueDir 'backlog-scan.json'
$baseCommit = (& git -C $auditRoot rev-parse --short $resolvedBase 2>$null | Select-Object -First 1)
if (-not $baseCommit) { $baseCommit = $resolvedBase }
$baseCommit = ([string]$baseCommit).Trim()

$queueLine = @"
Queue: add accepted code findings with scripts/queue-control.ps1 -AddTask -QueuePath '$queuePath' under .local/audit-queue/. Never modify or remove existing tasks. Never queue a disputed finding. If the process is denied that command, print the JSON and command instead of failing.
"@

$brief = @"
Use the backlog-audit skill and follow it exactly.
Base: $baseCommit ($resolvedBase). Store: docs/tracking/items/<YYYY-MM>/ (generated views: $deliverableRel, docs/deferred/open.md, docs/deferred/archive/*.md). Scan report: $scanReportPath. Queue: $queuePath.
The store is cumulative. Before editing, read the committed items, re-verify every prior verdict, and carry forward every prior DEF and G id with its state. Never delete, renumber, or reuse an id. Add this run's new grooming findings with the next unused G ids. If an existing item cannot be parsed, stop and report; do not overwrite it. After editing items, run .\scripts\update-tracking.ps1 to regenerate the views.
Write surface: only docs/tracking/items/*/*.md, docs/tracking/items.csv, docs/deferred/open.md, docs/deferred/archive/*.md, docs/deferred.md, and docs/roadmap.md. Do not edit code, tests, specs, baselines, scripts, .claude/, or .github/.
$queueLine
Do not commit or push; this wrapper runs the guard and commits the allowlisted paths when it passes. It snapshots the write surface and runs scripts/check-tracking.ps1 -RequireAllOpen after you finish; a lost prior id or a broken invariant restores the snapshot and fails the run.
"@

if ($WhatIfPreference) {
    Write-Host $brief
    exit 0
}

New-Item -ItemType Directory -Force -Path $queueDir | Out-Null
$historyDir = Join-Path $primaryRoot ('.local\audit\history\backlog-' + (Get-Date).ToString('yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Force -Path $historyDir | Out-Null
$snapshotDeferred = Join-Path $historyDir 'deferred'
$snapshotTracking = Join-Path $historyDir 'tracking'
$snapshotIndex = Join-Path $historyDir 'deferred.md'
$snapshotRoadmap = Join-Path $historyDir 'roadmap.md'
$hadDeferred = Test-Path -LiteralPath (Join-Path $auditRoot 'docs\deferred')
if ($hadDeferred) {
    Copy-Item -LiteralPath (Join-Path $auditRoot 'docs\deferred') -Destination $snapshotDeferred -Recurse
}
$hadTracking = Test-Path -LiteralPath (Join-Path $auditRoot 'docs\tracking')
if ($hadTracking) {
    Copy-Item -LiteralPath (Join-Path $auditRoot 'docs\tracking') -Destination $snapshotTracking -Recurse
}
$hadIndex = Test-Path -LiteralPath (Join-Path $auditRoot 'docs\deferred.md')
if ($hadIndex) {
    Copy-Item -LiteralPath (Join-Path $auditRoot 'docs\deferred.md') -Destination $snapshotIndex
}
$hadRoadmap = Test-Path -LiteralPath (Join-Path $auditRoot 'docs\roadmap.md')
if ($hadRoadmap) {
    Copy-Item -LiteralPath (Join-Path $auditRoot 'docs\roadmap.md') -Destination $snapshotRoadmap
}

function Restore-WriteSurface {
    $deferredTarget = Join-Path $auditRoot 'docs\deferred'
    if (Test-Path -LiteralPath $deferredTarget) {
        Remove-Item -LiteralPath $deferredTarget -Recurse -Force
    }
    if ($hadDeferred) {
        Copy-Item -LiteralPath $snapshotDeferred -Destination $deferredTarget -Recurse
    }
    $trackingTarget = Join-Path $auditRoot 'docs\tracking'
    if (Test-Path -LiteralPath $trackingTarget) {
        Remove-Item -LiteralPath $trackingTarget -Recurse -Force
    }
    if ($hadTracking) {
        Copy-Item -LiteralPath $snapshotTracking -Destination $trackingTarget -Recurse
    }
    $indexTarget = Join-Path $auditRoot 'docs\deferred.md'
    if ($hadIndex) {
        Copy-Item -LiteralPath $snapshotIndex -Destination $indexTarget -Force
    } elseif (Test-Path -LiteralPath $indexTarget) {
        Remove-Item -LiteralPath $indexTarget -Force
    }
    $roadmapTarget = Join-Path $auditRoot 'docs\roadmap.md'
    if ($hadRoadmap) {
        Copy-Item -LiteralPath $snapshotRoadmap -Destination $roadmapTarget -Force
    } elseif (Test-Path -LiteralPath $roadmapTarget) {
        Remove-Item -LiteralPath $roadmapTarget -Force
    }
    Write-RunnerLog ("restored the write surface from {0}" -f $historyDir) 'backlog-audit' 'restore'
}

Write-RunnerLog ("==> backlog audit started (branch: {0}; root: {1}; base: {2})" -f $branch, $auditRoot, $baseCommit) 'backlog-audit' 'start'
$timer = [System.Diagnostics.Stopwatch]::StartNew()

# 1. Deterministic scan (read-only except the local report).
$scanScript = Join-Path $auditRoot 'tools\backlog-dashboard\backlog_scan.py'
$python = (Get-Command python -ErrorAction SilentlyContinue).Source
if (-not $python) { $python = (Get-Command py -ErrorAction SilentlyContinue).Source }
if (-not $python) {
    Restore-WriteSurface
    throw 'python was not found on PATH; the backlog scan needs it'
}
$scanArgs = @($scanScript, '--root', $auditRoot, '--queue', $queuePath, '--out', $scanReportPath, '--base', $resolvedBase)
if ($auditNoIssues) { $scanArgs += '--no-issues' }
Write-RunnerLog ("running backlog scan: {0} {1}" -f $python, ($scanArgs -join ' ')) 'backlog-audit' 'scan'
$scanOutput = & $python @scanArgs 2>&1
$scanExit = $LASTEXITCODE
foreach ($line in @($scanOutput)) { Write-RunnerLog ([string]$line) 'backlog-audit' 'scan' }
if ($scanExit -ne 0) {
    Restore-WriteSurface
    throw ("backlog scan failed (exit {0}). Log: {1}" -f $scanExit, $logPath)
}

# 2. The audit itself.
$result = Invoke-Claude $brief $auditTimeoutMinutes
Write-ProcessOutput $result
Write-Tail $result.Stdout
$timer.Stop()

if ($result.TimedOut) {
    Restore-WriteSurface
    throw ("backlog audit timed out after {0} minutes. Log: {1}" -f $auditTimeoutMinutes, $logPath)
}
if ($result.ExitCode -ne 0) {
    Restore-WriteSurface
    throw ("backlog audit failed (exit {0}). Log: {1}" -f $result.ExitCode, $logPath)
}
if (-not (Test-Path -LiteralPath $deliverablePath)) {
    Restore-WriteSurface
    throw ("backlog audit finished without writing {0}. Log: {1}" -f $deliverableRel, $logPath)
}

# 3. Guard: prior ids preserved, verdicts valid, every open item covered.
$guardArgs = @{
    Root           = $auditRoot
    QueuePath      = $queuePath
    RequireAllOpen = $true
    BaselineRef    = 'HEAD'
}
& (Join-Path $PSScriptRoot 'check-tracking.ps1') @guardArgs
if ($LASTEXITCODE -ne 0) {
    Restore-WriteSurface
    throw ("backlog audit broke a tracking invariant; the write surface was restored. Log: {0}" -f $logPath)
}

# 4. Write-surface allowlist: only the item store, generated views, index, and
# roadmap may change.
$allowed = @(
    'docs/tracking/items.csv',
    'docs/deferred/open.md',
    'docs/deferred.md',
    'docs/roadmap.md'
)
$postStatus = @(& git -C $auditRoot status --porcelain -uall)
$changedPaths = @()
foreach ($line in $postStatus) {
    $path = $line.Substring(3).Trim('"').Replace('\', '/')
    if (-not $path) { continue }
    $changedPaths += $path
    $isAllowed = ($allowed -contains $path) -or
        ($path -match '^docs/tracking/items/[^/]+/[^/]+\.md$') -or
        ($path -match '^docs/deferred/archive/[^/]+\.md$')
    if (-not $isAllowed) {
        Restore-WriteSurface
        throw ("backlog audit changed unexpected path(s): {0}. Nothing was committed. Log: {1}" -f $path, $logPath)
    }
}

if ($changedPaths.Count -gt 0 -and -not $auditNoCommit) {
    & git -C $auditRoot add -- @changedPaths
    if ($LASTEXITCODE -ne 0) { throw 'git add failed after the backlog audit' }
    $message = 'backlog audit {0}: update tracking items and views' -f (Get-Date -Format 'yyyy-MM-dd')
    & git -C $auditRoot commit -m $message
    if ($LASTEXITCODE -ne 0) { throw 'git commit failed after the backlog audit' }
    $commit = (& git -C $auditRoot rev-parse --short HEAD 2>$null | Select-Object -First 1)
    Write-RunnerLog ("committed {0} changed path(s) on {1}: {2} ({3})" -f $changedPaths.Count, $branch, $message, $commit) 'backlog-audit' 'commit'
} elseif ($changedPaths.Count -gt 0) {
    Write-RunnerLog ("left {0} changed path(s) uncommitted (-NoCommit)" -f $changedPaths.Count) 'backlog-audit' 'commit'
} else {
    Write-RunnerLog 'the backlog audit produced no working-tree changes' 'backlog-audit' 'commit'
}

Write-RunnerLog ("==> backlog audit finished in {0} (branch: {1})" -f $timer.Elapsed.ToString('hh\:mm\:ss'), $branch) 'backlog-audit' 'done'
