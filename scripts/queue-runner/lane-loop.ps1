
function Get-LaneStopPath([string]$Path, [int]$Lane) {
    # The sentinel lives beside the queue file and names one lane, so a drain
    # for lane 1 never stops lane 2.
    Join-Path (Split-Path -Parent $Path) ("lane{0}.stop" -f $Lane)
}

function Get-GracefulStopDecision {
    param(
        [bool]$StopSignal,
        [bool]$TaskInFlight,
        [int]$InterruptCount
    )
    # continue: keep claiming; drain: finish the in-flight task and its delivery
    # before exiting; exit: stop now, nothing is in flight; abort: the second
    # interruption falls through to the default console abort.
    if ($InterruptCount -ge 2) { return 'abort' }
    if (-not ($StopSignal -or ($InterruptCount -ge 1))) { return 'continue' }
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

# A changed runner script reloads in place only when the primary checkout is
# clean and on main; otherwise the lane needs an operator restart.
function Get-RunnerReloadDecision([string]$BeforeHash, [string]$AfterHash, [string]$PrimaryBranch, [bool]$PrimaryDirty) {
    if ($BeforeHash -eq $AfterHash) { return 'none' }
    if ($PrimaryBranch -ne 'main' -or $PrimaryDirty) { return 'restart' }
    'reload'
}

# A delivery that changes the runner script itself sets the reload flag, so a
# runner fix merged by a normal feature task is picked up too, not only a
# tooling-fix merge. Other scripts/ files are not loaded by the runner.
function Test-RunnerScriptChanged([string[]]$Paths) {
    foreach ($path in @($Paths)) {
        $normalized = (([string]$path).Trim() -replace '\\', '/')
        if ($normalized -match '^scripts/queue-runner\.ps1$' -or $normalized -match '^scripts/queue-runner/.*\.ps1$') { return $true }
    }
    $false
}

# Pulls the primary checkout's main branch after a tooling fix and reports
# whether the runner script changed. A dirty primary or another branch is not
# touched: the lane logs that a restart is required instead.
function Update-RunnerScript {
    $primary = $script:PrimaryRoot
    $branch = ([string](& git -C $primary rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    $dirty = @(& git -C $primary status --porcelain 2>$null | Where-Object { $_ }).Count -gt 0
    if ($branch -ne 'main' -or $dirty) {
        $state = if ($dirty) { 'dirty' } else { "on '$branch'" }
        Write-Stamped ('lane {0}: runner update pending but the primary checkout is {1}; restart the lane to load it' -f $QueueNumber, $state)
        return $false
    }
    & git -C $primary fetch origin --quiet 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) { return $false }
    $before = $script:RunnerScriptHash
    & git -C $primary pull --ff-only --quiet 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) { return $false }
    try {
        $after = Get-RunnerScriptHash
    } catch {
        Write-Stamped ('lane {0}: runner script hash failed after update ({1}); restart the lane to load it' -f $QueueNumber, $_.Exception.Message)
        return $false
    }
    $decision = Get-RunnerReloadDecision $before $after 'main' $false
    $script:RunnerScriptHash = $after
    if ($decision -eq 'reload') {
        Write-Stamped ('lane {0}: runner script updated; reloading' -f $QueueNumber)
        return $true
    }
    $false
}

# Deterministic hash of the runner entry point plus every submodule directly
# under scripts/queue-runner/. A submodule change must trigger a reload too.
function Get-RunnerScriptHash {
    param(
        [string]$ScriptRoot = $script:ScriptRoot,
        [string]$EntryPath = $script:RunnerScriptPath
    )
    if (-not (Test-Path -LiteralPath $EntryPath -PathType Leaf)) {
        throw "runner entry script not found: $EntryPath"
    }
    $subDir = Join-Path $ScriptRoot 'queue-runner'
    if (-not (Test-Path -LiteralPath $subDir -PathType Container)) {
        throw "runner submodule directory not found: $subDir"
    }
    $base = Split-Path -Parent $ScriptRoot
    $pathByRel = @{}
    $relList = New-Object System.Collections.Generic.List[string]
    $entryRel = ([System.IO.Path]::GetRelativePath($base, $EntryPath) -replace '\\', '/')
    $pathByRel[$entryRel] = $EntryPath
    $relList.Add($entryRel)
    foreach ($file in (Get-ChildItem -LiteralPath $subDir -Filter '*.ps1' -File)) {
        $rel = ([System.IO.Path]::GetRelativePath($base, $file.FullName) -replace '\\', '/')
        $pathByRel[$rel] = $file.FullName
        $relList.Add($rel)
    }
    $relArray = $relList.ToArray()
    [System.Array]::Sort($relArray, [System.StringComparer]::Ordinal)
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($rel in $relArray) {
        $hash = (Get-FileHash -LiteralPath $pathByRel[$rel] -Algorithm SHA256).Hash
        $lines.Add(('{0}:{1}' -f $rel, $hash))
    }
    $joined = ($lines -join "`n")
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($joined)
        return ([System.BitConverter]::ToString($sha.ComputeHash($bytes)) -replace '-', '')
    } finally {
        $sha.Dispose()
    }
}
