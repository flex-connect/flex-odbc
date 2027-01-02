#requires -Version 7
<#
.SYNOPSIS
Clean up leftover local worktrees, target build state, `.local` scratch state,
and merged local branches in the primary checkout.

.DESCRIPTION
Run from any worktree; the script resolves the primary worktree from
`git worktree list --porcelain` and acts only there for worktree, path, and
branch cleanup. It refuses to act unless that primary is on `main` with an
empty `git status --porcelain`. A live queue runner or claimed task does not
block cleanup of unrelated worktrees, paths, and branches: the hard-coded keep
list protects lane state and `.local\queue`, and the lanes are reported.
`-Register` and `-RegisterOnly` still refuse while a lane is live, because
re-pointing the machine-wide driver registration can disrupt a lane's tests.
`-Force` downgrades the refusals to loud warnings.

Ad-hoc agent worktrees under `.worktrees\<slug>` (anything other than the
protected `.worktrees\lane1`/`.worktrees\lane2` keep paths) are removed once
their `feat/*` or `fix/*` branch is confirmed merged and the worktree is clean;
removing the worktree lets the merged-branch prune delete the branch too. A
merged worktree with uncommitted changes is skipped with a warning. Empty
leftover directories under `.worktrees\` that git no longer registers are
removed.

Target cleanup runs across every worktree (or only the ones named by
`-Worktree`):

- Stale build-unit directories under `target\<profile>\build\<package>\<hash>`.
  Cargo keys a unit directory by a hash of the unit's metadata; when a
  dependency changes the hash changes and cargo writes a new directory, but the
  old one stays on disk. Each integration test is its own unit, so one rebuild
  of the test harness leaves roughly ninety directories behind. The unit key
  comes from the fingerprint file name (for example
  `test-integration-test-wire_evolution` or `lib-flex_odbc`); per
  (package, unit key) the newest `-KeepGenerations` directories are kept and
  the rest are removed. Directories without a fingerprint key are left alone.
- `target\<profile>\incremental` (unless `-KeepIncremental`), the incremental
  compilation cache.
- Stray top-level entries in `target\` that cargo does not own (anything other
  than `debug`, `release`, `doc`, `test-dll`, `CACHEDIR.TAG`,
  `.rustc_info.json`, `.rustdoc_fingerprint.json`, `.cargo-lock`,
  `.cargo-build-lock`, and `.cargo-artifact-lock`). `target\queue` is removed
  only once `.local\queue\tasks.json` exists; otherwise it is kept with a
  warning.

With `-CleanTarget` the whole target directory of each selected worktree is
removed instead (the equivalent of `cargo clean`), except a legacy
`target\queue` that has not been migrated. Target cleanup refuses to run while
a cargo or rustc process is running, and skips a worktree whose target is in
use by a running process (a test binary or sidecar started from it). Removing
a hash directory, the incremental cache, or the whole target never breaks a
build; it only makes the next build recompile.

Local state under the primary `.local\` directory:

- `.local\queue` is protected by the keep list.
- `.local\scratch` is removed.
- `.local\test-fast-logs` keeps the newest `-KeepLogStamps` stamp directories
  and removes the older ones.

Registration currently points at a worktree this script removes, so it is
re-pointed first: `-Register` runs `scripts/build-sdk.ps1 -Register` from the
primary root (that script self-elevates), and `-RegisterOnly` does only that.
After cleanup the script reports the registered driver, DSNs, and the `Setup` /
`SetupSchema` values, flagging any that do not point under the primary
`target\release`.

Every removal goes through ShouldProcess, so `-WhatIf` prints the plan, the keep
list, and the branch states without building, writing the registry, removing
anything, or deleting a branch. By default every local `feat/*` and `fix/*`
branch that is not checked out and is confirmed merged (a merged PR, or main
ancestry when `gh` is unavailable or finds no PR) is deleted. `-PruneBranch`
limits branch pruning to the named branches; `-NoPruneBranches` skips it.

.NOTES
Never removes a lane worktree (`.worktrees\lane1`, `.worktrees\lane2`) or
`.local\queue`. Squash-merged branches are not ancestry-merged, so the `gh`
fallback cannot see them. Ad-hoc agent worktrees (`.worktrees\<slug>`) are
removed only when their branch is confirmed merged and the tree is clean.
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    # Re-point registration from the primary root before cleaning up.
    [switch]$Register,
    # Re-point registration and exit without any cleanup.
    [switch]$RegisterOnly,
    # Downgrade the primary-branch, clean-tree, and active-lane refusals to warnings.
    [switch]$Force,
    # Local feat/* or fix/* branches to prune; default is every merged branch.
    [string[]]$PruneBranch = @(),
    # Skip branch pruning.
    [switch]$NoPruneBranches,
    # Newest build-unit directories to keep per (package, unit key).
    [ValidateRange(1, 1000)]
    [int]$KeepGenerations = 1,
    # Keep target\<profile>\incremental.
    [switch]$KeepIncremental,
    # Remove the whole target directory of each selected worktree instead of
    # pruning stale build units and incremental caches.
    [switch]$CleanTarget,
    # Worktree leaf names or paths whose target is cleaned; default is every worktree.
    [string[]]$Worktree = @(),
    # Skip target pruning and stray-target cleanup.
    [switch]$SkipTargets,
    # Newest .local\test-fast-logs stamp directories to keep.
    [ValidateRange(0, 1000)]
    [int]$KeepLogStamps = 1,
    # Run the selection self-test against temporary directories and exit.
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'
$PlanOnly = [bool]$WhatIfPreference
# Clear the preference so nested cmdlets do not print a WhatIf line per item;
# every removal below is gated on $PlanOnly or an explicit ShouldProcess call.
$WhatIfPreference = $false

$KeepRelative = @(
    '.worktrees\lane1'
    '.worktrees\lane2'
    '.local\queue'
)

$CargoTargetEntries = @(
    'debug'
    'release'
    'doc'
    'test-dll'
    'CACHEDIR.TAG'
    '.rustc_info.json'
    '.rustdoc_fingerprint.json'
    '.cargo-lock'
    '.cargo-build-lock'
    '.cargo-artifact-lock'
)

$Removed = [System.Collections.Generic.List[string]]::new()
$Planned = [System.Collections.Generic.List[string]]::new()
$Skipped = [System.Collections.Generic.List[string]]::new()
$Pruned = [System.Collections.Generic.List[string]]::new()
$PlannedBranches = [System.Collections.Generic.List[string]]::new()

function Get-Norm([string]$Path) {
    ([IO.Path]::GetFullPath($Path)).TrimEnd('\')
}

function Test-Under([string]$Path, [string]$Root) {
    $norm = Get-Norm $Path
    $rootNorm = Get-Norm $Root
    $norm -ieq $rootNorm -or
        $norm.StartsWith($rootNorm + '\', [StringComparison]::OrdinalIgnoreCase)
}

function Assert-NotKept([string]$Path) {
    $norm = Get-Norm $Path
    foreach ($keep in $Keep) {
        if ((Test-Under $norm $keep) -or (Test-Under $keep $norm)) {
            throw "Refusing to remove '$norm': it overlaps keep path '$(Get-Norm $keep)'."
        }
    }
}

function Get-PrimaryWorktree {
    $first = & git worktree list --porcelain | Select-Object -First 1
    if ($first -notmatch '^worktree (.+)$') {
        throw 'Could not resolve the primary worktree from git worktree list.'
    }
    $Matches[1].Trim()
}

function Get-Worktrees {
    $entries = [System.Collections.Generic.List[object]]::new()
    $path = $null
    foreach ($line in (& git -C $Primary worktree list --porcelain)) {
        if ($line -match '^worktree (.+)$') {
            $path = $Matches[1].Trim()
        } elseif ($line -match '^branch refs/heads/(.+)$' -and $path) {
            $entries.Add([pscustomobject]@{ Path = $path; Branch = $Matches[1] })
            $path = $null
        } elseif ([string]::IsNullOrWhiteSpace($line)) {
            $path = $null
        }
    }
    $entries
}

function Get-WorktreePaths {
    $paths = [System.Collections.Generic.List[string]]::new()
    foreach ($line in (& git -C $Primary worktree list --porcelain 2>$null)) {
        if ($line -match '^worktree (.+)$') {
            $paths.Add((Get-Norm $Matches[1].Trim()))
        }
    }
    if ($paths.Count -eq 0) { throw 'No worktrees found; run from inside the flex-odbc repository.' }
    $paths
}

function Get-LiveLaneState {
    $details = [System.Collections.Generic.List[string]]::new()
    try {
        $runners = @(Get-CimInstance Win32_Process -Filter "Name='pwsh.exe' OR Name='powershell.exe'" -ErrorAction Stop |
            Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -match 'queue-runner\.ps1' })
        foreach ($runner in $runners) {
            $details.Add("queue runner pid $($runner.ProcessId)")
        }
    } catch {
        Write-Warning "Could not inspect running processes: $_"
    }
    $tasksPath = Join-Path $Primary '.local\queue\tasks.json'
    if (Test-Path -LiteralPath $tasksPath) {
        try {
            $queue = Get-Content -Raw -LiteralPath $tasksPath | ConvertFrom-Json
            foreach ($task in @($queue.tasks)) {
                if ($task.status -ne 'claimed' -or -not $task.claimed_by_pid) { continue }
                if (Get-Process -Id ([int]$task.claimed_by_pid) -ErrorAction SilentlyContinue) {
                    $details.Add("claimed task $($task.id) pid $($task.claimed_by_pid)")
                }
            }
        } catch {
            Write-Warning "Could not read $tasksPath`: $_"
        }
    }
    $details
}

function Remove-PathTarget {
    param($Cmdlet, [string]$Path)
    $norm = Get-Norm $Path
    Assert-NotKept $norm
    if (-not (Test-Path -LiteralPath $norm)) {
        $Skipped.Add("$norm (not present)")
        return
    }
    $isDirectory = (Get-Item -LiteralPath $norm -Force).PSIsContainer
    if ($Cmdlet.ShouldProcess($norm, 'Remove')) {
        try {
            Remove-Item -LiteralPath $norm -Recurse:$isDirectory -Force
            $Removed.Add($norm)
        } catch {
            $Skipped.Add("$norm (remove failed: $($_.Exception.Message))")
            Write-Warning "Could not remove $norm`: $_"
        }
    } elseif ($PlanOnly) {
        $Planned.Add($norm)
    }
}

function Remove-WorktreeTarget {
    param($Cmdlet, [string]$Path)
    $norm = Get-Norm $Path
    Assert-NotKept $norm
    if ((Get-Norm $CurrentWorktree) -ieq $norm) {
        $Skipped.Add("$norm (current worktree)")
        Write-Warning "$norm is the current worktree; skipping."
        return
    }
    if (-not (Test-Path -LiteralPath $norm)) {
        $Skipped.Add("$norm (not present)")
        return
    }
    $dirty = @(& git -C $norm status --porcelain 2>$null)
    if ($LASTEXITCODE -ne 0) {
        $Skipped.Add("$norm (not a git worktree)")
        Write-Warning "$norm is not a git worktree; skipping."
        return
    }
    if ($dirty.Count -gt 0) {
        $Skipped.Add("$norm (dirty worktree)")
        Write-Warning "$norm has uncommitted changes; skipping its removal."
        return
    }
    if ($Cmdlet.ShouldProcess($norm, 'git worktree remove')) {
        & git -C $Primary worktree remove $norm | Out-Null
        if ($LASTEXITCODE -eq 0) {
            $Removed.Add($norm)
        } else {
            $Skipped.Add("$norm (git worktree remove failed)")
            Write-Warning "git worktree remove failed for $norm; continuing."
        }
    } elseif ($PlanOnly) {
        $Planned.Add($norm)
    }
}

function Get-MergedByAncestry([string]$Branch) {
    if ($null -eq $script:MergedByAncestry) {
        $script:MergedByAncestry = @(& git -C $Primary branch --merged origin/main --format='%(refname:short)' 2>$null)
    }
    $script:MergedByAncestry -contains $Branch
}

function Get-MergedInfo([string]$Branch) {
    if ($script:GhAvailable) {
        try {
            $json = @(& gh pr list --state merged --head $Branch --json 'number,headRefName' --limit 1 2>$null)
            if ($LASTEXITCODE -eq 0) {
                $prs = @(if ($json) { ($json -join "`n") | ConvertFrom-Json })
                if ($prs.Count -gt 0) {
                    return [pscustomobject]@{ Merged = $true; Detail = "merged PR #$($prs[0].number)" }
                }
                if (Get-MergedByAncestry $Branch) {
                    return [pscustomobject]@{ Merged = $true; Detail = 'ancestry-merged into origin/main' }
                }
                return [pscustomobject]@{ Merged = $false; Detail = 'no merged PR' }
            }
        } catch {
            Write-Verbose "gh pr list failed for ${Branch}: $_"
        }
        $script:GhAvailable = $false
        Write-Warning 'gh pr list failed; falling back to git branch --merged (squash merges will not appear).'
    }
    if (Get-MergedByAncestry $Branch) {
        return [pscustomobject]@{ Merged = $true; Detail = 'ancestry-merged into origin/main' }
    }
    return [pscustomobject]@{ Merged = $false; Detail = 'not ancestry-merged (squash merges need gh)' }
}

# Ad-hoc agent worktrees live directly under .worktrees\<slug> beside the lane
# worktrees. The agent that creates one owns its cleanup (ADR 0045 D5): once its
# branch is merged and the tree is clean, cleanup-local removes the worktree so
# the merged-branch prune can delete the branch too. Lane worktrees, protected
# keep paths, the current worktree, and non-feat/fix branches are never
# selected.
function Get-MergedAdHocWorktreeEntries {
    param([object[]]$Worktrees, [string]$PrimaryRoot, [string]$Current, [string[]]$KeepPaths)
    $adhocRoot = Get-Norm (Join-Path $PrimaryRoot '.worktrees')
    $entries = [System.Collections.Generic.List[object]]::new()
    foreach ($entry in @($Worktrees)) {
        if (-not $entry -or -not $entry.Path -or -not $entry.Branch) { continue }
        $wt = Get-Norm $entry.Path
        if (-not (Test-Under $wt $adhocRoot)) { continue }
        if ($wt -ieq $adhocRoot) { continue }
        if ($Current -and $wt -ieq (Get-Norm $Current)) { continue }
        $protected = $false
        foreach ($keep in @($KeepPaths)) {
            if ((Test-Under $wt $keep) -or (Test-Under $keep $wt)) { $protected = $true; break }
        }
        if ($protected) { continue }
        if ($entry.Branch -notmatch '^(feat|fix)/') { continue }
        $merged = Get-MergedInfo $entry.Branch
        if (-not $merged.Merged) { continue }
        $dirty = @(& git -C $wt status --porcelain 2>$null)
        if ($LASTEXITCODE -ne 0) { continue }
        $entries.Add([pscustomobject]@{
                Path = $wt
                Branch = $entry.Branch
                Dirty = $dirty.Count -gt 0
                Detail = $merged.Detail
            })
    }
    $entries
}

# Empty directories under .worktrees\ that git no longer registers (a removed
# worktree or a failed add leaves one behind). Only truly empty directories
# outside the keep list and the current worktree are selected.
function Get-EmptyAdHocWorktreeDirs {
    param([string]$PrimaryRoot, [string]$Current, [string[]]$KeepPaths, [string[]]$RegisteredPaths)
    $adhocRoot = Join-Path $PrimaryRoot '.worktrees'
    if (-not (Test-Path -LiteralPath $adhocRoot)) { return @() }
    $registered = @($RegisteredPaths | ForEach-Object { Get-Norm $_ })
    $dirs = [System.Collections.Generic.List[string]]::new()
    foreach ($dir in @(Get-ChildItem -LiteralPath $adhocRoot -Directory -Force -ErrorAction SilentlyContinue)) {
        $norm = Get-Norm $dir.FullName
        if ($Current -and $norm -ieq (Get-Norm $Current)) { continue }
        $protected = $false
        foreach ($keep in @($KeepPaths)) {
            if ((Test-Under $norm $keep) -or (Test-Under $keep $norm)) { $protected = $true; break }
        }
        if ($protected) { continue }
        if ($registered -contains $norm) { continue }
        if (@(Get-ChildItem -LiteralPath $norm -Force -ErrorAction SilentlyContinue).Count -gt 0) { continue }
        $dirs.Add($norm)
    }
    $dirs
}

function Get-DirBytes([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return [int64]0 }
    $sum = (Get-ChildItem -LiteralPath $Path -Recurse -File -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    if ($null -eq $sum) { return [int64]0 }
    [int64]$sum
}

function Format-Size([int64]$Bytes) {
    if ($Bytes -ge 1GB) { return '{0:N2} GB' -f ($Bytes / 1GB) }
    '{0:N1} MB' -f ($Bytes / 1MB)
}

function Get-UnitKey([string]$HashDir) {
    $fingerprint = Join-Path $HashDir 'fingerprint'
    if (-not (Test-Path -LiteralPath $fingerprint)) { return $null }
    $names = @(Get-ChildItem -LiteralPath $fingerprint -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -notmatch '^(invoked\.timestamp|dep-|output-)' -and $_.Name -notmatch '\.json$' } |
        ForEach-Object Name)
    if ($names.Count -eq 0) { return $null }
    @($names | Sort-Object) -join '|'
}

function Get-HashDirStamp([string]$HashDir) {
    $invoked = Join-Path $HashDir 'fingerprint\invoked.timestamp'
    if (Test-Path -LiteralPath $invoked) {
        return (Get-Item -LiteralPath $invoked -Force).LastWriteTimeUtc
    }
    (Get-Item -LiteralPath $HashDir -Force).LastWriteTimeUtc
}

function Get-ProfileDirs([string]$TargetPath) {
    if (-not (Test-Path -LiteralPath $TargetPath)) { return @() }
    @(Get-ChildItem -LiteralPath $TargetPath -Directory -Force -ErrorAction SilentlyContinue |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'build') })
}

function Get-StaleBuildDirs {
    param([string]$ProfileDir, [int]$KeepGenerations)
    $buildRoot = Join-Path $ProfileDir 'build'
    $candidates = [System.Collections.Generic.List[object]]::new()
    $kept = 0
    foreach ($packageDir in Get-ChildItem -LiteralPath $buildRoot -Directory -Force -ErrorAction SilentlyContinue) {
        $groups = @{}
        foreach ($hashDir in Get-ChildItem -LiteralPath $packageDir.FullName -Directory -Force -ErrorAction SilentlyContinue) {
            $key = Get-UnitKey $hashDir.FullName
            if (-not $key) { continue }
            $entry = [pscustomobject]@{
                Path = $hashDir.FullName
                Package = $packageDir.Name
                Key = $key
                Stamp = Get-HashDirStamp $hashDir.FullName
            }
            if (-not $groups.ContainsKey($key)) {
                $groups[$key] = [System.Collections.Generic.List[object]]::new()
            }
            $groups[$key].Add($entry)
        }
        foreach ($key in $groups.Keys) {
            $ordered = @($groups[$key] | Sort-Object -Property @{ Expression = 'Stamp'; Descending = $true },
                @{ Expression = 'Path'; Descending = $true })
            for ($i = 0; $i -lt $ordered.Count; $i++) {
                if ($i -lt $KeepGenerations) {
                    $kept++
                    continue
                }
                $candidates.Add($ordered[$i])
            }
        }
    }
    [pscustomobject]@{ Candidates = $candidates; Kept = $kept }
}

function Get-StrayTargetEntries {
    param([string]$TargetPath, [switch]$KeepQueueChild)
    if (-not (Test-Path -LiteralPath $TargetPath)) { return @() }
    @(Get-ChildItem -LiteralPath $TargetPath -Force -ErrorAction SilentlyContinue |
        Where-Object {
            if ($CargoTargetEntries -contains $_.Name) { return $false }
            if ($KeepQueueChild -and $_.Name -ieq 'queue') { return $false }
            $true
        })
}

function Get-OldLogStamps {
    param([string]$Root, [int]$Keep)
    if (-not (Test-Path -LiteralPath $Root)) { return @() }
    $stamps = @(Get-ChildItem -LiteralPath $Root -Directory -Force -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^\d{8}-\d{6}$' } |
        Sort-Object -Property Name -Descending)
    if ($stamps.Count -le $Keep) { return @() }
    @($stamps[$Keep..($stamps.Count - 1)])
}

function Invoke-WorktreeClean {
    param(
        [string]$WorktreePath,
        [int]$KeepGenerations,
        [switch]$RemoveIncremental,
        [switch]$WholeTarget,
        [switch]$KeepQueueChild,
        [switch]$PlanOnly
    )
    $target = Join-Path $WorktreePath 'target'
    $result = [pscustomobject]@{
        Worktree = $WorktreePath
        Present = (Test-Path -LiteralPath $target)
        BeforeBytes = [int64]0
        AfterBytes = [int64]0
        PlannedDirs = 0
        RemovedDirs = 0
        PlannedStray = 0
        RemovedStray = 0
        PlannedBytes = [int64]0
        RemovedBytes = [int64]0
        IncrementalBytes = [int64]0
        PlannedIncremental = $false
        RemovedIncremental = $false
        PlanOnly = [bool]$PlanOnly
        Skipped = [System.Collections.Generic.List[string]]::new()
    }
    if (-not $result.Present) { return $result }
    $result.BeforeBytes = Get-DirBytes $target
    if ($WholeTarget) {
        $queueDir = Join-Path $target 'queue'
        $queueBytes = if ($KeepQueueChild) { Get-DirBytes $queueDir } else { [int64]0 }
        $result.PlannedDirs = 1
        $result.PlannedBytes = [Math]::Max([int64]0, $result.BeforeBytes - $queueBytes)
        if ($PlanOnly) {
            $result.AfterBytes = $queueBytes
            return $result
        }
        try {
            foreach ($child in Get-ChildItem -LiteralPath $target -Force -ErrorAction SilentlyContinue) {
                if ($KeepQueueChild -and $child.Name -ieq 'queue') { continue }
                Remove-Item -LiteralPath $child.FullName -Recurse -Force
            }
            $result.RemovedDirs = 1
            $result.RemovedBytes = [Math]::Max([int64]0, $result.BeforeBytes - (Get-DirBytes $target))
            $result.AfterBytes = Get-DirBytes $target
        } catch {
            $result.Skipped.Add("${target}: $($_.Exception.Message)")
            $result.AfterBytes = Get-DirBytes $target
        }
        return $result
    }
    foreach ($stray in Get-StrayTargetEntries -TargetPath $target -KeepQueueChild:$KeepQueueChild) {
        $bytes = Get-DirBytes $stray.FullName
        $result.PlannedStray++
        $result.PlannedBytes += $bytes
        if ($PlanOnly) { continue }
        try {
            Remove-Item -LiteralPath $stray.FullName -Recurse -Force
            $result.RemovedStray++
            $result.RemovedBytes += $bytes
        } catch {
            $result.Skipped.Add("$($stray.FullName): $($_.Exception.Message)")
        }
    }
    foreach ($profileDir in Get-ProfileDirs $target) {
        $scan = Get-StaleBuildDirs -ProfileDir $profileDir.FullName -KeepGenerations $KeepGenerations
        foreach ($candidate in $scan.Candidates) {
            $bytes = Get-DirBytes $candidate.Path
            $result.PlannedDirs++
            $result.PlannedBytes += $bytes
            if ($PlanOnly) { continue }
            try {
                Remove-Item -LiteralPath $candidate.Path -Recurse -Force
                $result.RemovedDirs++
                $result.RemovedBytes += $bytes
            } catch {
                $result.Skipped.Add("$($candidate.Path): $($_.Exception.Message)")
            }
        }
        if ($RemoveIncremental) {
            $incremental = Join-Path $profileDir.FullName 'incremental'
            if (Test-Path -LiteralPath $incremental) {
                $bytes = Get-DirBytes $incremental
                $result.IncrementalBytes += $bytes
                $result.PlannedBytes += $bytes
                $result.PlannedIncremental = $true
                if (-not $PlanOnly) {
                    try {
                        Remove-Item -LiteralPath $incremental -Recurse -Force
                        $result.RemovedBytes += $bytes
                        $result.RemovedIncremental = $true
                    } catch {
                        $result.Skipped.Add("${incremental}: $($_.Exception.Message)")
                    }
                }
            }
        }
    }
    if ($PlanOnly) {
        $result.AfterBytes = [Math]::Max([int64]0, $result.BeforeBytes - $result.PlannedBytes)
    } else {
        $result.AfterBytes = Get-DirBytes $target
    }
    $result
}

function Get-ActiveBuildProcesses {
    @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -in @('cargo.exe', 'rustc.exe') })
}

function Get-TargetUsingProcesses([string]$WorktreePath) {
    $target = (Get-Norm (Join-Path $WorktreePath 'target'))
    @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
        $_.ProcessId -ne $PID -and $_.ExecutablePath -and
        $_.ExecutablePath.StartsWith($target + '\', [StringComparison]::OrdinalIgnoreCase)
    })
}

function Invoke-SelfTest {
    $root = Join-Path ([IO.Path]::GetTempPath()) ('cleanup-local-selftest-' + [Guid]::NewGuid().ToString('N'))
    # Commit identity and line endings come from the environment so the
    # throwaway worktree repo needs no git config spawns.
    $gitEnv = @{
        GIT_AUTHOR_NAME = 'selftest'; GIT_AUTHOR_EMAIL = 'selftest@example.invalid'
        GIT_COMMITTER_NAME = 'selftest'; GIT_COMMITTER_EMAIL = 'selftest@example.invalid'
        GIT_CONFIG_COUNT = '1'; GIT_CONFIG_KEY_0 = 'core.autocrlf'; GIT_CONFIG_VALUE_0 = 'false'
    }
    $savedGitEnv = @{}
    try {
        foreach ($name in $gitEnv.Keys) {
            $savedGitEnv[$name] = [Environment]::GetEnvironmentVariable($name)
            [Environment]::SetEnvironmentVariable($name, $gitEnv[$name])
        }
        $build = Join-Path $root 'target\debug\build'
        function New-TestHashDir {
            param([string]$Package, [string]$Hash, [string]$Key, [datetime]$Stamp, [int]$Bytes, [switch]$NoKey)
            $dir = Join-Path $build "$Package\$Hash"
            $fp = Join-Path $dir 'fingerprint'
            New-Item -ItemType Directory -Force -Path $fp | Out-Null
            if (-not $NoKey) {
                Set-Content -LiteralPath (Join-Path $fp $Key) -Value 'x'
                Set-Content -LiteralPath (Join-Path $fp "$Key.json") -Value '{}'
                Set-Content -LiteralPath (Join-Path $fp "dep-$Key") -Value 'x'
                Set-Content -LiteralPath (Join-Path $fp 'invoked.timestamp') -Value 'x'
                (Get-Item -LiteralPath (Join-Path $fp 'invoked.timestamp')).LastWriteTimeUtc = $Stamp
            }
            $out = Join-Path $dir 'out'
            New-Item -ItemType Directory -Force -Path $out | Out-Null
            if ($Bytes -gt 0) {
                [IO.File]::WriteAllBytes((Join-Path $out 'artifact.bin'), [byte[]]::new($Bytes))
            }
            (Get-Item -LiteralPath $dir).LastWriteTimeUtc = $Stamp
            $dir
        }
        $t1 = [datetime]'2026-01-01T10:00:00Z'
        $t2 = [datetime]'2026-01-01T11:00:00Z'
        $t3 = [datetime]'2026-01-01T12:00:00Z'
        $oldest = New-TestHashDir -Package 'pkg-a' -Hash '1111111111111111' -Key 'lib-pkg_a' -Stamp $t1 -Bytes 1000
        $older = New-TestHashDir -Package 'pkg-a' -Hash '2222222222222222' -Key 'lib-pkg_a' -Stamp $t2 -Bytes 2000
        $newest = New-TestHashDir -Package 'pkg-a' -Hash '3333333333333333' -Key 'lib-pkg_a' -Stamp $t3 -Bytes 3000
        $otherKey = New-TestHashDir -Package 'pkg-a' -Hash '4444444444444444' -Key 'test-integration-test-one' -Stamp $t1 -Bytes 100
        $buildScript = New-TestHashDir -Package 'pkg-b' -Hash '5555555555555555' -Key 'run-build-script-build-script-build' -Stamp $t1 -Bytes 50
        $keyless = New-TestHashDir -Package 'pkg-b' -Hash '6666666666666666' -Key '' -Stamp $t1 -Bytes 50 -NoKey
        $incremental = Join-Path $root 'target\debug\incremental'
        New-Item -ItemType Directory -Force -Path (Join-Path $incremental 's-abc') | Out-Null
        [IO.File]::WriteAllBytes((Join-Path $incremental 's-abc\data.bin'), [byte[]]::new(500))
        $profile = Join-Path $root 'target\debug'

        if ((Get-UnitKey $oldest) -ne 'lib-pkg_a') { throw 'self-test: unit key extraction failed' }
        if ($null -ne (Get-UnitKey $keyless)) { throw 'self-test: keyless dir returned a key' }
        if (@(Get-ProfileDirs (Join-Path $root 'target')).Count -ne 1) { throw 'self-test: profile discovery failed' }

        $stale1 = @((Get-StaleBuildDirs -ProfileDir $profile -KeepGenerations 1).Candidates)
        if ($stale1.Count -ne 2) { throw "self-test: expected 2 stale dirs, got $($stale1.Count)" }
        $staleNames = @($stale1 | ForEach-Object { Split-Path -Leaf $_.Path } | Sort-Object)
        if (($staleNames -join ',') -ne '1111111111111111,2222222222222222') {
            throw "self-test: unexpected stale set $($staleNames -join ',')"
        }
        $stale2 = @((Get-StaleBuildDirs -ProfileDir $profile -KeepGenerations 2).Candidates)
        if ($stale2.Count -ne 1 -or (Split-Path -Leaf $stale2[0].Path) -ne '1111111111111111') {
            throw 'self-test: KeepGenerations 2 did not keep the two newest dirs'
        }

        $expectedPlanned = (Get-DirBytes $oldest) + (Get-DirBytes $older) + (Get-DirBytes $incremental)
        $plan = Invoke-WorktreeClean -WorktreePath $root -KeepGenerations 1 -RemoveIncremental -PlanOnly
        if ($plan.PlannedDirs -ne 2 -or $plan.RemovedDirs -ne 0 -or -not $plan.PlannedIncremental -or
            $plan.PlannedBytes -ne $expectedPlanned -or -not (Test-Path -LiteralPath $oldest)) {
            throw ("self-test: PlanOnly changed the tree or reported the wrong plan " +
                "(dirs=$($plan.PlannedDirs) removed=$($plan.RemovedDirs) inc=$($plan.PlannedIncremental) " +
                "bytes=$($plan.PlannedBytes) expected=$expectedPlanned oldest=$(Test-Path -LiteralPath $oldest))")
        }

        $keptIncremental = Invoke-WorktreeClean -WorktreePath $root -KeepGenerations 1
        if ($keptIncremental.RemovedDirs -ne 2 -or -not (Test-Path -LiteralPath $incremental)) {
            throw 'self-test: default run did not keep incremental or remove stale dirs'
        }

        $done = Invoke-WorktreeClean -WorktreePath $root -KeepGenerations 1 -RemoveIncremental
        if ($done.RemovedDirs -ne 0 -or $done.RemovedIncremental -ne $true) {
            throw 'self-test: incremental removal failed'
        }
        foreach ($gone in @($oldest, $older, $incremental)) {
            if (Test-Path -LiteralPath $gone) { throw "self-test: $gone should have been removed" }
        }
        foreach ($kept in @($newest, $otherKey, $buildScript, $keyless)) {
            if (-not (Test-Path -LiteralPath $kept)) { throw "self-test: $kept should have been kept" }
        }
        if ($done.AfterBytes -ne (Get-DirBytes (Join-Path $root 'target'))) {
            throw 'self-test: AfterBytes does not match the remaining target size'
        }

        $strayRoot = Join-Path $root 'stray'
        New-Item -ItemType Directory -Force -Path (Join-Path $strayRoot 'target\debug\build\pkg\hash\out') | Out-Null
        New-Item -ItemType Directory -Force -Path (Join-Path $strayRoot 'target\perf') | Out-Null
        Set-Content -LiteralPath (Join-Path $strayRoot 'target\perf\a.json') -Value '{}'
        New-Item -ItemType Directory -Force -Path (Join-Path $strayRoot 'target\queue') | Out-Null
        Set-Content -LiteralPath (Join-Path $strayRoot 'target\queue\tasks.json') -Value '{}'
        Set-Content -LiteralPath (Join-Path $strayRoot 'target\CACHEDIR.TAG') -Value 'x'
        $strayKeep = @(Get-StrayTargetEntries -TargetPath (Join-Path $strayRoot 'target') -KeepQueueChild |
            ForEach-Object Name | Sort-Object)
        if (($strayKeep -join ',') -ne 'perf') {
            throw "self-test: unexpected stray set with queue kept: $($strayKeep -join ',')"
        }
        $strayAll = @(Get-StrayTargetEntries -TargetPath (Join-Path $strayRoot 'target') |
            ForEach-Object Name | Sort-Object)
        if (($strayAll -join ',') -ne 'perf,queue') {
            throw "self-test: unexpected stray set: $($strayAll -join ',')"
        }
        $strayPlan = Invoke-WorktreeClean -WorktreePath $strayRoot -KeepGenerations 1 -KeepQueueChild -PlanOnly
        if ($strayPlan.PlannedStray -ne 1 -or -not (Test-Path -LiteralPath (Join-Path $strayRoot 'target\perf'))) {
            throw 'self-test: stray PlanOnly changed the tree or reported the wrong count'
        }
        $strayDone = Invoke-WorktreeClean -WorktreePath $strayRoot -KeepGenerations 1 -KeepQueueChild
        if ($strayDone.RemovedStray -ne 1 -or (Test-Path -LiteralPath (Join-Path $strayRoot 'target\perf')) -or
            -not (Test-Path -LiteralPath (Join-Path $strayRoot 'target\queue\tasks.json')) -or
            -not (Test-Path -LiteralPath (Join-Path $strayRoot 'target\debug\build\pkg\hash\out'))) {
            throw 'self-test: stray cleanup removed the wrong entries'
        }

        $wholeRoot = Join-Path $root 'whole'
        New-Item -ItemType Directory -Force -Path (Join-Path $wholeRoot 'target\debug\build\pkg\hash\out') | Out-Null
        [IO.File]::WriteAllBytes((Join-Path $wholeRoot 'target\debug\build\pkg\hash\out\a.bin'), [byte[]]::new(10))
        New-Item -ItemType Directory -Force -Path (Join-Path $wholeRoot 'target\queue') | Out-Null
        Set-Content -LiteralPath (Join-Path $wholeRoot 'target\queue\tasks.json') -Value '{}'
        $wholePlan = Invoke-WorktreeClean -WorktreePath $wholeRoot -KeepGenerations 1 -WholeTarget -KeepQueueChild -PlanOnly
        if ($wholePlan.PlannedDirs -ne 1 -or -not (Test-Path -LiteralPath (Join-Path $wholeRoot 'target'))) {
            throw 'self-test: WholeTarget PlanOnly changed the tree'
        }
        $wholeDone = Invoke-WorktreeClean -WorktreePath $wholeRoot -KeepGenerations 1 -WholeTarget -KeepQueueChild
        if ($wholeDone.RemovedDirs -ne 1 -or (Test-Path -LiteralPath (Join-Path $wholeRoot 'target\debug')) -or
            -not (Test-Path -LiteralPath (Join-Path $wholeRoot 'target\queue\tasks.json'))) {
            throw 'self-test: WholeTarget did not remove the target or did not keep target\queue'
        }
        $wholeDone2 = Invoke-WorktreeClean -WorktreePath $wholeRoot -KeepGenerations 1 -WholeTarget
        if ($wholeDone2.RemovedDirs -ne 1 -or (Test-Path -LiteralPath (Join-Path $wholeRoot 'target\queue'))) {
            throw 'self-test: WholeTarget did not remove a migrated target\queue'
        }

        $logs = Join-Path $root 'logs'
        foreach ($name in @('20260101-000000', '20260102-000000', '20260103-000000')) {
            New-Item -ItemType Directory -Force -Path (Join-Path $logs $name) | Out-Null
        }
        Set-Content -LiteralPath (Join-Path $logs 'notes.txt') -Value 'x'
        $old = @(Get-OldLogStamps -Root $logs -Keep 1 | ForEach-Object Name | Sort-Object)
        if (($old -join ',') -ne '20260101-000000,20260102-000000') {
            throw "self-test: unexpected old log stamps: $($old -join ',')"
        }
        $oldAll = @(Get-OldLogStamps -Root $logs -Keep 0 | ForEach-Object Name | Sort-Object)
        if ($oldAll.Count -ne 3) { throw 'self-test: KeepLogStamps 0 did not select every stamp' }

        # Ad-hoc worktree selection: merged+clean is selected, merged+dirty is
        # flagged, unmerged and protected lane worktrees are ignored, and an
        # empty unregistered directory is selected.
        $wtRepo = Join-Path $root 'wt-repo'
        New-Item -ItemType Directory -Force -Path $wtRepo | Out-Null
        & git -C $wtRepo init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $wtRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $wtRepo add -- base.txt
        & git -C $wtRepo commit -q -m 'base'
        $wtRoot = Join-Path $wtRepo '.worktrees'
        New-Item -ItemType Directory -Force -Path $wtRoot | Out-Null
        function Add-MergedWorktree {
            param([string]$Name, [switch]$Dirty)
            $path = Join-Path $wtRoot $Name
            & git -C $wtRepo worktree add -q -b "feat/$Name" $path 2>$null
            Set-Content -LiteralPath (Join-Path $path "$Name.txt") -Value $Name -Encoding utf8
            & git -C $path add -- "$Name.txt"
            & git -C $path commit -q -m "$Name work"
            & git -C $wtRepo merge -q --ff-only "feat/$Name" 2>$null
            & git -C $wtRepo update-ref refs/remotes/origin/main HEAD
            if ($Dirty) { Set-Content -LiteralPath (Join-Path $path 'untracked.txt') -Value 'u' -Encoding utf8 }
        }
        Add-MergedWorktree 'merged-clean'
        Add-MergedWorktree 'merged-dirty' -Dirty
        Add-MergedWorktree 'lane1'
        $unmergedPath = Join-Path $wtRoot 'unmerged'
        & git -C $wtRepo worktree add -q -b feat/unmerged $unmergedPath 2>$null
        Set-Content -LiteralPath (Join-Path $unmergedPath 'wip.txt') -Value 'w' -Encoding utf8
        & git -C $unmergedPath add -- wip.txt
        & git -C $unmergedPath commit -q -m 'unmerged work'
        New-Item -ItemType Directory -Force -Path (Join-Path $wtRoot 'empty-stale') | Out-Null

        $savedPrimary = $Primary
        $savedGh = $script:GhAvailable
        $savedMerged = $script:MergedByAncestry
        try {
            $Primary = $wtRepo
            $script:GhAvailable = $false
            $script:MergedByAncestry = $null
            $wts = @(Get-Worktrees)
            $keepPaths = @((Join-Path $wtRoot 'lane1'))
            $other = Join-Path $wtRoot 'other'
            $entries = @(Get-MergedAdHocWorktreeEntries -Worktrees $wts -PrimaryRoot $wtRepo -Current $other -KeepPaths $keepPaths)
            $names = @($entries | ForEach-Object { Split-Path -Leaf $_.Path } | Sort-Object)
            if (($names -join ',') -ne 'merged-clean,merged-dirty') {
                throw "self-test: unexpected merged ad-hoc worktrees: $($names -join ',')"
            }
            if (-not (($entries | Where-Object { (Split-Path -Leaf $_.Path) -eq 'merged-dirty' }).Dirty)) {
                throw 'self-test: merged-dirty was not flagged dirty'
            }
            if (($entries | Where-Object { (Split-Path -Leaf $_.Path) -eq 'merged-clean' }).Dirty) {
                throw 'self-test: merged-clean was flagged dirty'
            }
            $emptyDirs = @(Get-EmptyAdHocWorktreeDirs -PrimaryRoot $wtRepo -Current $other -KeepPaths $keepPaths `
                    -RegisteredPaths @($wts | ForEach-Object { $_.Path }))
            $emptyNames = @($emptyDirs | ForEach-Object { Split-Path -Leaf $_ } | Sort-Object)
            if (($emptyNames -join ',') -ne 'empty-stale') {
                throw "self-test: unexpected empty ad-hoc dirs: $($emptyNames -join ',')"
            }
        } finally {
            $script:GhAvailable = $savedGh
            $script:MergedByAncestry = $savedMerged
            $Primary = $savedPrimary
        }
        Write-Host 'cleanup-local self-test passed.'
    } finally {
        try {
            Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
        } finally {
            foreach ($name in $savedGitEnv.Keys) {
                [Environment]::SetEnvironmentVariable($name, $savedGitEnv[$name])
            }
        }
    }
}

function Show-RegistrationState {
    Write-Host ''
    Write-Host 'Registration and DSN verification'
    $key = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc'
    $release = Get-Norm (Join-Path $Primary 'target\release')
    if (Test-Path $key) {
        $props = Get-ItemProperty -Path $key
        Write-Host "  Setup:        $($props.Setup)"
        Write-Host "  SetupSchema:  $($props.SetupSchema)"
        foreach ($name in 'Setup', 'SetupSchema') {
            $value = $props.$name
            if (-not $value) {
                Write-Warning "$name is not set on $key."
            } elseif (-not (Test-Under $value $release)) {
                Write-Warning "$name does not point under $release (found $value)."
            }
        }
    } else {
        Write-Warning "Driver key $key not found."
    }
    try {
        $drivers = @(Get-OdbcDriver -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'flex-odbc' })
        Write-Host "  ODBC drivers:  $($drivers.Count) matching flex-odbc"
    } catch {
        Write-Warning "Get-OdbcDriver failed: $_"
    }
    try {
        $dsns = @(Get-OdbcDsn -ErrorAction SilentlyContinue | Where-Object { $_.DriverName -eq 'flex-odbc' })
        $names = @($dsns | ForEach-Object { $_.Name })
        Write-Host "  User DSNs:     $(if ($names.Count) { $names -join ', ' } else { 'none' })"
    } catch {
        Write-Warning "Get-OdbcDsn failed: $_"
    }
}

function Show-Summary {
    Write-Host ''
    Write-Host 'Summary'
    $removedText = if ($Removed.Count) { $Removed -join '; ' } elseif ($Planned.Count) { "planned: $($Planned -join '; ')" } else { 'none' }
    Write-Host "  removed:  $removedText"
    Write-Host "  kept:     $($Keep.Count) protected paths"
    $prunedText = if ($Pruned.Count) { $Pruned -join ', ' } elseif ($PlannedBranches.Count) { "planned: $($PlannedBranches -join ', ')" } else { 'none' }
    Write-Host "  pruned:   $prunedText"
    if (-not $SkipTargets) {
        if ($PlanOnly) {
            Write-Host "  target:   would free $(Format-Size $TargetPlanned)"
        } else {
            Write-Host "  target:   freed $(Format-Size $TargetFreed)"
        }
    }
    Write-Host "  skipped:  $(if ($Skipped.Count) { $Skipped -join '; ' } else { 'none' })"
}

if ($SelfTest) {
    Invoke-SelfTest
    return
}

$Primary = Get-Norm (Get-PrimaryWorktree)
$CurrentWorktree = Get-Norm (& git rev-parse --show-toplevel)
$Keep = @($KeepRelative | ForEach-Object { Get-Norm (Join-Path $Primary $_) })
$script:GhAvailable = [bool](Get-Command gh -ErrorAction SilentlyContinue)
$script:MergedByAncestry = $null

$WorktreeTargets = @(@('.worktrees\configdsn-add', '.worktrees\build-register') |
    ForEach-Object { Join-Path $Primary $_ })
$PathTargets = @(@(
    'target\local-setup'
    'target\arch-review-snapshot'
    '.local\scratch'
) | ForEach-Object { Join-Path $Primary $_ })
$PathTargets += @(Get-ChildItem -Path (Join-Path $Primary 'target\register-*') -Force -ErrorAction SilentlyContinue |
    Select-Object -ExpandProperty FullName)
$OldLogStamps = @(Get-OldLogStamps -Root (Join-Path $Primary '.local\test-fast-logs') -Keep $KeepLogStamps)
$QueueMigrated = Test-Path -LiteralPath (Join-Path $Primary '.local\queue\tasks.json')
$KeepQueueChild = -not $QueueMigrated

$AllWorktrees = @(Get-WorktreePaths)
if ($Worktree.Count -gt 0) {
    $SelectedWorktrees = @($AllWorktrees | Where-Object {
        $path = $_
        $leaf = Split-Path -Leaf $path
        @($Worktree | Where-Object {
            $want = $_
            $full = try { Get-Norm $want } catch { $want }
            $want -ieq $leaf -or $want -ieq $path -or $full -ieq $path
        }).Count -gt 0
    })
    if ($SelectedWorktrees.Count -eq 0) {
        throw "No worktree matches -Worktree $($Worktree -join ', '). Known: $(($AllWorktrees | ForEach-Object { Split-Path -Leaf $_ }) -join ', ')."
    }
} else {
    $SelectedWorktrees = $AllWorktrees
}

$Worktrees = @(Get-Worktrees)
$WorktreeBranchMap = @{}
foreach ($entry in $Worktrees) {
    if ($entry.Branch -and -not $WorktreeBranchMap.ContainsKey($entry.Branch)) {
        $WorktreeBranchMap[$entry.Branch] = $entry.Path
    }
}
$LocalBranches = @(& git -C $Primary for-each-ref --format='%(refname:short)' 'refs/heads/feat/' 'refs/heads/fix/' |
    Where-Object { $_ })

$AdHocEntries = @(Get-MergedAdHocWorktreeEntries -Worktrees $Worktrees -PrimaryRoot $Primary -Current $CurrentWorktree -KeepPaths $Keep)
foreach ($entry in $AdHocEntries) {
    if ($entry.Dirty) {
        $Skipped.Add("$($entry.Path) (dirty merged worktree; commit or discard changes first)")
        Write-Warning "$($entry.Path) is merged ($($entry.Detail)) but has uncommitted changes; skipping its removal."
        continue
    }
    if ($WorktreeTargets -notcontains $entry.Path) { $WorktreeTargets += $entry.Path }
}
$EmptyAdHocDirs = @(Get-EmptyAdHocWorktreeDirs -PrimaryRoot $Primary -Current $CurrentWorktree -KeepPaths $Keep `
        -RegisteredPaths @($Worktrees | ForEach-Object { $_.Path }))
$PathTargets += $EmptyAdHocDirs

Write-Host "Primary worktree: $Primary"
Write-Host 'Plan:'
if (-not $RegisterOnly) {
    foreach ($target in $WorktreeTargets) { Write-Host "  remove worktree $target" }
    foreach ($target in $PathTargets) { Write-Host "  remove path     $target" }
    foreach ($stamp in $OldLogStamps) { Write-Host "  remove path     $($stamp.FullName)" }
    if (-not $SkipTargets) {
        $targetVerb = if ($CleanTarget) { 'clean target' } else { 'prune target' }
        $targetNames = ($SelectedWorktrees | ForEach-Object { Split-Path -Leaf $_ }) -join ', '
        Write-Host "  $targetVerb  $targetNames"
    }
}
if ($Register -or $RegisterOnly) { Write-Host "  register        scripts\build-sdk.ps1 -Register from $Primary" }
if (-not $NoPruneBranches) {
    if ($PruneBranch.Count) {
        Write-Host "  prune branches  $($PruneBranch -join ', ')"
    } else {
        Write-Host '  prune branches  merged local feat/* and fix/* branches'
    }
}
Write-Host 'Keep list:'
foreach ($keepPath in $Keep) { Write-Host "  $keepPath" }

$refusals = [System.Collections.Generic.List[string]]::new()
$branch = (& git -C $Primary rev-parse --abbrev-ref HEAD).Trim()
if ($branch -ne 'main') {
    $refusals.Add("primary worktree is on '$branch', not 'main'")
}
$dirty = @(& git -C $Primary status --porcelain)
if ($dirty.Count -gt 0) {
    $refusals.Add('primary worktree is not clean')
}
$liveLanes = @(Get-LiveLaneState)
foreach ($live in $liveLanes) {
    if ($Register -or $RegisterOnly) {
        $refusals.Add($live)
    } else {
        Write-Host "  active lane: $live (protected by the keep list; cleanup continues)"
    }
}
$driverKey = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc'
if (-not ($Register -or $RegisterOnly)) {
    $registered = $null
    $readFailed = $false
    try {
        if (Test-Path $driverKey) {
            $registered = Get-ItemProperty -Path $driverKey
        }
    } catch {
        Write-Warning "Could not read $driverKey`: $_"
        $readFailed = $true
    }
    if ($readFailed) {
        $refusals.Add("could not read registered Setup/SetupSchema from $driverKey; pass -Register (or -RegisterOnly) to re-point registration first")
    } elseif ($registered) {
        foreach ($name in 'Setup', 'SetupSchema') {
            $value = $registered.$name
            if (-not $value) { continue }
            foreach ($target in @($WorktreeTargets) + @($PathTargets)) {
                if (Test-Under $value $target) {
                    $refusals.Add("registered $name points into removal target $target; pass -Register (or -RegisterOnly) to re-point registration at the primary target\release first")
                    break
                }
            }
        }
    }
}
if ($refusals.Count -gt 0) {
    $message = "Cleanup refused: $($refusals -join '; '). " +
        "Check out 'main' in $Primary and make it clean; stop the lanes before -Register; " +
        'or pass -Force to downgrade this to a warning.'
    if ($Force -or $PlanOnly) {
        Write-Warning $message
    } else {
        throw $message
    }
}

Write-Host ''
Write-Host 'Local feat/* and fix/* branches:'
foreach ($localBranch in $LocalBranches) {
    $where = if ($WorktreeBranchMap.ContainsKey($localBranch)) {
        "checked out at $($WorktreeBranchMap[$localBranch])"
    } else {
        'not checked out'
    }
    $merged = Get-MergedInfo $localBranch
    Write-Host ("  {0}  [{1}; {2}]" -f $localBranch, $where, $merged.Detail)
}
if (-not $LocalBranches.Count) { Write-Host '  (none)' }

if ($Register -or $RegisterOnly) {
    $buildScript = Join-Path $Primary 'scripts\build-sdk.ps1'
    if ($PlanOnly) {
        Write-Host "[WhatIf] Would run: $buildScript -Register"
    } else {
        Write-Host "Registering the driver from $Primary ..."
        $pwsh = (Get-Command pwsh).Source
        $argumentLine = '-NoProfile -ExecutionPolicy Bypass -File "{0}" -Register' -f $buildScript
        $process = Start-Process -FilePath $pwsh -ArgumentList $argumentLine `
            -WorkingDirectory $Primary -NoNewWindow -Wait -PassThru
        if ($process.ExitCode -ne 0) {
            throw "build-sdk.ps1 -Register failed with exit code $($process.ExitCode)."
        }
    }
}

if ($RegisterOnly) {
    Show-RegistrationState
    Show-Summary
    return
}

foreach ($target in $WorktreeTargets) {
    Remove-WorktreeTarget -Cmdlet $PSCmdlet -Path $target
}
foreach ($target in $PathTargets) {
    Remove-PathTarget -Cmdlet $PSCmdlet -Path $target
}
foreach ($stamp in $OldLogStamps) {
    Remove-PathTarget -Cmdlet $PSCmdlet -Path $stamp.FullName
}

$TargetRows = [System.Collections.Generic.List[object]]::new()
$TargetFreed = [int64]0
$TargetPlanned = [int64]0
if (-not $SkipTargets) {
    if (-not $QueueMigrated -and (Test-Path -LiteralPath (Join-Path $Primary 'target\queue'))) {
        Write-Warning 'Legacy target\queue is kept because .local\queue\tasks.json does not exist; move target\queue to .local\queue first.'
    }
    $activeBuilds = @(Get-ActiveBuildProcesses)
    if ($activeBuilds.Count -gt 0) {
        $pids = ($activeBuilds | ForEach-Object { "$($_.Name) pid $($_.ProcessId)" }) -join ', '
        Write-Warning "cargo or rustc is running ($pids); no target was touched. Rerun when the build is idle."
    } else {
        $removeIncremental = -not $KeepIncremental
        $verb = if ($CleanTarget) { 'Remove whole target' } else { 'Prune stale build units' }
        foreach ($wt in $SelectedWorktrees) {
            $users = @(Get-TargetUsingProcesses $wt)
            if ($users.Count -gt 0) {
                $pids = ($users | ForEach-Object { "$($_.Name) pid $($_.ProcessId)" }) -join ', '
                Write-Warning "Skipping target of $wt`: it is in use ($pids)."
                continue
            }
            $proceed = if ($PlanOnly) { $false } else { $PSCmdlet.ShouldProcess($wt, $verb) }
            $row = Invoke-WorktreeClean -WorktreePath $wt -KeepGenerations $KeepGenerations `
                -RemoveIncremental:$removeIncremental -WholeTarget:$CleanTarget `
                -KeepQueueChild:$KeepQueueChild -PlanOnly:(-not $proceed)
            $TargetRows.Add($row)
        }
        foreach ($row in $TargetRows) {
            $leaf = Split-Path -Leaf $row.Worktree
            if (-not $row.Present) {
                Write-Host ("  target {0,-16} no target" -f $leaf)
                continue
            }
            foreach ($skip in $row.Skipped) { Write-Warning "Skipped $skip" }
            $before = Format-Size $row.BeforeBytes
            if ($row.PlanOnly) {
                if ($row.PlannedBytes -eq 0) {
                    Write-Host ("  target {0,-16} {1}  nothing to remove" -f $leaf, $before)
                    continue
                }
                $detail = if ($CleanTarget) {
                    'whole target'
                } else {
                    $parts = @()
                    if ($row.PlannedDirs -gt 0) { $parts += "$($row.PlannedDirs) build dir(s)" }
                    if ($row.PlannedStray -gt 0) { $parts += "$($row.PlannedStray) stray entry(ies)" }
                    if ($row.PlannedIncremental) { $parts += "incremental ($(Format-Size $row.IncrementalBytes))" }
                    $parts -join ' + '
                }
                Write-Host ("  target {0,-16} {1} -> {2}  would free {3} ({4})" -f $leaf, $before, (Format-Size $row.AfterBytes), (Format-Size $row.PlannedBytes), $detail)
                $TargetPlanned += $row.PlannedBytes
            } elseif ($row.RemovedBytes -gt 0) {
                $detail = if ($CleanTarget) {
                    'whole target'
                } else {
                    $parts = @()
                    if ($row.RemovedDirs -gt 0) { $parts += "$($row.RemovedDirs) build dir(s)" }
                    if ($row.RemovedStray -gt 0) { $parts += "$($row.RemovedStray) stray entry(ies)" }
                    if ($row.RemovedIncremental) { $parts += "incremental ($(Format-Size $row.IncrementalBytes))" }
                    $parts -join ' + '
                }
                Write-Host ("  target {0,-16} {1} -> {2}  freed {3} ({4})" -f $leaf, $before, (Format-Size $row.AfterBytes), (Format-Size $row.RemovedBytes), $detail)
                $TargetFreed += $row.RemovedBytes
            } else {
                Write-Host ("  target {0,-16} {1}  nothing to remove" -f $leaf, $before)
            }
        }
    }
}

# Re-read worktrees: a removed worktree no longer checks out its branch.
$Worktrees = @(Get-Worktrees)
$WorktreeBranchMap = @{}
foreach ($entry in $Worktrees) {
    if ($entry.Branch -and -not $WorktreeBranchMap.ContainsKey($entry.Branch)) {
        $WorktreeBranchMap[$entry.Branch] = $entry.Path
    }
}

if (-not $NoPruneBranches) {
    $explicit = $PruneBranch.Count -gt 0
    $candidates = if ($explicit) { $PruneBranch } else { $LocalBranches }
    foreach ($prune in $candidates) {
        if ($prune -eq 'main') {
            Write-Warning "Refusing to delete 'main'."
            continue
        }
        if ($LocalBranches -notcontains $prune) {
            Write-Warning "'$prune' is not a local feat/* or fix/* branch; skipped."
            continue
        }
        if ($WorktreeBranchMap.ContainsKey($prune)) {
            if ($explicit) { Write-Warning "'$prune' is checked out at $($WorktreeBranchMap[$prune]); skipped." }
            continue
        }
        $merged = Get-MergedInfo $prune
        if (-not $merged.Merged) {
            if ($explicit) { Write-Warning "'$prune' is not confirmed merged ($($merged.Detail)); skipped." }
            continue
        }
        if ($PSCmdlet.ShouldProcess($prune, 'git branch -D')) {
            try {
                & git -C $Primary branch -D $prune 2>$null | Out-Null
                if ($LASTEXITCODE -eq 0) {
                    $Pruned.Add($prune)
                } else {
                    Write-Warning "git branch -D '$prune' failed."
                }
            } catch {
                Write-Warning "git branch -D '$prune' failed: $_"
            }
        } elseif ($PlanOnly) {
            $PlannedBranches.Add($prune)
        }
    }
}

if ($PlanOnly) {
    Write-Host ''
    Write-Host '[WhatIf] No build, registry write, removal, or branch delete ran.'
}
Show-RegistrationState
Show-Summary
