#requires -Version 7
<#
.SYNOPSIS
Free disk space in the cargo target directories of this repository's worktrees.

.DESCRIPTION
Prunes the two directories that grow without bound in a cargo target tree:

- Stale build-unit directories under target\<profile>\build\<package>\<hash>.
  Cargo keys a unit directory by a hash of the unit's metadata; when a
  dependency changes the hash changes and cargo writes a new directory, but the
  old one stays on disk. Each integration test is its own unit, so one rebuild
  of the test harness leaves roughly ninety directories behind. The unit key
  comes from the fingerprint file name (for example
  `test-integration-test-wire_evolution` or `lib-flex_odbc`); per
  (package, unit key) the newest -KeepGenerations directories are kept and the
  rest are removed. Directories without a fingerprint key are left alone.
- target\<profile>\incremental (unless -KeepIncremental), the incremental
  compilation cache.

With -WholeTarget the whole target directory of each selected worktree is
removed instead, except `target\queue`, which always holds the shared queue
state.

The script acts on every worktree listed by `git worktree list` (the primary
checkout and `.worktrees\*`), or only on the worktrees named by -Worktree. It
refuses to prune while a cargo or rustc process is running, and skips a
worktree whose target is in use by a running process (a test binary or sidecar
started from it). Removing a hash directory or the incremental cache never
breaks a build; it only makes the next build recompile the affected units.

-WhatIf prints the plan and totals without deleting anything.
-SelfTest runs an unprivileged self-test against a temporary directory.

.EXAMPLE
.\scripts\clean-targets.ps1 -WhatIf

.EXAMPLE
.\scripts\clean-targets.ps1

.EXAMPLE
.\scripts\clean-targets.ps1 -Worktree lane1 -WholeTarget -WhatIf
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    # Newest build-unit directories to keep per (package, unit key).
    [ValidateRange(1, 1000)]
    [int]$KeepGenerations = 1,
    # Keep target\<profile>\incremental.
    [switch]$KeepIncremental,
    # Remove the whole target directory of each selected worktree instead of
    # pruning stale build units and incremental caches.
    [switch]$WholeTarget,
    # Worktree leaf names or paths to act on; default is every worktree.
    [string[]]$Worktree = @(),
    # Run the selection self-test against a temporary directory and exit.
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'
$planOnly = [bool]$WhatIfPreference
# Clear the preference so nested cmdlets (Get-ChildItem, ForEach-Object) do not
# print a WhatIf line per item; deletions are gated on $planOnly below.
$WhatIfPreference = $false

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

