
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
    $script:PrimaryRoot = $primary
    $script:RepoRoot = (Resolve-Path -LiteralPath $lanePath).Path
    Sync-LocalSettings $primary $script:RepoRoot
}

# Detach any linked worktree that has $Branch checked out so this lane can
# check it out. A rebalanced task can leave its branch checked out in the
# source lane worktree, and git refuses to check out a branch in two
# worktrees. The primary checkout (the first worktree) is operator-owned and
# is never detached; the current worktree is left alone. A prunable holder
# (its directory is gone) is pruned instead of detached. Returns the paths of
# the worktrees that were released.
function Release-BranchFromOtherWorktrees([string]$Branch, [string]$RepoRoot = $script:RepoRoot) {
    if (-not $Branch) { return @() }
    $released = [System.Collections.Generic.List[string]]::new()
    $list = @(& git -C $RepoRoot worktree list --porcelain 2>$null)
    if ($LASTEXITCODE -ne 0) { return @() }
    $selfPath = ([string](& git -C $RepoRoot rev-parse --show-toplevel 2>$null) | Select-Object -First 1).Trim()
    if (-not $selfPath) { $selfPath = $RepoRoot }
    $selfPath = ([System.IO.Path]::GetFullPath($selfPath)).TrimEnd('\', '/')
    $entries = [System.Collections.Generic.List[object]]::new()
    $path = $null
    $entryBranch = ''
    $prunable = $false
    foreach ($line in $list) {
        if ($line -match '^worktree (.+)$') {
            $path = $Matches[1].Trim()
            $entryBranch = ''
            $prunable = $false
        } elseif ($line -match '^branch refs/heads/(.+)$' -and $path) {
            $entryBranch = $Matches[1].Trim()
        } elseif ($line -match '^prunable\b' -and $path) {
            $prunable = $true
        } elseif ([string]::IsNullOrWhiteSpace($line) -and $path) {
            $entries.Add([pscustomobject]@{ Path = $path; Branch = $entryBranch; Prunable = $prunable })
            $path = $null
        }
    }
    if ($path) {
        $entries.Add([pscustomobject]@{ Path = $path; Branch = $entryBranch; Prunable = $prunable })
    }
    $index = 0
    foreach ($entry in $entries) {
        $index++
        if ($entry.Branch -ne $Branch) { continue }
        if ($index -le 1) { continue }
        $holderFull = ([System.IO.Path]::GetFullPath($entry.Path)).TrimEnd('\', '/')
        if ($holderFull -ieq $selfPath) { continue }
        if ($entry.Prunable) {
            & git -C $RepoRoot worktree prune 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) { $released.Add($entry.Path) }
            continue
        }
        & git -C $entry.Path checkout --quiet --detach 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { $released.Add($entry.Path) }
    }
    @($released)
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
    $runnable = [System.Collections.Generic.List[object]]::new()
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
        [void]$runnable.Add($task)
    }
    # A task that has already been attempted (a retry after a timeout, exit
    # failure, or stale claim) is claimed again before a fresh task, so a
    # timed-out branch is retried immediately until its attempts are exhausted
    # instead of waiting behind the rest of the lane's queue.
    foreach ($task in $runnable) {
        if ([int]$task.attempts -gt 0) { return $task }
    }
    if ($runnable.Count -gt 0) { return $runnable[0] }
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
# tooling-fix merge. The runner also loads scripts/harness-invocation.ps1, so
# a change there reloads it as well. Other scripts/ files are not loaded by the
# runner.
function Test-RunnerScriptChanged([string[]]$Paths) {
    foreach ($path in @($Paths)) {
        $normalized = (([string]$path).Trim() -replace '\\', '/')
        if ($normalized -match '^scripts/queue-runner\.ps1$' -or
            $normalized -match '^scripts/queue-runner/.*\.ps1$' -or
            $normalized -match '^scripts/harness-invocation\.ps1$' -or
            $normalized -match '^scripts/tracking/lib\.ps1$') { return $true }
    }
    $false
}

# Fast-forward the primary checkout's main branch to origin/main. When the
# primary is on main and clean, merge origin/main into the working tree; when
# it is on another branch, fast-forward the local main ref without touching the
# working tree. A dirty primary on main, local commits ahead of origin, or a
# failed fetch leaves main as it is and reports why.
function Sync-PrimaryMain {
    param([string]$Primary = $script:PrimaryRoot)
    $branch = ([string](& git -C $Primary rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    $dirty = @(& git -C $Primary status --porcelain 2>$null | Where-Object { $_ }).Count -gt 0
    $before = ([string](& git -C $Primary rev-parse refs/heads/main 2>$null)).Trim()
    & git -C $Primary fetch origin --quiet 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) {
        return [pscustomobject]@{ Status = 'failed'; Branch = $branch; Dirty = $dirty; Before = $before; After = $before; Detail = 'git fetch origin failed' }
    }
    if ($branch -eq 'main') {
        if ($dirty) {
            return [pscustomobject]@{ Status = 'skipped'; Branch = $branch; Dirty = $true; Before = $before; After = $before; Detail = 'primary checkout is dirty' }
        }
        & git -C $Primary merge --ff-only --quiet origin/main 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) {
            return [pscustomobject]@{ Status = 'failed'; Branch = $branch; Dirty = $false; Before = $before; After = $before; Detail = 'main could not be fast-forwarded' }
        }
    } else {
        & git -C $Primary fetch origin main:main --quiet 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) {
            return [pscustomobject]@{ Status = 'failed'; Branch = $branch; Dirty = $dirty; Before = $before; After = $before; Detail = 'local main could not be fast-forwarded' }
        }
    }
    $after = ([string](& git -C $Primary rev-parse refs/heads/main 2>$null)).Trim()
    $status = if ($before -ne $after) { 'updated' } else { 'current' }
    return [pscustomobject]@{ Status = $status; Branch = $branch; Dirty = $dirty; Before = $before; After = $after; Detail = '' }
}

