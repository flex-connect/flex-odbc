#requires -Version 7
<#
.SYNOPSIS
Clean up leftover local worktrees, target scratch state, and stale `feat/*`
branches in the primary checkout.

.DESCRIPTION
Run from any worktree; the script resolves the primary worktree from
`git worktree list --porcelain` and acts only there. It refuses to act unless
that primary is on `main` with an empty `git status --porcelain`. A live queue
runner or claimed task does not block cleanup of unrelated worktrees, paths, and
branches: the hard-coded keep list protects lane state, and the lanes are
reported. `-Register` and `-RegisterOnly` still refuse while a lane is live,
because re-pointing the machine-wide driver registration can disrupt a lane's
tests. `-Force` downgrades the refusals to loud warnings.

Registration currently points at a worktree this script removes, so it is
re-pointed first: `-Register` runs `scripts/build-sdk.ps1 -Register` from the
primary root (that script self-elevates), and `-RegisterOnly` does only that.
After cleanup the script reports the registered driver, DSNs, and the `Setup` /
`SetupSchema` values, flagging any that do not point under the primary
`target\release`.

Every removal goes through ShouldProcess, so `-WhatIf` prints the plan, the keep
list, and the branch states without building, writing the registry, removing
anything, or deleting a branch. `-PruneBranch` removes only the named local
`feat/*` branches, only when a merged PR (or, without `gh`, main ancestry)
confirms the merge and no worktree has the branch checked out.

.NOTES
Never removes a lane worktree (`.worktrees\lane1`, `.worktrees\lane2`), the
shared `target\queue\tasks.json` and its lock, the queue logs, or the architect
checkpoints. Squash-merged branches are not ancestry-merged, so the `gh`
fallback cannot see them.
#>
[CmdletBinding(SupportsShouldProcess)]
param(
    # Re-point registration from the primary root before cleaning up.
    [switch]$Register,
    # Re-point registration and exit without any cleanup.
    [switch]$RegisterOnly,
    # Downgrade the primary-branch, clean-tree, and active-lane refusals to warnings.
    [switch]$Force,
    # Local feat/* branches to delete after confirming they are merged and unchecked out.
    [string[]]$PruneBranch = @()
)
$ErrorActionPreference = 'Stop'

$KeepRelative = @(
    '.worktrees\lane1'
    '.worktrees\lane2'
    'target\queue\tasks.json'
    'target\queue\tasks.json.lock'
    'target\queue\logs'
    'target\queue\architect-checkpoint.ps1'
    'target\queue\locked-checkpoint.ps1'
)

$Removed = [System.Collections.Generic.List[string]]::new()
$Planned = [System.Collections.Generic.List[string]]::new()
$Skipped = [System.Collections.Generic.List[string]]::new()
$Pruned = [System.Collections.Generic.List[string]]::new()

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
    $tasksPath = Join-Path $Primary 'target\queue\tasks.json'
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
    } elseif ($WhatIfPreference) {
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
    } elseif ($WhatIfPreference) {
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
    Write-Host "  pruned:   $(if ($Pruned.Count) { $Pruned -join ', ' } else { 'none' })"
    Write-Host "  skipped:  $(if ($Skipped.Count) { $Skipped -join '; ' } else { 'none' })"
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
    'target\queue\append-grpc-tasks.ps1'
    'target\queue\append-lane2-tasks.ps1'
    'target\queue\grpc-tasks.json'
    'target\queue\lane2-tasks.json'
    'target\queue\record-merged-prs.ps1'
) | ForEach-Object { Join-Path $Primary $_ })
$PathTargets += @(Get-ChildItem -Path (Join-Path $Primary 'target\register-*') -Force -ErrorAction SilentlyContinue |
    Select-Object -ExpandProperty FullName)

$Worktrees = @(Get-Worktrees)
$WorktreeBranchMap = @{}
foreach ($entry in $Worktrees) {
    if ($entry.Branch -and -not $WorktreeBranchMap.ContainsKey($entry.Branch)) {
        $WorktreeBranchMap[$entry.Branch] = $entry.Path
    }
}
$FeatBranches = @(& git -C $Primary for-each-ref --format='%(refname:short)' 'refs/heads/feat/' |
    Where-Object { $_ })

Write-Host "Primary worktree: $Primary"
Write-Host 'Plan:'
if (-not $RegisterOnly) {
    foreach ($target in $WorktreeTargets) { Write-Host "  remove worktree $target" }
    foreach ($target in $PathTargets) { Write-Host "  remove path     $target" }
}
if ($Register -or $RegisterOnly) { Write-Host "  register        scripts\build-sdk.ps1 -Register from $Primary" }
if ($PruneBranch.Count) { Write-Host "  prune branches  $($PruneBranch -join ', ')" }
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
    if ($Force -or $WhatIfPreference) {
        Write-Warning $message
    } else {
        throw $message
    }
}

Write-Host ''
Write-Host 'Local feat/* branches:'
foreach ($featBranch in $FeatBranches) {
    $where = if ($WorktreeBranchMap.ContainsKey($featBranch)) {
        "checked out at $($WorktreeBranchMap[$featBranch])"
    } else {
        'not checked out'
    }
    $merged = Get-MergedInfo $featBranch
    Write-Host ("  {0}  [{1}; {2}]" -f $featBranch, $where, $merged.Detail)
}
if (-not $FeatBranches.Count) { Write-Host '  (none)' }

if ($Register -or $RegisterOnly) {
    $buildScript = Join-Path $Primary 'scripts\build-sdk.ps1'
    if ($WhatIfPreference) {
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

# Re-read worktrees: a removed worktree no longer checks out its branch.
$Worktrees = @(Get-Worktrees)
$WorktreeBranchMap = @{}
foreach ($entry in $Worktrees) {
    if ($entry.Branch -and -not $WorktreeBranchMap.ContainsKey($entry.Branch)) {
        $WorktreeBranchMap[$entry.Branch] = $entry.Path
    }
}

foreach ($prune in $PruneBranch) {
    if ($prune -eq 'main') {
        Write-Warning "Refusing to delete 'main'."
        continue
    }
    if ($FeatBranches -notcontains $prune) {
        Write-Warning "'$prune' is not a local feat/* branch; skipped."
        continue
    }
    if ($WorktreeBranchMap.ContainsKey($prune)) {
        Write-Warning "'$prune' is checked out at $($WorktreeBranchMap[$prune]); skipped."
        continue
    }
    $merged = Get-MergedInfo $prune
    if (-not $merged.Merged) {
        Write-Warning "'$prune' is not confirmed merged ($($merged.Detail)); skipped."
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
    }
}

if ($WhatIfPreference) {
    Write-Host ''
    Write-Host '[WhatIf] No build, registry write, removal, or branch delete ran.'
}
Show-RegistrationState
Show-Summary