function Invoke-WorktreeClean {
    param(
        [string]$WorktreePath,
        [int]$KeepGenerations,
        [switch]$RemoveIncremental,
        [switch]$WholeTarget,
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
        $queueBytes = Get-DirBytes $queueDir
        $result.PlannedDirs = 1
        $result.PlannedBytes = [Math]::Max([int64]0, $result.BeforeBytes - $queueBytes)
        if ($PlanOnly) {
            $result.AfterBytes = $queueBytes
            return $result
        }
        try {
            foreach ($child in Get-ChildItem -LiteralPath $target -Force -ErrorAction SilentlyContinue) {
                if ($child.Name -ieq 'queue') { continue }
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

function Get-WorktreePaths {
    $paths = [System.Collections.Generic.List[string]]::new()
    foreach ($line in (& git worktree list --porcelain 2>$null)) {
        if ($line -match '^worktree (.+)$') {
            $paths.Add(([IO.Path]::GetFullPath($Matches[1].Trim())).TrimEnd('\'))
        }
    }
    if ($paths.Count -eq 0) { throw 'No worktrees found; run from inside the flex-odbc repository.' }
    $paths
}

function Get-ActiveBuildProcesses {
    @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -in @('cargo.exe', 'rustc.exe') })
}

function Get-TargetUsingProcesses([string]$WorktreePath) {
    $target = ([IO.Path]::GetFullPath((Join-Path $WorktreePath 'target'))).TrimEnd('\')
    @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Where-Object {
        $_.ProcessId -ne $PID -and $_.ExecutablePath -and
        $_.ExecutablePath.StartsWith($target + '\', [StringComparison]::OrdinalIgnoreCase)
    })
}

function Invoke-SelfTest {
    $root = Join-Path ([IO.Path]::GetTempPath()) ('clean-targets-selftest-' + [Guid]::NewGuid().ToString('N'))
    try {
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

        $wholeRoot = Join-Path $root 'whole'
        New-Item -ItemType Directory -Force -Path (Join-Path $wholeRoot 'target\debug\build\pkg\hash\out') | Out-Null
        [IO.File]::WriteAllBytes((Join-Path $wholeRoot 'target\debug\build\pkg\hash\out\a.bin'), [byte[]]::new(10))
        New-Item -ItemType Directory -Force -Path (Join-Path $wholeRoot 'target\queue') | Out-Null
        Set-Content -LiteralPath (Join-Path $wholeRoot 'target\queue\tasks.json') -Value '{}'
        $wholePlan = Invoke-WorktreeClean -WorktreePath $wholeRoot -KeepGenerations 1 -WholeTarget -PlanOnly
        if ($wholePlan.PlannedDirs -ne 1 -or -not (Test-Path -LiteralPath (Join-Path $wholeRoot 'target'))) {
            throw 'self-test: WholeTarget PlanOnly changed the tree'
        }
        $wholeDone = Invoke-WorktreeClean -WorktreePath $wholeRoot -KeepGenerations 1 -WholeTarget
        if ($wholeDone.RemovedDirs -ne 1 -or (Test-Path -LiteralPath (Join-Path $wholeRoot 'target\debug')) -or
            -not (Test-Path -LiteralPath (Join-Path $wholeRoot 'target\queue\tasks.json'))) {
            throw 'self-test: WholeTarget did not remove the target or did not keep target\queue'
        }
        Write-Host 'clean-targets self-test passed.'
    } finally {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) {
    Invoke-SelfTest
    return
}

$allWorktrees = @(Get-WorktreePaths)
if ($Worktree.Count -gt 0) {
    $selected = @($allWorktrees | Where-Object {
        $path = $_
        $leaf = Split-Path -Leaf $path
        @($Worktree | Where-Object {
            $want = $_
            $full = try { [IO.Path]::GetFullPath($want).TrimEnd('\') } catch { $want }
            $want -ieq $leaf -or $want -ieq $path -or $full -ieq $path
        }).Count -gt 0
    })
    if ($selected.Count -eq 0) {
        throw "No worktree matches -Worktree $($Worktree -join ', '). Known: $(($allWorktrees | ForEach-Object { Split-Path -Leaf $_ }) -join ', ')."
    }
} else {
    $selected = $allWorktrees
}

$activeBuilds = @(Get-ActiveBuildProcesses)
if ($activeBuilds.Count -gt 0) {
    $pids = ($activeBuilds | ForEach-Object { "$($_.Name) pid $($_.ProcessId)" }) -join ', '
    Write-Warning "cargo or rustc is running ($pids); no target was touched. Rerun when the build is idle."
    return
}

$removeIncremental = -not $KeepIncremental
$verb = if ($WholeTarget) { 'Remove whole target' } else { 'Prune stale build units' }
$rows = [System.Collections.Generic.List[object]]::new()
foreach ($wt in $selected) {
    $users = @(Get-TargetUsingProcesses $wt)
    if ($users.Count -gt 0) {
        $pids = ($users | ForEach-Object { "$($_.Name) pid $($_.ProcessId)" }) -join ', '
        Write-Warning "Skipping $wt`: its target is in use ($pids)."
        continue
    }
    $proceed = if ($planOnly) { $false } else { $PSCmdlet.ShouldProcess($wt, $verb) }
    $rows.Add((Invoke-WorktreeClean -WorktreePath $wt -KeepGenerations $KeepGenerations `
                -RemoveIncremental:$removeIncremental -WholeTarget:$WholeTarget -PlanOnly:(-not $proceed)))
}

$totalPlanned = [int64]0
$totalRemoved = [int64]0
foreach ($row in $rows) {
    $leaf = Split-Path -Leaf $row.Worktree
    if (-not $row.Present) {
        Write-Host ("{0,-16} no target" -f $leaf)
        continue
    }
    foreach ($skip in $row.Skipped) { Write-Warning "Skipped $skip" }
    $before = Format-Size $row.BeforeBytes
    if ($row.PlanOnly) {
        if ($row.PlannedBytes -eq 0) {
            Write-Host ("{0,-16} {1}  nothing to remove" -f $leaf, $before)
            continue
        }
        $detail = if ($WholeTarget) {
            'whole target'
        } else {
            "$($row.PlannedDirs) build dir(s)" + $(if ($row.PlannedIncremental) { " + incremental ($(Format-Size $row.IncrementalBytes))" } else { '' })
        }
        Write-Host ("{0,-16} {1} -> {2}  would free {3} ({4})" -f $leaf, $before, (Format-Size $row.AfterBytes), (Format-Size $row.PlannedBytes), $detail)
        $totalPlanned += $row.PlannedBytes
    } elseif ($row.RemovedBytes -gt 0) {
        $detail = if ($WholeTarget) {
            'whole target'
        } else {
            "$($row.RemovedDirs) build dir(s)" + $(if ($row.RemovedIncremental) { " + incremental ($(Format-Size $row.IncrementalBytes))" } else { '' })
        }
        Write-Host ("{0,-16} {1} -> {2}  freed {3} ({4})" -f $leaf, $before, (Format-Size $row.AfterBytes), (Format-Size $row.RemovedBytes), $detail)
        $totalRemoved += $row.RemovedBytes
    } else {
        Write-Host ("{0,-16} {1}  nothing to remove" -f $leaf, $before)
    }
}

if ($planOnly) {
    Write-Host ''
    Write-Host ("Would free {0} in total." -f (Format-Size $totalPlanned))
} else {
    Write-Host ''
    Write-Host ("Freed {0} in total." -f (Format-Size $totalRemoved))
}