# Sync the primary checkout's main branch, refresh the lane worktree's
# .claude/settings.local.json, and decide whether the runner script changed.
# Returns 'reload' when the runner script changed on a clean primary main,
# 'restart' when it changed but the primary is dirty or on another branch, and
# 'none' otherwise. A restart notice is logged once per changed hash, and the
# loaded hash is kept so the change is still detected once the primary is clean.
function Sync-LaneEnvironment {
    param([switch]$Quiet)
    $primary = $script:PrimaryRoot
    $sync = Sync-PrimaryMain -Primary $primary
    if ($sync.Status -eq 'updated' -and -not $Quiet) {
        $beforeShort = if ($sync.Before.Length -ge 7) { $sync.Before.Substring(0, 7) } else { $sync.Before }
        $afterShort = if ($sync.After.Length -ge 7) { $sync.After.Substring(0, 7) } else { $sync.After }
        Write-Stamped ('lane {0}: primary main updated {1} -> {2}' -f $QueueNumber, $beforeShort, $afterShort)
    } elseif ($sync.Status -eq 'failed' -and -not $Quiet) {
        if ($sync.Detail -ne $script:LastSyncFailure) {
            $script:LastSyncFailure = $sync.Detail
            Write-Stamped ('lane {0}: primary main not updated: {1}' -f $QueueNumber, $sync.Detail)
        }
    } else {
        $script:LastSyncFailure = ''
    }
    Sync-LocalSettings $primary $script:RepoRoot
    $branch = ([string](& git -C $primary rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    $dirty = @(& git -C $primary status --porcelain 2>$null | Where-Object { $_ }).Count -gt 0
    try {
        $after = Get-RunnerScriptHash
    } catch {
        Write-Stamped ('lane {0}: runner script hash failed ({1}); restart the lane to load it' -f $QueueNumber, $_.Exception.Message)
        return 'restart'
    }
    $decision = Get-RunnerReloadDecision $script:RunnerScriptHash $after $branch $dirty
    if ($decision -eq 'reload') {
        $script:RunnerScriptHash = $after
        $script:LastRestartNoticeHash = ''
        Write-Stamped ('lane {0}: runner script updated; reloading' -f $QueueNumber)
        return 'reload'
    }
    if ($decision -eq 'restart') {
        if ($after -ne $script:LastRestartNoticeHash) {
            $script:LastRestartNoticeHash = $after
            $state = if ($dirty) { 'dirty' } else { "on '$branch'" }
            Write-Stamped ('lane {0}: runner update pending but the primary checkout is {1}; restart the lane to load it' -f $QueueNumber, $state)
        }
        return 'restart'
    }
    $script:LastRestartNoticeHash = ''
    return 'none'
}

# Deterministic hash of the runner entry point, the shared harness helper it
# dot-sources, and every submodule directly under scripts/queue-runner/. A
# change to any of them must trigger a reload too.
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
    $harness = Join-Path $ScriptRoot 'harness-invocation.ps1'
    if (-not (Test-Path -LiteralPath $harness -PathType Leaf)) {
        throw "runner harness helper not found: $harness"
    }
    $trackingLib = Join-Path $ScriptRoot 'tracking\lib.ps1'
    if (-not (Test-Path -LiteralPath $trackingLib -PathType Leaf)) {
        throw "runner tracking helper not found: $trackingLib"
    }
    $base = Split-Path -Parent $ScriptRoot
    $pathByRel = @{}
    $relList = New-Object System.Collections.Generic.List[string]
    $entryRel = ([System.IO.Path]::GetRelativePath($base, $EntryPath) -replace '\\', '/')
    $pathByRel[$entryRel] = $EntryPath
    $relList.Add($entryRel)
    $harnessRel = ([System.IO.Path]::GetRelativePath($base, $harness) -replace '\\', '/')
    $pathByRel[$harnessRel] = $harness
    $relList.Add($harnessRel)
    $trackingRel = ([System.IO.Path]::GetRelativePath($base, $trackingLib) -replace '\\', '/')
    $pathByRel[$trackingRel] = $trackingLib
    $relList.Add($trackingRel)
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
