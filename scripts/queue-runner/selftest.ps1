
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
    $queue = [pscustomobject]@{ tasks = @() }
    Assert-CwEqual (Get-CheckWaitMinutes $queue) 15 'setting-precedence' 'default when absent'
    $queue = [pscustomobject]@{ tasks = @(); check_wait_minutes = 12 }
    Assert-CwEqual (Get-CheckWaitMinutes $queue) 12 'setting-precedence' 'queue check_wait_minutes'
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

    # --- required-contexts-compared ----------------------------------------
    $missing = @(Get-MissingCheckContexts -Required @('Unit tests', 'Rust sample') -Reported @('Unit tests', 'Rust sample', 'Build'))
    Assert-CwEqual $missing.Count 0 'required-contexts-compared' 'extra reported checks are fine'
    $missing = @(Get-MissingCheckContexts -Required @('Unit tests', 'Rust sample', 'Driver Manager tier') -Reported @('Unit tests', 'Rust sample', 'Client simulator'))
    Assert-CwEqual ($missing -join ',') 'Driver Manager tier' 'required-contexts-compared' 'the absent context is named'
    $missing = @(Get-MissingCheckContexts -Required @() -Reported @('Build'))
    Assert-CwEqual $missing.Count 0 'required-contexts-compared' 'no requirements means nothing is missing'
    $missing = @(Get-MissingCheckContexts -Required @('Build') -Reported @())
    Assert-CwEqual ($missing -join ',') 'Build' 'required-contexts-compared' 'an empty rollup misses every context'
    Write-Host 'PASS required-contexts-compared'

    # --- stale-base-refresh-decision ---------------------------------------
    $decision = Get-StaleBaseRefreshDecision -Behind $true -AttemptsUsed 0
    Assert-CwEqual $decision.Action 'update' 'stale-base-refresh-decision' 'behind and not attempted updates'
    Assert-CwTrue ([bool]$decision.Update) 'stale-base-refresh-decision' 'behind and not attempted must set Update'
    $decision = Get-StaleBaseRefreshDecision -Behind $false -AttemptsUsed 0
    Assert-CwEqual $decision.Action 'fail' 'stale-base-refresh-decision' 'up to date fails without an update'
    Assert-CwTrue (-not $decision.Update) 'stale-base-refresh-decision' 'up to date must not update'
    $decision = Get-StaleBaseRefreshDecision -Behind $true -AttemptsUsed 1
    Assert-CwEqual $decision.Action 'fail' 'stale-base-refresh-decision' 'a second failure fails without a second update'
    Assert-CwTrue (-not $decision.Update) 'stale-base-refresh-decision' 'an already-attempted branch must not update again'
    Write-Host 'PASS stale-base-refresh-decision'

    # --- stale-base-update-fails -------------------------------------------
    $calls = @{ Update = 0; FastForward = 0 }
    $updateProbe = { $calls.Update = $calls.Update + 1; [pscustomobject]@{ Output = @('update-branch: boom'); Code = 1 } }
    $fastForward = { $calls.FastForward = $calls.FastForward + 1; [pscustomobject]@{ Output = @(); Code = 0 } }
    $refresh = Invoke-StaleBaseRefresh -PrNumber '42' -Branch 'fix/stale' -UpdateProbe $updateProbe -FastForward $fastForward
    Assert-CwTrue (-not $refresh.Ok) 'stale-base-update-fails' 'a failed update fails the refresh'
    Assert-CwTrue ($refresh.Message -match 'boom') 'stale-base-update-fails' 'the update error is carried'
    Assert-CwEqual $calls.Update 1 'stale-base-update-fails' 'the update probe runs once, no retry'
    Assert-CwEqual $calls.FastForward 0 'stale-base-update-fails' 'no fast-forward after a failed update'
    $calls = @{ Update = 0; FastForward = 0 }
    $updateProbe = { $calls.Update = $calls.Update + 1; [pscustomobject]@{ Output = @('updated'); Code = 0 } }
    $fastForward = { $calls.FastForward = $calls.FastForward + 1; [pscustomobject]@{ Output = @('cannot fast-forward'); Code = 1 } }
    $refresh = Invoke-StaleBaseRefresh -PrNumber '42' -Branch 'fix/stale' -UpdateProbe $updateProbe -FastForward $fastForward
    Assert-CwTrue (-not $refresh.Ok) 'stale-base-update-fails' 'a failed fast-forward fails the refresh'
    Assert-CwTrue ($refresh.Message -match 'cannot fast-forward') 'stale-base-update-fails' 'the fast-forward error is carried'
    Assert-CwEqual $calls.Update 1 'stale-base-update-fails' 'the update probe runs once, no retry'
    Assert-CwEqual $calls.FastForward 1 'stale-base-update-fails' 'the fast-forward runs once, no retry'
    $refresh = Invoke-StaleBaseRefresh -PrNumber '42' -Branch 'fix/stale' -UpdateProbe { [pscustomobject]@{ Output = @(); Code = 0 } } -FastForward { [pscustomobject]@{ Output = @(); Code = 0 } }
    Assert-CwTrue ($refresh.Ok) 'stale-base-update-fails' 'a clean update succeeds'
    Assert-CwTrue ($refresh.Detail -match 'behind origin/main') 'stale-base-update-fails' 'the success detail names the stale base'
    Write-Host 'PASS stale-base-update-fails'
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

    function New-RbTask([string]$Id, [int]$Lane, [string]$Status, $Touches, [string[]]$DependsOn = @(), [int]$Attempts = 0) {
        $task = [pscustomobject]@{ id = $Id; status = $Status; queue = $Lane; stage = 'new'; attempts = $Attempts }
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

    # --- retry-before-fresh -------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'fresh' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'retry' 2 'pending' @('sdk/b.rs') @() 1)
    )
    $pick = Get-RunnableTask $q 2
    Assert-RbEqual $pick.id 'retry' 'retry-before-fresh' 'a pending retry is claimed before a fresh task'
    Write-Host 'PASS retry-before-fresh'

    # --- fresh-when-no-retry ------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'fresh' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'other' 2 'pending' @('sdk/b.rs'))
    )
    $pick = Get-RunnableTask $q 2
    Assert-RbEqual $pick.id 'fresh' 'fresh-when-no-retry' 'queue order is kept when no task is a retry'
    Write-Host 'PASS fresh-when-no-retry'

    # --- retry-blocked-by-dependency ----------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'fresh' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'retry' 2 'pending' @('sdk/b.rs') @('dep') 1),
        (New-RbTask 'dep' 1 'pending' @('sdk/c.rs'))
    )
    $pick = Get-RunnableTask $q 2
    Assert-RbEqual $pick.id 'fresh' 'retry-blocked-by-dependency' 'a retry whose dependency is unfinished is skipped'
    Write-Host 'PASS retry-blocked-by-dependency'

    # --- retry-other-lane-ignored -------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'fresh' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'retry' 1 'pending' @('sdk/b.rs') @() 1)
    )
    $pick = Get-RunnableTask $q 2
    Assert-RbEqual $pick.id 'fresh' 'retry-other-lane-ignored' 'a retry in another lane is not claimed'
    Write-Host 'PASS retry-other-lane-ignored'

    # --- retry-not-pending --------------------------------------------------
    $q = New-RbQueue @(
        (New-RbTask 'fresh' 2 'pending' @('sdk/a.rs')),
        (New-RbTask 'retry' 2 'blocked' @('sdk/b.rs') @() 1)
    )
    $pick = Get-RunnableTask $q 2
    Assert-RbEqual $pick.id 'fresh' 'retry-not-pending' 'a blocked retry is not claimed'
    Write-Host 'PASS retry-not-pending'
}

# Deterministic lane-worktree cases: a throwaway repo under %TEMP%, no queue
# file and no network.
function Invoke-LaneWorktreeSelfTests {
    function Assert-LaneTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    $savedRoot = $script:RepoRoot
    $savedPrimaryRoot = $script:PrimaryRoot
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
        Set-Content -LiteralPath (Join-Path $repo '.gitignore') -Value @('.claude/settings.local.json', '.worktrees/') -Encoding utf8
        & git -C $repo add README.md .gitignore
        & git -C $repo -c user.name=test -c user.email=test@example.com commit -qm init
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'commit' 'git commit failed'
        & git -C $repo branch -M main
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'branch-main' 'git branch -M main failed'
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

        # --- primary-main-sync ------------------------------------------------
        # A second clone advances origin/main; the primary checkout's main
        # follows it when clean and on main.
        $other = Join-Path $temp 'other'
        & git clone --quiet -b main $remote $other
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'primary-main-sync' 'git clone failed'
        Set-Content -LiteralPath (Join-Path $other 'README.md') -Value 'remote-1' -Encoding utf8
        & git -C $other add README.md
        & git -C $other -c user.name=test -c user.email=test@example.com commit -qm 'remote 1'
        & git -C $other push --quiet origin HEAD:main
        Assert-LaneTrue ($LASTEXITCODE -eq 0) 'primary-main-sync' 'git push failed'
        $remoteTip = ([string](& git -C $other rev-parse HEAD)).Trim()
        $sync = Sync-PrimaryMain -Primary $repo
        Assert-LaneTrue ($sync.Status -eq 'updated') 'primary-main-sync' ("expected updated, got '{0}'" -f $sync.Status)
        Assert-LaneTrue (([string](& git -C $repo rev-parse HEAD)).Trim() -eq $remoteTip) 'primary-main-sync' 'primary main did not fast-forward to origin/main'
        $sync = Sync-PrimaryMain -Primary $repo
        Assert-LaneTrue ($sync.Status -eq 'current') 'primary-main-sync' ("expected current, got '{0}'" -f $sync.Status)
        Write-Host 'PASS primary-main-sync'

        # A dirty primary on main is left alone.
        Set-Content -LiteralPath (Join-Path $other 'README.md') -Value 'remote-2' -Encoding utf8
        & git -C $other add README.md
        & git -C $other -c user.name=test -c user.email=test@example.com commit -qm 'remote 2'
        & git -C $other push --quiet origin HEAD:main
        $remoteTip2 = ([string](& git -C $other rev-parse HEAD)).Trim()
        Set-Content -LiteralPath (Join-Path $repo 'README.md') -Value 'dirty' -Encoding utf8
        $sync = Sync-PrimaryMain -Primary $repo
        Assert-LaneTrue ($sync.Status -eq 'skipped') 'primary-main-sync-dirty' ("expected skipped, got '{0}'" -f $sync.Status)
        Assert-LaneTrue (([string](& git -C $repo rev-parse HEAD)).Trim() -ne $remoteTip2) 'primary-main-sync-dirty' 'a dirty primary main was moved'
        & git -C $repo checkout -- README.md
        Write-Host 'PASS primary-main-sync-dirty'

        # On another branch, the local main ref still fast-forwards without
        # touching the working tree.
        & git -C $repo checkout --quiet -b other-branch
        $sync = Sync-PrimaryMain -Primary $repo
        Assert-LaneTrue ($sync.Status -eq 'updated') 'primary-main-sync-other-branch' ("expected updated, got '{0}'" -f $sync.Status)
        Assert-LaneTrue (([string](& git -C $repo rev-parse refs/heads/main)).Trim() -eq $remoteTip2) 'primary-main-sync-other-branch' 'local main did not fast-forward while on another branch'
        Assert-LaneTrue (([string](& git -C $repo rev-parse --abbrev-ref HEAD)).Trim() -eq 'other-branch') 'primary-main-sync-other-branch' 'the primary branch changed'
        & git -C $repo checkout --quiet main
        Write-Host 'PASS primary-main-sync-other-branch'

        # --- lane-environment-sync -------------------------------------------
        $savedScriptRoot = $script:ScriptRoot
        $savedRunnerPath = $script:RunnerScriptPath
        $savedHash = $script:RunnerScriptHash
        $savedRestartNotice = $script:LastRestartNoticeHash
        $savedSyncFailure = $script:LastSyncFailure
        $tempScripts = Join-Path $temp 'scripts'
        $tempSub = Join-Path $tempScripts 'queue-runner'
        New-Item -ItemType Directory -Path $tempSub -Force | Out-Null
        Copy-Item -LiteralPath $savedRunnerPath -Destination (Join-Path $tempScripts 'queue-runner.ps1')
        Copy-Item -LiteralPath (Join-Path $savedScriptRoot 'harness-invocation.ps1') -Destination (Join-Path $tempScripts 'harness-invocation.ps1')
        New-Item -ItemType Directory -Path (Join-Path $tempScripts 'tracking') -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $savedScriptRoot 'tracking\lib.ps1') -Destination (Join-Path $tempScripts 'tracking\lib.ps1')
        foreach ($file in (Get-ChildItem -LiteralPath (Join-Path $savedScriptRoot 'queue-runner') -Filter '*.ps1' -File)) {
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $tempSub $file.Name)
        }
        try {
            $script:ScriptRoot = $tempScripts
            $script:RunnerScriptPath = Join-Path $tempScripts 'queue-runner.ps1'
            $script:RunnerScriptHash = Get-RunnerScriptHash
            $script:PrimaryRoot = $repo
            $script:RepoRoot = $lane
            $script:LastRestartNoticeHash = ''
            $script:LastSyncFailure = ''
            Set-Content -LiteralPath $primarySettings -Value '{"env":{"A":"3"}}' -Encoding utf8
            $decision = Sync-LaneEnvironment
            Assert-LaneTrue ($decision -eq 'none') 'lane-environment-sync' ("expected none, got '{0}'" -f $decision)
            Assert-LaneTrue ((Get-Content -LiteralPath $copiedSettings -Raw) -match '"3"') 'lane-environment-sync' 'settings.local.json was not refreshed'
            Add-Content -LiteralPath (Join-Path $tempSub 'delivery.ps1') -Value '# changed'
            $decision = Sync-LaneEnvironment
            Assert-LaneTrue ($decision -eq 'reload') 'lane-environment-sync' ("expected reload, got '{0}'" -f $decision)
            Assert-LaneTrue ($script:RunnerScriptHash -eq (Get-RunnerScriptHash)) 'lane-environment-sync' 'the runner hash was not updated after reload'
            # A dirty primary with a changed script asks for a restart and keeps
            # the loaded hash so the change is still detected once it is clean.
            Add-Content -LiteralPath (Join-Path $tempSub 'delivery.ps1') -Value '# changed again'
            Set-Content -LiteralPath (Join-Path $repo 'README.md') -Value 'dirty' -Encoding utf8
            $loadedHash = $script:RunnerScriptHash
            $decision = Sync-LaneEnvironment
            Assert-LaneTrue ($decision -eq 'restart') 'lane-environment-sync' ("expected restart, got '{0}'" -f $decision)
            Assert-LaneTrue ($script:RunnerScriptHash -eq $loadedHash) 'lane-environment-sync' 'a restart decision must not advance the loaded hash'
            & git -C $repo checkout -- README.md
            $decision = Sync-LaneEnvironment
            Assert-LaneTrue ($decision -eq 'reload') 'lane-environment-sync' ("expected reload after the primary is clean, got '{0}'" -f $decision)
        } finally {
            $script:ScriptRoot = $savedScriptRoot
            $script:RunnerScriptPath = $savedRunnerPath
            $script:RunnerScriptHash = $savedHash
            $script:PrimaryRoot = $savedPrimaryRoot
            $script:RepoRoot = $savedRoot
            $script:LastRestartNoticeHash = $savedRestartNotice
            $script:LastSyncFailure = $savedSyncFailure
        }
        Write-Host 'PASS lane-environment-sync'

        # Local commits ahead of origin are not discarded.
        Set-Content -LiteralPath (Join-Path $repo 'local.txt') -Value 'local' -Encoding utf8
        & git -C $repo add local.txt
        & git -C $repo -c user.name=test -c user.email=test@example.com commit -qm 'local ahead'
        $localTip = ([string](& git -C $repo rev-parse HEAD)).Trim()
        $sync = Sync-PrimaryMain -Primary $repo
        Assert-LaneTrue ($sync.Status -eq 'current') 'primary-main-sync-ahead' ("expected current, got '{0}'" -f $sync.Status)
        Assert-LaneTrue (([string](& git -C $repo rev-parse HEAD)).Trim() -eq $localTip) 'primary-main-sync-ahead' 'a local commit ahead of origin was lost'
        Write-Host 'PASS primary-main-sync-ahead'
    } finally {
        $script:RepoRoot = $savedRoot
        $script:PrimaryRoot = $savedPrimaryRoot
        if (Test-Path -LiteralPath $repo) {
            & git -C $repo worktree remove --force $lane 2>$null
        }
        if (Test-Path -LiteralPath $temp) {
            Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

# Deterministic repair-replay cases: a throwaway repo under %TEMP% whose
# origin/<branch> carries a commit the local branch lacks. No queue file, gh,
# or network beyond the local bare repository.
function Invoke-RepairSelfTests {
    function Assert-RpTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-RpEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function New-RpCommit([string]$Repo, [string]$File, [string]$Content, [string]$Message) {
        Set-Content -LiteralPath (Join-Path $Repo $File) -Value $Content -Encoding utf8
        & git -C $Repo add $File
        & git -C $Repo -c user.name=test -c user.email=test@example.com commit -qm $Message
        if ($LASTEXITCODE -ne 0) { throw "FAIL repair-setup: git commit '$Message' failed" }
    }

    $savedRoot = $script:RepoRoot
    $savedQueuePath = $QueuePath
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-repair-' + [guid]::NewGuid().ToString('N'))
    $repo = Join-Path $temp 'repo'
    $remote = Join-Path $temp 'remote.git'
    $other = Join-Path $temp 'other'
    New-Item -ItemType Directory -Path $temp | Out-Null
    try {
        & git init --bare --quiet $remote
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-setup' 'git init --bare failed'
        & git --git-dir $remote symbolic-ref HEAD refs/heads/main
        & git init --quiet $repo
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-setup' 'git init failed'
        # The queue-runner self-test entry supplies commit identity and
        # core.autocrlf through the environment for throwaway repos.
        New-RpCommit $repo 'README.md' 'test' 'init'
        & git -C $repo remote add origin $remote
        & git -C $repo push --quiet -u origin HEAD:main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-setup' 'git push main failed'

        # The reviewed branch commit exists on both tips.
        & git -C $repo checkout -q -b fix/x
        New-RpCommit $repo 'reviewed.txt' 'reviewed' 'reviewed change'
        & git -C $repo push --quiet origin fix/x
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-setup' 'git push fix/x failed'
        $localTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()

        # Another session pushes a replay commit, so origin/fix/x is ahead of the
        # local branch; replaying from the local tip would omit that commit.
        & git clone --quiet $remote $other
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-setup' 'git clone failed'
        & git -C $other checkout -q fix/x
        New-RpCommit $other 'remote-only.txt' 'remote' 'remote-only replay'
        & git -C $other push --quiet origin fix/x
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-setup' 'git push remote-only failed'
        $remoteTip = ((& git -C $other rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue ($localTip -ne $remoteTip) 'repair-setup' 'the remote tip must be ahead of the local tip'

        $script:RepoRoot = $repo
        & git -C $repo fetch --quiet origin
        $plan = Get-RepairReplayPlan 'fix/x'
        Assert-RpTrue ([bool]$plan.Ok) 'repair-plan' ("the plan resolves (reason: {0})" -f $plan.Reason)
        Assert-RpEqual $plan.SourceTip $remoteTip 'repair-plan' 'the replay source is the remote tip'
        $subjects = @($plan.Subjects)
        Assert-RpTrue ($subjects -contains 'reviewed change') 'repair-plan' 'the shared commit is a reviewed subject'
        Assert-RpTrue ($subjects -contains 'remote-only replay') 'repair-plan' 'the remote-only commit is a reviewed subject'
        Write-Host 'PASS repair-plan'

        # Replay the plan's source exactly as the repair brief instructs; the
        # remote-only commit and the shared commit must survive.
        & git -C $repo checkout -q -B fix/x origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-replay' 'git checkout -B origin/main failed'
        $commits = @(& git -C $repo rev-list --reverse "origin/main..$($plan.SourceTip)")
        foreach ($commit in $commits) {
            $pick = @(& git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $commit 2>&1)
            if ($LASTEXITCODE -ne 0) {
                throw ("FAIL repair-replay: git cherry-pick {0} failed: {1}" -f $commit, (@($pick) -join ' '))
            }
        }
        $replayed = @(Get-BranchCommitSubjects 'fix/x')
        $missing = @(Get-MissingReplaySubjects -Reviewed $subjects -Replayed $replayed)
        Assert-RpEqual $missing.Count 0 'repair-replay' 'the replay carries every reviewed subject'
        Assert-RpTrue ($replayed -contains 'remote-only replay') 'repair-replay' 'the remote-only commit survives the replay'
        Write-Host 'PASS repair-replay'

        # Conflict repair is architect-led: the runner starts task-architect in
        # delivery-conflict-repair mode, and the architect spawns task-coder.
        $briefTask = [pscustomobject]@{ id = 'rb'; branch = 'feat/rb' }
        $repairBrief = Build-ArchitectConflictRepairBrief $briefTask '77' @('sdk/src/lib.rs') 'abc1234' '' $false
        Assert-RpTrue (Test-ArchitectConflictRepairBrief $repairBrief) 'repair-brief-agent' 'the brief names task-architect delivery repair'
        Assert-RpTrue ($repairBrief -match 'You are the task architect in delivery-conflict-repair mode') 'repair-brief-agent' 'the brief names the delivery mode'
        Assert-RpTrue ($repairBrief -match 'spawn task-coder in its delivery-conflict-repair') 'repair-brief-agent' 'the brief hands the merge repair to task-coder'
        Assert-RpTrue ($repairBrief -match 'Do not run git merge') 'repair-brief-agent' 'the brief forbids the coder from running git merge'
        Assert-RpTrue ($repairBrief -match 'git add') 'repair-brief-agent' 'the brief tells the coder to stage resolved files'
        Assert-RpTrue ($repairBrief -match 'commit the merge') 'repair-brief-agent' 'the brief tells the coder to commit the in-progress merge'
        Assert-RpTrue (-not ($repairBrief -match '(?m)^\s*\d+\.\s*git merge origin/main')) 'repair-brief-agent' 'the brief has no step that runs git merge origin/main'
        Assert-RpTrue ($repairBrief -match 'overrides the task-architect agent prompt') 'repair-brief-agent' 'the brief overrides the agent prompt'
        Assert-RpTrue ($repairBrief -match 'PR #77') 'repair-brief-agent' 'the brief carries the PR number'
        Assert-RpTrue ($repairBrief -match 'sdk/src/lib\.rs') 'repair-brief-agent' 'the brief carries the conflict paths'
        Assert-RpTrue ($repairBrief -match 'abc1234') 'repair-brief-agent' 'the brief carries the replay source'
        Assert-RpTrue (-not (Test-ArchitectConflictRepairBrief 'You are the merge-conflict repair agent for queued task.')) 'repair-brief-agent' 'the old standalone repair prompt is refused'
        Assert-RpTrue (-not (Test-ArchitectConflictRepairBrief 'You are task-coder in delivery-conflict-repair mode for queued task.')) 'repair-brief-agent' 'the coder-level prompt is not mistaken for the architect brief'
        $denied = @(Get-ConflictRepairDeniedTools)
        Assert-RpTrue ($denied -contains 'Bash(git push:*)') 'repair-brief-agent' 'the coder still cannot push'
        Assert-RpTrue ($denied -contains 'Bash(gh pr:*)') 'repair-brief-agent' 'the coder still cannot touch the PR'
        Assert-RpTrue ($denied -contains 'Bash(git reset:*)') 'repair-brief-agent' 'the coder still cannot rewrite the branch'
        Assert-RpTrue ($denied -contains 'Bash(git rebase:*)') 'repair-brief-agent' 'the coder still cannot rebase the branch'
        Assert-RpTrue ($denied -contains 'Bash(git merge:*)') 'repair-brief-agent' 'the coder cannot run git merge; the runner starts it'
        Assert-RpTrue ($denied -contains 'Bash(git branch -f:*)') 'repair-brief-agent' 'the coder cannot force the branch'
        Assert-RpTrue ($denied -contains 'Bash(git switch -c:*)') 'repair-brief-agent' 'the coder cannot create a branch with switch -c'
        Assert-RpTrue ($denied -contains 'Bash(git checkout -b:*)') 'repair-brief-agent' 'the coder cannot create a branch with checkout -b'
        Assert-RpTrue ($denied -contains 'Bash(git cherry-pick:*)') 'repair-brief-agent' 'the coder cannot cherry-pick onto main'
        Write-Host 'PASS repair-brief-agent'

        # A credential in the task notes or last_error must not reach the
        # conflict-repair brief; the brief carries the scrubbed compact task.
        $secretTask = [pscustomobject]@{
            id = 'rbcred'; branch = 'feat/rbcred'; pr = 78
            notes = 'provider failed at https://x/?key=sk-or-v1-abcdef1234567890'
            last_error = 'login failed Password=hunter2'
        }
        $secretBrief = Build-ArchitectConflictRepairBrief $secretTask '78' @('sdk/src/lib.rs') 'def5678' '' $false
        Assert-RpTrue (-not ($secretBrief -match 'sk-or-v1-abcdef1234567890')) 'repair-brief-credentials' 'the notes credential is scrubbed from the conflict-repair brief'
        Assert-RpTrue (-not ($secretBrief -match 'hunter2')) 'repair-brief-credentials' 'the last_error password is scrubbed from the conflict-repair brief'
        Assert-RpTrue ($secretBrief -match '<redacted') 'repair-brief-credentials' 'the brief carries a redaction placeholder'
        Assert-RpTrue ($secretBrief -match 'rbcred') 'repair-brief-credentials' 'the brief still carries the task id'
        Assert-RpTrue ($secretBrief -match 'feat/rbcred') 'repair-brief-credentials' 'the brief still carries the branch'
        Assert-RpTrue ($secretBrief -match 'PR #78') 'repair-brief-credentials' 'the brief still carries the PR number'
        Assert-RpTrue ($secretBrief -match 'sdk/src/lib\.rs') 'repair-brief-credentials' 'the brief still carries the conflict paths'
        Write-Host 'PASS repair-brief-credentials'

        # A reviewed tip amended after the early PR push: the pushed commit is
        # replaced by a replay that keeps every reviewed subject.
        & git -C $repo checkout -q -B fix/amend origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-amend' 'git checkout -B fix/amend failed'
        New-RpCommit $repo 'fixture.txt' 'fixture' 'fixture change'
        New-RpCommit $repo 'impl.txt' 'impl-v1' 'implementation change'
        & git -C $repo push --quiet -u origin fix/amend
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-amend' 'git push fix/amend failed'
        $pushedTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        # Advance main so a fallback push of the un-integrated amended tip
        # cannot satisfy the replay assertion.
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'main-only.txt' 'main' 'main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-amend' 'git push main advance failed'
        & git -C $repo fetch --quiet origin
        $advancedMain = ((& git -C $repo rev-parse origin/main) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $repo 'impl.txt') -Value 'impl-v2' -Encoding utf8
        & git -C $repo add impl.txt
        & git -C $repo -c user.name=test -c user.email=test@example.com commit -q --amend --no-edit
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-amend' 'git commit --amend failed'
        $amendedTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue ($pushedTip -ne $amendedTip) 'delivery-amend' 'the amend changes the tip'
        & git -C $repo fetch --quiet origin

        $amendState = Get-DeliveryPushState 'fix/amend'
        Assert-RpEqual $amendState.Kind 'amended' 'delivery-amend' 'the rewritten reviewed tip is classified as amended'
        Assert-RpEqual $amendState.RemoteTip $pushedTip 'delivery-amend' 'the lease is the fetched remote tip'
        Assert-RpEqual $amendState.LocalTip $amendedTip 'delivery-amend' 'the local tip is the amended tip'

        $amendSync = Sync-DeliveryBranch 'fix/amend'
        Assert-RpTrue ([bool]$amendSync.Ok) 'delivery-amend' ("the amended tip is delivered (reason: {0})" -f $amendSync.Message)
        Assert-RpTrue ($amendSync.Detail -match 'merged origin/main into the amended tip') 'delivery-amend' 'the successful merge is reported, not the fallback'
        $newRemote = ((& git -C $repo rev-parse origin/fix/amend) | Select-Object -First 1).Trim()
        Assert-RpTrue ($newRemote -ne $pushedTip) 'delivery-amend' 'the pushed commit is replaced'
        $content = @(& git -C $repo show 'origin/fix/amend:impl.txt' 2>$null)
        Assert-RpTrue (($content -join "`n") -match 'impl-v2') 'delivery-amend' 'the reviewed amend content survives the replacement'
        & git -C $repo merge-base --is-ancestor $advancedMain origin/fix/amend
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-amend' 'the merged tip contains the advanced origin/main'
        & git -C $repo merge-base --is-ancestor $amendedTip origin/fix/amend
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-amend' 'the amended tip stays an ancestor after the merge'
        $deliveredSubjects = @(Get-BranchCommitSubjects 'fix/amend')
        Assert-RpTrue ($deliveredSubjects -contains 'fixture change') 'delivery-amend' 'the fixture subject survives'
        Assert-RpTrue ($deliveredSubjects -contains 'implementation change') 'delivery-amend' 'the implementation subject survives'
        Write-Host 'PASS delivery-amend'

        # --- delivery-merge-keeps-ancestors ---------------------------------
        & git -C $repo checkout -q -B fix/merge-main origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-merge-keeps-ancestors' 'git checkout -B fix/merge-main failed'
        New-RpCommit $repo 'merge-fixture.txt' 'fixture' 'merge fixture change'
        $mergeFixture = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'merge-impl.txt' 'impl' 'merge implementation change'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'merge-main-only.txt' 'main' 'merge main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-merge-keeps-ancestors' 'git push main advance failed'
        $merged = Merge-OriginMainIntoBranch 'fix/merge-main'
        Assert-RpTrue ([bool]$merged.Ok -and [bool]$merged.Merged) 'delivery-merge-keeps-ancestors' ("expected a clean merge; got Ok=$($merged.Ok) Detail=$($merged.Detail)")
        & git -C $repo merge-base --is-ancestor $mergeFixture HEAD
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-merge-keeps-ancestors' 'the fixture commit stays an ancestor after the merge'
        Write-Host 'PASS delivery-merge-keeps-ancestors'

        # --- delivery-catchup-reviewer-tree ---------------------------------
        # The runner's catch-up merge of origin/main on top of the reviewed
        # snapshot is not a reviewer-tree change; an unrecorded commit after
        # the merge still fails the guard.
        & git -C $repo checkout -q -B fix/catchup origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-reviewer-tree' 'git checkout -B fix/catchup failed'
        New-RpCommit $repo 'catchup.txt' 'reviewed' 'catchup reviewed change'
        $catchupReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'catchup-main.txt' 'main' 'catchup main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-reviewer-tree' 'git push main advance failed'
        $catchupMerge = Merge-OriginMainIntoBranch 'fix/catchup'
        Assert-RpTrue ([bool]$catchupMerge.Ok -and [bool]$catchupMerge.Merged) 'delivery-catchup-reviewer-tree' ("expected a clean catch-up merge; got Ok=$($catchupMerge.Ok) Detail=$($catchupMerge.Detail)")
        $catchupTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue (Test-MergeSecondParentIsOriginMain $catchupTip) 'delivery-catchup-reviewer-tree' 'the catch-up merge second parent is origin/main'
        Assert-RpTrue (-not (Test-MergeSecondParentIsOriginMain $catchupReviewed)) 'delivery-catchup-reviewer-tree' 'a non-merge commit is not a merge of origin/main'
        $catchupTask = [pscustomobject]@{
            id = 'cu'; branch = 'fix/catchup'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $catchupReviewed; status = '' })
        }
        $catchupGuard = Test-ReviewerTreeUnchanged $catchupTask $repo
        Assert-RpTrue ([bool]$catchupGuard.Ok) 'delivery-catchup-reviewer-tree' ("the catch-up merge passes the guard; got: $($catchupGuard.Reason)")
        New-RpCommit $repo 'catchup-extra.txt' 'extra' 'unrecorded extra commit'
        $catchupExtraGuard = Test-ReviewerTreeUnchanged $catchupTask $repo
        Assert-RpTrue (-not [bool]$catchupExtraGuard.Ok) 'delivery-catchup-reviewer-tree' 'an unrecorded commit after the merge still fails the guard'
        Write-Host 'PASS delivery-catchup-reviewer-tree'

        # An amended reviewed tip (same tree) still passes the catch-up guard.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/catchup-amend origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-amend' 'git checkout -B fix/catchup-amend failed'
        New-RpCommit $repo 'catchup-amend.txt' 'reviewed' 'catchup amend reviewed'
        $amendReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo -c user.name=test -c user.email=test@example.com commit -q --amend -m 'catchup amend reviewed (amended)'
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-amend' 'git commit --amend failed'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'catchup-amend-main.txt' 'main' 'catchup amend main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-amend' 'git push main advance failed'
        $amendMerge = Merge-OriginMainIntoBranch 'fix/catchup-amend'
        Assert-RpTrue ([bool]$amendMerge.Ok -and [bool]$amendMerge.Merged) 'delivery-catchup-amend' ("expected a clean catch-up merge; got Ok=$($amendMerge.Ok) Detail=$($amendMerge.Detail)")
        $amendTask = [pscustomobject]@{
            id = 'cua'; branch = 'fix/catchup-amend'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $amendReviewed; status = '' })
        }
        $amendGuard = Test-ReviewerTreeUnchanged $amendTask $repo
        Assert-RpTrue ([bool]$amendGuard.Ok) 'delivery-catchup-amend' ("an amended reviewed tip passes the catch-up guard; got: $($amendGuard.Reason)")
        Write-Host 'PASS delivery-catchup-amend'

        # --- delivery-catchup-legacy-fix ------------------------------------
        # A legacy review-fix-done without a recorded commit accepts its single
        # fix commit and a runner catch-up merge on top of it, but not a merge
        # of an unrelated side branch.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/legacy-fix origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-legacy-fix' 'git checkout -B fix/legacy-fix failed'
        New-RpCommit $repo 'legacy-reviewed.txt' 'reviewed' 'legacy reviewed change'
        $legacyReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'legacy-fix.txt' 'fix' 'legacy review fix'
        $legacyFix = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'legacy-main.txt' 'main' 'legacy main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-legacy-fix' 'git push main advance failed'
        $legacyMerge = Merge-OriginMainIntoBranch 'fix/legacy-fix'
        Assert-RpTrue ([bool]$legacyMerge.Ok -and [bool]$legacyMerge.Merged) 'delivery-catchup-legacy-fix' ("expected a clean catch-up merge; got Ok=$($legacyMerge.Ok) Detail=$($legacyMerge.Detail)")
        $legacyTask = [pscustomobject]@{
            id = 'lf'; branch = 'fix/legacy-fix'
            progress = @(
                [pscustomobject]@{ event = 'reviewer-start'; tip = $legacyReviewed; status = '' },
                [pscustomobject]@{ event = 'review-fix-done'; detail = 'architect: legacy fix' }
            )
        }
        $legacyGuard = Test-ReviewerTreeUnchanged $legacyTask $repo
        Assert-RpTrue ([bool]$legacyGuard.Ok) 'delivery-catchup-legacy-fix' ("legacy fix plus catch-up merge passes the guard; got: $($legacyGuard.Reason)")
        & git -C $repo checkout -q -B fix/side-merge $legacyReviewed
        & git -C $repo checkout -q -B fix/side-branch $legacyReviewed
        New-RpCommit $repo 'side-branch.txt' 'side' 'side branch change'
        & git -C $repo checkout -q fix/side-merge
        & git -C $repo -c user.name=test -c user.email=test@example.com merge --no-ff --no-edit fix/side-branch 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-legacy-fix' 'git merge fix/side-branch failed'
        $sideMergeTask = [pscustomobject]@{
            id = 'sm'; branch = 'fix/side-merge'
            progress = @(
                [pscustomobject]@{ event = 'reviewer-start'; tip = $legacyReviewed; status = '' },
                [pscustomobject]@{ event = 'review-fix-done'; detail = 'architect: legacy fix' }
            )
        }
        $sideMergeGuard = Test-ReviewerTreeUnchanged $sideMergeTask $repo
        Assert-RpTrue (-not [bool]$sideMergeGuard.Ok) 'delivery-catchup-legacy-fix' 'a merge of an unrelated side branch still fails the guard'
        Write-Host 'PASS delivery-catchup-legacy-fix'

        # --- delivery-catchup-latest-fix ------------------------------------
        # A catch-up merge must sit on the latest recorded fix commit; a merge
        # on an earlier fix commit that drops a later one is refused.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/latest-fix origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-latest-fix' 'git checkout -B fix/latest-fix failed'
        New-RpCommit $repo 'latest-reviewed.txt' 'reviewed' 'latest reviewed change'
        $latestReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'latest-fix1.txt' 'fix1' 'latest fix one'
        $latestFix1 = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'latest-fix2.txt' 'fix2' 'latest fix two'
        $latestFix2 = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'latest-main.txt' 'main' 'latest main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-latest-fix' 'git push main advance failed'
        & git -C $repo checkout -q -B fix/latest-fix $latestFix1
        $latestEarlyMerge = Merge-OriginMainIntoBranch 'fix/latest-fix'
        Assert-RpTrue ([bool]$latestEarlyMerge.Ok -and [bool]$latestEarlyMerge.Merged) 'delivery-catchup-latest-fix' ("expected a clean catch-up merge; got Ok=$($latestEarlyMerge.Ok) Detail=$($latestEarlyMerge.Detail)")
        $latestTask = [pscustomobject]@{
            id = 'lt'; branch = 'fix/latest-fix'
            progress = @(
                [pscustomobject]@{ event = 'reviewer-start'; tip = $latestReviewed; status = '' },
                [pscustomobject]@{ event = 'triage-fix'; commit = $latestFix1 },
                [pscustomobject]@{ event = 'review-fix-done'; commit = $latestFix2 }
            )
        }
        $latestEarlyGuard = Test-ReviewerTreeUnchanged $latestTask $repo
        Assert-RpTrue (-not [bool]$latestEarlyGuard.Ok) 'delivery-catchup-latest-fix' 'a catch-up merge on an earlier fix commit is refused'
        & git -C $repo checkout -q -B fix/latest-fix $latestFix2
        $latestMerge = Merge-OriginMainIntoBranch 'fix/latest-fix'
        Assert-RpTrue ([bool]$latestMerge.Ok -and [bool]$latestMerge.Merged) 'delivery-catchup-latest-fix' ("expected a clean catch-up merge; got Ok=$($latestMerge.Ok) Detail=$($latestMerge.Detail)")
        $latestGuard = Test-ReviewerTreeUnchanged $latestTask $repo
        Assert-RpTrue ([bool]$latestGuard.Ok) 'delivery-catchup-latest-fix' ("a catch-up merge on the latest fix commit passes; got: $($latestGuard.Reason)")
        Write-Host 'PASS delivery-catchup-latest-fix'

        # --- delivery-catchup-pr-link ---------------------------------------
        # The runner's PR-link commit after reviewer-start passes the guard,
        # and a catch-up merge on top of it passes too.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/pr-link origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-pr-link' 'git checkout -B fix/pr-link failed'
        New-RpCommit $repo 'pr-link-reviewed.txt' 'reviewed' 'pr link reviewed change'
        $prLinkReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'pr-link.txt' 'link' 'Record PR #42 in tracking items'
        $prLinkCommit = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $prLinkTask = [pscustomobject]@{
            id = 'pl'; branch = 'fix/pr-link'
            progress = @(
                [pscustomobject]@{ event = 'reviewer-start'; tip = $prLinkReviewed; status = '' },
                [pscustomobject]@{ event = 'pr-link'; detail = 'recorded PR #42'; commit = $prLinkCommit }
            )
        }
        $prLinkGuard = Test-ReviewerTreeUnchanged $prLinkTask $repo
        Assert-RpTrue ([bool]$prLinkGuard.Ok) 'delivery-catchup-pr-link' ("the PR-link commit passes the guard; got: $($prLinkGuard.Reason)")
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'pr-link-main.txt' 'main' 'pr link main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-pr-link' 'git push main advance failed'
        $prLinkMerge = Merge-OriginMainIntoBranch 'fix/pr-link'
        Assert-RpTrue ([bool]$prLinkMerge.Ok -and [bool]$prLinkMerge.Merged) 'delivery-catchup-pr-link' ("expected a clean catch-up merge; got Ok=$($prLinkMerge.Ok) Detail=$($prLinkMerge.Detail)")
        $prLinkMergeGuard = Test-ReviewerTreeUnchanged $prLinkTask $repo
        Assert-RpTrue ([bool]$prLinkMergeGuard.Ok) 'delivery-catchup-pr-link' ("a catch-up merge on the PR-link commit passes; got: $($prLinkMergeGuard.Reason)")
        Write-Host 'PASS delivery-catchup-pr-link'

        # --- delivery-catchup-pr-link-non-descendant ------------------------
        # A PR-link commit that does not descend from the reviewed snapshot is
        # refused, directly and under a catch-up merge.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/pr-link-bad origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-pr-link-non-descendant' 'git checkout -B fix/pr-link-bad failed'
        New-RpCommit $repo 'pr-link-bad-reviewed.txt' 'reviewed' 'pr link bad reviewed change'
        $prLinkBadReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo checkout -q -B fix/pr-link-bad-side origin/main
        New-RpCommit $repo 'pr-link-bad.txt' 'link' 'Record PR #43 in tracking items'
        $prLinkBadCommit = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo checkout -q -B fix/pr-link-bad $prLinkBadCommit
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-pr-link-non-descendant' 'git checkout -B fix/pr-link-bad at the side commit failed'
        $prLinkBadTask = [pscustomobject]@{
            id = 'plb'; branch = 'fix/pr-link-bad'
            progress = @(
                [pscustomobject]@{ event = 'reviewer-start'; tip = $prLinkBadReviewed; status = '' },
                [pscustomobject]@{ event = 'pr-link'; detail = 'recorded PR #43'; commit = $prLinkBadCommit }
            )
        }
        $prLinkBadGuard = Test-ReviewerTreeUnchanged $prLinkBadTask $repo
        Assert-RpTrue (-not [bool]$prLinkBadGuard.Ok) 'delivery-catchup-pr-link-non-descendant' 'a non-descendant PR-link commit fails the guard'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'pr-link-bad-main.txt' 'main' 'pr link bad main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-pr-link-non-descendant' 'git push main advance failed'
        $prLinkBadMerge = Merge-OriginMainIntoBranch 'fix/pr-link-bad'
        Assert-RpTrue ([bool]$prLinkBadMerge.Ok -and [bool]$prLinkBadMerge.Merged) 'delivery-catchup-pr-link-non-descendant' ("expected a clean catch-up merge; got Ok=$($prLinkBadMerge.Ok) Detail=$($prLinkBadMerge.Detail)")
        $prLinkBadMergeGuard = Test-ReviewerTreeUnchanged $prLinkBadTask $repo
        Assert-RpTrue (-not [bool]$prLinkBadMergeGuard.Ok) 'delivery-catchup-pr-link-non-descendant' 'a catch-up merge on a non-descendant PR-link commit fails the guard'
        Write-Host 'PASS delivery-catchup-pr-link-non-descendant'

        # --- delivery-merge-refuses-main ------------------------------------
        $mainMerge = Merge-OriginMainIntoBranch 'main'
        Assert-RpTrue (-not [bool]$mainMerge.Ok) 'delivery-merge-refuses-main' 'Merge-OriginMainIntoBranch refuses main'
        $mainFf = Sync-LaneBranchFastForward 'main'
        Assert-RpTrue (-not [bool]$mainFf.Ok) 'delivery-merge-refuses-main' 'Sync-LaneBranchFastForward refuses main'
        $wrongHeadFf = Sync-LaneBranchFastForward 'fix/not-checked-out'
        Assert-RpTrue (-not [bool]$wrongHeadFf.Ok) 'delivery-merge-refuses-main' 'Sync-LaneBranchFastForward refuses a branch that is not checked out'
        Assert-RpTrue (-not (Test-MergeSecondParentIsOriginMain '0000000000000000000000000000000000000000')) 'delivery-merge-refuses-main' 'a missing commit is not a merge of origin/main'
        $refusalTask = [pscustomobject]@{ id = 'mp'; status = 'blocked'; stage = 'pr_open'; branch = 'fix/latest-fix' }
        $emptySubjectRefusal = Get-CombinedReplayFixRefusal $refusalTask $latestFix2 $latestFix1 'fix: known failure' '' @('reviewed') @('reviewed') @('sdk/a.rs') $true $true $true $true
        Assert-RpEqual $emptySubjectRefusal 'combined repair replay parent has no subject' 'delivery-merge-refuses-main' 'an empty replay parent subject is refused'
        Write-Host 'PASS delivery-merge-refuses-main'

        # --- delivery-behind-catchup ----------------------------------------
        # A local branch behind origin/<branch> with main advanced: FF first,
        # then the catch-up merge, so the push state is ahead, not diverged.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/behind-catchup origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind-catchup' 'git checkout -B fix/behind-catchup failed'
        New-RpCommit $repo 'behind-catchup.txt' 'one' 'behind catchup change'
        & git -C $repo push --quiet -u origin fix/behind-catchup
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind-catchup' 'git push fix/behind-catchup failed'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B fix/behind-catchup origin/fix/behind-catchup
        New-RpCommit $other 'behind-catchup2.txt' 'two' 'behind catchup remote ahead'
        & git -C $other push --quiet origin fix/behind-catchup
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind-catchup' 'git push remote ahead failed'
        $behindCatchupRemote = ((& git -C $other rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other checkout -q main
        New-RpCommit $other 'behind-catchup-main.txt' 'main' 'behind catchup main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind-catchup' 'git push main advance failed'
        & git -C $repo fetch --quiet origin
        $behindCatchupFf = Sync-LaneBranchFastForward 'fix/behind-catchup'
        Assert-RpTrue ([bool]$behindCatchupFf.Ok -and [bool]$behindCatchupFf.FastForwarded) 'delivery-behind-catchup' ("the behind branch fast-forwards; got Ok=$($behindCatchupFf.Ok) FF=$($behindCatchupFf.FastForwarded) Message=$($behindCatchupFf.Message)")
        $behindCatchupMerge = Merge-OriginMainIntoBranch 'fix/behind-catchup'
        Assert-RpTrue ([bool]$behindCatchupMerge.Ok -and [bool]$behindCatchupMerge.Merged) 'delivery-behind-catchup' ("expected a clean catch-up merge; got Ok=$($behindCatchupMerge.Ok) Detail=$($behindCatchupMerge.Detail)")
        $behindCatchupState = Get-DeliveryPushState 'fix/behind-catchup'
        Assert-RpEqual $behindCatchupState.Kind 'ahead' 'delivery-behind-catchup' 'FF then merge is ahead, not diverged'
        $behindCatchupTask = [pscustomobject]@{
            id = 'bc'; branch = 'fix/behind-catchup'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $behindCatchupRemote; status = '' })
        }
        $behindCatchupGuard = Test-ReviewerTreeUnchanged $behindCatchupTask $repo
        Assert-RpTrue ([bool]$behindCatchupGuard.Ok) 'delivery-behind-catchup' ("the FF plus catch-up merge passes the guard; got: $($behindCatchupGuard.Reason)")
        Write-Host 'PASS delivery-behind-catchup'

        # --- delivery-catchup-remote-tip ------------------------------------
        # A branch fast-forwarded to origin/<branch> and then merged with
        # origin/main passes the guard when the reviewed tip is an ancestor of
        # the fast-forwarded remote tip.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/remote-tip origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-remote-tip' 'git checkout -B fix/remote-tip failed'
        New-RpCommit $repo 'remote-tip-reviewed.txt' 'reviewed' 'remote tip reviewed change'
        $remoteTipReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/remote-tip
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-remote-tip' 'git push fix/remote-tip failed'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B fix/remote-tip origin/fix/remote-tip
        New-RpCommit $other 'remote-tip-extra.txt' 'extra' 'remote tip extra commit'
        & git -C $other push --quiet origin fix/remote-tip
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-remote-tip' 'git push remote tip extra failed'
        & git -C $other checkout -q main
        New-RpCommit $other 'remote-tip-main.txt' 'main' 'remote tip main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-remote-tip' 'git push main advance failed'
        & git -C $repo fetch --quiet origin
        $remoteTipFf = Sync-LaneBranchFastForward 'fix/remote-tip'
        Assert-RpTrue ([bool]$remoteTipFf.Ok -and [bool]$remoteTipFf.FastForwarded) 'delivery-catchup-remote-tip' ("the branch fast-forwards; got Ok=$($remoteTipFf.Ok) FF=$($remoteTipFf.FastForwarded) Message=$($remoteTipFf.Message)")
        $remoteTipMerge = Merge-OriginMainIntoBranch 'fix/remote-tip'
        Assert-RpTrue ([bool]$remoteTipMerge.Ok -and [bool]$remoteTipMerge.Merged) 'delivery-catchup-remote-tip' ("expected a clean catch-up merge; got Ok=$($remoteTipMerge.Ok) Detail=$($remoteTipMerge.Detail)")
        $remoteTipTask = [pscustomobject]@{
            id = 'rt'; branch = 'fix/remote-tip'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $remoteTipReviewed; status = '' })
        }
        $remoteTipGuard = Test-ReviewerTreeUnchanged $remoteTipTask $repo
        Assert-RpTrue ([bool]$remoteTipGuard.Ok) 'delivery-catchup-remote-tip' ("the remote-tip FF plus catch-up merge passes the guard; got: $($remoteTipGuard.Reason)")
        Write-Host 'PASS delivery-catchup-remote-tip'

        # --- delivery-catchup-chain -----------------------------------------
        # Two consecutive runner catch-up merges pass the guard; a non-merge
        # commit or a merge of a non-main branch in the chain fails.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/chain origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-chain' 'git checkout -B fix/chain failed'
        New-RpCommit $repo 'chain-reviewed.txt' 'reviewed' 'chain reviewed change'
        $chainReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'chain-main1.txt' 'main1' 'chain main advance one'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-chain' 'git push main advance one failed'
        $chainMerge1 = Merge-OriginMainIntoBranch 'fix/chain'
        Assert-RpTrue ([bool]$chainMerge1.Ok -and [bool]$chainMerge1.Merged) 'delivery-catchup-chain' ("expected the first catch-up merge; got Ok=$($chainMerge1.Ok) Detail=$($chainMerge1.Detail)")
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'chain-main2.txt' 'main2' 'chain main advance two'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-chain' 'git push main advance two failed'
        $chainMerge2 = Merge-OriginMainIntoBranch 'fix/chain'
        Assert-RpTrue ([bool]$chainMerge2.Ok -and [bool]$chainMerge2.Merged) 'delivery-catchup-chain' ("expected the second catch-up merge; got Ok=$($chainMerge2.Ok) Detail=$($chainMerge2.Detail)")
        $chainTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $chainTask = [pscustomobject]@{
            id = 'ch'; branch = 'fix/chain'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $chainReviewed; status = '' })
        }
        Assert-RpTrue (Test-IsRunnerMainCatchUpMerge $chainTask $chainReviewed $chainTip $repo) 'delivery-catchup-chain' 'a two-merge catch-up chain is accepted'
        Assert-RpTrue (Test-MergeSecondParentIsOriginMain $chainTip $repo -NoFetch) 'delivery-catchup-chain' 'the chain check reuses the fetched origin/main without another fetch'
        $chainGuard = Test-ReviewerTreeUnchanged $chainTask $repo
        Assert-RpTrue ([bool]$chainGuard.Ok) 'delivery-catchup-chain' ("the two-merge chain passes the guard; got: $($chainGuard.Reason)")
        New-RpCommit $repo 'chain-extra.txt' 'extra' 'chain unrecorded commit'
        $chainExtraTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue (-not (Test-IsRunnerMainCatchUpMerge $chainTask $chainReviewed $chainExtraTip $repo)) 'delivery-catchup-chain' 'a non-merge commit in the chain is refused'
        $chainExtraGuard = Test-ReviewerTreeUnchanged $chainTask $repo
        Assert-RpTrue (-not [bool]$chainExtraGuard.Ok) 'delivery-catchup-chain' 'a non-merge commit after the chain fails the guard'
        & git -C $repo checkout -q -B fix/chain-side $chainReviewed
        & git -C $repo checkout -q -B fix/chain-side-branch $chainReviewed
        New-RpCommit $repo 'chain-side.txt' 'side' 'chain side branch change'
        & git -C $repo checkout -q fix/chain-side
        & git -C $repo -c user.name=test -c user.email=test@example.com merge --no-ff --no-edit fix/chain-side-branch 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-chain' 'git merge fix/chain-side-branch failed'
        $chainSideTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $chainSideTask = [pscustomobject]@{
            id = 'chs'; branch = 'fix/chain-side'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $chainReviewed; status = '' })
        }
        Assert-RpTrue (-not (Test-IsRunnerMainCatchUpMerge $chainSideTask $chainReviewed $chainSideTip $repo)) 'delivery-catchup-chain' 'a merge of a non-main branch is refused'
        $chainSideGuard = Test-ReviewerTreeUnchanged $chainSideTask $repo
        Assert-RpTrue (-not [bool]$chainSideGuard.Ok) 'delivery-catchup-chain' 'a merge of a non-main branch fails the guard'
        Write-Host 'PASS delivery-catchup-chain'

        # --- delivery-catchup-amend-changed ---------------------------------
        # An amended reviewed tip with different content is not the reviewed
        # snapshot; only a same-tree amend is accepted.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/amend-changed origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-amend-changed' 'git checkout -B fix/amend-changed failed'
        New-RpCommit $repo 'amend-changed.txt' 'reviewed' 'amend changed reviewed'
        $amendChangedReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $amendChangedTree = ((& git -C $repo rev-parse 'HEAD^{tree}') | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $repo 'amend-changed.txt') -Value 'changed' -Encoding utf8
        & git -C $repo add amend-changed.txt
        & git -C $repo -c user.name=test -c user.email=test@example.com commit -q --amend --no-edit
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-amend-changed' 'git commit --amend failed'
        $amendChangedTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue (-not (Test-CatchUpBase $amendChangedTip $amendChangedReviewed '' @() $amendChangedTree $repo)) 'delivery-catchup-amend-changed' 'an amend with different content is not a catch-up base'
        $amendChangedTask = [pscustomobject]@{
            id = 'ac'; branch = 'fix/amend-changed'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $amendChangedReviewed; status = '' })
        }
        $amendChangedGuard = Test-ReviewerTreeUnchanged $amendChangedTask $repo
        Assert-RpTrue (-not [bool]$amendChangedGuard.Ok) 'delivery-catchup-amend-changed' 'an amended tip with changed content fails the guard'
        Write-Host 'PASS delivery-catchup-amend-changed'

        # --- delivery-catchup-dirty -----------------------------------------
        # A catch-up merge with uncommitted changes in the working tree fails
        # the guard; the recorded status belongs to the reviewed snapshot.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/catchup-dirty origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-dirty' 'git checkout -B fix/catchup-dirty failed'
        New-RpCommit $repo 'catchup-dirty.txt' 'reviewed' 'catchup dirty reviewed'
        $catchupDirtyReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'catchup-dirty-main.txt' 'main' 'catchup dirty main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-dirty' 'git push main advance failed'
        $catchupDirtyMerge = Merge-OriginMainIntoBranch 'fix/catchup-dirty'
        Assert-RpTrue ([bool]$catchupDirtyMerge.Ok -and [bool]$catchupDirtyMerge.Merged) 'delivery-catchup-dirty' ("expected a clean catch-up merge; got Ok=$($catchupDirtyMerge.Ok) Detail=$($catchupDirtyMerge.Detail)")
        $catchupDirtyTask = [pscustomobject]@{
            id = 'cd'; branch = 'fix/catchup-dirty'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $catchupDirtyReviewed; status = '' })
        }
        Set-Content -LiteralPath (Join-Path $repo 'catchup-dirty.txt') -Value 'dirty' -Encoding utf8
        $catchupDirtyGuard = Test-ReviewerTreeUnchanged $catchupDirtyTask $repo
        Assert-RpTrue (-not [bool]$catchupDirtyGuard.Ok) 'delivery-catchup-dirty' 'a dirty working tree after the catch-up merge fails the guard'
        Assert-RpEqual $catchupDirtyGuard.Reason 'working tree changed during review' 'delivery-catchup-dirty' 'the dirty tree is reported as a working-tree change'
        & git -C $repo checkout -- catchup-dirty.txt
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-catchup-dirty' 'git checkout -- catchup-dirty.txt failed'
        $catchupDirtyCleanGuard = Test-ReviewerTreeUnchanged $catchupDirtyTask $repo
        Assert-RpTrue ([bool]$catchupDirtyCleanGuard.Ok) 'delivery-catchup-dirty' ("a clean tree after the catch-up merge passes; got: $($catchupDirtyCleanGuard.Reason)")
        Write-Host 'PASS delivery-catchup-dirty'

        # --- delivery-remote-tip-ff -----------------------------------------
        # A branch fast-forwarded to origin/<branch> passes the guard when the
        # reviewed tip is an ancestor; a local-only commit on top fails.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/remote-ff origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-remote-tip-ff' 'git checkout -B fix/remote-ff failed'
        New-RpCommit $repo 'remote-ff-reviewed.txt' 'reviewed' 'remote ff reviewed change'
        $remoteFfReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/remote-ff
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-remote-tip-ff' 'git push fix/remote-ff failed'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B fix/remote-ff origin/fix/remote-ff
        New-RpCommit $other 'remote-ff-extra.txt' 'extra' 'remote ff extra commit'
        & git -C $other push --quiet origin fix/remote-ff
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-remote-tip-ff' 'git push remote ff extra failed'
        & git -C $repo fetch --quiet origin
        $remoteFfSync = Sync-LaneBranchFastForward 'fix/remote-ff'
        Assert-RpTrue ([bool]$remoteFfSync.Ok -and [bool]$remoteFfSync.FastForwarded) 'delivery-remote-tip-ff' ("the branch fast-forwards; got Ok=$($remoteFfSync.Ok) FF=$($remoteFfSync.FastForwarded) Message=$($remoteFfSync.Message)")
        $remoteFfTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $remoteFfTask = [pscustomobject]@{
            id = 'rf'; branch = 'fix/remote-ff'
            progress = @([pscustomobject]@{ event = 'reviewer-start'; tip = $remoteFfReviewed; status = '' })
        }
        Assert-RpTrue (Test-IsRunnerRemoteTipFastForward $remoteFfTask $remoteFfReviewed $remoteFfTip $repo) 'delivery-remote-tip-ff' 'the fast-forwarded remote tip is accepted'
        Assert-RpTrue (-not (Test-IsRunnerRemoteTipFastForward $remoteFfTask $latestFix2 $remoteFfTip $repo)) 'delivery-remote-tip-ff' 'a recorded tip that is not an ancestor is refused'
        $remoteFfGuard = Test-ReviewerTreeUnchanged $remoteFfTask $repo
        Assert-RpTrue ([bool]$remoteFfGuard.Ok) 'delivery-remote-tip-ff' ("the remote-tip fast-forward passes the guard; got: $($remoteFfGuard.Reason)")
        New-RpCommit $repo 'remote-ff-local.txt' 'local' 'remote ff local commit'
        $remoteFfLocalTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue (-not (Test-IsRunnerRemoteTipFastForward $remoteFfTask $remoteFfReviewed $remoteFfLocalTip $repo)) 'delivery-remote-tip-ff' 'a local-only commit on top of the remote tip is refused'
        $remoteFfLocalGuard = Test-ReviewerTreeUnchanged $remoteFfTask $repo
        Assert-RpTrue (-not [bool]$remoteFfLocalGuard.Ok) 'delivery-remote-tip-ff' 'a local-only commit after the fast-forward fails the guard'
        Write-Host 'PASS delivery-remote-tip-ff'

        # --- delivery-restore-dirty -----------------------------------------
        # Restore-LaneBranchTip refuses to reset over tracked uncommitted
        # changes and leaves HEAD where it was.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/restore-dirty origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-restore-dirty' 'git checkout -B fix/restore-dirty failed'
        New-RpCommit $repo 'restore-dirty.txt' 'one' 'restore dirty one'
        $restoreDirtyOne = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'restore-dirty.txt' 'two' 'restore dirty two'
        $restoreDirtyTwo = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $repo 'restore-dirty.txt') -Value 'dirty' -Encoding utf8
        Assert-RpTrue (-not (Restore-LaneBranchTip 'fix/restore-dirty' $restoreDirtyOne)) 'delivery-restore-dirty' 'Restore-LaneBranchTip refuses a dirty working tree'
        $restoreDirtyHead = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpEqual $restoreDirtyHead $restoreDirtyTwo 'delivery-restore-dirty' 'HEAD stays at the tip when the tree is dirty'
        & git -C $repo checkout -- restore-dirty.txt
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-restore-dirty' 'git checkout -- restore-dirty.txt failed'
        Assert-RpTrue (Restore-LaneBranchTip 'fix/restore-dirty' $restoreDirtyOne) 'delivery-restore-dirty' 'Restore-LaneBranchTip resets a clean tree'
        $restoreDirtyAfter = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpEqual $restoreDirtyAfter $restoreDirtyOne 'delivery-restore-dirty' 'HEAD is back at the requested tip'
        Write-Host 'PASS delivery-restore-dirty'

        # --- delivery-combined-topology -------------------------------------
        # Combined repair accepts a single fix commit on top of the runner's
        # merge of origin/main on top of the pre-merge tip; a merge commit tip,
        # a wrong pre-merge tip, or a merge of a non-main branch is refused.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/combined-topo origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-combined-topology' 'git checkout -B fix/combined-topo failed'
        New-RpCommit $repo 'combined-reviewed.txt' 'reviewed' 'combined reviewed change'
        $combinedReviewed = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'combined-main.txt' 'main' 'combined main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-combined-topology' 'git push main advance failed'
        $combinedMerge = Merge-OriginMainIntoBranch 'fix/combined-topo'
        Assert-RpTrue ([bool]$combinedMerge.Ok -and [bool]$combinedMerge.Merged) 'delivery-combined-topology' ("expected a clean catch-up merge; got Ok=$($combinedMerge.Ok) Detail=$($combinedMerge.Detail)")
        $combinedMergeTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'combined-fix.txt' 'fix' 'combined fix commit'
        $combinedFix = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $combinedTask = [pscustomobject]@{ id = 'ct'; status = 'blocked'; stage = 'pr_open'; branch = 'fix/combined-topo'; touches = @() }
        $combinedOk = Get-CombinedReplayFixRefusal $combinedTask $combinedFix $combinedMergeTip 'combined fix commit' 'combined reviewed change' @('combined reviewed change') @('combined reviewed change') @('combined-fix.txt') $true $true $true $true $combinedReviewed
        Assert-RpEqual $combinedOk '' 'delivery-combined-topology' 'a fix on top of the runner merge is accepted'
        $combinedWrongPre = Get-CombinedReplayFixRefusal $combinedTask $combinedFix $combinedMergeTip 'combined fix commit' 'combined reviewed change' @('combined reviewed change') @('combined reviewed change') @('combined-fix.txt') $true $true $true $true $latestFix2
        Assert-RpEqual $combinedWrongPre 'combined repair replay parent must be the merge of origin/main on top of the pre-merge tip' 'delivery-combined-topology' 'a merge on a different pre-merge tip is refused'
        $combinedMergeTipRefusal = Get-CombinedReplayFixRefusal $combinedTask $combinedMergeTip $combinedReviewed 'combined reviewed change' 'combined reviewed change' @('combined reviewed change') @('combined reviewed change') @('combined-reviewed.txt') $true $true $true $true $combinedReviewed
        Assert-RpEqual $combinedMergeTipRefusal 'combined repair fix must be a single commit on top of the replay, not a merge commit' 'delivery-combined-topology' 'a merge commit tip is refused'
        $combinedWrongParent = Get-CombinedReplayFixRefusal $combinedTask $combinedFix $combinedReviewed 'combined fix commit' 'combined reviewed change' @('combined reviewed change') @('combined reviewed change') @('combined-fix.txt') $true $true $true $true $combinedReviewed
        Assert-RpEqual $combinedWrongParent 'combined repair fix must be a single commit on top of the replay' 'delivery-combined-topology' 'a fix whose parent is not the replay tip is refused'
        & git -C $repo checkout -q -B fix/combined-side $combinedReviewed
        & git -C $repo checkout -q -B fix/combined-side-branch $combinedReviewed
        New-RpCommit $repo 'combined-side.txt' 'side' 'combined side branch change'
        & git -C $repo checkout -q fix/combined-side
        & git -C $repo -c user.name=test -c user.email=test@example.com merge --no-ff --no-edit fix/combined-side-branch 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-combined-topology' 'git merge fix/combined-side-branch failed'
        $combinedSideMerge = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'combined-side-fix.txt' 'fix' 'combined side fix commit'
        $combinedSideFix = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $combinedSideTask = [pscustomobject]@{ id = 'cts'; status = 'blocked'; stage = 'pr_open'; branch = 'fix/combined-side'; touches = @() }
        $combinedSideRefusal = Get-CombinedReplayFixRefusal $combinedSideTask $combinedSideFix $combinedSideMerge 'combined side fix commit' 'combined reviewed change' @('combined reviewed change') @('combined reviewed change') @('combined-side-fix.txt') $true $true $true $true $combinedReviewed
        Assert-RpEqual $combinedSideRefusal 'combined repair replay parent must be a merge of origin/main' 'delivery-combined-topology' 'a replay parent merging a non-main branch is refused'
        Write-Host 'PASS delivery-combined-topology'

        # --- delivery-conflict-leave-merge ----------------------------------
        # -LeaveConflict keeps MERGE_HEAD for the repair agent; the runner can
        # restore the pre-merge tip and refuses main or another branch.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/conflict origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-conflict-leave-merge' 'git checkout -B fix/conflict failed'
        New-RpCommit $repo 'conflict.txt' 'branch' 'conflict branch change'
        $conflictPreTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'conflict.txt' 'main' 'conflict main change'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-conflict-leave-merge' 'git push main advance failed'
        $conflictMerge = Merge-OriginMainIntoBranch 'fix/conflict' -LeaveConflict
        Assert-RpTrue ((-not [bool]$conflictMerge.Ok) -and [bool]$conflictMerge.Conflict) 'delivery-conflict-leave-merge' ("expected a conflict; got Ok=$($conflictMerge.Ok) Conflict=$($conflictMerge.Conflict) Detail=$($conflictMerge.Detail)")
        $mergeHead = ([string](@(& git -C $repo rev-parse --verify --quiet MERGE_HEAD 2>$null) | Select-Object -First 1) ?? '').Trim()
        Assert-RpTrue ([bool]$mergeHead) 'delivery-conflict-leave-merge' 'MERGE_HEAD stays for the repair agent'
        Assert-RpTrue (-not (Restore-LaneBranchTip 'main' $conflictPreTip)) 'delivery-conflict-leave-merge' 'Restore-LaneBranchTip refuses main'
        Assert-RpTrue (-not (Restore-LaneBranchTip 'fix/other' $conflictPreTip)) 'delivery-conflict-leave-merge' 'Restore-LaneBranchTip refuses a branch that is not checked out'
        Assert-RpTrue (Restore-LaneBranchTip 'fix/conflict' $conflictPreTip) 'delivery-conflict-leave-merge' 'Restore-LaneBranchTip restores the pre-merge tip'
        $restoredTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpEqual $restoredTip $conflictPreTip 'delivery-conflict-leave-merge' 'HEAD is back at the pre-merge tip'
        $mergeHeadAfter = ([string](@(& git -C $repo rev-parse --verify --quiet MERGE_HEAD 2>$null) | Select-Object -First 1) ?? '').Trim()
        Assert-RpTrue (-not $mergeHeadAfter) 'delivery-conflict-leave-merge' 'MERGE_HEAD is cleared after restore'
        # Without -LeaveConflict the runner aborts the conflicting merge itself.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/conflict-abort origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-conflict-leave-merge' 'git checkout -B fix/conflict-abort failed'
        New-RpCommit $repo 'conflict-abort.txt' 'branch' 'conflict abort branch change'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q main
        New-RpCommit $other 'conflict-abort.txt' 'main' 'conflict abort main change'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-conflict-leave-merge' 'git push main advance failed'
        $abortMerge = Merge-OriginMainIntoBranch 'fix/conflict-abort'
        Assert-RpTrue ((-not [bool]$abortMerge.Ok) -and [bool]$abortMerge.Conflict) 'delivery-conflict-leave-merge' ("expected a conflict; got Ok=$($abortMerge.Ok) Conflict=$($abortMerge.Conflict) Detail=$($abortMerge.Detail)")
        $abortMergeHead = ([string](@(& git -C $repo rev-parse --verify --quiet MERGE_HEAD 2>$null) | Select-Object -First 1) ?? '').Trim()
        Assert-RpTrue (-not $abortMergeHead) 'delivery-conflict-leave-merge' 'a conflict without -LeaveConflict aborts the merge'
        Write-Host 'PASS delivery-conflict-leave-merge'

        # --- delivery-merge-no-origin ---------------------------------------
        # No origin remote is a skip; a configured origin without origin/main
        # is an error, not a silent success.
        $noOrigin = Join-Path $temp 'no-origin'
        New-Item -ItemType Directory -Path $noOrigin -Force | Out-Null
        & git -C $noOrigin init -q -b main
        New-RpCommit $noOrigin 'README.md' 'base' 'init'
        & git -C $noOrigin checkout -q -b feat/no-origin
        $savedRepoRootForNoOrigin = $script:RepoRoot
        try {
            $script:RepoRoot = $noOrigin
            $noOriginMerge = Merge-OriginMainIntoBranch 'feat/no-origin'
            Assert-RpTrue ([bool]$noOriginMerge.Ok -and -not [bool]$noOriginMerge.Merged) 'delivery-merge-no-origin' ("no origin remote is a skip; got Ok=$($noOriginMerge.Ok) Merged=$($noOriginMerge.Merged)")
            $emptyRemote = Join-Path $temp 'empty-remote.git'
            & git init --bare --quiet $emptyRemote
            & git -C $noOrigin remote add origin $emptyRemote
            $noMainMerge = Merge-OriginMainIntoBranch 'feat/no-origin'
            Assert-RpTrue (-not [bool]$noMainMerge.Ok) 'delivery-merge-no-origin' 'a configured origin without origin/main is an error'
        } finally {
            $script:RepoRoot = $savedRepoRootForNoOrigin
        }
        Write-Host 'PASS delivery-merge-no-origin'

        # --- combined-replay-merge-parent -----------------------------------
        # A combined repair replay parent must be a merge of origin/main, not
        # any two-parent merge.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/wrong-merge origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'combined-replay-merge-parent' 'git checkout -B fix/wrong-merge failed'
        New-RpCommit $repo 'wrong-merge.txt' 'base' 'wrong merge base'
        & git -C $repo checkout -q -B fix/side origin/main
        New-RpCommit $repo 'side.txt' 'side' 'side change'
        & git -C $repo checkout -q fix/wrong-merge
        & git -C $repo -c user.name=test -c user.email=test@example.com merge --no-ff --no-edit fix/side 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'combined-replay-merge-parent' 'git merge fix/side failed'
        $wrongMerge = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'wrong-fix.txt' 'fix' 'fix: known failure'
        $wrongFix = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue (-not (Test-MergeSecondParentIsOriginMain $wrongMerge)) 'combined-replay-merge-parent' 'a merge of a side branch is not a merge of origin/main'
        $mergeParentTask = [pscustomobject]@{ id = 'mp'; status = 'blocked'; stage = 'pr_open'; branch = 'fix/wrong-merge' }
        $wrongRefusal = Get-CombinedReplayFixRefusal $mergeParentTask $wrongFix $wrongMerge 'fix: known failure' 'side merge' @('reviewed') @('reviewed') @('sdk/a.rs') $true $true $true $true
        Assert-RpEqual $wrongRefusal 'combined repair replay parent must be a merge of origin/main' 'combined-replay-merge-parent' 'a merge of a side branch is refused'
        & git -C $repo checkout -q -B fix/catchup-fix $catchupTip
        New-RpCommit $repo 'catchup-fix.txt' 'fix' 'fix: known failure'
        $catchupFix = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $catchupRefusal = Get-CombinedReplayFixRefusal $mergeParentTask $catchupFix $catchupTip 'fix: known failure' 'catchup merge' @('catchup reviewed change') @('catchup reviewed change') @('sdk/a.rs') $true $true $true $true
        Assert-RpEqual $catchupRefusal '' 'combined-replay-merge-parent' 'a catch-up merge of origin/main is accepted as the replay parent'
        Write-Host 'PASS combined-replay-merge-parent'

        # A remote-only commit with no local counterpart must never be forced
        # over: the delivery fails and leaves the remote tip alone.
        & git -C $repo checkout -q -B fix/div origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-diverge' 'git checkout -B fix/div failed'
        New-RpCommit $repo 'local.txt' 'local' 'local work'
        & git -C $repo push --quiet -u origin fix/div
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-diverge' 'git push fix/div failed'
        New-RpCommit $repo 'local2.txt' 'local2' 'local work 2'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B fix/div origin/fix/div
        New-RpCommit $other 'remote.txt' 'remote' 'remote work'
        & git -C $other push --quiet origin fix/div
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-diverge' 'git push remote work failed'
        $divRemote = ((& git -C $other rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo fetch --quiet origin

        $divState = Get-DeliveryPushState 'fix/div'
        Assert-RpEqual $divState.Kind 'diverged' 'delivery-diverge' 'unmatched remote work is not an amend'
        $divSync = Sync-DeliveryBranch 'fix/div'
        Assert-RpTrue (-not $divSync.Ok) 'delivery-diverge' 'the delivery refuses to force over remote-only work'
        $divAfter = ((& git -C $repo rev-parse origin/fix/div) | Select-Object -First 1).Trim()
        Assert-RpEqual $divAfter $divRemote 'delivery-diverge' 'the remote tip is unchanged'
        Write-Host 'PASS delivery-diverge'

        # A local branch that was never pushed has no remote-tracking ref; the
        # push state must report 'new' instead of throwing on a null tip.
        & git -C $repo checkout -q -B fix/unpushed origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-unpushed' 'git checkout -B fix/unpushed failed'
        New-RpCommit $repo 'unpushed.txt' 'unpushed' 'unpushed work'
        $unpushedState = Get-DeliveryPushState 'fix/unpushed'
        Assert-RpEqual $unpushedState.Kind 'new' 'delivery-unpushed' 'a never-pushed branch reports new'
        Assert-RpEqual $unpushedState.RemoteTip '' 'delivery-unpushed' 'a never-pushed branch has no remote tip'
        Write-Host 'PASS delivery-unpushed'

        # A stale lease is a failed push, never an overwrite.
        $staleLease = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $leaseResult = Push-BranchWithLease 'fix/div' $staleLease
        Assert-RpTrue (-not $leaseResult.Ok) 'delivery-lease' 'a stale lease fails instead of overwriting'
        $leaseAfter = ((& git -C $repo rev-parse origin/fix/div) | Select-Object -First 1).Trim()
        Assert-RpEqual $leaseAfter $divRemote 'delivery-lease' 'the failed lease leaves the remote tip alone'
        Write-Host 'PASS delivery-lease'

        # A local branch behind its remote ref is fast-forwarded, not rewritten.
        & git -C $repo checkout -q -B fix/behind origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind' 'git checkout -B fix/behind failed'
        New-RpCommit $repo 'behind.txt' 'one' 'behind change'
        & git -C $repo push --quiet -u origin fix/behind
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind' 'git push fix/behind failed'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B fix/behind origin/fix/behind
        New-RpCommit $other 'behind2.txt' 'two' 'remote ahead'
        & git -C $other push --quiet origin fix/behind
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-behind' 'git push remote ahead failed'
        $aheadTip = ((& git -C $other rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo fetch --quiet origin

        $behindState = Get-DeliveryPushState 'fix/behind'
        Assert-RpEqual $behindState.Kind 'behind' 'delivery-behind' 'the local branch is behind its remote ref'
        $behindSync = Sync-DeliveryBranch 'fix/behind'
        Assert-RpTrue ([bool]$behindSync.Ok) 'delivery-behind' ("the local branch fast-forwards (reason: {0})" -f $behindSync.Message)
        $behindLocal = ((& git -C $repo rev-parse fix/behind) | Select-Object -First 1).Trim()
        Assert-RpEqual $behindLocal $aheadTip 'delivery-behind' 'the local branch matches the remote tip'
        Write-Host 'PASS delivery-behind'

        # A conflict-repair replay rewrites every parent, so the amend key
        # cannot match. The delivery recognizes the replayed reviewed commits
        # and replaces the remote tip under a lease instead of refusing as a
        # divergence. A reviewed commit whose patch already landed upstream is
        # an empty pick the replay drops, so it is not work the replay lost.
        & git -C $repo checkout -q -B fix/replay origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-replay' 'git checkout -B fix/replay failed'
        New-RpCommit $repo 'replay-fixture.txt' 'fixture' 'replay fixture change'
        New-RpCommit $repo 'replay-impl.txt' 'impl' 'replay implementation change'
        New-RpCommit $repo 'replay-equiv.txt' 'shared' 'replay equivalent change'
        & git -C $repo push --quiet -u origin fix/replay
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-replay' 'git push fix/replay failed'
        $replayPushedTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()

        # Advance main and land the equivalent patch there under another subject.
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'main-replay.txt' 'main' 'replay main advance'
        New-RpCommit $other 'replay-equiv.txt' 'shared' 'upstream equivalent replay (#10)'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-replay' 'git push main failed'
        & git -C $repo fetch --quiet origin

        # Replay the unique reviewed commits onto the advanced main; the
        # equivalent commit is an empty pick and is dropped, as the conflict
        # repair does.
        & git -C $repo checkout -q -B fix/replay origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-replay' 'git checkout -B fix/replay origin/main failed'
        & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick "$replayPushedTip~2" "$replayPushedTip~1" 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'delivery-replay' 'the unique reviewed commits replay'
        $replayTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue ($replayTip -ne $replayPushedTip) 'delivery-replay' 'the replay changes the tip'

        $replayState = Get-DeliveryPushState 'fix/replay'
        Assert-RpEqual $replayState.Kind 'replayed' 'delivery-replay' 'the replayed reviewed commits are not a divergence'
        Assert-RpEqual $replayState.RemoteTip $replayPushedTip 'delivery-replay' 'the lease is the fetched remote tip'
        $replaySync = Sync-DeliveryBranch 'fix/replay'
        Assert-RpTrue ([bool]$replaySync.Ok) 'delivery-replay' ("the replayed tip is delivered (reason: {0})" -f $replaySync.Message)
        $replayRemote = ((& git -C $repo rev-parse origin/fix/replay) | Select-Object -First 1).Trim()
        Assert-RpEqual $replayRemote $replayTip 'delivery-replay' 'the replayed tip replaces the remote tip'
        $replayContent = @(& git -C $repo show 'origin/fix/replay:replay-impl.txt' 2>$null)
        Assert-RpTrue (($replayContent -join "`n") -match 'impl') 'delivery-replay' 'the replayed implementation content survives'
        Write-Host 'PASS delivery-replay'

        # A reviewed commit whose patch already landed upstream is not a
        # reviewed subject: the replay cherry-picks it empty and drops it, so
        # listing subjects by ancestry alone reports it missing after a
        # successful replay (#743 landed upstream of the call-lifetime branch).
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/equiv origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-equivalent' 'git checkout -B fix/equiv failed'
        New-RpCommit $repo 'equiv.txt' 'shared' 'branch equivalent change'
        New-RpCommit $repo 'unique.txt' 'unique' 'reviewed unique change'
        $equivTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        # Land the same patch on main as a distinct commit with a distinct subject.
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'equiv.txt' 'shared' 'upstream equivalent change (#9)'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-equivalent' 'git push main failed'
        & git -C $repo fetch --quiet origin

        $equivSubjects = @(Get-BranchCommitSubjects $equivTip)
        Assert-RpTrue ($equivSubjects -contains 'reviewed unique change') 'repair-equivalent' 'the unique reviewed subject is recorded'
        Assert-RpTrue (-not ($equivSubjects -contains 'branch equivalent change')) 'repair-equivalent' 'an upstream-equivalent patch is not a reviewed subject'

        # Replay onto origin/main keeps only the unique commit; the equivalent
        # patch is already present, so a replay of it is an empty pick.
        & git -C $repo checkout -q -B fix/equiv origin/main
        & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $equivTip 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'repair-equivalent' 'the unique reviewed commit replays'
        $equivReplayed = @(Get-BranchCommitSubjects 'fix/equiv')
        $equivMissing = @(Get-MissingReplaySubjects -Reviewed $equivSubjects -Replayed $equivReplayed)
        Assert-RpEqual $equivMissing.Count 0 'repair-equivalent' 'the upstream-equivalent patch is not reported missing'
        Write-Host 'PASS repair-equivalent'

        # --- replay-checkpoints ---------------------------------------------
        # A runner replay onto origin/main rewrites the fixture and branch-tip
        # SHAs. The runner re-records the fixture commit and reviewer-start tip
        # so the delivery guards do not compare the stale SHAs with the
        # replayed branch tip.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/checkpoints origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints' 'git checkout -B fix/checkpoints failed'
        New-RpCommit $repo 'ckpt-fixture.txt' 'fixture' 'checkpoint fixture change'
        $oldFixture = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'ckpt-impl.txt' 'impl' 'checkpoint implementation change'
        $oldTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/checkpoints
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints' 'git push fix/checkpoints failed'

        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'ckpt-main.txt' 'main' 'checkpoint main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints' 'git push main failed'
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/checkpoints origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints' 'git checkout -B fix/checkpoints origin/main failed'
        $oldCommits = @(& git -C $repo rev-list --reverse "origin/main..$oldTip" 2>$null)
        Assert-RpEqual $oldCommits.Count 2 'replay-checkpoints' 'the reviewed branch has the fixture and implementation commits'
        foreach ($commit in $oldCommits) {
            & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $commit 2>&1 | Out-Null
            Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints' ("git cherry-pick {0} failed" -f $commit)
        }
        $newTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        $newFixture = ((& git -C $repo rev-parse 'HEAD^') | Select-Object -First 1).Trim()
        Assert-RpTrue ($newFixture -ne $oldFixture -and $newTip -ne $oldTip) 'replay-checkpoints' 'the replay rewrites the fixture and tip SHAs'

        $QueuePath = Join-Path $temp 'tasks-checkpoints.json'
        $ckptTask = [pscustomobject]@{
            id = 'replay-checkpoints'; title = 'replay-checkpoints'; status = 'claimed'
            stage = 'pr_open'; attempts = 1; queue = 1; branch = 'fix/checkpoints'
            last_error = $null; notes = ''; progress = @(
                [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $oldFixture },
                [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $oldTip; status = '' }
            )
        }
        $ckptQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($ckptTask) }
        Set-Content -LiteralPath $QueuePath -Value ($ckptQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $script:RepoRoot = $repo

        $freezeBefore = Test-FixtureFreezeForTask $ckptTask $repo
        Assert-RpTrue ([bool]$freezeBefore.Ok) 'replay-checkpoints' ("the rewritten fixture is accepted by the content/patch-id fallback; got Ok=$($freezeBefore.Ok) Reason=$($freezeBefore.Reason)")
        $reviewBefore = Test-ReviewerTreeUnchanged $ckptTask $repo
        Assert-RpTrue ((-not $reviewBefore.Ok) -and ([string]$reviewBefore.Reason) -match '^tip ') 'replay-checkpoints' ("expected the stale reviewer tip mismatch; got Ok=$($reviewBefore.Ok) Reason=$($reviewBefore.Reason)")

        $synced = Sync-TaskReplayProgress 'replay-checkpoints'
        Assert-RpTrue ([bool]$synced) 'replay-checkpoints' 'the sync reports updated records'
        $savedTask = Find-Task (Read-Queue) 'replay-checkpoints'
        $lastFixture = @($savedTask.progress | Where-Object { $_.event -eq 'fixture-committed' })[-1]
        Assert-RpEqual ([string]$lastFixture.commit) $newFixture 'replay-checkpoints' 'the fixture commit maps to its replayed counterpart'
        $lastReview = @($savedTask.progress | Where-Object { $_.event -eq 'reviewer-start' })[-1]
        Assert-RpEqual ([string]$lastReview.tip) $newTip 'replay-checkpoints' 'the reviewer-start tip moves to the replayed branch tip'
        $freezeAfter = Test-FixtureFreezeForTask $savedTask $repo
        Assert-RpTrue ([bool]$freezeAfter.Ok) 'replay-checkpoints' ("the fixture-freeze guard passes after the sync; reason: {0}" -f $freezeAfter.Reason)
        $reviewAfter = Test-ReviewerTreeUnchanged $savedTask $repo
        Assert-RpTrue ([bool]$reviewAfter.Ok) 'replay-checkpoints' ("the reviewer-tree guard passes after the sync; reason: {0}" -f $reviewAfter.Reason)
        Write-Host 'PASS replay-checkpoints'

        # --- replay-checkpoints-combined ------------------------------------
        # A combined replay plus one gated fix commit moves the reviewer-start
        # tip to the fix-commit branch tip, not the replayed reviewed tip.
        & git -C $repo checkout -q -B fix/checkpoints-fix origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-combined' 'git checkout -B fix/checkpoints-fix failed'
        New-RpCommit $repo 'ckpt2-fixture.txt' 'fixture' 'checkpoint fixture change two'
        $oldFixture2 = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'ckpt2-impl.txt' 'impl' 'checkpoint implementation change two'
        $oldTip2 = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/checkpoints-fix
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-combined' 'git push fix/checkpoints-fix failed'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'ckpt2-main.txt' 'main' 'checkpoint main advance two'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-combined' 'git push main failed'
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/checkpoints-fix origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-combined' 'git checkout -B fix/checkpoints-fix origin/main failed'
        $oldCommits2 = @(& git -C $repo rev-list --reverse "origin/main..$oldTip2" 2>$null)
        Assert-RpEqual $oldCommits2.Count 2 'replay-checkpoints-combined' 'the reviewed branch has the fixture and implementation commits'
        foreach ($commit in $oldCommits2) {
            & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $commit 2>&1 | Out-Null
            Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-combined' ("git cherry-pick {0} failed" -f $commit)
        }
        $replayed2 = @(& git -C $repo rev-list --reverse "origin/main..HEAD" 2>$null)
        Assert-RpEqual $replayed2.Count 2 'replay-checkpoints-combined' 'the replay produced the fixture and implementation commits'
        $replayedFixture2 = ([string]$replayed2[0]).Trim()
        New-RpCommit $repo 'ckpt2-fix.txt' 'fix' 'checkpoint gated fix'
        $newTip2 = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()

        $combinedTask = [pscustomobject]@{
            id = 'replay-checkpoints-combined'; title = 'replay-checkpoints-combined'; status = 'claimed'
            stage = 'pr_open'; attempts = 1; queue = 1; branch = 'fix/checkpoints-fix'
            last_error = $null; notes = ''; progress = @(
                [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $oldFixture2 },
                [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $oldTip2; status = '' }
            )
        }
        $combinedQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($combinedTask) }
        Set-Content -LiteralPath $QueuePath -Value ($combinedQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $synced2 = Sync-TaskReplayProgress 'replay-checkpoints-combined'
        Assert-RpTrue ([bool]$synced2) 'replay-checkpoints-combined' 'the sync reports updated records'
        $savedTask2 = Find-Task (Read-Queue) 'replay-checkpoints-combined'
        $lastFixture2 = @($savedTask2.progress | Where-Object { $_.event -eq 'fixture-committed' })[-1]
        Assert-RpEqual ([string]$lastFixture2.commit) $replayedFixture2 'replay-checkpoints-combined' 'the fixture commit maps to its replayed counterpart'
        $lastReview2 = @($savedTask2.progress | Where-Object { $_.event -eq 'reviewer-start' })[-1]
        Assert-RpEqual ([string]$lastReview2.tip) $newTip2 'replay-checkpoints-combined' 'the reviewer-start tip moves to the fix-commit branch tip'
        $freezeAfter2 = Test-FixtureFreezeForTask $savedTask2 $repo
        Assert-RpTrue ([bool]$freezeAfter2.Ok) 'replay-checkpoints-combined' ("the fixture-freeze guard passes; reason: {0}" -f $freezeAfter2.Reason)
        $reviewAfter2 = Test-ReviewerTreeUnchanged $savedTask2 $repo
        Assert-RpTrue ([bool]$reviewAfter2.Ok) 'replay-checkpoints-combined' ("the reviewer-tree guard passes; reason: {0}" -f $reviewAfter2.Reason)
        Write-Host 'PASS replay-checkpoints-combined'

        # --- replay-checkpoints-stale ---------------------------------------
        # A commit with no unique subject match in the replayed range is left
        # stale, so the guards fail closed.
        $staleTask = [pscustomobject]@{
            id = 'replay-checkpoints-stale'; title = 'replay-checkpoints-stale'; status = 'claimed'
            stage = 'pr_open'; attempts = 1; queue = 1; branch = 'fix/checkpoints'
            last_error = $null; notes = ''; progress = @(
                [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $oldFixture2 },
                [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $oldTip2; status = '' }
            )
        }
        $staleQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($staleTask) }
        Set-Content -LiteralPath $QueuePath -Value ($staleQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $synced3 = Sync-TaskReplayProgress 'replay-checkpoints-stale'
        Assert-RpTrue (-not [bool]$synced3) 'replay-checkpoints-stale' 'an unresolvable commit leaves no mapped records'
        $savedTask3 = Find-Task (Read-Queue) 'replay-checkpoints-stale'
        Assert-RpEqual ([string]$savedTask3.progress[0].commit) $oldFixture2 'replay-checkpoints-stale' 'the unmatched commit stays stale'
        Assert-RpEqual ([string]$savedTask3.progress[1].tip) $oldTip2 'replay-checkpoints-stale' 'the unmatched tip stays stale'
        $freezeStale = Test-FixtureFreezeForTask $savedTask3 $repo
        Assert-RpTrue (-not [bool]$freezeStale.Ok) 'replay-checkpoints-stale' 'the fixture-freeze guard still fails closed'
        Write-Host 'PASS replay-checkpoints-stale'

        # --- replay-checkpoints-reviewfix -----------------------------------
        # A review-fix commit recorded in review-fix-done is replayed too; its
        # stale SHA must map so the reviewer-tree guard's review-fix exception
        # accepts the replayed fix commit. The recorded reviewer-start base is
        # still an ancestor of the replayed tip, so it is an unchanged no-op.
        & git -C $repo fetch --quiet origin
        $reviewFixBase = ((& git -C $repo rev-parse origin/main) | Select-Object -First 1).Trim()
        & git -C $repo checkout -q -B fix/checkpoints-reviewfix origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-reviewfix' 'git checkout -B fix/checkpoints-reviewfix failed'
        New-RpCommit $repo 'rvfixture.txt' 'fixture' 'reviewfix fixture change'
        $oldFixtureRf = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'rvimpl.txt' 'impl' 'reviewfix implementation change'
        New-RpCommit $repo 'rvfix.txt' 'fix' 'reviewfix fix change'
        $oldReviewFix = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/checkpoints-reviewfix
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-reviewfix' 'git push fix/checkpoints-reviewfix failed'

        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'rvmain.txt' 'main' 'reviewfix main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-reviewfix' 'git push main failed'
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/checkpoints-reviewfix origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-reviewfix' 'git checkout -B fix/checkpoints-reviewfix origin/main failed'
        $oldCommitsRf = @(& git -C $repo rev-list --reverse "origin/main..$oldReviewFix" 2>$null)
        Assert-RpEqual $oldCommitsRf.Count 3 'replay-checkpoints-reviewfix' 'the reviewed branch has the fixture, implementation, and review-fix commits'
        foreach ($commit in $oldCommitsRf) {
            & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $commit 2>&1 | Out-Null
            Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-reviewfix' ("git cherry-pick {0} failed" -f $commit)
        }
        $replayedRf = @(& git -C $repo rev-list --reverse "origin/main..HEAD" 2>$null)
        Assert-RpEqual $replayedRf.Count 3 'replay-checkpoints-reviewfix' 'the replay produced the fixture, implementation, and review-fix commits'
        $replayedFixtureRf = ([string]$replayedRf[0]).Trim()
        $replayedReviewFix = ([string]$replayedRf[2]).Trim()
        $newTipRf = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue ($replayedFixtureRf -ne $oldFixtureRf -and $replayedReviewFix -ne $oldReviewFix) 'replay-checkpoints-reviewfix' 'the replay rewrites the fixture and review-fix SHAs'
        & git -C $repo merge-base --is-ancestor $reviewFixBase $newTipRf
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-checkpoints-reviewfix' 'the recorded reviewer-start base stays an ancestor of the replayed tip'

        $reviewFixTask = [pscustomobject]@{
            id = 'replay-checkpoints-reviewfix'; title = 'replay-checkpoints-reviewfix'; status = 'claimed'
            stage = 'pr_open'; attempts = 1; queue = 1; branch = 'fix/checkpoints-reviewfix'
            last_error = $null; notes = ''; progress = @(
                [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $oldFixtureRf },
                [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixBase; status = '' },
                [pscustomobject]@{ at = '2026-12-12T00:02:00Z'; event = 'review-fix-done'; detail = 'review fix'; commit = $oldReviewFix }
            )
        }
        $reviewFixQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($reviewFixTask) }
        Set-Content -LiteralPath $QueuePath -Value ($reviewFixQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $freezeBeforeRf = Test-FixtureFreezeForTask $reviewFixTask $repo
        Assert-RpTrue ([bool]$freezeBeforeRf.Ok) 'replay-checkpoints-reviewfix' ("the rewritten fixture is accepted by the content/patch-id fallback; got Ok=$($freezeBeforeRf.Ok) Reason=$($freezeBeforeRf.Reason)")
        $reviewBeforeRf = Test-ReviewerTreeUnchanged $reviewFixTask $repo
        Assert-RpTrue ((-not $reviewBeforeRf.Ok) -and ([string]$reviewBeforeRf.Reason) -match '^tip ') 'replay-checkpoints-reviewfix' ("expected the stale review-fix commit to fail the reviewer guard; got Ok=$($reviewBeforeRf.Ok) Reason=$($reviewBeforeRf.Reason)")

        $syncedRf = Sync-TaskReplayProgress 'replay-checkpoints-reviewfix'
        Assert-RpTrue ([bool]$syncedRf) 'replay-checkpoints-reviewfix' 'the sync reports updated records'
        $savedTaskRf = Find-Task (Read-Queue) 'replay-checkpoints-reviewfix'
        $lastFixtureRf = @($savedTaskRf.progress | Where-Object { $_.event -eq 'fixture-committed' })[-1]
        Assert-RpEqual ([string]$lastFixtureRf.commit) $replayedFixtureRf 'replay-checkpoints-reviewfix' 'the fixture commit maps to its replayed counterpart'
        $reviewFixDone = @($savedTaskRf.progress | Where-Object { $_.event -eq 'review-fix-done' })[-1]
        Assert-RpEqual ([string]$reviewFixDone.commit) $replayedReviewFix 'replay-checkpoints-reviewfix' 'the review-fix commit maps to its replayed counterpart'
        $lastReviewRf = @($savedTaskRf.progress | Where-Object { $_.event -eq 'reviewer-start' })[-1]
        Assert-RpEqual ([string]$lastReviewRf.tip) $reviewFixBase 'replay-checkpoints-reviewfix' 'the reviewer-start tip stays the unchanged ancestor'
        $freezeAfterRf = Test-FixtureFreezeForTask $savedTaskRf $repo
        Assert-RpTrue ([bool]$freezeAfterRf.Ok) 'replay-checkpoints-reviewfix' ("the fixture-freeze guard passes after the sync; reason: {0}" -f $freezeAfterRf.Reason)
        $reviewAfterRf = Test-ReviewerTreeUnchanged $savedTaskRf $repo
        Assert-RpTrue ([bool]$reviewAfterRf.Ok) 'replay-checkpoints-reviewfix' ("the reviewer-tree guard passes via the review-fix exception; reason: {0}" -f $reviewAfterRf.Reason)
        Write-Host 'PASS replay-checkpoints-reviewfix'

        # --- replay-commit-resolution ---------------------------------------
        # Get-ReplayedCommit returns an unchanged ancestor, resolves a unique
        # subject match, and fails closed on empty, missing, or ambiguous
        # input. Sync-TaskReplayProgress fails closed for a missing task id or
        # an unresolvable branch.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/commit-resolution origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'git checkout -B fix/commit-resolution failed'
        $resolutionBase = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-RpCommit $repo 'res-unique.txt' 'unique' 'resolution unique change'
        $uniqueTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/commit-resolution
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'git push fix/commit-resolution failed'
        Assert-RpEqual (Get-ReplayedCommit $resolutionBase $uniqueTip) $resolutionBase 'replay-commit-resolution' 'an unchanged ancestor returns the same SHA'
        Assert-RpEqual (Get-ReplayedCommit '' $uniqueTip) '' 'replay-commit-resolution' 'an empty commit returns empty'
        Assert-RpEqual (Get-ReplayedCommit $uniqueTip '') '' 'replay-commit-resolution' 'an empty new tip returns empty'
        Assert-RpEqual (Get-ReplayedCommit ('deadbeef' * 5) $uniqueTip) '' 'replay-commit-resolution' 'a missing commit returns empty'

        # Advance main so the cherry-pick has a different parent and always
        # rewrites the SHA even when it lands in the same second.
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'res-main.txt' 'main' 'resolution main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'git push main failed'
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/commit-resolution-replayed origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'git checkout -B fix/commit-resolution-replayed failed'
        & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $uniqueTip 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'the unique commit replays'
        $replayedUnique = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpTrue ($replayedUnique -ne $uniqueTip) 'replay-commit-resolution' 'the replay rewrites the unique commit'
        Assert-RpEqual (Get-ReplayedCommit $uniqueTip $replayedUnique) $replayedUnique 'replay-commit-resolution' 'a unique subject match resolves to the replayed commit'

        # Two same-subject commits in origin/main..<tip> are ambiguous; a
        # same-subject commit on a side branch outside the range does not
        # resolve the match, so the helper fails closed.
        & git -C $repo checkout -q -B fix/resolution-side origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'git checkout -B fix/resolution-side failed'
        New-RpCommit $repo 'res-side.txt' 'side' 'resolution ambiguous subject'
        $sideCommit = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo checkout -q -B fix/resolution-ambiguous origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-commit-resolution' 'git checkout -B fix/resolution-ambiguous failed'
        New-RpCommit $repo 'res-a1.txt' 'one' 'resolution ambiguous subject'
        New-RpCommit $repo 'res-a2.txt' 'two' 'resolution ambiguous subject'
        $ambiguousTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-RpEqual (Get-ReplayedCommit $sideCommit $ambiguousTip) '' 'replay-commit-resolution' 'two subject matches are ambiguous and fail closed'

        $unresolvedTask = [pscustomobject]@{
            id = 'replay-unresolved-branch'; title = 'replay-unresolved-branch'; status = 'claimed'
            stage = 'pr_open'; attempts = 1; queue = 1; branch = 'fix/no-such-branch'
            last_error = $null; notes = ''; progress = @(
                [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $uniqueTip }
            )
        }
        $resolutionQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($unresolvedTask) }
        Set-Content -LiteralPath $QueuePath -Value ($resolutionQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        Assert-RpTrue (-not [bool](Sync-TaskReplayProgress 'missing-task-id')) 'replay-commit-resolution' 'a missing task id returns false'
        Assert-RpTrue (-not [bool](Sync-TaskReplayProgress 'replay-unresolved-branch')) 'replay-commit-resolution' 'an unresolvable branch returns false'
        Write-Host 'PASS replay-commit-resolution'

        # --- merge-commit-not-reviewed --------------------------------------
        # A triage conflict-resolution merge commit is not a reviewed commit:
        # the reviewed-commit records and the replay plan exclude it, and the
        # replay verification does not report its subject missing.
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q -B fix/merge origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'merge-commit-not-reviewed' 'git checkout -B fix/merge failed'
        New-RpCommit $repo 'merge-a.txt' 'a' 'merge reviewed one'
        New-RpCommit $repo 'merge-b.txt' 'b' 'merge reviewed two'
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'merge-main.txt' 'main' 'merge main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'merge-commit-not-reviewed' 'git push main advance failed'
        & git -C $repo fetch --quiet origin
        & git -C $repo checkout -q fix/merge
        & git -C $repo -c user.name=test -c user.email=test@example.com merge -q --no-ff origin/main -m 'Merge conflict resolution for main' 2>&1 | Out-Null
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'merge-commit-not-reviewed' 'the triage-style merge commit is created'
        $mergeTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo push --quiet -u origin fix/merge
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'merge-commit-not-reviewed' 'git push fix/merge failed'
        & git -C $repo fetch --quiet origin
        $mergeRecords = @(Get-BranchCommitRecords 'fix/merge')
        $mergeSubjects = @($mergeRecords | ForEach-Object { $_.Subject })
        Assert-RpTrue ($mergeSubjects -contains 'merge reviewed one') 'merge-commit-not-reviewed' 'the first reviewed commit is recorded'
        Assert-RpTrue ($mergeSubjects -contains 'merge reviewed two') 'merge-commit-not-reviewed' 'the second reviewed commit is recorded'
        Assert-RpTrue (-not ($mergeSubjects -contains 'Merge conflict resolution for main')) 'merge-commit-not-reviewed' 'the merge commit subject is not a reviewed subject'
        Assert-RpEqual (@($mergeRecords | Where-Object { $_.Sha -eq $mergeTip }).Count) 0 'merge-commit-not-reviewed' 'the merge commit is not a reviewed commit record'
        $mergePlan = Get-RepairReplayPlan 'fix/merge'
        Assert-RpTrue ([bool]$mergePlan.Ok) 'merge-commit-not-reviewed' ("the merge branch plan resolves (reason: {0})" -f $mergePlan.Reason)
        Assert-RpEqual @($mergePlan.Commits).Count 2 'merge-commit-not-reviewed' 'the replay plan carries only the non-merge commits'
        Assert-RpTrue (-not (@($mergePlan.Subjects) -contains 'Merge conflict resolution for main')) 'merge-commit-not-reviewed' 'the replay plan excludes the merge subject'
        & git -C $repo checkout -q -B fix/merge-replay origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'merge-commit-not-reviewed' 'git checkout -B fix/merge-replay failed'
        foreach ($commit in @($mergePlan.Commits)) {
            & git -C $repo -c user.name=test -c user.email=test@example.com cherry-pick $commit.Sha 2>&1 | Out-Null
            Assert-RpTrue ($LASTEXITCODE -eq 0) 'merge-commit-not-reviewed' ("git cherry-pick {0} failed" -f $commit.Sha)
        }
        $mergeReplayed = @(Get-BranchCommitSubjects 'fix/merge-replay')
        $mergeReviewed = @($mergeRecords) + @([pscustomobject]@{ Sha = $mergeTip; Subject = 'Merge conflict resolution for main' })
        $mergeMissing = @(Get-MissingReplayCommits -ReviewedCommits $mergeReviewed -Replayed $mergeReplayed)
        Assert-RpEqual $mergeMissing.Count 0 'merge-commit-not-reviewed' 'the merge commit is not a missing reviewed subject'
        Write-Host 'PASS merge-commit-not-reviewed'

        # --- replay-merge-check ---------------------------------------------
        # Get-ReplayMergeCheck refreshes origin/main, then verifies the branch
        # merges cleanly with it. A clean merge reports the refreshed tip; a
        # conflict reports its paths; an unrefreshable or unresolvable
        # origin/main fails closed with a message.
        & git -C $repo fetch --quiet origin
        & git -C $other fetch --quiet origin
        & git -C $other checkout -q -B main origin/main
        New-RpCommit $other 'merge-check-main.txt' 'main' 'merge check main advance'
        & git -C $other push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git push main advance failed'
        $refreshedMain = ((& git -C $other rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo checkout -q -B fix/merge-check-clean origin/main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git checkout -B fix/merge-check-clean failed'
        New-RpCommit $repo 'merge-check-clean.txt' 'clean' 'merge check clean change'
        $cleanCheck = Get-ReplayMergeCheck 'fix/merge-check-clean'
        Assert-RpTrue ([bool]$cleanCheck.Ok) 'replay-merge-check' ("a clean branch verifies (message: {0})" -f $cleanCheck.Message)
        Assert-RpTrue (-not [bool]$cleanCheck.Conflict) 'replay-merge-check' 'a clean branch is not a conflict'
        Assert-RpEqual $cleanCheck.MainTip $refreshedMain 'replay-merge-check' 'the clean check reports the refreshed origin/main tip'
        Assert-RpEqual @($cleanCheck.Paths).Count 0 'replay-merge-check' 'a clean branch reports no conflict paths'

        & git -C $repo checkout -q -B fix/merge-check-conflict 'origin/main~1'
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git checkout -B fix/merge-check-conflict failed'
        New-RpCommit $repo 'merge-check-main.txt' 'branch' 'merge check conflicting change'
        $conflictCheck = Get-ReplayMergeCheck 'fix/merge-check-conflict'
        Assert-RpTrue (-not [bool]$conflictCheck.Ok) 'replay-merge-check' 'a conflicting branch is not Ok'
        Assert-RpTrue ([bool]$conflictCheck.Conflict) 'replay-merge-check' 'a conflicting branch sets Conflict'
        Assert-RpTrue (@($conflictCheck.Paths) -contains 'merge-check-main.txt') 'replay-merge-check' 'the conflicting path is reported'

        $noOriginRepo = Join-Path $temp 'no-origin'
        & git init --quiet $noOriginRepo
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git init no-origin failed'
        New-RpCommit $noOriginRepo 'a.txt' 'a' 'no origin init'
        $script:RepoRoot = $noOriginRepo
        $fetchFail = Get-ReplayMergeCheck 'main'
        Assert-RpTrue (-not [bool]$fetchFail.Ok) 'replay-merge-check' 'a failed fetch is not Ok'
        Assert-RpTrue (-not [bool]$fetchFail.Conflict) 'replay-merge-check' 'a failed fetch is not a conflict'
        Assert-RpTrue (-not [string]::IsNullOrWhiteSpace([string]$fetchFail.Message)) 'replay-merge-check' 'a failed fetch reports a message'

        # A stale origin/main ref must not be verified against when the refresh
        # fails: break the remote after fetching so origin/main still resolves.
        $staleRemote = Join-Path $temp 'stale-origin.git'
        $staleRepo = Join-Path $temp 'stale-origin'
        & git init --bare --quiet $staleRemote
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git init --bare stale-origin failed'
        & git init --quiet $staleRepo
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git init stale-origin failed'
        & git -C $staleRepo symbolic-ref HEAD refs/heads/main
        New-RpCommit $staleRepo 'a.txt' 'a' 'stale origin init'
        & git -C $staleRepo remote add origin $staleRemote
        & git -C $staleRepo push --quiet origin main
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git push stale origin main failed'
        & git -C $staleRepo fetch --quiet origin
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git fetch stale origin failed'
        Assert-RpTrue ([bool]((& git -C $staleRepo rev-parse --verify --quiet origin/main 2>$null) | Select-Object -First 1)) 'replay-merge-check' 'the stale origin/main ref exists'
        & git -C $staleRepo checkout -q -b fix/stale-fetch
        & git -C $staleRepo remote set-url origin (Join-Path $temp 'missing-origin.git')
        $script:RepoRoot = $staleRepo
        $staleFail = Get-ReplayMergeCheck 'fix/stale-fetch'
        Assert-RpTrue (-not [bool]$staleFail.Ok) 'replay-merge-check' 'a stale-ref fetch failure is not Ok'
        Assert-RpTrue (-not [bool]$staleFail.Conflict) 'replay-merge-check' 'a stale-ref fetch failure is not a conflict'
        Assert-RpTrue (([string]$staleFail.Message) -match 'fetch|refresh') 'replay-merge-check' ("a stale-ref fetch failure reports a fetch-failure message (message: {0})" -f $staleFail.Message)

        $noMainRemote = Join-Path $temp 'no-main.git'
        $noMainRepo = Join-Path $temp 'no-main'
        & git init --bare --quiet $noMainRemote
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git init --bare no-main failed'
        & git init --quiet $noMainRepo
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git init no-main failed'
        New-RpCommit $noMainRepo 'a.txt' 'a' 'no main init'
        & git -C $noMainRepo checkout -q -b topic
        & git -C $noMainRepo remote add origin $noMainRemote
        & git -C $noMainRepo push --quiet origin topic
        Assert-RpTrue ($LASTEXITCODE -eq 0) 'replay-merge-check' 'git push topic failed'
        $script:RepoRoot = $noMainRepo
        $unresolved = Get-ReplayMergeCheck 'topic'
        Assert-RpTrue (-not [bool]$unresolved.Ok) 'replay-merge-check' 'an unresolvable origin/main is not Ok'
        Assert-RpTrue (-not [bool]$unresolved.Conflict) 'replay-merge-check' 'an unresolvable origin/main is not a conflict'
        Assert-RpTrue (-not [string]::IsNullOrWhiteSpace([string]$unresolved.Message)) 'replay-merge-check' 'an unresolvable origin/main reports a message'
        $script:RepoRoot = $repo
        Write-Host 'PASS replay-merge-check'
    } finally {
        $script:RepoRoot = $savedRoot
        $QueuePath = $savedQueuePath
        if (Test-Path -LiteralPath $temp) {
            Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

# Deterministic tooling cases: diagram lines, attempt summary, merge-conflict
# classification, setting precedence, the architect brief, and the delivery
# guard. No real queue file, gh, or network; the delivery-guard case uses a
# temp git repo and temp queue file.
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
        $task = [pscustomobject]@{ id = $Id; status = $Status; stage = 'new'; attempts = 0; queue = $Lane }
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

    # Row of the first diagram line that renders the given task id.
    function Get-DgRow([object[]]$Lines, [string]$Id) {
        $pattern = '\[[^\]]+\]\s+' + [regex]::Escape($Id) + '(?:\s|$)'
        for ($i = 0; $i -lt $Lines.Count; $i++) {
            if ($Lines[$i] -match $pattern) { return $i }
        }
        return -1
    }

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
        (New-DgTask 'dependent' 1 'pending' 'new' 0 @('dependency')),
        (New-DgTask 'dependency' 1 'done' 'merged' 1),
        (New-DgTask 'unrelated' 2 'done' 'merged' 1)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text -match '(?m)^LANE 1[ \t]+LANE 2\r?$') 'diagram-order-and-badges' ('expected LANE 1 and LANE 2 side by side on one line; got: ' + $text)
    Assert-TlTrue ($text.Contains('[pending] dependent  stage new  attempts 0')) 'diagram-order-and-badges' 'pending badge with stage and attempts'
    Assert-TlTrue (-not $text.Contains('[done] dependency')) 'diagram-order-and-badges' 'a finished dependency is hidden by default'
    Assert-TlTrue (-not ($text -match '(?m)^\s*v\s*$')) 'diagram-order-and-badges' 'a hidden finished dependency draws no connector'
    Assert-TlTrue (-not $text.Contains('[done] unrelated')) 'diagram-order-and-badges' 'finished tasks with no unfinished dependent are hidden by default'
    $allLines = @(Get-DiagramLines $tasks 0 $true)
    $text = $allLines -join "`n"
    Assert-TlTrue ($text.Contains('[done] dependency  stage merged  attempts 1')) 'diagram-order-and-badges' ('done badge with stage and attempts under -All; got: ' + $text)
    Assert-TlTrue ($text.IndexOf('dependency  stage merged') -lt $text.IndexOf('dependent  stage new')) 'diagram-order-and-badges' 'a dependency must precede its dependent'
    $depRow = Get-DgRow $allLines 'dependency'
    $dependentRow = Get-DgRow $allLines 'dependent'
    Assert-TlTrue ($dependentRow -eq $depRow + 2 -and $allLines[$depRow + 1] -match '^\s*v$') 'diagram-order-and-badges' ('a single v arrow line links the chain entries; dependency row {0}, dependent row {1}; got: {2}' -f $depRow, $dependentRow, $text)
    Assert-TlTrue (-not ($text -match '(?m)^\s*\|\s*$')) 'diagram-order-and-badges' 'the within-lane connector draws no | line'
    Write-Host 'PASS diagram-order-and-badges'

    # --- diagram-cross-lane-and-filters ------------------------------------
    $tasks = @(
        (New-DgTask 'code' 2 'pending' 'new' 0 @('spec')),
        (New-DgTask 'spec' 1 'pending' 'new' 0),
        (New-DgTask 'other' 1 'done' 'merged' 1)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text -match '-+>[ \t]*\[pending\] code') 'diagram-cross-lane-and-filters' ('expected a drawn arrow into [pending] code; got: ' + $text)
    Assert-TlTrue (-not $text.Contains('code (lane 2) -> spec (lane 1)')) 'diagram-cross-lane-and-filters' 'a drawn edge is not repeated as a text edge'
    Assert-TlTrue (-not $text.Contains('CROSS-LANE')) 'diagram-cross-lane-and-filters' 'no text section when every cross-lane edge is drawn'
    Assert-TlTrue (-not $text.Contains('other (lane 1)')) 'diagram-cross-lane-and-filters' 'unrelated done tasks are not selected'
    $text = (@(Get-DiagramLines $tasks 2 $false)) -join "`n"
    Assert-TlTrue (-not $text.Contains('LANE 1')) 'diagram-cross-lane-and-filters' '-QueueNumber 2 draws only lane 2'
    Assert-TlTrue ($text.Contains('LANE 2')) 'diagram-cross-lane-and-filters' 'lane 2 section is present'
    Assert-TlTrue ($text.Contains('CROSS-LANE')) 'diagram-cross-lane-and-filters' 'an edge with a filtered-out endpoint stays a text edge'
    Assert-TlTrue ($text.Contains('code (lane 2) -> spec (lane 1)')) 'diagram-cross-lane-and-filters' 'the lane-filtered view lists the cross-lane edge'
    Assert-TlTrue (-not ($text -match '-+>[ \t]*\[pending\]')) 'diagram-cross-lane-and-filters' 'the single-lane view draws no arrow'
    $text = (@(Get-DiagramLines $tasks 0 $true)) -join "`n"
    Assert-TlTrue ($text.Contains('[done] other  stage merged  attempts 1')) 'diagram-cross-lane-and-filters' '-All includes finished tasks'
    Write-Host 'PASS diagram-cross-lane-and-filters'

    # --- diagram-transitive-reduction --------------------------------------
    # A cross-lane dependent that lists a chain's members directly is linked
    # only to the nearest provider on the path; the implied edges are not
    # drawn, the finished dependency is hidden, and the single remaining edge
    # shares the provider's row as a straight run.
    $tasks = @(
        (New-DgTask 'root' 1 'pending' 'new' 0),
        (New-DgTask 'middle' 1 'pending' 'new' 0 @('root')),
        (New-DgTask 'nearest' 1 'pending' 'new' 0 @('middle')),
        (New-DgTask 'finished' 1 'done' 'merged' 1),
        (New-DgTask 'waiter' 2 'pending' 'new' 0 @('finished', 'root', 'middle', 'nearest'))
    )
    $lines = @(Get-DiagramLines $tasks 0 $false)
    $text = $lines -join "`n"
    $nearestRow = Get-DgRow $lines 'nearest'
    $waiterRow = Get-DgRow $lines 'waiter'
    Assert-TlTrue ($nearestRow -ge 0 -and $waiterRow -ge 0) 'diagram-transitive-reduction' ('nearest and waiter must render; nearest row {0}, waiter row {1}; got: {2}' -f $nearestRow, $waiterRow, $text)
    Assert-TlTrue ($nearestRow -eq $waiterRow) 'diagram-transitive-reduction' ('the dependent shares its nearest provider''s row; nearest row {0}, waiter row {1}' -f $nearestRow, $waiterRow)
    Assert-TlTrue ($lines[$waiterRow] -match 'nearest[^\r\n]*---+>[ \t]*\[pending\] waiter') 'diagram-transitive-reduction' ('a straight arrow links nearest and waiter; got: [{0}]' -f $lines[$waiterRow])
    Assert-TlTrue (-not $text.Contains('[done] finished')) 'diagram-transitive-reduction' 'a finished dependency is hidden by default'
    Assert-TlTrue (-not $text.Contains('+')) 'diagram-transitive-reduction' ('implied edges must not draw a branch or riser; got: ' + $text)
    Assert-TlTrue (-not $text.Contains('CROSS-LANE')) 'diagram-transitive-reduction' 'a drawn edge is not repeated as a text edge'
    Write-Host 'PASS diagram-transitive-reduction'

    # --- diagram-cross-lane-shared-row -------------------------------------
    # One shared row grid: a cross-lane dependent takes its provider's row when
    # that row is free in the dependent's lane, otherwise the nearest free row
    # below (never provider.row+1, so a multi-row edge keeps a connector row).
    $tasks = @(
        (New-DgTask 'provider' 1 'pending' 'new' 0),
        (New-DgTask 'first' 2 'pending' 'new' 0 @('provider')),
        (New-DgTask 'second' 2 'pending' 'new' 0 @('provider')),
        (New-DgTask 'tail' 2 'pending' 'new' 0 @('second'))
    )
    $lines = @(Get-DiagramLines $tasks 0 $false)
    $text = $lines -join "`n"
    $providerRow = Get-DgRow $lines 'provider'
    $firstRow = Get-DgRow $lines 'first'
    $secondRow = Get-DgRow $lines 'second'
    $tailRow = Get-DgRow $lines 'tail'
    Assert-TlTrue ($providerRow -ge 0 -and $firstRow -ge 0 -and $secondRow -ge 0 -and $tailRow -ge 0) 'diagram-cross-lane-shared-row' ('every task must render on its own row; rows: provider {0}, first {1}, second {2}, tail {3}; got: {4}' -f $providerRow, $firstRow, $secondRow, $tailRow, $text)
    Assert-TlTrue ($providerRow -eq $firstRow -and $lines[$providerRow] -match '\[pending\] provider' -and $lines[$providerRow] -match '\[pending\] first') 'diagram-cross-lane-shared-row' ('the first cross-lane dependent shares the provider row; provider row {0}, first row {1}, provider line: [{2}]' -f $providerRow, $firstRow, $lines[$providerRow])
    Assert-TlTrue ($secondRow -eq $providerRow + 2) 'diagram-cross-lane-shared-row' ('a second dependent on one provider takes the nearest free row below, provider.row+2, never provider.row+1; provider row {0}, second row {1}' -f $providerRow, $secondRow)
    Assert-TlTrue ($secondRow -lt $tailRow) 'diagram-cross-lane-shared-row' ('the second dependent precedes its own dependent; second row {0}, tail row {1}' -f $secondRow, $tailRow)
    $providerLine = $lines[$providerRow]
    Assert-TlTrue ($providerLine -match '-+' -and $providerLine.Contains('+') -and $providerLine -match '>[ \t]*\[pending\] first') 'diagram-cross-lane-shared-row' ('the provider row carries a horizontal run with a + branch and an arrowhead into [pending] first; got: [{0}]' -f $providerLine)
    Assert-TlTrue ($lines[$secondRow] -match '\+-*>[ \t]*\[pending\] second') 'diagram-cross-lane-shared-row' ('the second dependent row carries the + corner and arrowhead; got: [{0}]' -f $lines[$secondRow])
    $between = @()
    for ($r = $secondRow + 1; $r -lt $tailRow; $r++) { $between += $lines[$r] }
    Assert-TlTrue ($between.Count -eq 1 -and $between[0] -match '^\s*v$') 'diagram-cross-lane-shared-row' ('a single v connector row sits between second and tail; between: [{0}]' -f ($between -join '] ['))
    Assert-TlTrue (-not ($text.Contains('\') -or $text.Contains('/'))) 'diagram-cross-lane-shared-row' 'connectors use only ASCII |, +, -, and the arrowheads'
    foreach ($pair in @(@('first', 'provider'), @('second', 'provider'), @('tail', 'second'))) {
        $depRow = Get-DgRow $lines $pair[0]
        $provRow = Get-DgRow $lines $pair[1]
        Assert-TlTrue ($depRow -ge $provRow) 'diagram-cross-lane-shared-row' ('dependent {0} (row {1}) must not sit above provider {2} (row {3})' -f $pair[0], $depRow, $pair[1], $provRow)
    }
    Write-Host 'PASS diagram-cross-lane-shared-row'

    # --- diagram-cross-lane-riser ------------------------------------------
    # A provider that must stay above a multi-row cross-lane edge keeps a riser
    # after row alignment: the dependent is below it with a + corner, and a row
    # between them carries | at that column.
    $tasks = @(
        (New-DgTask 'spec' 1 'pending' 'new' 0),
        (New-DgTask 'p1' 2 'pending' 'new' 0),
        (New-DgTask 'p2' 2 'pending' 'new' 0 @('p1')),
        (New-DgTask 'code' 2 'pending' 'new' 0 @('p2', 'spec'))
    )
    $lines = @(Get-DiagramLines $tasks 0 $false)
    $text = $lines -join "`n"
    $specRow = Get-DgRow $lines 'spec'
    $codeRow = Get-DgRow $lines 'code'
    Assert-TlTrue ($specRow -ge 0 -and $codeRow -ge 0 -and $codeRow -gt $specRow) 'diagram-cross-lane-riser' ('the cross-lane dependent must render below its provider; spec row {0}, code row {1}; got: {2}' -f $specRow, $codeRow, $text)
    $specLine = $lines[$specRow]
    $codeLine = $lines[$codeRow]
    $sourceCol = $specLine.IndexOf('+')
    $cornerCol = $codeLine.IndexOf('+')
    Assert-TlTrue ($sourceCol -ge 0) 'diagram-cross-lane-riser' ('the provider row carries the + gutter source marker; got: [{0}]' -f $specLine)
    Assert-TlTrue ($sourceCol -eq $cornerCol) 'diagram-cross-lane-riser' ('the + source column on the provider must equal the + corner column on the dependent; source col {0}, corner col {1}, provider row: [{2}], dependent row: [{3}]' -f $sourceCol, $cornerCol, $specLine, $codeLine)
    $riserRow = ''
    for ($r = $specRow + 1; $r -lt $codeRow; $r++) {
        if ([string]::IsNullOrEmpty($riserRow) -and $lines[$r].Length -gt $sourceCol -and $lines[$r][$sourceCol] -eq '|') { $riserRow = $lines[$r] }
    }
    Assert-TlTrue (-not [string]::IsNullOrEmpty($riserRow)) 'diagram-cross-lane-riser' ('an intermediate row must carry the riser | at the edge column {0}; provider row: [{1}], dependent row: [{2}]' -f $sourceCol, $specLine, $codeLine)
    Assert-TlTrue ($codeLine -match '\+-*>[ \t]*\[pending\] code') 'diagram-cross-lane-riser' ('the arrowhead is adjacent to [pending] code; got: [{0}]' -f $codeLine)
    Assert-TlTrue (-not $text.Contains('code (lane 2) -> spec (lane 1)')) 'diagram-cross-lane-riser' 'a drawn edge is not repeated as a text edge'
    Assert-TlTrue (-not $text.Contains('CROSS-LANE')) 'diagram-cross-lane-riser' 'no text section when every cross-lane edge is drawn'
    Write-Host 'PASS diagram-cross-lane-riser'

    # --- diagram-cross-lane-reverse ----------------------------------------
    $tasks = @(
        (New-DgTask 'consumer' 1 'pending' 'new' 0 @('provider')),
        (New-DgTask 'provider' 2 'pending' 'new' 0)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text -match '(?m)^\s+\[pending\] consumer[^\r\n]*<-+') 'diagram-cross-lane-reverse' ('the lane-1 dependent carries a left arrowhead; got: ' + $text)
    Assert-TlTrue (-not $text.Contains('consumer (lane 1) -> provider (lane 2)')) 'diagram-cross-lane-reverse' 'a drawn edge is not repeated as a text edge'
    Assert-TlTrue (-not $text.Contains('CROSS-LANE')) 'diagram-cross-lane-reverse' 'no text section when every cross-lane edge is drawn'
    Write-Host 'PASS diagram-cross-lane-reverse'

    # --- diagram-cross-lane-reverse-riser ----------------------------------
    # A lane-1 dependent that must stay below a lane-2 provider keeps the
    # reverse riser after row alignment: + on the provider row, a + corner and
    # left arrowhead on the dependent row, and | between them at that column.
    $tasks = @(
        (New-DgTask 'p1' 2 'pending' 'new' 0),
        (New-DgTask 'p2' 2 'pending' 'new' 0 @('p1')),
        (New-DgTask 'c0' 1 'pending' 'new' 0),
        (New-DgTask 'c1' 1 'pending' 'new' 0 @('c0')),
        (New-DgTask 'consumer' 1 'pending' 'new' 0 @('c1', 'p2'))
    )
    $lines = @(Get-DiagramLines $tasks 0 $false)
    $text = $lines -join "`n"
    $p2Row = Get-DgRow $lines 'p2'
    $consumerRow = Get-DgRow $lines 'consumer'
    Assert-TlTrue ($p2Row -ge 0 -and $consumerRow -ge 0 -and $consumerRow -gt $p2Row) 'diagram-cross-lane-reverse-riser' ('the lane-1 dependent must render below its lane-2 provider; p2 row {0}, consumer row {1}; got: {2}' -f $p2Row, $consumerRow, $text)
    $p2Line = $lines[$p2Row]
    $consumerLine = $lines[$consumerRow]
    Assert-TlTrue ($consumerLine -match 'consumer[^\r\n]*<' -and $consumerLine -match '<-+') 'diagram-cross-lane-reverse-riser' ('the consumer row carries a left arrowhead and a rightward run toward the riser; got: [{0}]' -f $consumerLine)
    $sourceCol = $p2Line.IndexOf('+')
    $cornerCol = $consumerLine.IndexOf('+')
    Assert-TlTrue ($sourceCol -ge 0 -and $cornerCol -ge 0 -and $sourceCol -eq $cornerCol) 'diagram-cross-lane-reverse-riser' ('the + source column on the provider must equal the + corner column on the dependent; source col {0}, corner col {1}, provider row: [{2}], dependent row: [{3}]' -f $sourceCol, $cornerCol, $p2Line, $consumerLine)
    $riserRow = ''
    for ($r = $p2Row + 1; $r -lt $consumerRow; $r++) {
        if ([string]::IsNullOrEmpty($riserRow) -and $lines[$r].Length -gt $sourceCol -and $lines[$r][$sourceCol] -eq '|') { $riserRow = $lines[$r] }
    }
    Assert-TlTrue (-not [string]::IsNullOrEmpty($riserRow)) 'diagram-cross-lane-reverse-riser' ('an intermediate row must carry the riser | at the edge column {0}; provider row: [{1}], dependent row: [{2}]' -f $sourceCol, $p2Line, $consumerLine)
    Assert-TlTrue (-not $text.Contains('CROSS-LANE')) 'diagram-cross-lane-reverse-riser' 'a drawn edge is not repeated as a text edge'
    Assert-TlTrue (-not ($text.Contains('\') -or $text.Contains('/'))) 'diagram-cross-lane-reverse-riser' 'connectors use only ASCII |, +, -, and the arrowheads'
    Write-Host 'PASS diagram-cross-lane-reverse-riser'

    # --- diagram-cross-lane-mixed ------------------------------------------
    # t1 (lane 1) waits on t3 (lane 2) and t2 (lane 2) waits on t1, so t3 must
    # precede t2 in lane 2 even though the task list names t2 first. The shared
    # grid must keep that dependency order, put t1 on t3's row, keep t2 below
    # t1, and stay bounded instead of climbing an ever-growing column.
    $tasks = @(
        (New-DgTask 't1' 1 'pending' 'new' 0 @('t3')),
        (New-DgTask 't2' 2 'pending' 'new' 0 @('t1')),
        (New-DgTask 't3' 2 'pending' 'new' 0)
    )
    $lines = @(Get-DiagramLines $tasks 0 $false)
    $text = $lines -join "`n"
    $t1RowIndex = Get-DgRow $lines 't1'
    $t2RowIndex = Get-DgRow $lines 't2'
    $t3RowIndex = Get-DgRow $lines 't3'
    Assert-TlTrue ($t1RowIndex -ge 0 -and $t2RowIndex -ge 0 -and $t3RowIndex -ge 0) 'diagram-cross-lane-mixed' ('every task must render; rows: t1 {0}, t2 {1}, t3 {2}; got: {3}' -f $t1RowIndex, $t2RowIndex, $t3RowIndex, $text)
    Assert-TlTrue ($t1RowIndex -eq $t3RowIndex) 'diagram-cross-lane-mixed' ('t1 waits on t3, so it shares t3''s row; t1 row {0}, t3 row {1}' -f $t1RowIndex, $t3RowIndex)
    Assert-TlTrue ($t3RowIndex -lt $t2RowIndex) 'diagram-cross-lane-mixed' ('t2 waits on t1 which waits on t3, so t3 stays above t2; t3 row {0}, t2 row {1}' -f $t3RowIndex, $t2RowIndex)
    Assert-TlTrue ($t2RowIndex -ge $t1RowIndex + 2) 'diagram-cross-lane-mixed' ('a multi-row edge keeps a row between t1 and t2; t1 row {0}, t2 row {1}' -f $t1RowIndex, $t2RowIndex)
    Assert-TlTrue ($lines[$t1RowIndex].Contains('<')) 'diagram-cross-lane-mixed' ('the [pending] t1 row carries a left arrowhead in the gutter; got: ' + $lines[$t1RowIndex])
    Assert-TlTrue ($lines[$t2RowIndex] -match '>[ \t]*\[pending\] t2') 'diagram-cross-lane-mixed' ('the lane-2 dependent carries a right arrowhead beside its cell; got: ' + $lines[$t2RowIndex])
    Assert-TlTrue ($text.Contains('>') -and $text.Contains('<')) 'diagram-cross-lane-mixed' 'both arrowheads survive'
    Assert-TlTrue ($lines.Count -le 8) 'diagram-cross-lane-mixed' ('the layout must stay bounded, not diverge into a huge column; line count {0}' -f $lines.Count)
    Assert-TlTrue (-not ($text.Contains('\') -or $text.Contains('/'))) 'diagram-cross-lane-mixed' 'connectors use only ASCII |, +, -, and the arrowheads'
    Assert-TlTrue (-not $text.Contains('CROSS-LANE')) 'diagram-cross-lane-mixed' 'no text section when every cross-lane edge is drawn'
    Write-Host 'PASS diagram-cross-lane-mixed'

    # --- diagram-connectors -------------------------------------------------
    $tasks = @(
        (New-DgTask 'alpha' 1 'pending' 'new' 0),
        (New-DgTask 'beta' 1 'pending' 'new' 0)
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue (-not ($text -match '(?m)^\s*v\s*$')) 'diagram-connectors' 'independent tasks must not draw a connector'
    Assert-TlTrue (-not ($text -match '-+>')) 'diagram-connectors' 'independent tasks must not draw a cross-lane arrow'
    Assert-TlTrue (-not ($text -match '<+-')) 'diagram-connectors' 'independent tasks must not draw a reverse cross-lane arrow'
    $tasks = @(
        (New-DgTask 'dependency' 1 'pending' 'new' 0),
        (New-DgTask 'dependent' 1 'pending' 'new' 0 @('dependency'))
    )
    $text = (@(Get-DiagramLines $tasks 0 $false)) -join "`n"
    Assert-TlTrue ($text -match '(?m)^\s*v\s*$') 'diagram-connectors' 'a dependency pair must draw a connector'
    Assert-TlTrue (-not ($text -match '(?m)^\s*\|\s*$')) 'diagram-connectors' 'a dependency pair draws one v line, no | riser'
    Write-Host 'PASS diagram-connectors'

    # --- diagram-lane-shifts-up --------------------------------------------
    # A lane-2 block waits on a lane-1 chain. When the chain shortens, the
    # dependent moves up onto its provider's row and the rest of lane 2
    # follows, leaving no blank row where the finished task used to be.
    $tasks = @(
        (New-DgTask 'first' 1 'pending' 'new' 0),
        (New-DgTask 'provider' 1 'pending' 'new' 0 @('first')),
        (New-DgTask 'waiter' 2 'pending' 'new' 0 @('provider')),
        (New-DgTask 'next' 2 'pending' 'new' 0),
        (New-DgTask 'last' 2 'pending' 'new' 0)
    )
    $lines = @(Get-DiagramLines $tasks 0 $false)
    $text = $lines -join "`n"
    $firstRow = Get-DgRow $lines 'first'
    $providerRow = Get-DgRow $lines 'provider'
    $waiterRow = Get-DgRow $lines 'waiter'
    $nextRow = Get-DgRow $lines 'next'
    $lastRow = Get-DgRow $lines 'last'
    Assert-TlTrue ($providerRow -eq $firstRow + 2 -and $waiterRow -eq $providerRow) 'diagram-lane-shifts-up' ('the waiter shares its provider row; provider row {0}, waiter row {1}; got: {2}' -f $providerRow, $waiterRow, $text)
    Assert-TlTrue ($nextRow -eq $waiterRow + 1 -and $lastRow -eq $nextRow + 1) 'diagram-lane-shifts-up' ('lane 2 follows with no gap; waiter {0}, next {1}, last {2}; got: {3}' -f $waiterRow, $nextRow, $lastRow, $text)
    Assert-TlTrue ($lines[$providerRow] -match 'provider[^\r\n]*---+>[ \t]*\[pending\] waiter') 'diagram-lane-shifts-up' ('a straight arrow links provider and waiter; got: [{0}]' -f $lines[$providerRow])
    Assert-TlTrue ($lines[$firstRow + 1] -match '^\s*v$') 'diagram-lane-shifts-up' ('the lane-1 pair is linked by one v line; line: [{0}]' -f $lines[$firstRow + 1])
    Write-Host 'PASS diagram-lane-shifts-up'

    # --- diagram-cross-lane-unselected -------------------------------------
    $tasks = @(
        (New-DgTask 'consumer' 1 'pending' 'new' 0 @('provider')),
        (New-DgTask 'provider' 2 'pending' 'new' 0)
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

    # --- claude-output ------------------------------------------------------
    $parsed = ConvertFrom-ClaudeOutput '{"type":"result","subtype":"success","result":"hello","num_turns":4,"duration_ms":1200,"usage":{"input_tokens":10,"cache_creation_input_tokens":2,"cache_read_input_tokens":5,"output_tokens":3,"output_tokens_details":{"thinking_tokens":1}},"total_cost_usd":0.25,"modelUsage":{"deepseek-standard":{"inputTokens":10,"outputTokens":3,"cacheReadInputTokens":5,"cacheCreationInputTokens":2,"thinkingTokens":1,"costUSD":0.25}}}'
    Assert-TlEqual $parsed.Text 'hello' 'claude-output' 'the result text is unwrapped'
    Assert-TlEqual (Get-UsageNumber $parsed.Usage 'input_tokens') 10 'claude-output' 'input tokens are read'
    Assert-TlEqual (Get-UsageNumber $parsed.Usage 'cache_read_input_tokens') 5 'claude-output' 'cache reads are read'
    Assert-TlEqual (Get-UsageNumber $parsed.Usage 'cache_creation_input_tokens') 2 'claude-output' 'cache writes are read'
    Assert-TlEqual (Get-UsageNumber $parsed.Usage 'output_tokens') 3 'claude-output' 'output tokens are read'
    Assert-TlEqual (Get-UsageNumber $parsed.Usage.output_tokens_details 'thinking_tokens') 1 'claude-output' 'thinking tokens are read'
    Assert-TlTrue ([Math]::Abs([double]$parsed.CostUsd - 0.25) -lt 1e-9) 'claude-output' 'the CLI cost estimate is carried'
    Assert-TlTrue ($null -ne $parsed.ModelUsage) 'claude-output' 'per-model usage is carried'
    Assert-TlEqual (Get-UsageNumber $parsed.ModelUsage.'deepseek-standard' 'inputTokens') 10 'claude-output' 'per-model input tokens are read'
    Assert-TlEqual $parsed.NumTurns 4 'claude-output' 'num_turns is carried'
    Assert-TlEqual $parsed.DurationMs 1200 'claude-output' 'duration_ms is carried'
    $plain = ConvertFrom-ClaudeOutput 'plain agent text'
    Assert-TlEqual $plain.Text 'plain agent text' 'claude-output' 'non-JSON stdout is the text'
    Assert-TlTrue ($null -eq $plain.Usage) 'claude-output' 'non-JSON stdout has no usage'
    $partial = ConvertFrom-ClaudeOutput '{"type":"result","result":"cut'
    Assert-TlEqual $partial.Text '{"type":"result","result":"cut' 'claude-output' 'partial JSON falls back to raw text'
    Assert-TlTrue ($null -eq $partial.Usage) 'claude-output' 'partial JSON has no usage'
    $script:UsageTotals = $null
    $savedLogPath = $script:LogPath
    $usageLog = Join-Path ([System.IO.Path]::GetTempPath()) ("flex-odbc-usage-" + [guid]::NewGuid().ToString() + '.log')
    $script:LogPath = $usageLog
    Add-ClaudeUsage $parsed 'test'
    Add-ClaudeUsage $parsed 'test'
    $usageText = ''
    if (Test-Path -LiteralPath $usageLog) { $usageText = Get-Content -LiteralPath $usageLog -Raw }
    Assert-TlTrue ($usageText -match 'usage-model test model=deepseek-standard in=10 cache_read=5 cache_write=2 out=3 thinking=1 cli_cost_usd=0.250000') 'claude-usage' 'the per-model usage line is emitted'
    Assert-TlTrue ($usageText -match 'usage-meta test turns=4 duration_ms=1200') 'claude-usage' 'the turns and duration line is emitted'
    Remove-Item -LiteralPath $usageLog -Force -ErrorAction SilentlyContinue
    $script:LogPath = $savedLogPath
    Assert-TlEqual $script:UsageTotals.calls 2 'claude-usage' 'both invocations are counted'
    Assert-TlEqual $script:UsageTotals.input 20 'claude-usage' 'input tokens accumulate'
    Assert-TlEqual $script:UsageTotals.output 6 'claude-usage' 'output tokens accumulate'
    Assert-TlEqual $script:UsageTotals.thinking 2 'claude-usage' 'thinking tokens accumulate'
    Assert-TlTrue ((Format-UsageTotal $script:UsageTotals) -like 'usage total: calls=2*') 'claude-usage' 'the total line is formatted'
    $script:UsageTotals = $null
    Assert-TlEqual (Format-UsageTotal $script:UsageTotals) '' 'claude-usage' 'no invocations emit no total'
    Write-Host 'PASS claude-usage'

    # --- task-boundary ------------------------------------------------------
    $begin = Format-TaskBoundary 'begin' '0-perf-mock' 1 'delivery, stage pr_open'
    Assert-TlEqual $begin '====== begin task 0-perf-mock attempt 1 (delivery, stage pr_open) ======' 'task-boundary' 'the begin boundary names the task, attempt, and mode'
    $end = Format-TaskBoundary 'end' '0-perf-mock' 2 'done, PR #563, 00:22'
    Assert-TlEqual $end '====== end task 0-perf-mock attempt 2 (done, PR #563, 00:22) ======' 'task-boundary' 'the end boundary names the outcome and elapsed time'
    $bare = Format-TaskBoundary 'begin' 'x' 1 ''
    Assert-TlEqual $bare '====== begin task x attempt 1 ======' 'task-boundary' 'an empty detail leaves no empty parentheses'
    Write-Host 'PASS task-boundary'

    # --- delivery-checks-classification -----------------------------------
    $ck0 = [DateTime]::new(2026, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
    function New-CkTask($events) { [pscustomobject]@{ progress = @($events) } }
    function New-CkEntry([string]$event, [string]$detail, [int]$seconds) {
        [pscustomobject]@{ event = $event; detail = $detail; at = $ck0.AddSeconds($seconds) }
    }

    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #1 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #1 checks failed: Build FAILURE' 60),
        (New-CkEntry 'coder-start' 'spawning task-coder' 120),
        (New-CkEntry 'checks-passed' 'PR #1 checks passed' 300)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.FirstRun 'real' 'delivery-checks-classification' 'a recorded fix recovers as real'
    Assert-TlEqual @($result.Events).Count 1 'delivery-checks-classification' 'one checks-failed event'
    Assert-TlEqual $result.Events[0].Category 'real' 'delivery-checks-classification' 'the fixed failure is real'
    Assert-TlTrue $result.Recovered 'delivery-checks-classification' 'checks-passed recovers the delivery'
    Assert-TlTrue ((Format-ChecksClassification $result).StartsWith('checks: first-run=real')) 'delivery-checks-classification' 'the per-task line names the first-run category'

    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #2 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #2 checks failed: no checks in rollup' 60),
        (New-CkEntry 'claimed' 'attempt 2' 61),
        (New-CkEntry 'pr-submitted' 'PR #2 submitted' 62),
        (New-CkEntry 'checks-passed' 'PR #2 checks passed' 300)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.FirstRun 'check-wait' 'delivery-checks-classification' 'an empty rollup is check-wait, not a failure'
    Assert-TlEqual $result.Events[0].Category 'check-wait' 'delivery-checks-classification' 'no-rollup stays check-wait'
    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #3 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #3 checks failed: Java sample IN_PROGRESS' 60),
        (New-CkEntry 'checks-passed' 'PR #3 checks passed' 300)
    )
    Assert-TlEqual (Get-ProgressDeliveryClassification $task).Events[0].Category 'check-wait' 'delivery-checks-classification' 'IN_PROGRESS is check-wait even without no-rollup'

    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #4 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #4 checks failed: Rust sample FAILURE' 60),
        (New-CkEntry 'claimed' 'attempt 2' 61),
        (New-CkEntry 'pr-submitted' 'PR #4 submitted' 62),
        (New-CkEntry 'merged' 'PR #4 merged' 300)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.FirstRun 'retried' 'delivery-checks-classification' 'a rerun with no recorded fix is retried-to-green'
    Assert-TlTrue $result.Recovered 'delivery-checks-classification' 'merged recovers the delivery'

    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #5 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #5 checks failed: build-test FAILURE' 60)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.FirstRun 'superseded' 'delivery-checks-classification' 'an unresolved retired context is superseded'
    Assert-TlTrue (-not $result.Recovered) 'delivery-checks-classification' 'an unresolved delivery is not recovered'

    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #6 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #6 checks failed: Build FAILURE' 60)
    )
    Assert-TlEqual (Get-ProgressDeliveryClassification $task).FirstRun 'open' 'delivery-checks-classification' 'an unresolved current context is open'

    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #7 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #7 checks failed: no checks in rollup' 60),
        (New-CkEntry 'claimed' 'attempt 2' 61),
        (New-CkEntry 'pr-submitted' 'PR #7 submitted' 62),
        (New-CkEntry 'checks-failed' 'PR #7 checks failed: Build FAILURE' 120),
        (New-CkEntry 'coder-start' 'spawning task-coder' 180),
        (New-CkEntry 'checks-passed' 'PR #7 checks passed' 300)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.FirstRun 'check-wait' 'delivery-checks-classification' 'first-run keeps the first failure category'
    Assert-TlEqual (@($result.Events | ForEach-Object { $_.Category }) -join ',') 'check-wait,real' 'delivery-checks-classification' 'later events keep their own category'
    $text = Get-ChecksSummaryText @($result)
    Assert-TlTrue ($text.Contains('1 delivery(s) with a failure')) 'delivery-checks-classification' ('aggregate delivery count; got: ' + $text)
    Assert-TlTrue ($text.Contains('first-run real 0, retried 0, check-wait 1')) 'delivery-checks-classification' ('aggregate first-run counts; got: ' + $text)
    Assert-TlTrue ($text.Contains('events real 1, retried 0, check-wait 1')) 'delivery-checks-classification' ('aggregate event counts; got: ' + $text)
    Assert-TlTrue ($text.Contains('recovered 1/1')) 'delivery-checks-classification' ('aggregate recovery count; got: ' + $text)
    Assert-TlEqual (Get-ChecksSummaryText @()) '' 'delivery-checks-classification' 'no failures means no summary line'

    $contexts = @(Get-ProgressFailingContexts 'PR #8 checks failed: rust-sample FAILURE, csharp-sample FAILURE, java-sample FAILURE')
    Assert-TlEqual ($contexts -join ',') 'rust-sample,csharp-sample,java-sample' 'delivery-checks-classification' 'every failing context is parsed'
    Assert-TlTrue (Test-ProgressAllContextsRetired $contexts) 'delivery-checks-classification' 'all legacy sample contexts are retired'
    $contexts = @(Get-ProgressFailingContexts 'PR #9 checks failed: Build FAILURE')
    Assert-TlTrue (-not (Test-ProgressAllContextsRetired $contexts)) 'delivery-checks-classification' 'a current context is not retired'
    Assert-TlEqual (@(Get-ProgressFailingContexts 'PR #10 checks still pending after 15 extra minute(s): Build IN_PROGRESS').Count) 0 'delivery-checks-classification' 'a pending detail has no failing-context list'
    Write-Host 'PASS delivery-checks-classification'

    # --- delivery-checks-recovered-state ----------------------------------
    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #11 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #11 checks failed: Build FAILURE' 60),
        (New-CkEntry 'checks-passed' 'PR #11 checks passed' 120),
        (New-CkEntry 'checks-failed' 'PR #11 checks failed: Unit tests FAILURE' 180)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.Events[0].Category 'retried' 'delivery-checks-recovered-state' 'the early failure recovered'
    Assert-TlEqual $result.Events[1].Category 'open' 'delivery-checks-recovered-state' 'the last failure is still open'
    Assert-TlTrue (-not $result.Recovered) 'delivery-checks-recovered-state' 'a latest open failure is not recovered'
    Assert-TlTrue ((Format-ChecksClassification $result).EndsWith('| unrecovered')) 'delivery-checks-recovered-state' 'the per-task line prints unrecovered'
    Write-Host 'PASS delivery-checks-recovered-state'

    # --- delivery-checks-pr-match -----------------------------------------
    $task = New-CkTask @(
        (New-CkEntry 'pr-submitted' 'PR #12 submitted' 0),
        (New-CkEntry 'checks-failed' 'PR #12 checks failed: Build FAILURE' 60),
        (New-CkEntry 'pr-submitted' 'PR #99 submitted' 120),
        (New-CkEntry 'checks-passed' 'PR #99 checks passed' 180),
        (New-CkEntry 'merged' 'PR #99 merged' 240),
        (New-CkEntry 'checks-failed' 'PR #12 checks failed: Build FAILURE' 300)
    )
    $result = Get-ProgressDeliveryClassification $task
    Assert-TlEqual $result.Events[0].Category 'open' 'delivery-checks-pr-match' 'PR #99 does not recover PR #12'
    Assert-TlEqual $result.Events[1].Category 'open' 'delivery-checks-pr-match' 'the later PR #12 failure is open'
    Assert-TlTrue (-not $result.Recovered) 'delivery-checks-pr-match' 'another PR never recovers this one'
    $task = New-CkTask @(
        (New-CkEntry 'checks-failed' 'checks failed: Build FAILURE' 0),
        (New-CkEntry 'merged' 'merged' 60)
    )
    Assert-TlTrue (Get-ProgressDeliveryClassification $task).Recovered 'delivery-checks-pr-match' 'unknown PR numbers stay permissive'
    Write-Host 'PASS delivery-checks-pr-match'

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
    $mixed = @(
        '0123456789abcdef',
        'docs/a.md',
        'Auto-merging docs/a.md',
        'CONFLICT (content): Merge conflict in docs/a.md',
        'sdk/b.rs'
    )
    $paths = @(Get-ConflictPathsFromMergeTree $mixed 1)
    Assert-TlEqual $paths.Count 2 'conflict-classification' 'diagnostic messages are filtered from paths'
    Assert-TlEqual $paths[0] 'docs/a.md' 'conflict-classification' 'first real path after diagnostics'
    Assert-TlEqual $paths[1] 'sdk/b.rs' 'conflict-classification' 'second real path after diagnostics'
    Assert-TlEqual (@(Get-ConflictPathsFromMergeTree @('0123', 'CONFLICT (content): Merge conflict in x') 1)).Count 0 'conflict-classification' 'a diagnostic-only conflict has no paths'
    Assert-TlEqual (@(Get-ConflictPathsFromMergeTree @('0123', 'docs/a.md') 2)).Count 0 'conflict-classification' 'a git error is not a conflict'
    Assert-TlEqual (Get-ConflictMergeRef 'feat/x' $true) 'origin/feat/x' 'conflict-classification' 'the remote tip is preferred'
    Assert-TlEqual (Get-ConflictMergeRef 'feat/x' $false) 'feat/x' 'conflict-classification' 'the local branch is the fallback'
    Assert-TlEqual (Get-ConflictMergeRef '' $true) '' 'conflict-classification' 'no branch has no merge ref'
    # A non-ASCII conflicting path is read raw (core.quotepath=false, UTF-8),
    # not quoted by git's default core.quotepath.
    $conflictRepo = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-conflict-' + [guid]::NewGuid().ToString('N'))
    $savedConflictRoot = $script:RepoRoot
    try {
        New-Item -ItemType Directory -Path $conflictRepo -Force | Out-Null
        & git -C $conflictRepo init -q -b main 2>$null
        New-Item -ItemType Directory -Path (Join-Path $conflictRepo 'docs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $conflictRepo 'docs/é.md') -Value 'base' -Encoding utf8
        & git -C $conflictRepo add -- 'docs/é.md'
        & git -C $conflictRepo commit -q -m 'base'
        & git -C $conflictRepo checkout -q -b feat/conflict
        Set-Content -LiteralPath (Join-Path $conflictRepo 'docs/é.md') -Value 'branch' -Encoding utf8
        & git -C $conflictRepo add -- 'docs/é.md'
        & git -C $conflictRepo commit -q -m 'branch change'
        & git -C $conflictRepo checkout -q main
        Set-Content -LiteralPath (Join-Path $conflictRepo 'docs/é.md') -Value 'main' -Encoding utf8
        & git -C $conflictRepo add -- 'docs/é.md'
        & git -C $conflictRepo commit -q -m 'main change'
        $conflictMain = ((& git -C $conflictRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $conflictRepo update-ref refs/remotes/origin/main $conflictMain
        $script:RepoRoot = $conflictRepo
        $conflictPaths = @(Get-ConflictingPaths 'feat/conflict')
        Assert-TlTrue ($conflictPaths -contains 'docs/é.md') 'conflict-classification' ("a non-ASCII conflicting path is decoded raw; got: $($conflictPaths -join ', ')")
        Assert-TlEqual (@($conflictPaths | Where-Object { ([string]$_).StartsWith('"') }).Count) 0 'conflict-classification' 'a non-ASCII conflicting path is not quoted'
    } finally {
        $script:RepoRoot = $savedConflictRoot
        Remove-Item -LiteralPath $conflictRepo -Recurse -Force -ErrorAction SilentlyContinue
    }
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
    $queue = [pscustomobject]@{ tasks = @() }
    Assert-TlEqual (Get-ConflictRepairAttempts $queue) 3 'conflict-repair-setting' 'default when absent'
    $queue = [pscustomobject]@{ tasks = @(); conflict_repair_attempts = 2 }
    Assert-TlEqual (Get-ConflictRepairAttempts $queue) 2 'conflict-repair-setting' 'queue conflict_repair_attempts'
    $queue = [pscustomobject]@{ tasks = @(); conflict_repair_attempts = 0 }
    Assert-TlEqual (Get-ConflictRepairAttempts $queue) 0 'conflict-repair-setting' 'an explicit zero disables repair'
    Write-Host 'PASS conflict-repair-setting'

    # --- conflict-repair-race-budget --------------------------------------
    Assert-TlTrue (-not (Test-ConflictRepairRace '' 'abc')) 'conflict-repair-race-budget' 'no previous repair base is not a race'
    Assert-TlTrue (-not (Test-ConflictRepairRace 'abc' '')) 'conflict-repair-race-budget' 'a missing current main tip is not a race'
    Assert-TlTrue (-not (Test-ConflictRepairRace 'abc' 'abc')) 'conflict-repair-race-budget' 'an unchanged origin/main is not a race'
    Assert-TlTrue (Test-ConflictRepairRace 'abc' 'def') 'conflict-repair-race-budget' 'origin/main advanced since the last repair is a race'
    $raceDecision = Get-ConflictRepairBudgetDecision -Used 1 -Limit 3 -IsRace $true -RaceRetriesUsed 0 -RaceBound 2
    Assert-TlEqual $raceDecision.Action 'race-retry' 'conflict-repair-race-budget' 'a race within the bound retries'
    Assert-TlEqual $raceDecision.Used 1 'conflict-repair-race-budget' 'a race retry does not spend an attempt'
    Assert-TlEqual $raceDecision.RaceRetriesUsed 1 'conflict-repair-race-budget' 'a race retry increments the race counter'
    $nonRaceDecision = Get-ConflictRepairBudgetDecision -Used 1 -Limit 3 -IsRace $false -RaceRetriesUsed 0 -RaceBound 2
    Assert-TlEqual $nonRaceDecision.Action 'attempt' 'conflict-repair-race-budget' 'a non-race conflict consumes an attempt'
    Assert-TlEqual $nonRaceDecision.Used 2 'conflict-repair-race-budget' 'a non-race conflict increments used'
    $racePastBound = Get-ConflictRepairBudgetDecision -Used 1 -Limit 3 -IsRace $true -RaceRetriesUsed 2 -RaceBound 2
    Assert-TlEqual $racePastBound.Action 'attempt' 'conflict-repair-race-budget' 'a race past the bound falls through to a normal attempt'
    Assert-TlEqual $racePastBound.Used 2 'conflict-repair-race-budget' 'a race past the bound consumes an attempt'
    $racePastBoundExhausted = Get-ConflictRepairBudgetDecision -Used 3 -Limit 3 -IsRace $true -RaceRetriesUsed 2 -RaceBound 2
    Assert-TlEqual $racePastBoundExhausted.Action 'exhausted' 'conflict-repair-race-budget' 'a race past the bound can exhaust the budget'
    $raceOverLimit = Get-ConflictRepairBudgetDecision -Used 3 -Limit 3 -IsRace $true -RaceRetriesUsed 0 -RaceBound 2
    Assert-TlEqual $raceOverLimit.Action 'race-retry' 'conflict-repair-race-budget' 'a race within the bound retries without spending the exhausted budget'
    $disabledDecision = Get-ConflictRepairBudgetDecision -Used 0 -Limit 0 -IsRace $false -RaceRetriesUsed 0 -RaceBound 2
    Assert-TlEqual $disabledDecision.Action 'exhausted' 'conflict-repair-race-budget' 'zero attempts disables repair'
    Write-Host 'PASS conflict-repair-race-budget'

    # --- conflict-repair-state-update -------------------------------------
    # The cycle applies a budget decision through Get-ConflictRepairStateUpdate:
    # a race retry leaves the attempt counter unchanged, increments the race
    # counter, and records the origin/main tip a successful repair was verified
    # against; a non-race consumes an attempt; a race past the bound falls
    # through to a normal attempt.
    $raceState = Get-ConflictRepairStateUpdate -Decision $raceDecision -Used 1 -RaceRetriesUsed 0 -RepairOk $true -BaseMainTip 'main-tip-1'
    Assert-TlEqual $raceState.Used 1 'conflict-repair-state-update' 'a race retry leaves the attempt counter unchanged'
    Assert-TlEqual $raceState.RaceRetriesUsed 1 'conflict-repair-state-update' 'a race retry increments the race counter'
    Assert-TlEqual $raceState.BaseMainTip 'main-tip-1' 'conflict-repair-state-update' 'a successful race retry records the verified main tip'
    $raceApplied = Get-ConflictRepairStateUpdate -Decision $raceDecision -Used $raceState.Used -RaceRetriesUsed $raceState.RaceRetriesUsed -RepairOk $true -BaseMainTip 'main-tip-1'
    Assert-TlEqual $raceApplied.Used 1 'conflict-repair-state-update' 're-applying the race state leaves the attempt counter unchanged'
    Assert-TlEqual $raceApplied.RaceRetriesUsed 1 'conflict-repair-state-update' 're-applying the race state keeps the race counter'
    $raceFailed = Get-ConflictRepairStateUpdate -Decision $raceDecision -Used 1 -RaceRetriesUsed 0 -RepairOk $false -BaseMainTip 'main-tip-1'
    Assert-TlEqual $raceFailed.BaseMainTip '' 'conflict-repair-state-update' 'a failed repair does not record a main tip'
    $nonRaceState = Get-ConflictRepairStateUpdate -Decision $nonRaceDecision -Used 1 -RaceRetriesUsed 0 -RepairOk $true -BaseMainTip 'main-tip-2'
    Assert-TlEqual $nonRaceState.Used 2 'conflict-repair-state-update' 'a non-race conflict consumes an attempt'
    Assert-TlEqual $nonRaceState.RaceRetriesUsed 0 'conflict-repair-state-update' 'a non-race conflict leaves the race counter unchanged'
    Assert-TlEqual $nonRaceState.BaseMainTip 'main-tip-2' 'conflict-repair-state-update' 'a successful non-race repair records the verified main tip'
    $pastBoundState = Get-ConflictRepairStateUpdate -Decision $racePastBound -Used 1 -RaceRetriesUsed 2 -RepairOk $false
    Assert-TlEqual $pastBoundState.Action 'attempt' 'conflict-repair-state-update' 'a race past the bound falls through to an attempt'
    Assert-TlEqual $pastBoundState.Used 2 'conflict-repair-state-update' 'a race past the bound consumes an attempt'
    Assert-TlEqual $pastBoundState.RaceRetriesUsed 2 'conflict-repair-state-update' 'a race past the bound does not increment the race counter'
    $exhaustedState = Get-ConflictRepairStateUpdate -Decision $disabledDecision -Used 0 -RaceRetriesUsed 0
    Assert-TlEqual $exhaustedState.Action 'exhausted' 'conflict-repair-state-update' 'an exhausted budget stays exhausted'
    Assert-TlEqual $exhaustedState.Used 0 'conflict-repair-state-update' 'an exhausted budget leaves the attempt counter unchanged'
    Write-Host 'PASS conflict-repair-state-update'

    # --- architect-repair-budget ------------------------------------------
    Assert-TlEqual $script:ArchitectRepairLimit 3 'architect-repair-budget' 'the hard cap is three'
    $normal = [pscustomobject]@{
        stage = 'implemented'
        progress = @(
            [pscustomobject]@{ event = 'claimed'; detail = 'attempt 1' },
            [pscustomobject]@{ event = 'reviewed'; detail = 'reviewed' },
            [pscustomobject]@{ event = 'implemented'; detail = 'implemented' }
        )
    }
    Assert-TlEqual (Get-ArchitectRepairCount $normal) 0 'architect-repair-budget' 'no architect-repair events'
    $conflictRepairs = [pscustomobject]@{
        stage = 'pr_open'
        progress = @(
            [pscustomobject]@{ event = 'pr-conflict'; detail = 'conflict' },
            [pscustomobject]@{ event = 'pr-repair'; detail = 'repair failed' },
            [pscustomobject]@{ event = 'conflict_repair'; detail = 'attempt' }
        )
    }
    Assert-TlEqual (Get-ArchitectRepairCount $conflictRepairs) 0 'architect-repair-budget' 'pr-repair and conflict_repair do not count'
    $repaired = [pscustomobject]@{
        stage = 'implemented'
        progress = @(
            [pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 1/3: build' },
            [pscustomobject]@{ event = 'claimed'; detail = 'attempt 1' }
        )
    }
    Assert-TlEqual (Get-ArchitectRepairCount $repaired) 1 'architect-repair-budget' 'one architect-repair event is counted'
    Assert-TlTrue (Test-PendingArchitectRepair $repaired) 'architect-repair-budget' 'a claimed repair task is pending repair'
    Assert-TlEqual (Get-ArchitectBriefKind $repaired) 'repair' 'architect-repair-budget' 'the repair brief is selected'
    Assert-TlTrue (-not (Test-PendingArchitectRepair ([pscustomobject]@{ stage = 'implemented' }))) 'architect-repair-budget' 'no progress is not a repair'
    $reviewedRepair = [pscustomobject]@{
        stage = 'implemented'
        progress = @(
            [pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 1/3: build' },
            [pscustomobject]@{ event = 'reviewed'; detail = 'reviewed' }
        )
    }
    Assert-TlTrue (-not (Test-PendingArchitectRepair $reviewedRepair)) 'architect-repair-budget' 'a later reviewed event ends the repair'
    $operatorFixedRepair = [pscustomobject]@{
        stage = 'implemented'
        progress = @(
            [pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 1/3: build' },
            [pscustomobject]@{ event = 'operator-fixed'; detail = 'operator: fixed outside the queue' }
        )
    }
    Assert-TlTrue (-not (Test-PendingArchitectRepair $operatorFixedRepair)) 'architect-repair-budget' 'an operator-fixed event ends the repair'
    $normalAfter = [pscustomobject]@{
        stage = 'implemented'
        progress = @(
            [pscustomobject]@{ event = 'implemented'; detail = 'implemented' },
            [pscustomobject]@{ event = 'claimed'; detail = 'attempt 1' }
        )
    }
    Assert-TlTrue (-not (Test-PendingArchitectRepair $normalAfter)) 'architect-repair-budget' 'a normal implemented task is not a repair'
    Assert-TlEqual (Get-ArchitectBriefKind $normalAfter) 'normal' 'architect-repair-budget' 'the normal brief is selected'
    $nonDelivery = [pscustomobject]@{ stage = 'new'; progress = @() }
    Assert-TlTrue ((Get-ArchitectRepairRefusal $nonDelivery ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) -like 'not a delivery-stage*') 'architect-repair-budget' 'a non-delivery stage is refused'
    $exhausted = [pscustomobject]@{
        stage = 'pr_open'
        last_error = 'build failed'
        progress = @(
            [pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 1/3: a'; fingerprint = 'fp-a' },
            [pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 2/3: b'; fingerprint = 'fp-b' },
            [pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 3/3: c'; fingerprint = 'fp-c' }
        )
    }
    Assert-TlTrue ((Get-ArchitectRepairRefusal $exhausted ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) -like 'architect repair budget spent*') 'architect-repair-budget' 'a spent budget is refused'
    $allowed = [pscustomobject]@{
        stage = 'pr_open'; last_error = 'build failed'
        progress = @([pscustomobject]@{ event = 'checks-failed'; detail = 'build'; fingerprint = 'fp-x'; tip = 't'; kind = 'deterministic' })
    }
    Assert-TlEqual (Get-ArchitectRepairRefusal $allowed ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) '' 'architect-repair-budget' 'a delivery-stage block with budget is allowed'
    $sameFingerprint = [pscustomobject]@{
        stage = 'pr_open'; last_error = 'build failed'; failure_signature = 'fp-a'
        progress = @([pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 1/3: a'; fingerprint = 'fp-a' })
    }
    Assert-TlTrue ((Get-ArchitectRepairRefusal $sameFingerprint ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) -like 'this failure signature was already repaired*') 'architect-repair-budget' 'the same failure signature is refused'
    $newFingerprint = [pscustomobject]@{
        stage = 'pr_open'; last_error = 'build failed'; failure_signature = 'fp-b'
        progress = @([pscustomobject]@{ event = 'architect-repair'; detail = 'architect repair 1/3: a'; fingerprint = 'fp-a' })
    }
    Assert-TlEqual (Get-ArchitectRepairRefusal $newFingerprint ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) '' 'architect-repair-budget' 'a distinct failure signature gets a repair'
    $negated = [pscustomobject]@{ stage = 'pr_open'; last_error = 'build failed'; failure_signature = 'fp-negated'; progress = @() }
    Assert-TlEqual (Get-ArchitectRepairRefusal $negated ([pscustomobject]@{ Reason = 'this is CI wiring, not a spec/baseline/protocol conflict'; Evidence = 'Build FAILURE'; Substantive = $false })) '' 'architect-repair-budget' 'a negated marker is not substantive'
    $conflictSignal = [pscustomobject]@{
        stage = 'pr_open'; progress = @([pscustomobject]@{ event = 'pr-conflict'; detail = 'PR #1 conflicts in sdk/x.rs' })
    }
    Assert-TlEqual (Get-ArchitectRepairRefusal $conflictSignal ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) '' 'architect-repair-budget' 'a recorded pr-conflict event is a failure signal'
    $noSignal = [pscustomobject]@{ stage = 'pr_open'; last_error = 'build failed'; progress = @() }
    Assert-TlTrue ((Get-ArchitectRepairRefusal $noSignal ([pscustomobject]@{ Reason = 'build'; Evidence = '' })) -like 'no machine-checkable failure signal*') 'architect-repair-budget' 'a healthy tree with no recorded failure is refused'
    Assert-TlTrue (-not (Test-SubstantiveMarker 'this is not a protocol conflict' 'protocol conflict')) 'architect-repair-budget' 'a negated marker does not match'
    Assert-TlTrue (Test-SubstantiveMarker 'this is a protocol conflict' 'protocol conflict') 'architect-repair-budget' 'an asserted marker matches'
    Assert-TlTrue (-not (Test-SubstantiveMarker 'this cannot be a protocol conflict' 'protocol conflict')) 'architect-repair-budget' 'a cannot clause does not match a marker'
    Assert-TlTrue (-not (Test-SubstantiveMarker "it doesn't touch the protocol conflict" 'protocol conflict')) 'architect-repair-budget' 'a doesn''t clause does not match a marker'
    $nullSubstantive = [pscustomobject]@{ stage = 'pr_open'; last_error = 'build failed'; progress = @() }
    $nullVerdict = [pscustomobject]@{ Action = 'repair'; Reason = 'spec conflict in the wire protocol'; Evidence = ''; Substantive = $null }
    Assert-TlTrue ((Get-ArchitectRepairRefusal $nullSubstantive $nullVerdict) -like 'substantive*') 'architect-repair-budget' 'a null substantive flag still applies marker matching'
    $parsedRepair = ConvertFrom-TriageVerdict '{"action":"repair","reason":"spec conflict in the wire protocol","evidence":""}'
    Assert-TlTrue ((Get-ArchitectRepairRefusal $nullSubstantive $parsedRepair) -like 'substantive*') 'architect-repair-budget' 'a parser verdict without a substantive flag still applies marker matching'
    Assert-TlEqual (Get-NormalizedFailureLine "`e[32m2026-12-13T06:31:36.147Z FAIL x in D:\a\b\c.txt 12ms") 'FAIL x in <path>' 'architect-repair-budget' 'a failure line is normalized for fingerprinting'
    Assert-TlEqual (Get-NormalizedFailureLine 'FAIL src/x.rs:42:7') 'FAIL src/x.rs' 'architect-repair-budget' 'a file line and column are not part of the fingerprint'
    $staleFailure = [pscustomobject]@{ failure_signature = 'fp'; failure_tip = 'tip'; failure_kind = 'deterministic' }
    Clear-FailureFields $staleFailure
    Assert-TlTrue (-not $staleFailure.PSObject.Properties['failure_signature']) 'architect-repair-budget' 'a success clears the stale failure signature'
    Write-Host 'PASS architect-repair-budget'

    # --- combined-replay-fix ------------------------------------------------
    $knownTask = [pscustomobject]@{ stage = 'pr_open'; failure_signature = 'fp-x'; failure_kind = 'deterministic'; progress = @() }
    $known = Get-KnownReplayFailure $knownTask 'FAIL SQLGetData(unicode_wchar): expected "hi😀", got "hi??"'
    Assert-TlTrue $known.Available 'combined-replay-fix' 'a deterministic failure with an excerpt is fixable in the replay'
    $noFp = [pscustomobject]@{ stage = 'pr_open'; progress = @() }
    Assert-TlTrue (-not (Get-KnownReplayFailure $noFp 'FAIL x').Available) 'combined-replay-fix' 'no fingerprint is not fixable in the replay'
    Assert-TlTrue (-not (Get-KnownReplayFailure $knownTask 'FAIL query-baselines.json').Available) 'combined-replay-fix' 'a substantive failure is not auto-fixed'
    Assert-TlTrue (-not (Get-KnownReplayFailure $knownTask '').Available) 'combined-replay-fix' 'an absent excerpt is not auto-fixed'
    $fixTask = [pscustomobject]@{ id = 'cr'; status = 'blocked'; stage = 'pr_open'; branch = 'feat/x' }
    Assert-TlEqual (Get-CombinedReplayFixRefusal $fixTask 'fixsha' 'replaysha' 'fix: known failure' 'Harness: mirror' @('Harness: mirror') @('Harness: mirror') @('sdk/a.rs') $true $true $true $true) '' 'combined-replay-fix' 'one fix commit on the replay is allowed'
    Assert-TlTrue ((Get-CombinedReplayFixRefusal $fixTask 'samesha' 'samesha' 'x' 'Harness: mirror' @('Harness: mirror') @('Harness: mirror') @('sdk/a.rs') $true $true $true $true) -like '*no fix commit*') 'combined-replay-fix' 'a replay without a fix is refused'
    Assert-TlTrue ((Get-CombinedReplayFixRefusal $fixTask 'fixsha' 'replaysha' 'Harness: mirror' 'Harness: mirror' @('Harness: mirror') @('Harness: mirror') @('sdk/a.rs') $true $true $true $true) -like '*reviewed commit*') 'combined-replay-fix' 'amending a reviewed commit is refused'
    Assert-TlTrue ((Get-CombinedReplayFixRefusal $fixTask 'fixsha' 'replaysha' 'fix: known failure' 'fix: other' @('Harness: mirror') @('Harness: mirror') @('sdk/a.rs') $true $true $true $true) -like '*exactly one fix commit*') 'combined-replay-fix' 'multiple fix commits are refused'
    Assert-TlTrue ((Get-CombinedReplayFixRefusal $fixTask 'fixsha' 'replaysha' 'fix: known failure' 'Harness: mirror' @('Harness: mirror') @('other') @('sdk/a.rs') $true $true $true $true) -like '*missing*') 'combined-replay-fix' 'a replay that drops a reviewed subject is refused'
    Assert-TlTrue ((Get-CombinedReplayFixRefusal $fixTask 'fixsha' 'replaysha' 'fix: known failure' 'Harness: mirror' @('Harness: mirror') @('Harness: mirror') @('scripts/x.ps1') $true $true $true $true) -like '*outside the task touches*') 'combined-replay-fix' 'an undeclared scripts/ path is refused'
    # A non-ASCII forbidden path in the combined replay fix must reach the
    # refusal check raw, not quoted by git's default core.quotepath.
    $crRepo = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-cr-' + [guid]::NewGuid().ToString('N'))
    $savedCrRoot = $script:RepoRoot
    try {
        New-Item -ItemType Directory -Path $crRepo -Force | Out-Null
        & git -C $crRepo init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $crRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $crRepo add -- base.txt
        & git -C $crRepo commit -q -m 'base'
        $crReplay = ((& git -C $crRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        New-Item -ItemType Directory -Path (Join-Path $crRepo 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $crRepo 'docs/test-specs/é.md') -Value 'forbidden' -Encoding utf8
        & git -C $crRepo add -- 'docs/test-specs/é.md'
        & git -C $crRepo commit -q -m 'fix: forbidden non-ascii path'
        $crTip = ((& git -C $crRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $script:RepoRoot = $crRepo
        $crPaths = @(Get-CombinedReplayFixPaths $crReplay $crTip)
        Assert-TlTrue ($crPaths -contains 'docs/test-specs/é.md') 'combined-replay-fix' ("a non-ASCII path is decoded raw; got: $($crPaths -join ', ')")
        $crRefusal = Get-CombinedReplayFixRefusal $fixTask $crTip $crReplay 'fix: forbidden non-ascii path' 'Harness: mirror' @('Harness: mirror') @('Harness: mirror') $crPaths $true $true $true $true
        Assert-TlTrue ($crRefusal -like 'fix touches a forbidden path: docs/test-specs/*') 'combined-replay-fix' ("a non-ASCII forbidden path is refused raw; got: $crRefusal")
    } finally {
        $script:RepoRoot = $savedCrRoot
        Remove-Item -LiteralPath $crRepo -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS combined-replay-fix'

    # --- replay-upstream-subsumed -------------------------------------------
    # A reviewed commit whose changes origin/main already carries (every
    # removed line absent, every added line present, possibly extended by
    # upstream) is an empty cherry-pick the replay drops. The replay
    # verification must not report it missing, the push state must recognize
    # the replayed tip, and a retried delivery must re-record stale SHAs.
    $subsumedTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-subsumed-' + [guid]::NewGuid().ToString('N'))
    $savedSubsumedRepoRoot = $script:RepoRoot
    $savedSubsumedQueuePath = $script:QueuePath
    try {
        $subsumedRemote = Join-Path $subsumedTemp 'remote.git'
        $subsumedRepo = Join-Path $subsumedTemp 'repo'
        $subsumedOther = Join-Path $subsumedTemp 'other'
        New-Item -ItemType Directory -Path $subsumedTemp -Force | Out-Null
        & git init --bare --quiet $subsumedRemote
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git init --bare failed'
        & git --git-dir $subsumedRemote symbolic-ref HEAD refs/heads/main
        & git init --quiet $subsumedRepo
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git init failed'
        New-Item -ItemType Directory -Path (Join-Path $subsumedRepo 'docs/tracking/items/2026-12') -Force | Out-Null
        $subsumedBase = @(
            '# Deferred',
            '- Task: old-task',
            '- Needed: old text'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/items/2026-12/ARC921-alpha-issue.md') -Value $subsumedBase -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/items/2026-12/ARC921-alpha-issue.md'
        & git -C $subsumedRepo commit -q -m 'base'
        & git -C $subsumedRepo remote add origin $subsumedRemote
        & git -C $subsumedRepo push --quiet -u origin HEAD:main
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git push main failed'
        $subsumedOriginalMain = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()

        & git -C $subsumedRepo checkout -q -b feat/subsumed
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $subsumedRepo add -- fixture.txt
        & git -C $subsumedRepo commit -q -m 'fixture commit'
        $subsumedFixture = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $subsumedDocs = @(
            '# Deferred',
            '- Needed: raise or redesign the record cap if a real application needs every per-row detail'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/items/2026-12/ARC921-alpha-issue.md') -Value $subsumedDocs -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/items/2026-12/ARC921-alpha-issue.md'
        & git -C $subsumedRepo commit -q -m 'Docs: drop stale task link on entry'
        $subsumedDocsSha = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'impl.txt') -Value 'impl' -Encoding utf8
        & git -C $subsumedRepo add -- impl.txt
        & git -C $subsumedRepo commit -q -m 'implementation commit'
        $subsumedImpl = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $subsumedReviewedTip = $subsumedImpl
        & git -C $subsumedRepo push --quiet -u origin feat/subsumed
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git push feat/subsumed failed'

        # Against the original origin/main the docs commit is not subsumed: the
        # line it removed is still on main. A root commit is never subsumed.
        $script:RepoRoot = $subsumedRepo
        & git -C $subsumedRepo fetch --quiet origin
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git fetch origin (original main) failed'
        Assert-TlTrue (-not (Test-CommitUpstreamSubsumed $subsumedDocsSha)) 'replay-upstream-subsumed' 'the docs commit is not upstream-subsumed against the original main'
        Assert-TlTrue (-not (Test-CommitUpstreamSubsumed $subsumedOriginalMain)) 'replay-upstream-subsumed' 'a root commit is not upstream-subsumed'

        & git clone --quiet $subsumedRemote $subsumedOther
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git clone failed'
        & git -C $subsumedOther checkout -q main
        $subsumedUpstream = @(
            '# Deferred',
            '- Needed: raise or redesign the record cap if a real application needs every per-row detail (follow-up)'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $subsumedOther 'docs/tracking/items/2026-12/ARC921-alpha-issue.md') -Value $subsumedUpstream -Encoding utf8
        & git -C $subsumedOther add -- 'docs/tracking/items/2026-12/ARC921-alpha-issue.md'
        & git -C $subsumedOther commit -q -m 'Docs: drop stale task link and extend follow-up'
        & git -C $subsumedOther push --quiet origin main
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git push main advance failed'
        & git -C $subsumedRepo fetch --quiet origin
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git fetch origin failed'

        $script:RepoRoot = $subsumedRepo
        Assert-TlTrue (Test-CommitUpstreamSubsumed $subsumedDocsSha) 'replay-upstream-subsumed' 'the docs commit is upstream-subsumed against the advanced main'

        # A commit adding a short line that is only a prefix of an existing
        # main line is not upstream-subsumed.
        & git -C $subsumedRepo checkout -q -B feat/short-prefix $subsumedOriginalMain
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git checkout -B feat/short-prefix failed'
        $subsumedShortDoc = @(
            '# Deferred',
            '- Needed: raise'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/items/2026-12/ARC921-alpha-issue.md') -Value $subsumedShortDoc -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/items/2026-12/ARC921-alpha-issue.md'
        & git -C $subsumedRepo commit -q -m 'short prefix commit'
        $subsumedShortPrefix = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-TlTrue (-not (Test-CommitUpstreamSubsumed $subsumedShortPrefix)) 'replay-upstream-subsumed' 'a short prefix line is not upstream-subsumed'

        # An upstream rewrite that trims a trailing column from the same row is
        # subsumed: main keeps a substantial prefix of both the removed and the
        # added line. A main line that prefixes only the added line (the removed
        # line is unrelated) is not evidence the commit landed upstream.
        $rowUpstream = @(
            '# Deferred work',
            '',
            '| Month | Archive |',
            '|---|---|',
            '| 2026-12 | `docs/tracking/items.csv` |'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $subsumedOther 'docs/tracking/README.md') -Value $rowUpstream -Encoding utf8
        & git -C $subsumedOther add -- 'docs/tracking/README.md'
        & git -C $subsumedOther commit -q -m 'Docs: drop the archive index Items column'
        & git -C $subsumedOther push --quiet origin main
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git push main row rewrite failed'
        & git -C $subsumedRepo fetch --quiet origin
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git fetch origin (row rewrite) failed'

        $rowOriginal = @(
            '# Deferred work',
            '',
            '| Month | Archive | Items |',
            '|---|---|---|',
            '| 2026-12 | `docs/tracking/items.csv` | 393 |'
        ) -join "`n"
        $rowEdited = @(
            '# Deferred work',
            '',
            '| Month | Archive | Items |',
            '|---|---|---|',
            '| 2026-12 | `docs/tracking/items.csv` | 392 |'
        ) -join "`n"
        & git -C $subsumedRepo checkout -q -B feat/rewritten-row $subsumedOriginalMain
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git checkout -B feat/rewritten-row failed'
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/README.md') -Value $rowOriginal -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/README.md'
        & git -C $subsumedRepo commit -q -m 'index base'
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/README.md') -Value $rowEdited -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/README.md'
        & git -C $subsumedRepo commit -q -m 'docs(deferred): keep the pinned 2026-12 archive index count at 392'
        $rowCommit = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $script:RepoRoot = $subsumedRepo
        Assert-TlTrue (Test-CommitUpstreamSubsumed $rowCommit) 'replay-upstream-subsumed' 'an upstream rewrite trimming the edited row is upstream-subsumed'
        $rowMissing = @(Get-MissingReplayCommits -ReviewedCommits @([pscustomobject]@{ Sha = $rowCommit; Subject = 'docs(deferred): keep the pinned 2026-12 archive index count at 392' }) -Replayed @('fixture commit'))
        Assert-TlEqual $rowMissing.Count 0 'replay-upstream-subsumed' ("the rewritten-row commit is not reported missing; got: $($rowMissing -join '; ')")

        & git -C $subsumedRepo checkout -q -B feat/unrelated-prefix $subsumedOriginalMain
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git checkout -B feat/unrelated-prefix failed'
        $unrelatedDoc = @(
            '# Deferred',
            '- Task: old-task',
            '- Needed: raise or redesign the record cap if a real application needs every per-row detail (follow-up) extra'
        ) -join "`n"
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/items/2026-12/ARC921-alpha-issue.md') -Value $unrelatedDoc -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/items/2026-12/ARC921-alpha-issue.md'
        & git -C $subsumedRepo commit -q -m 'unrelated prefix commit'
        $unrelatedPrefix = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-TlTrue (-not (Test-CommitUpstreamSubsumed $unrelatedPrefix)) 'replay-upstream-subsumed' 'a main line prefixing only the added line is not upstream-subsumed'

        # A merge commit whose first-parent diff is main's change is not
        # upstream-subsumed.
        & git -C $subsumedRepo checkout -q -B merge-side $subsumedOriginalMain
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git checkout -B merge-side failed'
        Set-Content -LiteralPath (Join-Path $subsumedRepo 'docs/tracking/items/2026-12/ARC921-alpha-issue.md') -Value $subsumedUpstream -Encoding utf8
        & git -C $subsumedRepo add -- 'docs/tracking/items/2026-12/ARC921-alpha-issue.md'
        & git -C $subsumedRepo commit -q -m 'upstream docs rewrite on side'
        & git -C $subsumedRepo checkout -q -B merge-topic $subsumedOriginalMain
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git checkout -B merge-topic failed'
        & git -C $subsumedRepo merge --no-ff -q -m 'merge side' merge-side 2>&1 | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git merge --no-ff failed'
        $subsumedMerge = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-TlTrue (-not (Test-CommitUpstreamSubsumed $subsumedMerge)) 'replay-upstream-subsumed' 'a merge commit is not upstream-subsumed'

        # Replay the fixture and implementation commits only, simulating the
        # empty cherry-pick that drops the upstream-subsumed docs commit.
        & git -C $subsumedRepo checkout -q -B feat/subsumed origin/main
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'git checkout -B feat/subsumed origin/main failed'
        & git -C $subsumedRepo cherry-pick $subsumedFixture 2>&1 | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'the fixture commit replays'
        $replayedFixture = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $subsumedRepo cherry-pick $subsumedImpl 2>&1 | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'replay-upstream-subsumed' 'the implementation commit replays'
        $replayedTip = ((& git -C $subsumedRepo rev-parse HEAD) | Select-Object -First 1).Trim()

        Assert-TlTrue (-not (Test-CommitUpstreamSubsumed $subsumedFixture)) 'replay-upstream-subsumed' 'the fixture commit is not upstream-subsumed'
        $subsumedRecords = @(Get-BranchCommitRecords $subsumedReviewedTip)
        $subsumedDocRecord = @($subsumedRecords | Where-Object { $_.Sha -eq $subsumedDocsSha })
        Assert-TlEqual $subsumedDocRecord.Count 1 'replay-upstream-subsumed' 'the reviewed records include the docs commit'
        $subsumedReplayedSubjects = @(Get-BranchCommitSubjects 'feat/subsumed')
        $subsumedMissing = @(Get-MissingReplayCommits -ReviewedCommits $subsumedRecords -Replayed $subsumedReplayedSubjects)
        Assert-TlEqual $subsumedMissing.Count 0 'replay-upstream-subsumed' ("no reviewed commit is reported missing; got: $($subsumedMissing -join '; ')")
        $subsumedImplRecords = @($subsumedRecords | Where-Object { $_.Subject -eq 'implementation commit' })
        $subsumedMissingImpl = @(Get-MissingReplayCommits -ReviewedCommits $subsumedImplRecords -Replayed @('fixture commit'))
        Assert-TlEqual $subsumedMissingImpl.Count 1 'replay-upstream-subsumed' ("a genuinely missing non-subsumed commit is reported; got: $($subsumedMissingImpl -join '; ')")
        Assert-TlEqual ([string]$subsumedMissingImpl[0]) 'implementation commit' 'replay-upstream-subsumed' 'the missing commit is the implementation commit'
        $subsumedState = Get-DeliveryPushState 'feat/subsumed'
        Assert-TlEqual $subsumedState.Kind 'replayed' 'replay-upstream-subsumed' 'the replayed tip is classified as replayed'

        $script:QueuePath = Join-Path $subsumedTemp 'tasks.json'
        $subsumedQueue = [pscustomobject]@{
            version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                [pscustomobject]@{
                    id = 'replay-subsumed'; title = 'replay-subsumed'; status = 'claimed'
                    stage = 'reviewed'; attempts = 1; queue = 1; branch = 'feat/subsumed'
                    touches = @('scripts/'); last_error = $null; notes = ''
                    progress = @(
                        [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $subsumedFixture },
                        [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $subsumedReviewedTip; status = '' }
                    )
                }
            )
        }
        Set-Content -LiteralPath $script:QueuePath -Value ($subsumedQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $subsumedTask = Find-Task (Read-Queue) 'replay-subsumed'
        $subsumedFreezeBefore = Test-FixtureFreezeForTask $subsumedTask $subsumedRepo
        Assert-TlTrue ([bool]$subsumedFreezeBefore.Ok) 'replay-upstream-subsumed' ("the rewritten fixture is accepted by the content/patch-id fallback; got Ok=$($subsumedFreezeBefore.Ok) Reason=$($subsumedFreezeBefore.Reason)")

        # Without a runner-recorded replay marker after the last reviewer-start
        # the re-record is refused, so a manual rebase still fails closed.
        $subsumedGuardNoMarker = Test-DeliveryGuard 'replay-subsumed'
        Assert-TlTrue (-not $subsumedGuardNoMarker.Ok) 'replay-upstream-subsumed' ("a replayed tip with no replay marker must fail the delivery guard; got Ok=$($subsumedGuardNoMarker.Ok) Message=$($subsumedGuardNoMarker.Message)")
        Add-DeliveryProgress 'replay-subsumed' 'tip-replayed' 'runner replay'

        $subsumedGuard = Test-DeliveryGuard 'replay-subsumed'
        Assert-TlTrue $subsumedGuard.Ok 'replay-upstream-subsumed' ("the delivery guard passes after the runner re-records; got Ok=$($subsumedGuard.Ok) Message=$($subsumedGuard.Message)")
        $subsumedSaved = Find-Task (Read-Queue) 'replay-subsumed'
        $subsumedLastFixture = @($subsumedSaved.progress | Where-Object { $_.event -eq 'fixture-committed' })[-1]
        Assert-TlEqual ([string]$subsumedLastFixture.commit) $replayedFixture 'replay-upstream-subsumed' 'the fixture commit is re-recorded to its replayed counterpart'
        $subsumedLastReview = @($subsumedSaved.progress | Where-Object { $_.event -eq 'reviewer-start' })[-1]
        Assert-TlEqual ([string]$subsumedLastReview.tip) $replayedTip 'replay-upstream-subsumed' 'the reviewer-start tip moves to the replayed tip'

        $subsumedSync = Sync-DeliveryBranch 'feat/subsumed'
        Assert-TlTrue ([bool]$subsumedSync.Ok) 'replay-upstream-subsumed' ("the replayed tip is pushed; got: $($subsumedSync.Message)")
        $subsumedRemoteTip = ((& git -C $subsumedRepo rev-parse origin/feat/subsumed) | Select-Object -First 1).Trim()
        Assert-TlEqual $subsumedRemoteTip $replayedTip 'replay-upstream-subsumed' 'the replayed tip replaces the remote tip'
    } finally {
        $script:RepoRoot = $savedSubsumedRepoRoot
        $script:QueuePath = $savedSubsumedQueuePath
        Remove-Item -LiteralPath $subsumedTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS replay-upstream-subsumed'

    # --- replay-reviewed-tip ------------------------------------------------
    # The architect can replay the branch onto origin/main during a review-fix
    # round and record the reviewer-start at the replayed tip. The last
    # reviewer-start tip then equals the branch tip while the fixture commit
    # still points at the pre-replay commit. The delivery guard must re-record
    # the stale fixture commit without requiring a runner replay marker, and
    # must still fail closed when the stale commit cannot be mapped.
    $reviewedTipTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-reviewed-tip-' + [guid]::NewGuid().ToString('N'))
    $savedReviewedTipRepoRoot = $script:RepoRoot
    $savedReviewedTipQueuePath = $script:QueuePath
    try {
        $rtRemote = Join-Path $reviewedTipTemp 'remote.git'
        $rtRepo = Join-Path $reviewedTipTemp 'repo'
        $rtOther = Join-Path $reviewedTipTemp 'other'
        New-Item -ItemType Directory -Path $reviewedTipTemp -Force | Out-Null
        & git init --bare --quiet $rtRemote
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git init --bare failed'
        & git --git-dir $rtRemote symbolic-ref HEAD refs/heads/main
        & git init --quiet $rtRepo
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git init failed'
        Set-Content -LiteralPath (Join-Path $rtRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $rtRepo add -- base.txt
        & git -C $rtRepo commit -q -m 'base'
        & git -C $rtRepo remote add origin $rtRemote
        & git -C $rtRepo push --quiet -u origin HEAD:main
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git push main failed'

        & git -C $rtRepo checkout -q -b fix/reviewed-tip
        Set-Content -LiteralPath (Join-Path $rtRepo 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $rtRepo add -- fixture.txt
        & git -C $rtRepo commit -q -m 'reviewed-tip fixture commit'
        $rtOldFixture = ((& git -C $rtRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $rtRepo 'impl.txt') -Value 'impl' -Encoding utf8
        & git -C $rtRepo add -- impl.txt
        & git -C $rtRepo commit -q -m 'reviewed-tip implementation commit'
        $rtOldImpl = ((& git -C $rtRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $rtRepo push --quiet -u origin fix/reviewed-tip
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git push fix/reviewed-tip failed'

        & git clone --quiet $rtRemote $rtOther
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git clone failed'
        & git -C $rtOther checkout -q main
        Set-Content -LiteralPath (Join-Path $rtOther 'main.txt') -Value 'main' -Encoding utf8
        & git -C $rtOther add -- main.txt
        & git -C $rtOther commit -q -m 'main advance'
        & git -C $rtOther push --quiet origin main
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git push main advance failed'

        & git -C $rtRepo fetch --quiet origin
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git fetch origin failed'
        & git -C $rtRepo checkout -q -B fix/reviewed-tip origin/main
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git checkout -B fix/reviewed-tip origin/main failed'
        & git -C $rtRepo cherry-pick $rtOldFixture 2>&1 | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'the fixture commit replays'
        $rtReplayedFixture = ((& git -C $rtRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $rtRepo cherry-pick $rtOldImpl 2>&1 | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'the implementation commit replays'
        Set-Content -LiteralPath (Join-Path $rtRepo 'fix.txt') -Value 'fix' -Encoding utf8
        & git -C $rtRepo add -- fix.txt
        & git -C $rtRepo commit -q -m 'reviewed-tip review fix'
        $rtNewTip = ((& git -C $rtRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-TlTrue ($rtReplayedFixture -ne $rtOldFixture -and $rtNewTip -ne $rtOldImpl) 'replay-reviewed-tip' 'the replay rewrites the fixture and tip SHAs'

        $script:RepoRoot = $rtRepo
        $rtState = Get-DeliveryPushState 'fix/reviewed-tip'
        Assert-TlEqual $rtState.Kind 'replayed' 'replay-reviewed-tip' 'the replayed tip is classified as replayed'

        $script:QueuePath = Join-Path $reviewedTipTemp 'tasks.json'
        $rtQueue = [pscustomobject]@{
            version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                [pscustomobject]@{
                    id = 'replay-reviewed-tip'; title = 'replay-reviewed-tip'; status = 'claimed'
                    stage = 'reviewed'; attempts = 1; queue = 1; branch = 'fix/reviewed-tip'
                    touches = @('scripts/'); last_error = $null; notes = ''
                    progress = @(
                        [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $rtOldFixture },
                        [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $rtOldImpl; status = '' },
                        [pscustomobject]@{ at = '2026-12-12T00:02:00Z'; event = 'review-fix-done'; detail = 'review fix'; commit = $rtNewTip },
                        [pscustomobject]@{ at = '2026-12-12T00:03:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $rtNewTip; status = '' }
                    )
                }
            )
        }
        Set-Content -LiteralPath $script:QueuePath -Value ($rtQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $rtTask = Find-Task (Read-Queue) 'replay-reviewed-tip'
        $rtFreezeBefore = Test-FixtureFreezeForTask $rtTask $rtRepo
        Assert-TlTrue ([bool]$rtFreezeBefore.Ok) 'replay-reviewed-tip' ("the rewritten fixture is accepted by the content/patch-id fallback; got Ok=$($rtFreezeBefore.Ok) Reason=$($rtFreezeBefore.Reason)")

        # No replay marker is present, but the last reviewer-start tip equals
        # the branch tip, so the guard re-records the stale fixture commit.
        $rtGuard = Test-DeliveryGuard 'replay-reviewed-tip'
        Assert-TlTrue $rtGuard.Ok 'replay-reviewed-tip' ("the delivery guard passes when the reviewer-start tip equals the branch tip; got Ok=$($rtGuard.Ok) Message=$($rtGuard.Message)")
        $rtSaved = Find-Task (Read-Queue) 'replay-reviewed-tip'
        $rtLastFixture = @($rtSaved.progress | Where-Object { $_.event -eq 'fixture-committed' })[-1]
        Assert-TlEqual ([string]$rtLastFixture.commit) $rtReplayedFixture 'replay-reviewed-tip' 'the fixture commit is re-recorded to its replayed counterpart'
        $rtLastReview = @($rtSaved.progress | Where-Object { $_.event -eq 'reviewer-start' })[-1]
        Assert-TlEqual ([string]$rtLastReview.tip) $rtNewTip 'replay-reviewed-tip' 'the reviewer-start tip stays the current branch tip'

        # A stale fixture commit with no unique subject match still fails
        # closed even when the reviewer-start tip equals the branch tip.
        & git -C $rtRepo checkout -q -b unmapped-base origin/main
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git checkout -B unmapped-base failed'
        Set-Content -LiteralPath (Join-Path $rtRepo 'unmapped.txt') -Value 'unmapped' -Encoding utf8
        & git -C $rtRepo add -- unmapped.txt
        & git -C $rtRepo commit -q -m 'unmapped fixture commit'
        $rtUnmappedCommit = ((& git -C $rtRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $rtRepo checkout -q fix/reviewed-tip
        Assert-TlEqual $LASTEXITCODE 0 'replay-reviewed-tip' 'git checkout fix/reviewed-tip failed'
        $rtUnmappedQueue = [pscustomobject]@{
            version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                [pscustomobject]@{
                    id = 'replay-reviewed-tip-unmapped'; title = 'replay-reviewed-tip-unmapped'; status = 'claimed'
                    stage = 'reviewed'; attempts = 1; queue = 1; branch = 'fix/reviewed-tip'
                    touches = @('scripts/'); last_error = $null; notes = ''
                    progress = @(
                        [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $rtUnmappedCommit },
                        [pscustomobject]@{ at = '2026-12-12T00:03:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $rtNewTip; status = '' }
                    )
                }
            )
        }
        Set-Content -LiteralPath $script:QueuePath -Value ($rtUnmappedQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $rtUnmappedGuard = Test-DeliveryGuard 'replay-reviewed-tip-unmapped'
        Assert-TlTrue (-not $rtUnmappedGuard.Ok) 'replay-reviewed-tip' ("an unmappable stale fixture commit must still fail closed; got Ok=$($rtUnmappedGuard.Ok) Message=$($rtUnmappedGuard.Message)")
        Assert-TlTrue ([string]$rtUnmappedGuard.Message -match 'not an ancestor') 'replay-reviewed-tip' ("the unmappable fixture commit fails the freeze check; got $($rtUnmappedGuard.Message)")
    } finally {
        $script:RepoRoot = $savedReviewedTipRepoRoot
        $script:QueuePath = $savedReviewedTipQueuePath
        Remove-Item -LiteralPath $reviewedTipTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS replay-reviewed-tip'

    # --- triage-fix-gate ---------------------------------------------------
    $fixTask = [pscustomobject]@{ id = 'fix1'; branch = 'feat/x'; stage = 'pr_open' }
    $fixVerdict = [pscustomobject]@{ Action = 'fix'; Commit = 'abc1234'; Gate = 'gate.ps1 pass'; Reason = 'r'; Evidence = 'e' }
    Assert-TlEqual (Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('sdk/a.rs') $true $true) '' 'triage-fix-gate' 'a verified clean fix is allowed'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('scripts/queue-runner.ps1') $true $true) -like 'fix touches a scripts/ path outside the task touches*') 'triage-fix-gate' 'an undeclared scripts/ fix is refused'
    $toolingFix = [pscustomobject]@{ id = 'fix2'; branch = 'fix/x'; stage = 'pr_open'; touches = @('scripts/test-dm.ps1') }
    Assert-TlEqual (Get-TriageFixRefusal $toolingFix $fixVerdict 'old' 'abc1234' @('scripts/test-dm.ps1') $true $true) '' 'triage-fix-gate' 'a scripts/ path declared in touches is allowed'
    $fixtureFix = [pscustomobject]@{ id = 'fix0'; branch = 'feat/x'; stage = 'new' }
    Assert-TlTrue ((Get-TriageFixRefusal $fixtureFix $fixVerdict 'old' 'abc1234' @('sdk/a.rs') $true $true) -like 'not a delivery-stage*') 'triage-fix-gate' 'a fixture-stage fix is refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'old' @('sdk/a.rs') $true $true) -like '*nothing changed*') 'triage-fix-gate' 'an unchanged tip is refused'
    $noGate = [pscustomobject]@{ Action = 'fix'; Commit = 'abc1234'; Gate = ''; Reason = 'r'; Evidence = 'e' }
    Assert-TlEqual (Get-TriageFixRefusal $fixTask $noGate 'old' 'abc1234' @('sdk/a.rs') $true $true) '' 'triage-fix-gate' 'the gate is verified by the runner, not the child'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask ([pscustomobject]@{ Action = 'fix'; Commit = ''; Gate = 'pass' }) 'old' 'abc1234' @('sdk/a.rs') $true $true) -like 'fix verdict has no commit*') 'triage-fix-gate' 'a missing commit is refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('sdk/a.rs') $false $true) -like '*not clean*') 'triage-fix-gate' 'a dirty tree is refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('sdk/a.rs') $true $true $false $true) -like '*does not descend*') 'triage-fix-gate' 'a rewritten history is refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('sdk/a.rs') $true $true $true $false) -like '*not on the task branch*') 'triage-fix-gate' 'a commit on another branch is refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('.github/workflows/ci.yml') $true $true) -like 'fix touches a forbidden path*return repair*') 'triage-fix-gate' 'a ci.yml fix is refused and points to repair'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('.github/workflows/codeql.yml') $true $true) -like 'fix touches a forbidden path*return repair*') 'triage-fix-gate' 'another workflow fix is refused and points to repair'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('docs/developer/security-review.md') $true $true) -like 'fix touches a forbidden path: docs/developer/security-review.md*') 'triage-fix-gate' 'a fix touching docs/developer/security-review.md is refused'
    Assert-TlEqual (Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @('docs/developer/queue-lanes.md') $true $true) '' 'triage-fix-gate' 'a fix touching a normal docs path is allowed'
    # A triage fix may merge origin/main; upstream paths the merge brings in
    # unchanged are excluded from the forbidden-path and scripts/ checks.
    $mergePaths = @('scripts/check-adr-grill.ps1', 'docs/test-specs/x.md')
    Assert-TlEqual (Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' $mergePaths $true $true $true $true @()) '' 'triage-fix-gate' 'a pure merge of origin/main is allowed'
    Assert-TlEqual (Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' $mergePaths $true $true $true $true @('sdk/a.rs')) '' 'triage-fix-gate' 'a merge of origin/main with an own sdk change is allowed'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' $mergePaths $true $true $true $true @('docs/test-specs/x.md')) -like 'fix touches a forbidden path*') 'triage-fix-gate' 'a forbidden path in FixPaths is still refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' $mergePaths $true $true $true $true @('scripts/check-adr-grill.ps1')) -like 'fix touches a scripts/ path outside the task touches*') 'triage-fix-gate' 'an undeclared scripts/ path in FixPaths is still refused'
    # A merge-resolution delete has an empty net diff but a non-empty FixPaths;
    # it must reach the forbidden-path check, not be refused as "changed no files".
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @() $true $true $true $true @('docs/test-specs/x.md')) -like 'fix touches a forbidden path: docs/test-specs/x.md*') 'triage-fix-gate' 'a merge-resolution delete of a forbidden path is refused by the forbidden-path check'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' $mergePaths $true $true $true $true @('docs/developer/security-review.md')) -like 'fix touches a forbidden path: docs/developer/security-review.md*') 'triage-fix-gate' 'a fix whose FixPaths touches docs/developer/security-review.md is refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @() $true $true $true $true @()) -like '*changed no files*') 'triage-fix-gate' 'an empty net diff and empty FixPaths is refused as changed no files'
    # A pure commit-message amend of the tip does not descend from the
    # pre-triage tip and changes no files, but its tree is identical, so the
    # runner accepts it and re-records the progress SHAs.
    Assert-TlEqual (Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @() $true $true $false $true @() $true) '' 'triage-fix-gate' 'a pure commit-message amend of the tip is allowed'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @() $true $true $false $true @() $false) -like '*does not descend*') 'triage-fix-gate' 'a non-amend rewrite is still refused'
    Assert-TlTrue ((Get-TriageFixRefusal $fixTask $fixVerdict 'old' 'abc1234' @() $true $true $false $true @('docs/test-specs/x.md') $true) -like 'fix touches a forbidden path*') 'triage-fix-gate' 'an amend with a forbidden FixPaths entry is still refused'
    $amendTask = [pscustomobject]@{
        progress = @(
            [pscustomobject]@{ event = 'fixture-committed'; commit = 'old' },
            [pscustomobject]@{ event = 'reviewer-start'; tip = 'old'; status = '' },
            [pscustomobject]@{ event = 'review-fix-done'; commit = 'old' },
            [pscustomobject]@{ event = 'triage-fix'; commit = 'other' }
        )
    }
    Assert-TlTrue (Update-TaskAmendRecords $amendTask 'old' 'new') 'triage-fix-gate' 'an amend re-records the progress SHAs'
    Assert-TlEqual ([string]$amendTask.progress[0].commit) 'new' 'triage-fix-gate' 'the fixture commit follows the amend'
    Assert-TlEqual ([string]$amendTask.progress[1].tip) 'new' 'triage-fix-gate' 'the reviewer-start tip follows the amend'
    Assert-TlEqual ([string]$amendTask.progress[2].commit) 'new' 'triage-fix-gate' 'the review-fix commit follows the amend'
    Assert-TlEqual ([string]$amendTask.progress[3].commit) 'other' 'triage-fix-gate' 'an unrelated commit is left alone'
    Write-Host 'PASS triage-fix-gate'

    # --- identical-delivery-guard ------------------------------------------
    $identical = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @(
            [pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'b'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' }
        )
    }
    Assert-TlTrue (Get-IdenticalDeliveryBlock $identical 'tip1') 'identical-delivery-guard' 'two identical failures on the same tip block'
    Assert-TlTrue (-not (Get-IdenticalDeliveryBlock $identical 'tip2')) 'identical-delivery-guard' 'a changed tip is allowed'
    $oneFailure = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @([pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' })
    }
    Assert-TlTrue (-not (Get-IdenticalDeliveryBlock $oneFailure 'tip1')) 'identical-delivery-guard' 'one failure is allowed one retry'
    $different = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @(
            [pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp1'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'b'; fingerprint = 'fp2'; tip = 'tip1'; kind = 'deterministic' }
        )
    }
    Assert-TlTrue (-not (Get-IdenticalDeliveryBlock $different 'tip1')) 'identical-delivery-guard' 'different fingerprints are allowed'
    $checkWait = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @(
            [pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp'; tip = 'tip1'; kind = 'check-wait' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'b'; fingerprint = 'fp'; tip = 'tip1'; kind = 'check-wait' }
        )
    }
    Assert-TlTrue (-not (Get-IdenticalDeliveryBlock $checkWait 'tip1')) 'identical-delivery-guard' 'a pending check is not blocked'
    $afterToolingFix = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @(
            [pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'b'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'tooling-fix-merged'; detail = 'tooling fix merged' }
        )
    }
    Assert-TlTrue (-not (Get-IdenticalDeliveryBlock $afterToolingFix 'tip1')) 'identical-delivery-guard' 'failures before a tooling fix merge do not block the retry'
    $afterReload = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @(
            [pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'b'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'runner-reloaded'; detail = 'runner reloaded' }
        )
    }
    Assert-TlTrue (-not (Get-IdenticalDeliveryBlock $afterReload 'tip1')) 'identical-delivery-guard' 'failures before a runner reload do not block the retry'
    $newFailures = [pscustomobject]@{
        stage = 'pr_open'; branch = 'feat/x'
        progress = @(
            [pscustomobject]@{ event = 'checks-failed'; detail = 'a'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'b'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'tooling-fix-merged'; detail = 'tooling fix merged' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'c'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' },
            [pscustomobject]@{ event = 'checks-failed'; detail = 'd'; fingerprint = 'fp'; tip = 'tip1'; kind = 'deterministic' }
        )
    }
    Assert-TlTrue (Get-IdenticalDeliveryBlock $newFailures 'tip1') 'identical-delivery-guard' 'two identical failures after the fix still block'
    Write-Host 'PASS identical-delivery-guard'

    # --- runner-script-reload ----------------------------------------------
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts/queue-runner.ps1')) 'runner-script-reload' 'the runner script path triggers a reload'
    Assert-TlTrue (Test-RunnerScriptChanged @('docs/x.md', 'scripts/queue-runner.ps1')) 'runner-script-reload' 'the runner script is found in a mixed change list'
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts\queue-runner.ps1')) 'runner-script-reload' 'a backslash path is normalized'
    Assert-TlTrue (-not (Test-RunnerScriptChanged @('scripts/test-dm.ps1'))) 'runner-script-reload' 'another scripts file does not reload the runner'
    Assert-TlTrue (-not (Test-RunnerScriptChanged @())) 'runner-script-reload' 'an empty change list does not reload'
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts/queue-runner/delivery.ps1')) 'runner-script-reload' 'a submodule path triggers a reload'
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts\queue-runner\delivery.ps1')) 'runner-script-reload' 'a backslash submodule path is normalized'
    Assert-TlTrue (Test-RunnerScriptChanged @('docs/x.md', 'scripts/queue-runner/delivery.ps1')) 'runner-script-reload' 'a submodule is found in a mixed change list'
    Assert-TlTrue (-not (Test-RunnerScriptChanged @('scripts/queue-runner/readme.txt'))) 'runner-script-reload' 'a non-ps1 file under queue-runner does not reload'
    Assert-TlTrue (-not (Test-RunnerScriptChanged @('scripts/queue-runner-other/x.ps1'))) 'runner-script-reload' 'a sibling directory does not reload'
    Assert-TlTrue (-not (Test-RunnerScriptChanged @('scripts/other.ps1'))) 'runner-script-reload' 'another scripts file does not reload'
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts/harness-invocation.ps1')) 'runner-script-reload' 'the shared harness helper triggers a reload'
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts\harness-invocation.ps1')) 'runner-script-reload' 'a backslash harness helper path is normalized'
    Assert-TlTrue (Test-RunnerScriptChanged @('scripts/tracking/lib.ps1')) 'runner-script-reload' 'the shared tracking helper triggers a reload'
    Write-Host 'PASS runner-script-reload'

    # --- runner-script-hash ------------------------------------------------
    $hash = Get-RunnerScriptHash
    Assert-TlTrue ($hash -match '^[0-9A-Fa-f]{64}$') 'runner-script-hash' 'the runner hash is 64 hex characters'
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-runner-hash-' + [guid]::NewGuid().ToString('N'))
    try {
        $tempScripts = Join-Path $tempRoot 'scripts'
        $tempSub = Join-Path $tempScripts 'queue-runner'
        New-Item -ItemType Directory -Path $tempSub -Force | Out-Null
        Copy-Item -LiteralPath $script:RunnerScriptPath -Destination (Join-Path $tempScripts 'queue-runner.ps1')
        Copy-Item -LiteralPath (Join-Path $script:ScriptRoot 'harness-invocation.ps1') -Destination (Join-Path $tempScripts 'harness-invocation.ps1')
        New-Item -ItemType Directory -Path (Join-Path $tempScripts 'tracking') -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $script:ScriptRoot 'tracking\lib.ps1') -Destination (Join-Path $tempScripts 'tracking\lib.ps1')
        foreach ($file in (Get-ChildItem -LiteralPath (Join-Path $script:ScriptRoot 'queue-runner') -Filter '*.ps1' -File)) {
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $tempSub $file.Name)
        }
        $tempEntry = Join-Path $tempScripts 'queue-runner.ps1'
        $baseHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-TlTrue ($baseHash -match '^[0-9A-Fa-f]{64}$') 'runner-script-hash' 'the temp copy hash is 64 hex characters'
        $delivery = Join-Path $tempSub 'delivery.ps1'
        Add-Content -LiteralPath $delivery -Value '# changed'
        $modifiedHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-TlTrue ($modifiedHash -ne $baseHash) 'runner-script-hash' 'modifying a submodule changes the hash'
        $added = Join-Path $tempSub 'extra.ps1'
        Set-Content -LiteralPath $added -Value 'function Test-Extra { }'
        $addedHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-TlTrue ($addedHash -ne $modifiedHash) 'runner-script-hash' 'adding a submodule changes the hash'
        Remove-Item -LiteralPath $added -Force
        $removedHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-TlTrue ($removedHash -ne $addedHash) 'runner-script-hash' 'removing a submodule changes the hash'
        Assert-TlEqual $removedHash $modifiedHash 'runner-script-hash' 'removing the added submodule restores the modified hash'
        Add-Content -LiteralPath (Join-Path $tempScripts 'harness-invocation.ps1') -Value '# changed'
        $harnessHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-TlTrue ($harnessHash -ne $removedHash) 'runner-script-hash' 'modifying harness-invocation.ps1 changes the hash'
        Add-Content -LiteralPath (Join-Path $tempScripts 'tracking\lib.ps1') -Value '# changed'
        $trackingHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-TlTrue ($trackingHash -ne $harnessHash) 'runner-script-hash' 'modifying tracking/lib.ps1 changes the hash'
    } finally {
        if (Test-Path -LiteralPath $tempRoot) { Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue }
    }
    Write-Host 'PASS runner-script-hash'

    # --- sensitive-deliverable ---------------------------------------------
    Assert-TlTrue ((Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @('.claude/rules/') })) -like 'deliverable under .claude/*') 'sensitive-deliverable' 'a .claude touch is refused'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @('.claude-foo/') })) '' 'sensitive-deliverable' 'a .claude-foo path is allowed'
    Assert-TlTrue ((Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); goal = 'write a rule at .claude/rules/x.md' })) -like 'the task text asks*') 'sensitive-deliverable' 'a .claude goal is refused'
    Assert-TlTrue ((Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); goal = 'draft a rule in .claude/rules/x.md' })) -like 'the task text asks*') 'sensitive-deliverable' 'a draft verb is refused'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); goal = 'do not write under .claude/' })) '' 'sensitive-deliverable' 'a negated .claude instruction is allowed'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); notes = 'The lane cannot edit `.claude/rules/wire-protocol.md`, which lists the Value variants and the family rule.' })) '' 'sensitive-deliverable' 'a cannot clause is not a deliverable request'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); notes = "The lane can't edit .claude/rules/wire-protocol.md." })) '' 'sensitive-deliverable' 'a can''t clause is not a deliverable request'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); notes = 'The lane is unable to edit .claude/rules/wire-protocol.md.' })) '' 'sensitive-deliverable' 'an unable to clause is not a deliverable request'
    Assert-TlTrue ((Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); notes = 'Edit .claude/rules/wire-protocol.md to add the variant.' })) -like 'the task text asks*') 'sensitive-deliverable' 'a genuine .claude request is still refused'
    Assert-TlTrue ((Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @('sdk/.claude/rules/x.md') })) -like 'deliverable under .claude/*') 'sensitive-deliverable' 'a nested .claude path is refused'
    Assert-TlTrue ((Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @('./.claude/rules/') })) -like 'deliverable under .claude/*') 'sensitive-deliverable' 'a dot-slash .claude path is refused'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @(); goal = 'Address the .claude/ rules prompt' })) '' 'sensitive-deliverable' 'a verb substring is not a write instruction'
    Assert-TlEqual (Get-SensitiveDeliverableReason ([pscustomobject]@{ touches = @('sdk/src/lib.rs') })) '' 'sensitive-deliverable' 'a normal path is allowed'
    Write-Host 'PASS sensitive-deliverable'

    # --- credential-and-stderr-hygiene -------------------------------------
    $scrubbed = Remove-CredentialText 'https://x/?key=sk-or-v1-abcdef1234567890&foo=1 Authorization: Bearer abc.def'
    Assert-TlTrue ($scrubbed -notmatch 'sk-or-v1-abcdef1234567890') 'credential-hygiene' 'the key is removed'
    Assert-TlTrue ($scrubbed -match '<redacted') 'credential-hygiene' 'a redaction placeholder is present'
    Assert-TlEqual (Remove-CredentialText 'task-runner') 'task-runner' 'credential-hygiene' 'an ordinary sk- word is not redacted'
    $connectionSecret = Remove-CredentialText 'Password=hunter2; sig=abc123; https://user:pass@host/x'
    Assert-TlTrue ($connectionSecret -notmatch 'hunter2') 'credential-hygiene' 'a connection password is removed'
    Assert-TlTrue ($connectionSecret -notmatch 'abc123') 'credential-hygiene' 'a SAS signature is removed'
    Assert-TlTrue ($connectionSecret -notmatch 'user:pass') 'credential-hygiene' 'URL userinfo is removed'
    Assert-TlEqual (Get-MeaningfulError "[claude-code:unrecognized_model] x`nreal error") 'real error' 'credential-hygiene' 'the model banner is not the failure'
    Write-Host 'PASS credential-hygiene'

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
    Assert-TlEqual $added.stage 'new' 'add-task-record' 'a new task defaults to the new stage'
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
    $threw = $false
    try { Add-QueueTaskRecord $q ([pscustomobject]@{ id = 'fix/slash'; queue = 2 }) } catch { $threw = $true }
    Assert-TlTrue $threw 'add-task-record' 'a slash in the task id must be refused'
    Write-Host 'PASS add-task-record'

    # --- task-log-path -----------------------------------------------------
    Assert-TlEqual (Get-SafeTaskLogId 'fix/local-dm-provisioning') 'fix-local-dm-provisioning' 'task-log-path' 'a slash id is sanitized for the log name'
    Assert-TlEqual (Get-SafeTaskLogId '0-query-fixture-cases') '0-query-fixture-cases' 'task-log-path' 'a normal id is unchanged for the log name'
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    $logDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-log-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    try {
        $script:QueuePath = Join-Path $logDir 'tasks.json'
        $script:LogPath = ''
        Start-TaskLog 'fix/slash' 1
        Assert-TlTrue (Test-Path -LiteralPath $script:LogPath) 'task-log-path' 'a slash id writes a log file instead of throwing'
        Assert-TlTrue ((Split-Path -Leaf $script:LogPath) -like 'fix-slash-attempt1-*') 'task-log-path' 'the log file uses the sanitized id'
    } finally {
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
        Remove-Item -LiteralPath $logDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS task-log-path'

    # --- mailbox-folder ----------------------------------------------------
    $mailboxTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-mailbox-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $mailboxTemp | Out-Null
    $savedMailboxQueuePath = $script:QueuePath
    try {
        $script:QueuePath = Join-Path $mailboxTemp 'tasks.json'
        $expectedMailbox = [System.IO.Path]::GetFullPath((Join-Path $mailboxTemp 'tasks\task-x\msgs'))
        Assert-TlEqual (Get-TaskMailboxDirectory 'task-x') $expectedMailbox 'mailbox-folder' 'Get-TaskMailboxDirectory returns the absolute per-task msgs folder'
        Assert-TlTrue ([System.IO.Path]::IsPathRooted((Get-TaskMailboxDirectory 'task-x'))) 'mailbox-folder' 'the mailbox path is absolute'
        Assert-TlEqual (Get-TaskMailboxDirectory '') '' 'mailbox-folder' 'an empty task id has no mailbox folder'
        foreach ($dotId in @('.', '..', '...')) {
            Assert-TlEqual (Get-TaskMailboxDirectory $dotId) '' 'mailbox-folder' ("the all-dots task id '$dotId' has no mailbox folder")
        }
        $slashId = Get-TaskMailboxDirectory 'fix/a b'
        $plainId = Get-TaskMailboxDirectory 'fix-a-b'
        Assert-TlTrue ($slashId -ne $plainId) 'mailbox-folder' 'sanitized ids that collide as log ids get distinct mailbox folders'
        Assert-TlTrue ($slashId -match [regex]::Escape((Get-TaskMailboxId 'fix/a b'))) 'mailbox-folder' 'a changed task id uses the mailbox id suffix'
        $initPath = Initialize-TaskMailbox 'task-x'
        Assert-TlEqual $initPath $expectedMailbox 'mailbox-folder' 'Initialize-TaskMailbox returns the msgs folder'
        Assert-TlTrue (Test-Path -LiteralPath $initPath) 'mailbox-folder' 'Initialize-TaskMailbox creates the msgs folder'
        $staleFile = Join-Path $initPath 'stale-msg.md'
        Set-Content -LiteralPath $staleFile -Value 'stale' -Encoding utf8
        Initialize-TaskMailbox 'task-x' | Out-Null
        Assert-TlTrue (Test-Path -LiteralPath $staleFile) 'mailbox-folder' 'a second Initialize-TaskMailbox keeps messages for retry and resume'
        Initialize-TaskMailbox 'task-x' -Fresh | Out-Null
        Assert-TlTrue (-not (Test-Path -LiteralPath $staleFile)) 'mailbox-folder' 'Initialize-TaskMailbox -Fresh clears leftovers on a first claim'
        $msgPath = Write-TaskMailboxMessage -TaskId 'task-x' -From 'task-coder' -To 'task-tester' -Type 'spec-defect' -Refs 'spec.md:1 commit:abc' -Body 'need a revision'
        Assert-TlTrue (Test-Path -LiteralPath $msgPath) 'mailbox-folder' 'Write-TaskMailboxMessage creates an immutable message file'
        Assert-TlTrue ((Split-Path -Leaf $msgPath) -eq '0001-task-coder-spec-defect.md') 'mailbox-folder' 'the first message uses the immutable NNNN-from-type name'
        $msgPath2 = Write-TaskMailboxMessage -TaskId 'task-x' -From 'task-tester' -To 'task-coder' -Type 'revision' -Refs 'spec.md:1 commit:def' -Body 'revised'
        Assert-TlTrue ((Split-Path -Leaf $msgPath2) -eq '0002-task-tester-revision.md') 'mailbox-folder' 'the next message gets the next sequence number'
        $parsed = ConvertFrom-TaskMailboxMessage $msgPath
        Assert-TlEqual $parsed.type 'spec-defect' 'mailbox-folder' 'ConvertFrom-TaskMailboxMessage reads the type field'
        $decisionPath = Write-TaskMailboxMessage -TaskId 'task-x' -From 'task-architect' -To 'task-coder' -Type 'decision' -Refs $msgPath -Body 'sent to coder'
        Assert-TlTrue ((Split-Path -Leaf $decisionPath) -eq '0003-task-architect-decision.md') 'mailbox-folder' 'a decision message uses the decision type'
        $findingReport = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:12 commit:abc1234'
            'severity: low'
            'size: trivial'
            ''
            'rename the local'
            '```'
        ) -join "`n"
        $persisted = @(Save-ReviewerMailboxFindings -TaskId 'task-x' -Report $findingReport)
        Assert-TlEqual $persisted.Count 1 'mailbox-folder' 'Save-ReviewerMailboxFindings writes one finding file'
        Assert-TlTrue (Test-Path -LiteralPath $persisted[0]) 'mailbox-folder' 'the persisted finding file exists'
        $denied = $false
        try { [void](Save-ReviewerMailboxFindings -TaskId '..' -Report $findingReport) } catch { $denied = $true }
        Assert-TlTrue $denied 'mailbox-folder' 'Save-ReviewerMailboxFindings denies an unsafe task id'
        $clean = @(Save-ReviewerMailboxFindings -TaskId 'task-x' -Report 'no mailbox block')
        Assert-TlEqual $clean.Count 0 'mailbox-folder' 'Save-ReviewerMailboxFindings returns empty for a clean review'
        $again = @(Save-ReviewerMailboxFindings -TaskId 'task-x' -Report $findingReport)
        Assert-TlEqual $again.Count 1 'mailbox-folder' 'a repeated persist does not duplicate the same finding'
        Assert-TlEqual $again[0] $persisted[0] 'mailbox-folder' 'a repeated persist returns the existing finding path'
        $omittedFrom = @(
            '```mailbox'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:18 commit:abc1234'
            'severity: low'
            'size: trivial'
            ''
            'rename the other local'
            '```'
        ) -join "`n"
        $omitted = @(Save-ReviewerMailboxFindings -TaskId 'task-x' -Report $omittedFrom)
        $omittedAgain = @(Save-ReviewerMailboxFindings -TaskId 'task-x' -Report $omittedFrom)
        Assert-TlEqual $omitted.Count 1 'mailbox-folder' 'a finding that omits from is persisted once'
        Assert-TlEqual $omittedAgain.Count 1 'mailbox-folder' 'a repeated persist of a finding that omits from does not duplicate it'
        Assert-TlEqual $omittedAgain[0] $omitted[0] 'mailbox-folder' 'the omitted-from persist returns the existing finding path'
        $unclosed = $false
        try { [void](Save-ReviewerMailboxFindings -TaskId 'task-x' -Report ('```mailbox' + "`n" + 'type: finding')) } catch { $unclosed = $true }
        Assert-TlTrue $unclosed 'mailbox-folder' 'an unclosed mailbox fence is malformed'
        $denied = $false
        $coderFinding = "from: task-coder`nto: task-architect`ntype: finding`nrefs: a:1`nseverity: low`nsize: trivial`n`nno"
        $coderReport = '```mailbox' + "`n" + $coderFinding + "`n" + '```'
        try { [void](Save-ReviewerMailboxFindings -TaskId 'task-x' -Report $coderReport) } catch { $denied = $true }
        Assert-TlTrue $denied 'mailbox-folder' 'Save-ReviewerMailboxFindings denies a finding that is not from the reviewer'
        $clearedTaskDir = Split-Path -Parent (Get-TaskMailboxDirectory 'task-x')
        Clear-TaskMailbox 'task-x'
        Assert-TlTrue (-not (Test-Path -LiteralPath $clearedTaskDir)) 'mailbox-folder' 'Clear-TaskMailbox removes the per-task folder'
        Assert-TlTrue (Test-Path -LiteralPath $mailboxTemp) 'mailbox-folder' 'Clear-TaskMailbox leaves the queue directory intact'
        Set-Content -LiteralPath $script:QueuePath -Value '{}' -Encoding utf8
        Clear-TaskMailbox '..'
        Assert-TlTrue (Test-Path -LiteralPath $mailboxTemp) 'mailbox-folder' "Clear-TaskMailbox '..' leaves the queue directory intact"
        Assert-TlTrue (Test-Path -LiteralPath $script:QueuePath) 'mailbox-folder' "Clear-TaskMailbox '..' leaves the queue file intact"
        $hook = Join-Path $script:RepoRoot '.claude\hooks\block-reviewer-writes.mjs'
        $denyPayload = '{"agent_type":"task-reviewer","tool_name":"Write","tool_input":{"file_path":"mailbox.md","content":"x"}}'
        $denyPayload | & node $hook | Out-Null
        Assert-TlTrue ($LASTEXITCODE -eq 2) 'mailbox-folder' 'the reviewer write hook denies Write'
        $allowPayload = '{"agent_type":"task-coder","tool_name":"Write","tool_input":{"file_path":"mailbox.md","content":"x"}}'
        $allowPayload | & node $hook | Out-Null
        Assert-TlTrue ($LASTEXITCODE -eq 0) 'mailbox-folder' 'the reviewer write hook allows a non-reviewer Write'
    } finally {
        $script:QueuePath = $savedMailboxQueuePath
        Remove-Item -LiteralPath $mailboxTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    # The helpers above are covered directly. The runner call sites are not
    # hermetically tested: Initialize-TaskMailbox at claim
    # (scripts/queue-runner.ps1, the claim path after the queue lock) and
    # Clear-TaskMailbox at done (scripts/queue-runner/delivery.ps1, the merged
    # delivery path) run only inside the full runner/delivery loops. Verifying
    # them would need those loops to run end to end, so this gap is documented
    # rather than asserted on source text.
    Write-Host 'PASS mailbox-folder'

    # --- mailbox-reuse ------------------------------------------------------
    # A reused task id starts fresh when its task record has no
    # mailbox_initialized flag: leftovers from a failed cleanup are removed.
    # A retry or resume whose record has mailbox_initialized keeps messages.
    $reuseTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-mailbox-reuse-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $reuseTemp | Out-Null
    $savedReuseQueuePath = $script:QueuePath
    try {
        $script:QueuePath = Join-Path $reuseTemp 'tasks.json'
        Assert-TlTrue ([bool](Get-Command 'Initialize-TaskMailboxForClaim' -ErrorAction SilentlyContinue)) 'mailbox-reuse' 'a claim-init mailbox helper exists'
        $reuseDir = Initialize-TaskMailbox 'task-reused'
        $reuseStale = Join-Path $reuseDir '0001-task-coder-spec-defect.md'
        Set-Content -LiteralPath $reuseStale -Value 'stale' -Encoding utf8
        $claimDir = Initialize-TaskMailboxForClaim -Task ([pscustomobject]@{ id = 'task-reused' })
        Assert-TlEqual $claimDir (Get-TaskMailboxDirectory 'task-reused') 'mailbox-reuse' 'the claim-init helper returns the per-task msgs folder'
        Assert-TlTrue (Test-Path -LiteralPath $claimDir) 'mailbox-reuse' 'the claim-init helper creates the msgs folder'
        Assert-TlTrue (-not (Test-Path -LiteralPath $reuseStale)) 'mailbox-reuse' 'a reused task id without mailbox_initialized starts fresh and drops leftover messages'
        $retryFile = Join-Path $claimDir '0001-task-coder-spec-defect.md'
        Set-Content -LiteralPath $retryFile -Value 'kept' -Encoding utf8
        Initialize-TaskMailboxForClaim -Task ([pscustomobject]@{ id = 'task-reused'; mailbox_initialized = $true }) | Out-Null
        Assert-TlTrue (Test-Path -LiteralPath $retryFile) 'mailbox-reuse' 'a retry with mailbox_initialized keeps existing messages'
        $falseFlagDir = Initialize-TaskMailbox 'task-false-flag'
        $falseStale = Join-Path $falseFlagDir '0001-task-coder-spec-defect.md'
        Set-Content -LiteralPath $falseStale -Value 'stale' -Encoding utf8
        Initialize-TaskMailboxForClaim -Task ([pscustomobject]@{ id = 'task-false-flag'; mailbox_initialized = $false }) | Out-Null
        Assert-TlTrue (-not (Test-Path -LiteralPath $falseStale)) 'mailbox-reuse' 'a false mailbox_initialized flag also starts fresh'
        $newClaimDir = Initialize-TaskMailboxForClaim -Task ([pscustomobject]@{ id = 'task-new-claim' })
        Assert-TlTrue (Test-Path -LiteralPath $newClaimDir) 'mailbox-reuse' 'a first claim with no folder creates the mailbox folder'
        Assert-TlEqual (Initialize-TaskMailboxForClaim -Task ([pscustomobject]@{ id = '..' })) '' 'mailbox-reuse' 'the claim-init helper rejects an all-dots task id'
    } finally {
        $script:QueuePath = $savedReuseQueuePath
        Remove-Item -LiteralPath $reuseTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS mailbox-reuse'

    # --- mailbox-win-id -----------------------------------------------------
    # Trailing-dot and reserved Windows device names cannot collide with a
    # plain id or resolve to a Windows device name.
    $winTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-mailbox-win-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $winTemp | Out-Null
    $savedWinQueuePath = $script:QueuePath
    try {
        $script:QueuePath = Join-Path $winTemp 'tasks.json'
        $reservedPattern = '^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$'
        $plainId = Get-TaskMailboxId 'task'
        $dotId = Get-TaskMailboxId 'task.'
        Assert-TlTrue ($plainId -and $dotId) 'mailbox-win-id' 'task and task. both get a mailbox id'
        Assert-TlTrue ($dotId -ne $plainId) 'mailbox-win-id' 'task. and task get distinct mailbox ids'
        Assert-TlTrue ($dotId -notmatch '\.$') 'mailbox-win-id' 'a trailing-dot id loses the trailing dot in the mailbox folder name'
        Assert-TlTrue ((Get-TaskMailboxDirectory 'task.') -ne (Get-TaskMailboxDirectory 'task')) 'mailbox-win-id' 'task. and task get distinct mailbox folders'
        $logDot = Get-SafeTaskLogId 'task.'
        Assert-TlTrue ($logDot -and $logDot -notmatch '[. ]$') 'mailbox-win-id' 'Get-SafeTaskLogId does not end with a trailing dot'
        foreach ($reserved in @('CON', 'PRN', 'AUX', 'NUL', 'COM1', 'COM9', 'LPT1', 'LPT9', 'con', 'com1', 'lpt9', 'CON.txt', 'aux.c', 'NUL.any')) {
            $safe = Get-SafeTaskLogId $reserved
            $safeStem = ($safe -split '\.')[0]
            Assert-TlTrue ($safe -and $safe -notmatch '[. ]$') 'mailbox-win-id' ("Get-SafeTaskLogId '{0}' returns a name without a trailing dot" -f $reserved)
            Assert-TlTrue ($safeStem -notmatch $reservedPattern) 'mailbox-win-id' ("Get-SafeTaskLogId '{0}' is not a reserved Windows device name" -f $reserved)
            $mbId = Get-TaskMailboxId $reserved
            $mbStem = ($mbId -split '\.')[0]
            Assert-TlTrue ($mbId -and $mbId -notmatch '[. ]$') 'mailbox-win-id' ("Get-TaskMailboxId '{0}' returns a name without a trailing dot" -f $reserved)
            Assert-TlTrue ($mbStem -notmatch $reservedPattern) 'mailbox-win-id' ("Get-TaskMailboxId '{0}' is not a reserved Windows device name" -f $reserved)
            Assert-TlTrue ((Get-TaskMailboxDirectory $reserved) -ne '') 'mailbox-win-id' ("Get-TaskMailboxDirectory '{0}' returns a safe folder" -f $reserved)
        }
        Assert-TlTrue ((Get-TaskMailboxId 'CON') -ne (Get-TaskMailboxId 'con')) 'mailbox-win-id' 'reserved names differing only by case get distinct mailbox ids'
        foreach ($dotIdName in @('.', '..', '...')) {
            Assert-TlEqual (Get-TaskMailboxId $dotIdName) '' 'mailbox-win-id' ("the all-dots task id '{0}' has no mailbox id" -f $dotIdName)
            Assert-TlEqual (Get-TaskMailboxDirectory $dotIdName) '' 'mailbox-win-id' ("the all-dots task id '{0}' has no mailbox folder" -f $dotIdName)
        }
    } finally {
        $script:QueuePath = $savedWinQueuePath
        Remove-Item -LiteralPath $winTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS mailbox-win-id'

    # --- mailbox-severity ---------------------------------------------------
    # Finding severity is lowercase low|medium|high|critical. Invalid or
    # missing severity is rejected by both the writer and reviewer persist.
    $sevTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-mailbox-sev-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $sevTemp | Out-Null
    $savedSevQueuePath = $script:QueuePath
    try {
        $script:QueuePath = Join-Path $sevTemp 'tasks.json'
        foreach ($sev in @('low', 'medium', 'high', 'critical')) {
            $sevPath = Write-TaskMailboxMessage -TaskId 'task-sev' -From 'task-reviewer' -To 'task-architect' -Type 'finding' -Refs 'a:1' -Body ("finding " + $sev) -Severity $sev -Size 'small'
            $sevParsed = ConvertFrom-TaskMailboxMessage $sevPath
            Assert-TlEqual $sevParsed.severity $sev 'mailbox-severity' ("Write-TaskMailboxMessage accepts severity '{0}' and it round-trips" -f $sev)
        }
        $sevDir = Get-TaskMailboxDirectory 'task-sev'
        $sevBefore = @(Get-ChildItem -LiteralPath $sevDir -File -ErrorAction SilentlyContinue).Count
        foreach ($bad in @('', 'Low', 'HIGH', 'Critical', 'severe', 'info', 'medium ')) {
            $threw = $false
            try { [void](Write-TaskMailboxMessage -TaskId 'task-sev' -From 'task-reviewer' -To 'task-architect' -Type 'finding' -Refs 'a:1' -Body 'bad' -Severity $bad -Size 'small') } catch { $threw = $true }
            Assert-TlTrue $threw 'mailbox-severity' ("Write-TaskMailboxMessage rejects finding severity '{0}'" -f $bad)
        }
        $sevAfter = @(Get-ChildItem -LiteralPath $sevDir -File -ErrorAction SilentlyContinue).Count
        Assert-TlEqual $sevAfter $sevBefore 'mailbox-severity' 'a rejected severity writes no message file'
        $validReport = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:30 commit:abc1234'
            'severity: medium'
            'size: small'
            ''
            'a valid medium finding'
            '```'
        ) -join "`n"
        $persistedSev = @(Save-ReviewerMailboxFindings -TaskId 'task-sev' -Report $validReport)
        Assert-TlEqual $persistedSev.Count 1 'mailbox-severity' 'Save-ReviewerMailboxFindings persists a finding with severity medium'
        Assert-TlEqual (ConvertFrom-TaskMailboxMessage $persistedSev[0]).severity 'medium' 'mailbox-severity' 'the persisted finding keeps severity medium'
        foreach ($sevLine in @('severity: Low', 'severity: HIGH', 'severity: bogus', 'severity:')) {
            $badReport = @(
                '```mailbox'
                'from: task-reviewer'
                'to: task-architect'
                'type: finding'
                'refs: sdk/src/lib.rs:31 commit:abc1234'
                $sevLine
                'size: small'
                ''
                ('a finding with ' + $sevLine)
                '```'
            ) -join "`n"
            $threw = $false
            try { [void](Save-ReviewerMailboxFindings -TaskId 'task-sev' -Report $badReport) } catch { $threw = $true }
            Assert-TlTrue $threw 'mailbox-severity' ("Save-ReviewerMailboxFindings rejects '{0}'" -f $sevLine)
        }
        $missingSevReport = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:32 commit:abc1234'
            'size: small'
            ''
            'a finding with no severity line'
            '```'
        ) -join "`n"
        $threw = $false
        try { [void](Save-ReviewerMailboxFindings -TaskId 'task-sev' -Report $missingSevReport) } catch { $threw = $true }
        Assert-TlTrue $threw 'mailbox-severity' 'Save-ReviewerMailboxFindings rejects a finding with missing severity'
    } finally {
        $script:QueuePath = $savedSevQueuePath
        Remove-Item -LiteralPath $sevTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS mailbox-severity'

    # --- mailbox-fields -----------------------------------------------------
    # attempt, round, and in_reply_to are separate message fields, written by
    # Write-TaskMailboxMessage and parsed by both readers and reviewer persist.
    $fieldsTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-mailbox-fields-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $fieldsTemp | Out-Null
    $savedFieldsQueuePath = $script:QueuePath
    try {
        $script:QueuePath = Join-Path $fieldsTemp 'tasks.json'
        $replyTo = '0000-task-architect-decision.md'
        $fieldsPath = Write-TaskMailboxMessage -TaskId 'task-fields' -From 'task-coder' -To 'task-architect' -Type 'spec-defect' -Refs 'spec.md:3 commit:abc' -Body 'question' -Attempt 2 -Round 1 -InReplyTo $replyTo
        $fieldsRaw = Get-Content -LiteralPath $fieldsPath -Raw
        Assert-TlTrue ($fieldsRaw -match '(?m)^attempt: 2\r?$') 'mailbox-fields' 'the message file carries attempt: 2'
        Assert-TlTrue ($fieldsRaw -match '(?m)^round: 1\r?$') 'mailbox-fields' 'the message file carries round: 1'
        Assert-TlTrue ($fieldsRaw -match ('(?m)^in_reply_to: ' + [regex]::Escape($replyTo) + '\r?$')) 'mailbox-fields' 'the message file carries in_reply_to'
        $fieldsParsed = ConvertFrom-TaskMailboxMessage $fieldsPath
        Assert-TlEqual ([string]$fieldsParsed.attempt) '2' 'mailbox-fields' 'ConvertFrom-TaskMailboxMessage reads attempt'
        Assert-TlEqual ([string]$fieldsParsed.round) '1' 'mailbox-fields' 'ConvertFrom-TaskMailboxMessage reads round'
        Assert-TlEqual $fieldsParsed.in_reply_to $replyTo 'mailbox-fields' 'ConvertFrom-TaskMailboxMessage reads in_reply_to'
        $textParsed = ConvertFrom-TaskMailboxText ("from: task-coder`nto: task-tester`ntype: revision`nrefs: spec.md:3`nattempt: 3`nround: 2`nin_reply_to: 0002-task-tester-revision.md`n`nbody")
        Assert-TlEqual ([string]$textParsed.attempt) '3' 'mailbox-fields' 'ConvertFrom-TaskMailboxText reads attempt'
        Assert-TlEqual ([string]$textParsed.round) '2' 'mailbox-fields' 'ConvertFrom-TaskMailboxText reads round'
        Assert-TlEqual $textParsed.in_reply_to '0002-task-tester-revision.md' 'mailbox-fields' 'ConvertFrom-TaskMailboxText reads in_reply_to'
        $plainPath = Write-TaskMailboxMessage -TaskId 'task-fields' -From 'task-coder' -To 'task-tester' -Type 'revision' -Refs 'r' -Body 'plain'
        $plainParsed = ConvertFrom-TaskMailboxMessage $plainPath
        Assert-TlEqual $plainParsed.type 'revision' 'mailbox-fields' 'a message without the optional fields still parses'
        Assert-TlTrue (-not $plainParsed.in_reply_to) 'mailbox-fields' 'an omitted in_reply_to stays empty'
        $fieldsReport = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:40 commit:abc1234'
            'severity: low'
            'size: trivial'
            'attempt: 1'
            'round: 2'
            'in_reply_to: 0000-task-architect-decision.md'
            ''
            'reviewer finding with reply fields'
            '```'
        ) -join "`n"
        $persistedFields = @(Save-ReviewerMailboxFindings -TaskId 'task-fields' -Report $fieldsReport)
        Assert-TlEqual $persistedFields.Count 1 'mailbox-fields' 'Save-ReviewerMailboxFindings persists a finding with reply fields'
        $reviewParsed = ConvertFrom-TaskMailboxMessage $persistedFields[0]
        Assert-TlEqual ([string]$reviewParsed.attempt) '1' 'mailbox-fields' 'the persisted finding keeps attempt'
        Assert-TlEqual ([string]$reviewParsed.round) '2' 'mailbox-fields' 'the persisted finding keeps round'
        Assert-TlEqual $reviewParsed.in_reply_to '0000-task-architect-decision.md' 'mailbox-fields' 'the persisted finding keeps in_reply_to'
    } finally {
        $script:QueuePath = $savedFieldsQueuePath
        Remove-Item -LiteralPath $fieldsTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS mailbox-fields'

    # --- log-format ---------------------------------------------------------
    $expectedLog = "14:02:32 " + 'architect'.PadRight(9) + ": start - start"
    Assert-TlEqual (Format-LogLine 'architect' 'start' 'start' '14:02:32') $expectedLog 'log-format' 'the log4j line shape is stable'
    $fields = Get-EventLogFields 'tester-start' $null
    Assert-TlEqual $fields.Actor 'tester' 'log-format' 'tester-start is a tester event'
    Assert-TlEqual $fields.Stage 'start' 'log-format' 'tester-start is the start status'
    $fields = Get-EventLogFields 'pr-submitted' $null
    Assert-TlEqual $fields.Actor 'architect' 'log-format' 'pr-submitted is an architect event'
    Assert-TlEqual $fields.Stage 'pr' 'log-format' 'pr-submitted is the pr status'
    $fields = Get-EventLogFields 'merged' $null
    Assert-TlEqual $fields.Stage 'merged' 'log-format' 'merged is the merged status'
    $claimedTask = [pscustomobject]@{ stage = 'new' }
    $fields = Get-EventLogFields 'claimed' $claimedTask
    Assert-TlEqual $fields.Actor 'runner' 'log-format' 'a fixture claim is a runner event'
    Assert-TlEqual $fields.Stage 'claim' 'log-format' 'a fixture claim is the claim status'
    $fields = Get-EventLogFields 'claimed' ([pscustomobject]@{ stage = 'pr_open' })
    Assert-TlEqual $fields.Stage 'start' 'log-format' 'a delivery claim starts delivery'
    $fields = Get-EventLogFields 'reviewer-done' $null
    Assert-TlEqual $fields.Actor 'reviewer' 'log-format' 'reviewer-done is a reviewer event'
    Assert-TlEqual $fields.Stage 'done' 'log-format' 'reviewer-done is the done status'
    $fields = Get-EventLogFields 'review-fix-start' $null 'task-coder: fix the finding'
    Assert-TlEqual $fields.Actor 'coder' 'log-format' 'a coder review fix is a coder event'
    Assert-TlEqual $fields.Stage 'fix' 'log-format' 'a review fix start is the fix status'
    $fields = Get-EventLogFields 'review-fix-done' $null 'architect: fixed the finding; gate pass'
    Assert-TlEqual $fields.Actor 'architect' 'log-format' 'an architect review fix is an architect event'
    Assert-TlEqual $fields.Stage 'done' 'log-format' 'a review fix done is the done status'
    $fields = Get-EventLogFields 'pr-conflict-unverified' $null
    Assert-TlEqual $fields.Actor 'runner' 'log-format' 'pr-conflict-unverified is a runner event'
    Assert-TlEqual $fields.Stage 'pr' 'log-format' 'pr-conflict-unverified is the pr status'
    $fields = Get-EventLogFields 'triage-invalid' $null
    Assert-TlEqual $fields.Actor 'triage' 'log-format' 'triage-invalid is a triage event'
    Assert-TlEqual $fields.Stage 'triage' 'log-format' 'triage-invalid is the triage status'
    $fields = Get-EventLogFields 'repair-no-fix' $null
    Assert-TlEqual $fields.Actor 'runner' 'log-format' 'repair-no-fix is a runner event'
    Assert-TlEqual $fields.Stage 'blocked' 'log-format' 'repair-no-fix is the blocked status'
    $fields = Get-EventLogFields 'sub-item-excluded' $null
    Assert-TlEqual $fields.Actor 'operator' 'log-format' 'sub-item-excluded is an operator event'
    Assert-TlEqual $fields.Stage 'ready' 'log-format' 'sub-item-excluded is the ready status'
    Write-Host 'PASS log-format'

    # --- architect-block ----------------------------------------------------
    $blockedTask = [pscustomobject]@{ progress = @([pscustomobject]@{ event = 'architect-blocked'; detail = 'needs a human decision on the reference conflict' }) }
    Assert-TlEqual (Get-ArchitectBlockReason $blockedTask) 'needs a human decision on the reference conflict' 'architect-block' 'a trailing architect-blocked event carries the question'
    $normalTask = [pscustomobject]@{ progress = @([pscustomobject]@{ event = 'reviewed'; detail = 'reviewed' }) }
    Assert-TlEqual (Get-ArchitectBlockReason $normalTask) '' 'architect-block' 'a normal trailing event is not a block'
    Assert-TlEqual (Format-ArchitectBlockReason 'needs human input: sign off the ADR') 'architect needs human input: sign off the ADR' 'architect-block' 'an already-prefixed question is not doubled'
    Assert-TlEqual (Format-ArchitectBlockReason 'sign off the ADR') 'architect needs human input: sign off the ADR' 'architect-block' 'a bare question gets the prefix once'
    Write-Host 'PASS architect-block'

    # --- display-state ------------------------------------------------------
    $bt = [pscustomobject]@{ status = 'blocked'; last_error = 'checks failed for PR #1'; progress = @([pscustomobject]@{ event = 'checks-failed'; detail = 'x' }) }
    Assert-TlEqual (Get-TaskDisplayState $bt) 'blocked (triaging)' 'display-state' 'a blocked task awaiting triage is triaging'
    Assert-TlEqual (Get-TaskStatusColor $bt) 'Yellow' 'display-state' 'triaging is yellow'
    $bt.last_error = 'triage escalate: needs an operator security decision'
    Assert-TlEqual (Get-TaskDisplayState $bt) 'blocked (operator)' 'display-state' 'an escalated task is operator-blocked'
    Assert-TlEqual (Get-TaskStatusColor $bt) 'Red' 'display-state' 'operator block is red'
    $btTriage = [pscustomobject]@{ status = 'blocked'; last_error = 'checks failed'; progress = @([pscustomobject]@{ event = 'triage'; detail = 'triage escalate: x' }) }
    Assert-TlEqual (Get-TaskDisplayState $btTriage) 'blocked (operator)' 'display-state' 'a trailing escalated triage event is operator-blocked'
    $btOperator = [pscustomobject]@{ status = 'blocked'; last_error = 'operator block: x'; progress = @() }
    Assert-TlEqual (Get-TaskDisplayState $btOperator) 'blocked (operator)' 'display-state' 'an operator block is operator-blocked'
    $pending = [pscustomobject]@{ status = 'pending'; last_error = 'checks failed'; progress = @() }
    Assert-TlEqual (Get-TaskDisplayState $pending) 'pending' 'display-state' 'a pending task keeps its status'
    Assert-TlEqual (Get-TaskStatusColor $pending) 'Yellow' 'display-state' 'a pending task with an error is yellow'
    $claimed = [pscustomobject]@{ status = 'claimed'; last_error = $null; progress = @() }
    Assert-TlEqual (Get-TaskDisplayState $claimed) 'claimed' 'display-state' 'a claimed task keeps its status'
    Assert-TlEqual (Get-TaskStatusColor $claimed) 'Green' 'display-state' 'a claimed task is green'
    $btRetryRefused = [pscustomobject]@{ status = 'blocked'; last_error = 'triage retry refused: identical deterministic failure on unchanged tip abc123'; progress = @() }
    Assert-TlEqual (Get-TaskDisplayState $btRetryRefused) 'blocked (operator)' 'display-state' 'a settled triage retry refusal is operator-blocked'
    Assert-TlEqual (Get-TaskStatusColor $btRetryRefused) 'Red' 'display-state' 'a settled triage retry refusal is red'
    $btRetryExhausted = [pscustomobject]@{ status = 'blocked'; last_error = 'triage retry budget exhausted: flake'; progress = @() }
    Assert-TlEqual (Get-TaskDisplayState $btRetryExhausted) 'blocked (operator)' 'display-state' 'a settled triage retry budget exhaustion is operator-blocked'
    $btEventRefused = [pscustomobject]@{ status = 'blocked'; last_error = 'checks failed'; progress = @([pscustomobject]@{ event = 'triage'; detail = 'triage retry refused: identical deterministic failure on unchanged tip abc123' }) }
    Assert-TlEqual (Get-TaskDisplayState $btEventRefused) 'blocked (operator)' 'display-state' 'a trailing refused retry triage event is operator-blocked'
    $btEventExhausted = [pscustomobject]@{ status = 'blocked'; last_error = 'checks failed'; progress = @([pscustomobject]@{ event = 'triage'; detail = 'triage retry budget exhausted: flake' }) }
    Assert-TlEqual (Get-TaskDisplayState $btEventExhausted) 'blocked (operator)' 'display-state' 'a trailing exhausted retry triage event is operator-blocked'
    $btEventInProgress = [pscustomobject]@{ status = 'blocked'; last_error = 'checks failed'; progress = @([pscustomobject]@{ event = 'triage'; detail = 'triage retry 1/2: flake' }) }
    Assert-TlEqual (Get-TaskDisplayState $btEventInProgress) 'blocked (triaging)' 'display-state' 'an in-progress retry triage event is still triaging'
    Write-Host 'PASS display-state'

    # --- checkpoint-notes --------------------------------------------------
    $task = [pscustomobject]@{ id = 'note-task'; status = 'claimed'; stage = 'new'; notes = $null }
    Set-TaskCheckpoint -Task $task -Now '2026-12-10T00:00:00.0000000Z' `
        -Event 'gate-done' -Detail 'gate green' -Stage 'reviewed' `
        -Notes 'gate green: 88 exports' -SetNotes $true
    Assert-TlEqual $task.notes 'gate green: 88 exports' 'checkpoint-notes' '-Notes sets the record notes'
    Assert-TlEqual $task.stage 'reviewed' 'checkpoint-notes' '-Stage is applied in the same call'
    Assert-TlEqual $task.claimed_at '2026-12-10T00:00:00.0000000Z' 'checkpoint-notes' 'claimed_at is refreshed in the same call'
    Assert-TlEqual (@($task.progress).Count) 1 'checkpoint-notes' '-Event appends one progress entry'
    Assert-TlEqual $task.progress[0].event 'gate-done' 'checkpoint-notes' 'the event slug is recorded'
    Assert-TlEqual $task.progress[0].detail 'gate green' 'checkpoint-notes' 'the detail is recorded'
    Set-TaskCheckpoint -Task $task -Now '2026-12-10T00:01:00.0000000Z' `
        -Event 'reviewer-start' -Detail 'spawned reviewer' -SetNotes $false
    Assert-TlEqual $task.notes 'gate green: 88 exports' 'checkpoint-notes' 'omitting -Notes leaves notes unchanged'
    Assert-TlEqual $task.stage 'reviewed' 'checkpoint-notes' 'omitting -Stage leaves the stage unchanged'
    $bare = [pscustomobject]@{ id = 'bare'; status = 'claimed'; stage = 'new' }
    Set-TaskCheckpoint -Task $bare -Now '2026-12-10T00:02:00.0000000Z' -Notes 'created' -SetNotes $true
    Assert-TlEqual $bare.notes 'created' 'checkpoint-notes' 'a record without notes gains the property'
    Write-Host 'PASS checkpoint-notes'

    # --- early-pr-submit ---------------------------------------------------
    $early = [pscustomobject]@{ id = 'early'; status = 'claimed'; stage = 'implemented'; pr = $null; branch = 'feat/early' }
    Assert-TlTrue (Test-EarlyPrSubmit $early $false) 'early-pr-submit' 'claimed/implemented with no PR qualifies'
    Assert-TlTrue (-not (Test-EarlyPrSubmit ([pscustomobject]@{ status = 'claimed'; stage = 'reviewed'; pr = $null; branch = 'feat/early' }) $false)) 'early-pr-submit' 'a reviewed stage does not qualify'
    Assert-TlTrue (-not (Test-EarlyPrSubmit ([pscustomobject]@{ status = 'claimed'; stage = 'implemented'; pr = 'https://github.com/flex-connect/flex-odbc/pull/1'; branch = 'feat/early' }) $false)) 'early-pr-submit' 'an existing PR does not qualify'
    Assert-TlTrue (-not (Test-EarlyPrSubmit ([pscustomobject]@{ status = 'pending'; stage = 'implemented'; pr = $null; branch = 'feat/early' }) $false)) 'early-pr-submit' 'a pending task does not qualify'
    Assert-TlTrue (-not (Test-EarlyPrSubmit $early $true)) 'early-pr-submit' 'an already submitted task does not qualify'
    Write-Host 'PASS early-pr-submit'

    # --- early-pr-conflict -------------------------------------------------
    # Early PR submission detects a merge conflict as soon as the PR opens,
    # before the review finishes. All probes are injected; no gh, git, queue
    # file, child process, or sleep is used.
    $conflictJson = '{"mergeable":"CONFLICTING","mergeStateStatus":"DIRTY"}'
    $cleanJson = '{"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN"}'
    $conflictState = { $conflictJson }.GetNewClosure()
    $cleanState = { $cleanJson }.GetNewClosure()
    $twoPathProbe = { @('docs/a.md', 'sdk/b.rs') }
    $onePathProbe = { @('docs/a.md') }
    $noPathProbe = { @() }

    $paths = @(Get-PrConflictPaths -PrNumber '77' -Branch 'feat/early' -StateProbe $conflictState -PathProbe $twoPathProbe)
    Assert-TlEqual $paths.Count 2 'early-pr-conflict' 'Get-PrConflictPaths returns both conflicting paths'
    Assert-TlEqual ($paths -join ',') 'docs/a.md,sdk/b.rs' 'early-pr-conflict' 'Get-PrConflictPaths preserves path order'
    $paths = @(Get-PrConflictPaths -PrNumber '77' -Branch 'feat/early' -StateProbe $conflictState -PathProbe $noPathProbe)
    Assert-TlEqual $paths.Count 0 'early-pr-conflict' 'Get-PrConflictPaths returns no paths when git reports none'
    $paths = @(Get-PrConflictPaths -PrNumber '77' -Branch 'feat/early' -StateProbe $cleanState -PathProbe $onePathProbe)
    Assert-TlEqual $paths.Count 0 'early-pr-conflict' 'Get-PrConflictPaths ignores paths for a mergeable PR'
    Assert-TlTrue (Test-PrConflicting -PrNumber '77' -Branch 'feat/early' -StateProbe $conflictState -PathProbe $twoPathProbe) 'early-pr-conflict' 'Test-PrConflicting delegates and returns true for conflicting paths'
    Assert-TlTrue (-not (Test-PrConflicting -PrNumber '77' -Branch 'feat/early' -StateProbe $conflictState -PathProbe $noPathProbe)) 'early-pr-conflict' 'Test-PrConflicting delegates and returns false for no paths'

    Assert-TlEqual (Get-EarlyPrSubmitAction $null) 'none' 'early-pr-conflict' 'no early submit result takes no action'
    Assert-TlEqual (Get-EarlyPrSubmitAction ([pscustomobject]@{ Submitted = $false; PrNumber = ''; Conflict = $false; Paths = @() })) 'none' 'early-pr-conflict' 'an unsubmitted PR takes no action'
    Assert-TlEqual (Get-EarlyPrSubmitAction ([pscustomobject]@{ Submitted = $true; PrNumber = '77'; Conflict = $false; Paths = @() })) 'none' 'early-pr-conflict' 'a clean early PR takes no action'
    Assert-TlEqual (Get-EarlyPrSubmitAction ([pscustomobject]@{ Submitted = $true; PrNumber = '77'; Conflict = $true; Paths = @('docs/a.md') })) 'abort' 'early-pr-conflict' 'a conflicting early PR aborts the architect'
    Assert-TlEqual (Get-EarlyPrSubmitAction ([pscustomobject]@{ Submitted = $true; PrNumber = '77'; Conflict = $true; Paths = @() })) 'none' 'early-pr-conflict' 'a conflicting early PR with no paths takes no action'

    $probeResult = Get-EarlyPrConflictProbe $twoPathProbe
    Assert-TlTrue $probeResult.Conflict 'early-pr-conflict' 'Get-EarlyPrConflictProbe sets Conflict for returned paths'
    Assert-TlEqual (@($probeResult.Paths).Count) 2 'early-pr-conflict' 'Get-EarlyPrConflictProbe returns both paths'
    Assert-TlEqual $probeResult.Error '' 'early-pr-conflict' 'Get-EarlyPrConflictProbe has no error for a clean probe'
    $probeResult = Get-EarlyPrConflictProbe $noPathProbe
    Assert-TlTrue (-not $probeResult.Conflict) 'early-pr-conflict' 'Get-EarlyPrConflictProbe sets Conflict false for no paths'
    Assert-TlEqual (@($probeResult.Paths).Count) 0 'early-pr-conflict' 'Get-EarlyPrConflictProbe returns no paths'
    Assert-TlEqual $probeResult.Error '' 'early-pr-conflict' 'Get-EarlyPrConflictProbe has no error when no paths are returned'
    $probeResult = Get-EarlyPrConflictProbe { throw 'boom' }
    Assert-TlTrue (-not $probeResult.Conflict) 'early-pr-conflict' 'Get-EarlyPrConflictProbe sets Conflict false when the probe throws'
    Assert-TlEqual (@($probeResult.Paths).Count) 0 'early-pr-conflict' 'Get-EarlyPrConflictProbe returns no paths when the probe throws'
    Assert-TlEqual $probeResult.Error 'boom' 'early-pr-conflict' 'Get-EarlyPrConflictProbe returns the probe error message'

    $repair = @{ Calls = 0 }
    $repairOk = { $repair.Calls = $repair.Calls + 1; $null }.GetNewClosure()
    $result = Invoke-EarlyPrConflictRepair -TaskId 'early-task' -PrNumber '77' -Branch 'feat/early' `
        -ConflictProbe $twoPathProbe -RepairAction $repairOk
    Assert-TlTrue $result.Conflict 'early-pr-conflict' 'a conflicting PR sets Conflict'
    Assert-TlEqual (@($result.Paths).Count) 2 'early-pr-conflict' 'the conflict paths are returned'
    Assert-TlEqual (@($result.Paths) -join ',') 'docs/a.md,sdk/b.rs' 'early-pr-conflict' 'the conflict paths keep their order'
    Assert-TlTrue $result.Repaired 'early-pr-conflict' 'a clean repair returns Repaired true'
    Assert-TlEqual $result.Reason '' 'early-pr-conflict' 'a clean repair has an empty reason'
    Assert-TlEqual $repair.Calls 1 'early-pr-conflict' 'the repair action runs once'

    $script:ConflictRepairsUsed = 2
    $script:ConflictRepairRaceRetriesUsed = 1
    $script:ConflictRepairMainTip = 'abc'
    $result = Invoke-EarlyPrConflictRepair -TaskId 'early-task' -PrNumber '77' -Branch 'feat/early' `
        -ConflictProbe $twoPathProbe -RepairAction $repairOk
    Assert-TlEqual $script:ConflictRepairsUsed 0 'early-pr-conflict' 'Invoke-EarlyPrConflictRepair resets ConflictRepairsUsed'
    Assert-TlEqual $script:ConflictRepairRaceRetriesUsed 0 'early-pr-conflict' 'Invoke-EarlyPrConflictRepair resets ConflictRepairRaceRetriesUsed'
    Assert-TlEqual $script:ConflictRepairMainTip '' 'early-pr-conflict' 'Invoke-EarlyPrConflictRepair clears ConflictRepairMainTip'

    $script:ConflictRepairsUsed = 2
    $script:ConflictRepairRaceRetriesUsed = 1
    $script:ConflictRepairMainTip = 'abc'
    $result = Invoke-EarlyPrConflictRepair -TaskId 'early-task' -PrNumber '77' -Branch 'feat/early' `
        -ConflictProbe $noPathProbe -RepairAction $repairOk
    Assert-TlEqual $script:ConflictRepairsUsed 0 'early-pr-conflict' 'Invoke-EarlyPrConflictRepair resets ConflictRepairsUsed when no conflict is found'
    Assert-TlEqual $script:ConflictRepairRaceRetriesUsed 0 'early-pr-conflict' 'Invoke-EarlyPrConflictRepair resets ConflictRepairRaceRetriesUsed when no conflict is found'
    Assert-TlEqual $script:ConflictRepairMainTip '' 'early-pr-conflict' 'Invoke-EarlyPrConflictRepair clears ConflictRepairMainTip when no conflict is found'

    $repair = @{ Calls = 0 }
    $repairShouldNotRun = { $repair.Calls = $repair.Calls + 1; $null }.GetNewClosure()
    $result = Invoke-EarlyPrConflictRepair -TaskId 'early-task' -PrNumber '77' -Branch 'feat/early' `
        -ConflictProbe $noPathProbe -RepairAction $repairShouldNotRun
    Assert-TlTrue (-not $result.Conflict) 'early-pr-conflict' 'a clean probe sets Conflict false'
    Assert-TlEqual (@($result.Paths).Count) 0 'early-pr-conflict' 'a clean probe returns no paths'
    Assert-TlTrue (-not $result.Repaired) 'early-pr-conflict' 'a clean probe is not a repair'
    Assert-TlEqual $repair.Calls 0 'early-pr-conflict' 'the repair action does not run without a conflict'

    $repair = @{ Calls = 0 }
    $repairFailed = { $repair.Calls = $repair.Calls + 1; 'conflict repair attempts exhausted (3)' }.GetNewClosure()
    $result = Invoke-EarlyPrConflictRepair -TaskId 'early-task' -PrNumber '77' -Branch 'feat/early' `
        -ConflictProbe $onePathProbe -RepairAction $repairFailed
    Assert-TlTrue $result.Conflict 'early-pr-conflict' 'a failed repair still reports Conflict'
    Assert-TlTrue (-not $result.Repaired) 'early-pr-conflict' 'a failed repair reports Repaired false'
    Assert-TlEqual $result.Reason 'conflict repair attempts exhausted (3)' 'early-pr-conflict' 'the failed repair reason is returned'
    Assert-TlEqual $repair.Calls 1 'early-pr-conflict' 'the failed repair action runs once'

    Assert-TlEqual (Get-EarlyPrRepairDecision ([pscustomobject]@{ Conflict = $true; Repaired = $true; Reason = '' })) 'restart' 'early-pr-conflict' 'a repaired conflict restarts the check wait'
    Assert-TlEqual (Get-EarlyPrRepairDecision ([pscustomobject]@{ Conflict = $false; Repaired = $false; Reason = '' })) 'restart' 'early-pr-conflict' 'a clean result restarts the check wait'
    Assert-TlEqual (Get-EarlyPrRepairDecision ([pscustomobject]@{ Conflict = $true; Repaired = $false; Reason = 'conflict-unverified' })) 'restart' 'early-pr-conflict' 'the conflict-unverified sentinel restarts the check wait'
    Assert-TlEqual (Get-EarlyPrRepairDecision ([pscustomobject]@{ Conflict = $true; Repaired = $false; Reason = 'conflict repair attempts exhausted (3)' })) 'fail' 'early-pr-conflict' 'a confirmed conflict with a failure reason fails'
    Assert-TlEqual (Get-EarlyPrRepairDecision ([pscustomobject]@{ Conflict = $true; Repaired = $false; Reason = '' })) 'fail' 'early-pr-conflict' 'a confirmed conflict with an empty reason fails'
    Assert-TlEqual (Get-EarlyPrRepairDecision $null) 'fail' 'early-pr-conflict' 'a null repair result fails'

    Assert-TlTrue (-not (Test-ConflictRepairFailure $null)) 'early-pr-conflict' 'a null repair reason is not a failure'
    Assert-TlTrue (-not (Test-ConflictRepairFailure '')) 'early-pr-conflict' 'an empty repair reason is not a failure'
    Assert-TlTrue (-not (Test-ConflictRepairFailure 'conflict-unverified')) 'early-pr-conflict' 'the conflict-unverified sentinel is not a failure'
    Assert-TlTrue (Test-ConflictRepairFailure 'conflict repair attempts exhausted (3)') 'early-pr-conflict' 'a repair failure reason is a failure'

    # Test-ConflictRepairFailure covers the sentinel guard Wait-ForChecks applies
    # to an Invoke-ConflictRepairCycle result; Wait-ForChecks itself is not
    # hermetically tested. Invoke-CheckWaitSelfTests covers
    # Wait-ForCheckRegistration via conflict-stops-registration-wait.
    Write-Host 'PASS early-pr-conflict'

    # --- status-block ------------------------------------------------------
    $blockTask = [pscustomobject]@{
        id = 'block-me'; status = 'pending'; stage = 'new'; attempts = 2
        claimed_at = '2026-12-10T00:00:00Z'; claimed_by_pid = 4242; last_error = $null
    }
    Set-TaskBlocked -Task $blockTask -Reason 'waiting on a spec'
    Assert-TlEqual $blockTask.status 'blocked' 'status-block' 'a pending task becomes blocked'
    Assert-TlEqual $blockTask.last_error 'operator block: waiting on a spec' 'status-block' 'the operator block prefix is recorded'
    Assert-TlEqual $blockTask.claimed_at $null 'status-block' 'the claim timestamp is cleared'
    Assert-TlEqual $blockTask.claimed_by_pid $null 'status-block' 'the claim pid is cleared'
    Assert-TlEqual $blockTask.stage 'new' 'status-block' 'the stage is unchanged'
    Assert-TlEqual $blockTask.attempts 2 'status-block' 'the attempt count is unchanged'
    Assert-TlEqual (@($blockTask.progress).Count) 1 'status-block' 'one progress event is appended'
    Assert-TlEqual $blockTask.progress[0].event 'blocked' 'status-block' 'the event is blocked'
    Assert-TlEqual $blockTask.progress[0].detail 'operator: waiting on a spec' 'status-block' 'the detail names the operator reason'
    Set-TaskBlocked -Task $blockTask -Reason 'still waiting'
    Assert-TlEqual $blockTask.status 'blocked' 'status-block' 'a blocked task can be re-blocked'
    Assert-TlEqual $blockTask.last_error 'operator block: still waiting' 'status-block' 're-blocking updates the reason'
    Assert-TlEqual (@($blockTask.progress).Count) 2 'status-block' 're-blocking appends another event'
    Write-Host 'PASS status-block'

    # --- status-done -------------------------------------------------------
    $doneTask = [pscustomobject]@{
        id = 'done-me'; status = 'blocked'; stage = 'reviewed'; attempts = 2
        claimed_at = '2026-12-10T00:00:00Z'; claimed_by_pid = 4242
        last_error = 'operator block: waiting on a spec'
    }
    Set-TaskDone -Task $doneTask -Now '2026-12-11T00:02:00.0000000Z'
    Assert-TlEqual $doneTask.status 'done' 'status-done' 'a blocked task can be marked done'
    Assert-TlEqual $doneTask.stage 'merged' 'status-done' 'the stage is forced to merged'
    Assert-TlEqual $doneTask.finished_at '2026-12-11T00:02:00.0000000Z' 'status-done' 'finished_at is the supplied time'
    Assert-TlEqual $doneTask.last_error $null 'status-done' 'last_error is cleared'
    Assert-TlEqual $doneTask.claimed_at $null 'status-done' 'the claim timestamp is cleared'
    Assert-TlEqual $doneTask.claimed_by_pid $null 'status-done' 'the claim pid is cleared'
    Assert-TlEqual (@($doneTask.progress).Count) 1 'status-done' 'one progress event is appended'
    Assert-TlEqual $doneTask.progress[0].event 'done' 'status-done' 'the event is done'
    Assert-TlTrue ([string]$doneTask.progress[0].detail).StartsWith('marked done by operator') 'status-done' 'the detail marks the operator action'
    Write-Host 'PASS status-done'

    # --- status-refused ----------------------------------------------------
    function New-StatusTask([string]$Status) {
        [pscustomobject]@{
            id = 'refused'; status = $Status; stage = 'new'; attempts = 1
            claimed_at = '2026-12-10T00:00:00Z'; claimed_by_pid = 4242; last_error = 'kept'
        }
    }
    foreach ($case in @(
            @{ Status = 'done'; Label = 'blocking a done task' },
            @{ Status = 'claimed'; Label = 'blocking a claimed task' })) {
        $refused = New-StatusTask $case.Status
        $threw = $false
        try { Set-TaskBlocked -Task $refused -Reason 'x' } catch { $threw = $true }
        Assert-TlTrue $threw 'status-refused' $case.Label
        Assert-TlEqual $refused.status $case.Status 'status-refused' ('the status is unchanged for ' + $case.Label)
        Assert-TlEqual $refused.last_error 'kept' 'status-refused' ('last_error is unchanged for ' + $case.Label)
        Assert-TlTrue (-not $refused.PSObject.Properties['progress']) 'status-refused' ('no progress is appended for ' + $case.Label)
    }
    foreach ($case in @(
            @{ Status = 'done'; Label = 'marking a done task done' },
            @{ Status = 'claimed'; Label = 'marking a claimed task done' })) {
        $refused = New-StatusTask $case.Status
        $threw = $false
        try { Set-TaskDone -Task $refused -Now '2026-12-11T00:04:00.0000000Z' } catch { $threw = $true }
        Assert-TlTrue $threw 'status-refused' $case.Label
        Assert-TlEqual $refused.status $case.Status 'status-refused' ('the status is unchanged for ' + $case.Label)
        Assert-TlEqual $refused.stage 'new' 'status-refused' ('the stage is unchanged for ' + $case.Label)
        Assert-TlTrue (-not $refused.PSObject.Properties['finished_at']) 'status-refused' ('no finished_at is set for ' + $case.Label)
    }
    $emptyReason = New-StatusTask 'pending'
    $threw = $false
    try { Set-TaskBlocked -Task $emptyReason -Reason '   ' } catch { $threw = $true }
    Assert-TlTrue $threw 'status-refused' 'an empty -Reason is refused'
    Assert-TlEqual $emptyReason.status 'pending' 'status-refused' 'a refused empty reason leaves the status unchanged'
    Assert-TlEqual $emptyReason.last_error 'kept' 'status-refused' 'a refused empty reason leaves last_error unchanged'
    Write-Host 'PASS status-refused'

    # --- operator-block-triage ---------------------------------------------
    $operatorBlocked = [pscustomobject]@{ id = 'op'; status = 'blocked'; last_error = 'operator block: waiting on a spec'; progress = @() }
    $runnerBlocked = [pscustomobject]@{ id = 'run'; status = 'blocked'; last_error = 'attempts exhausted'; progress = @() }
    Assert-TlTrue (-not (Test-TaskNeedsTriage $operatorBlocked)) 'operator-block-triage' 'triage skips an operator block'
    Assert-TlTrue (Test-TaskNeedsTriage $runnerBlocked) 'operator-block-triage' 'triage still handles a runner block'
    Write-Host 'PASS operator-block-triage'

    # --- delivery-codeql-dismissal ----------------------------------------
    # Pure classifier only: alerts and file contents are injected, no network.
    $cqFiles = @{
        'sdk/src/test_only.rs' = @(
            'pub fn live() {}',
            '#[cfg(test)]',
            'mod tests {',
            '    fn a() { assert!(true); }',
            '}',
            'pub fn after() {}'
        )
        'sdk/src/shipped.rs' = @(
            'pub fn log_thing() { eprintln!("sensitive"); }',
            '#[cfg(test)]',
            'mod tests { }'
        )
        'sdk/src/braces.rs' = @(
            'pub fn live() { let x = "{"; }',
            '#[cfg(test)]',
            'mod tests {',
            '    const S: &str = "}";',
            '    fn a() {}',
            '}'
        )
        'sdk/src/unbalanced.rs' = @(
            'pub fn live() { }',
            '}',
            'pub fn after() {}'
        )
    }
    $cqRead = {
        param([string]$Path)
        if ($cqFiles.ContainsKey($Path)) { $cqFiles[$Path] } else { $null }
    }
    function New-CqAlert([int]$Number, [string]$Rule, [string]$Path, [int]$Line, [int]$Pr = 7) {
        [pscustomobject]@{
            number              = $Number
            rule                = [pscustomobject]@{ id = $Rule }
            most_recent_instance = [pscustomobject]@{
                ref      = "refs/pull/$Pr/merge"
                location = [pscustomobject]@{ path = $Path; start_line = $Line }
            }
        }
    }

    $alerts = @(
        (New-CqAlert 1 'rust/cleartext-logging' 'test-harness/tests/replay.rs' 12),
        (New-CqAlert 2 'rust/cleartext-logging' 'sdk/abi-tests/tests/ffi.rs' 3),
        (New-CqAlert 3 'rust/cleartext-logging' 'sdk/src/test_only.rs' 4),
        (New-CqAlert 4 'rust/cleartext-logging' 'sdk/src/braces.rs' 5)
    )
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 4 'delivery-codeql-dismissal' 'every provably test-only alert is dismissed'
    Assert-TlEqual @($decision.Refusals).Count 0 'delivery-codeql-dismissal' 'a fully test-only set refuses nothing'
    Assert-TlEqual (@($decision.Dismiss | ForEach-Object { $_.Number }) -join ',') '1,2,3,4' 'delivery-codeql-dismissal' 'dismissals name each alert'

    $alerts = @(
        (New-CqAlert 11 'rust/cleartext-logging' 'test-harness/tests/replay.rs' 12),
        (New-CqAlert 12 'rust/cleartext-logging' 'sdk/src/shipped.rs' 1)
    )
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 0 'delivery-codeql-dismissal' 'one shipped-code location refuses the whole set'
    Assert-TlEqual @($decision.Refusals).Count 1 'delivery-codeql-dismissal' 'the shipped location is named'
    Assert-TlTrue ((@($decision.Refusals) -join ' ').Contains('shipped code')) 'delivery-codeql-dismissal' 'the refusal names shipped code'

    $alerts = @((New-CqAlert 21 'rust/path-injection' 'test-harness/tests/replay.rs' 12))
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 0 'delivery-codeql-dismissal' 'another rule is refused'
    Assert-TlTrue ((@($decision.Refusals) -join ' ').Contains('rust/path-injection')) 'delivery-codeql-dismissal' 'the refusal names the rule'

    $alerts = @((New-CqAlert 22 'rust/hard-coded-cryptographic-value' 'sdk/abi-tests/tests/statement.rs' 12))
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 1 'delivery-codeql-dismissal' 'a test-only hard-coded cryptographic value is dismissed'

    Assert-TlEqual (Get-CodeQlAlertLocationClass -Path 'tools/perf/src/lib.rs' -Line 55 -ReadFile $cqRead) 'perf-tool' 'delivery-codeql-dismissal' 'the approved perf-tool path is classified'
    $alerts = @((New-CqAlert 40 'rust/cleartext-logging' 'tools/perf/src/lib.rs' 55))
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 1 'delivery-codeql-dismissal' 'the approved perf-tool false positive is dismissed'
    Assert-TlEqual @($decision.Refusals).Count 0 'delivery-codeql-dismissal' 'the approved perf-tool false positive refuses nothing'
    $alerts = @((New-CqAlert 41 'rust/hard-coded-cryptographic-value' 'tools/perf/src/lib.rs' 55))
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 0 'delivery-codeql-dismissal' 'another rule in the perf tool is refused'
    Assert-TlTrue ((@($decision.Refusals) -join ' ').Contains('not the approved perf-tool')) 'delivery-codeql-dismissal' 'the perf-tool refusal names the rule'
    $alerts = @((New-CqAlert 42 'rust/cleartext-logging' 'tools/other/src/lib.rs' 55))
    $decision = Get-CodeQlDismissalDecision -Alerts $alerts -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 0 'delivery-codeql-dismissal' 'another tools path is not approved'

    foreach ($ambiguous in @(
            @{ Label = 'line 0'; Alert = (New-CqAlert 31 'rust/cleartext-logging' 'sdk/src/test_only.rs' 0) },
            @{ Label = 'unreadable file'; Alert = (New-CqAlert 32 'rust/cleartext-logging' 'sdk/src/missing.rs' 1) },
            @{ Label = 'not inside cfg(test)'; Alert = (New-CqAlert 33 'rust/cleartext-logging' 'sdk/src/shipped.rs' 1) },
            @{ Label = 'neither test path'; Alert = (New-CqAlert 34 'rust/cleartext-logging' 'tools/sqlserver-baseline/Program.cs' 1) },
            @{ Label = 'another PR ref'; Alert = (New-CqAlert 35 'rust/cleartext-logging' 'test-harness/tests/replay.rs' 12 99) },
            @{ Label = 'line past end of file'; Alert = (New-CqAlert 36 'rust/cleartext-logging' 'sdk/src/test_only.rs' 99) },
            @{ Label = 'untrackable brace state'; Alert = (New-CqAlert 37 'rust/cleartext-logging' 'sdk/src/unbalanced.rs' 3) })) {
        $decision = Get-CodeQlDismissalDecision -Alerts @($ambiguous.Alert) -PrNumber 7 -ReadFile $cqRead
        Assert-TlEqual @($decision.Dismiss).Count 0 'delivery-codeql-dismissal' ('an ambiguous location is refused: ' + $ambiguous.Label)
        Assert-TlEqual @($decision.Refusals).Count 1 'delivery-codeql-dismissal' ('the refusal is recorded: ' + $ambiguous.Label)
    }
    $decision = Get-CodeQlDismissalDecision -Alerts @() -PrNumber 7 -ReadFile $cqRead
    Assert-TlEqual @($decision.Dismiss).Count 0 'delivery-codeql-dismissal' 'no listed alerts refuses rather than dismisses'

    $codeQl = [pscustomobject]@{ __typename = 'CheckRun'; name = 'CodeQL'; workflowName = ''; status = 'COMPLETED'; conclusion = 'FAILURE' }
    $check = Get-CodeQlOnlyFailure @($codeQl)
    Assert-TlTrue ($null -ne $check) 'delivery-codeql-dismissal' 'a single failing code-scanning CodeQL check is recognized'
    $other = [pscustomobject]@{ __typename = 'CheckRun'; name = 'Build'; workflowName = 'CI'; status = 'COMPLETED'; conclusion = 'FAILURE' }
    Assert-TlTrue ($null -eq (Get-CodeQlOnlyFailure @($codeQl, $other))) 'delivery-codeql-dismissal' 'more than one failure is not a CodeQL-only failure'
    $analyze = [pscustomobject]@{ __typename = 'CheckRun'; name = 'Analyze Rust'; workflowName = 'CodeQL'; status = 'COMPLETED'; conclusion = 'FAILURE' }
    Assert-TlTrue ($null -eq (Get-CodeQlOnlyFailure @($analyze))) 'delivery-codeql-dismissal' 'the CodeQL actions job is not the code-scanning check'
    Assert-TlEqual (Get-CodeQlAlertDismissUrl 42) 'repos/{owner}/{repo}/code-scanning/alerts/42' 'delivery-codeql-dismissal' 'the dismissal URL keeps the gh placeholders and appends the alert number'
    Write-Host 'PASS delivery-codeql-dismissal'

    # --- tooling-repair helpers -------------------------------------------
    Assert-TlTrue (Test-ToolingFixDiff @('scripts/queue-runner.ps1', 'docs/developer/queue-lanes.md')) 'tooling-repair' 'scripts and docs are in scope'
    Assert-TlTrue (-not (Test-ToolingFixDiff @('sdk/abi-tests/tests/statement.rs'))) 'tooling-repair' 'sdk paths are refused'
    Assert-TlTrue (-not (Test-ToolingFixDiff @('scripts/queue-runner.ps1', 'proto/driver.proto'))) 'tooling-repair' 'one outside path refuses the set'
    Assert-TlTrue (-not (Test-ToolingFixDiff @())) 'tooling-repair' 'an unreadable diff is refused'

    Assert-TlEqual (Get-RunnerReloadDecision 'a' 'a' 'main' $false) 'none' 'tooling-repair' 'an unchanged script does not reload'
    Assert-TlEqual (Get-RunnerReloadDecision 'a' 'b' 'main' $false) 'reload' 'tooling-repair' 'a changed script reloads on clean main'
    Assert-TlEqual (Get-RunnerReloadDecision 'a' 'b' 'fix/x' $false) 'restart' 'tooling-repair' 'another primary branch needs a restart'
    Assert-TlEqual (Get-RunnerReloadDecision 'a' 'b' 'main' $true) 'restart' 'tooling-repair' 'a dirty primary needs a restart'

    $fix = New-ToolingFixTask ([pscustomobject]@{ id = 'demo-task'; last_error = 'Error formatting a string near offset 7' }) ([pscustomobject]@{ Reason = 'runner crash'; Evidence = 'scripts/queue-runner.ps1:1863' }) 1
    Assert-TlEqual $fix.id 'tooling-fix-demo-task-1' 'tooling-repair' 'the fix task id is deterministic'
    Assert-TlEqual $fix.branch 'fix/tooling-demo-task-1' 'tooling-repair' 'the fix task uses a fix/ branch'
    Assert-TlEqual $fix.queue 1 'tooling-repair' 'the fix task keeps the lane'
    Assert-TlEqual $fix.status 'pending' 'tooling-repair' 'the fix task is pending'
    Assert-TlEqual $fix.stage 'new' 'tooling-repair' 'the fix task starts at new'
    Assert-TlTrue ($null -eq (Get-TaskBranchError $fix.branch)) 'tooling-repair' 'the fix branch passes the branch gate'
    Assert-TlTrue ([string]$fix.goal -like '*Error formatting a string near offset 7*') 'tooling-repair' 'the goal carries the error'
    Assert-TlTrue ([string]$fix.goal -like '*CodeQL dismissal policy*') 'tooling-repair' 'the goal forbids policy changes'
    Write-Host 'PASS tooling-repair-helpers'

    # --- normal-mode-denylist ----------------------------------------------
    # The normal task-architect launch carries a base denylist so the runner
    # remains the sole pusher, PR owner, branch rewriter, and runner invoker.
    # Assert both Bash and PowerShell spellings so dropping one fails the suite.
    $baseDenied = @(Get-BaseDeniedTools)
    Assert-TlTrue ($baseDenied -contains 'Bash(git push:*)') 'normal-mode-denylist' 'the architect cannot push (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git push:*)') 'normal-mode-denylist' 'the architect cannot push (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(gh pr create:*)') 'normal-mode-denylist' 'the architect cannot open a PR (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(gh pr create:*)') 'normal-mode-denylist' 'the architect cannot open a PR (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(gh pr merge:*)') 'normal-mode-denylist' 'the architect cannot merge a PR (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(gh pr merge:*)') 'normal-mode-denylist' 'the architect cannot merge a PR (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(gh pr comment:*)') 'normal-mode-denylist' 'the architect cannot comment on a PR (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(gh pr comment:*)') 'normal-mode-denylist' 'the architect cannot comment on a PR (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(gh pr ready:*)') 'normal-mode-denylist' 'the architect cannot mark a PR ready (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(gh pr ready:*)') 'normal-mode-denylist' 'the architect cannot mark a PR ready (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git reset:*)') 'normal-mode-denylist' 'the architect cannot reset the branch (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git reset:*)') 'normal-mode-denylist' 'the architect cannot reset the branch (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git checkout -B:*)') 'normal-mode-denylist' 'the architect cannot recreate the branch (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git checkout -B:*)') 'normal-mode-denylist' 'the architect cannot recreate the branch (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git branch -f:*)') 'normal-mode-denylist' 'the architect cannot force the branch (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git branch -f:*)') 'normal-mode-denylist' 'the architect cannot force the branch (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git cherry-pick:*)') 'normal-mode-denylist' 'the architect cannot cherry-pick onto main (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git cherry-pick:*)') 'normal-mode-denylist' 'the architect cannot cherry-pick onto main (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git update-ref:*)') 'normal-mode-denylist' 'the architect cannot update refs (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git update-ref:*)') 'normal-mode-denylist' 'the architect cannot update refs (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git switch -c:*)') 'normal-mode-denylist' 'the architect cannot create a branch with switch -c (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git switch -c:*)') 'normal-mode-denylist' 'the architect cannot create a branch with switch -c (PowerShell)'
    # Every role launch denies the branch-rewriting and main-pulling spellings.
    $conflictDenied = @(Get-ConflictRepairDeniedTools)
    $followUpDenied = @(Get-PrFollowUpDeniedTools)
    $triageDenied = @(Get-TriageDeniedTools)
    foreach ($pattern in @('git rebase', 'git merge', 'git switch -C', 'git checkout -f', 'git checkout --force', 'git branch -D', 'git branch --delete', 'git branch --force', 'git pull --rebase', 'git pull -r', 'git pull --no-rebase', 'git pull origin main', 'git -C', 'git -c')) {
        foreach ($list in @($baseDenied, $conflictDenied, $followUpDenied, $triageDenied)) {
            Assert-TlTrue ($list -ccontains ("Bash({0}:*)" -f $pattern)) 'normal-mode-denylist' ("the role cannot run {0} (Bash)" -f $pattern)
            Assert-TlTrue ($list -ccontains ("PowerShell({0}:*)" -f $pattern)) 'normal-mode-denylist' ("the role cannot run {0} (PowerShell)" -f $pattern)
        }
    }
    # The exact command with no trailing arguments needs its own pattern.
    foreach ($list in @($baseDenied, $conflictDenied, $followUpDenied, $triageDenied)) {
        Assert-TlTrue ($list -ccontains 'Bash(git pull origin main)') 'normal-mode-denylist' 'the role cannot run the exact git pull origin main (Bash)'
        Assert-TlTrue ($list -ccontains 'PowerShell(git pull origin main)') 'normal-mode-denylist' 'the role cannot run the exact git pull origin main (PowerShell)'
    }
    # Case-sensitive: checkout -B stays denied while checkout -b creates the branch.
    Assert-TlTrue (-not ($baseDenied -ccontains 'Bash(git checkout -b:*)')) 'normal-mode-denylist' 'the architect can create the task branch with checkout -b (Bash)'
    Assert-TlTrue (-not ($baseDenied -ccontains 'PowerShell(git checkout -b:*)')) 'normal-mode-denylist' 'the architect can create the task branch with checkout -b (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(git worktree:*)') 'normal-mode-denylist' 'the architect cannot manage worktrees (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(git worktree:*)') 'normal-mode-denylist' 'the architect cannot manage worktrees (PowerShell)'
    Assert-TlTrue ($baseDenied -contains 'Bash(*queue-runner.ps1*)') 'normal-mode-denylist' 'the architect cannot run the runner (Bash)'
    Assert-TlTrue ($baseDenied -contains 'PowerShell(*queue-runner.ps1*)') 'normal-mode-denylist' 'the architect cannot run the runner (PowerShell)'
    Assert-TlTrue (-not ($baseDenied -match 'queue-control\.ps1')) 'normal-mode-denylist' 'queue-control stays available for checkpoints'
    Write-Host 'PASS normal-mode-denylist'

    # --- delivery-followup-repair ------------------------------------------
    # A follow-up repair runs the mechanical check wait first: it owns
    # CodeQL-only dismissal and the stale-base refresh, then routes the task to
    # the architect repair brief when the failure survives. Only blocked and
    # escalate stop delivery before the wait. The route itself is exercised by
    # followup-repair-route below.
    Assert-TlEqual (Get-PrFollowUpDeliveryStop 'repair') '' 'delivery-followup-repair' 'repair proceeds to the mechanical wait'
    Assert-TlEqual (Get-PrFollowUpDeliveryStop 'merge') '' 'delivery-followup-repair' 'merge proceeds to the mechanical wait'
    Assert-TlEqual (Get-PrFollowUpDeliveryStop 'pending') '' 'delivery-followup-repair' 'pending proceeds to the mechanical wait'
    Assert-TlEqual (Get-PrFollowUpDeliveryStop 'blocked') 'blocked' 'delivery-followup-repair' 'blocked stops delivery'
    Assert-TlEqual (Get-PrFollowUpDeliveryStop 'escalate') 'escalate' 'delivery-followup-repair' 'escalate stops delivery'
    $twoVerdicts = @'
{"action":"repair","reason":"CodeQL check failed","evidence":"CodeQL"}
{"action":"merge","reason":"only the non-required CodeQL check failed","evidence":"required checks green"}
'@
    $finalVerdict = ConvertFrom-PrFollowUpVerdict $twoVerdicts
    Assert-TlEqual $finalVerdict.Action 'merge' 'delivery-followup-repair' 'the final verdict wins over an earlier relayed verdict'
    $trailing = '{"action":"merge","reason":"r"}' + "`n" + '{"note":"not a verdict"}'
    $trailingVerdict = ConvertFrom-PrFollowUpVerdict $trailing
    Assert-TlEqual $trailingVerdict.Action 'merge' 'delivery-followup-repair' 'a trailing non-verdict object is skipped'
    $singleRepair = ConvertFrom-PrFollowUpVerdict '{"action":"repair","reason":"r"}'
    Assert-TlEqual $singleRepair.Action 'repair' 'delivery-followup-repair' 'a single repair verdict still parses'
    Assert-TlTrue ($null -eq (ConvertFrom-PrFollowUpVerdict 'no verdict here')) 'delivery-followup-repair' 'missing JSON is still rejected'
    Assert-TlTrue ($null -eq (ConvertFrom-PrFollowUpVerdict '{"action":"fix"}')) 'delivery-followup-repair' 'a triage-only action is still rejected'
    $script:CiExcerptCache['pr:77'] = ''
    $fuTask = [pscustomobject]@{ id = 'fu2'; branch = 'fix/fu2'; title = 'fu2' }
    $fuBrief = Build-ArchitectPrFollowUpBrief $fuTask '77'
    Assert-TlTrue ($fuBrief -match 'mechanical check wait') 'delivery-followup-repair' 'the brief says the mechanical wait runs before the repair route'
    Write-Host 'PASS delivery-followup-repair'

    # --- followup-repair-route ---------------------------------------------
    # A follow-up `repair` verdict routes through the same transition as the
    # triage `repair` verdict, so the budget and the identical-failure guard
    # cannot diverge. The route is allowed only within the budget and the
    # guard, and the follow-up parser carries the structured substantive flag.
    function New-FrTask([string]$Id, [hashtable]$Extra = @{}) {
        $task = [pscustomobject]@{
            id = $Id; status = 'pending'; stage = 'pr_open'; attempts = 2
            claimed_at = '2026-12-16T00:00:00Z'; claimed_by_pid = 4242
            last_error = 'PR #729 checks failed: Java sample FAILURE'; queue = 1
        }
        foreach ($key in $Extra.Keys) { $task | Add-Member -NotePropertyName $key -NotePropertyValue $Extra[$key] -Force }
        $task
    }

    $frVerdict = [pscustomobject]@{
        Action = 'repair'; Reason = 'flaky Java test'; Evidence = 'Java sample FAILURE'; Substantive = $false
    }
    $frTask = New-FrTask 'fr1' @{
        progress = @([pscustomobject]@{
                at = 't'; event = 'checks-failed'; detail = 'PR #729 checks failed: Java sample FAILURE'
                fingerprint = 'fp-java'; tip = 'tip-729'; kind = 'deterministic'
            })
    }
    $route = Invoke-ArchitectRepairRoute $frTask $frVerdict
    Assert-TlTrue ([bool]$route.Routed) 'followup-repair-route' 'a fresh fingerprint is routed'
    Assert-TlEqual ([string]$frTask.status) 'pending' 'followup-repair-route' 'the routed task is pending'
    Assert-TlEqual ([string]$frTask.stage) 'implemented' 'followup-repair-route' 'the routed task restarts at implemented'
    Assert-TlEqual ([int]$frTask.attempts) 0 'followup-repair-route' 'attempts are reset'
    Assert-TlTrue ($null -eq $frTask.claimed_at -and $null -eq $frTask.claimed_by_pid) 'followup-repair-route' 'the claim is cleared'
    Assert-TlTrue ($null -eq $frTask.last_error) 'followup-repair-route' 'last_error is cleared'
    $frEvents = @($frTask.progress | Where-Object { [string]$_.event -eq 'architect-repair' })
    Assert-TlEqual $frEvents.Count 1 'followup-repair-route' 'one architect-repair event is recorded'
    Assert-TlTrue ([string]$frEvents[0].detail -like 'architect repair 1/3: *') 'followup-repair-route' 'the detail counts the budget'
    Assert-TlEqual ([string]$frEvents[0].fingerprint) 'fp-java' 'followup-repair-route' 'the event records the fingerprint'
    Assert-TlEqual ([string]$frEvents[0].tip) 'tip-729' 'followup-repair-route' 'the event records the tip'
    Assert-TlEqual ([string]$frEvents[0].kind) 'deterministic' 'followup-repair-route' 'the event records the kind'
    Assert-TlEqual ([string]$frEvents[0].diagnosis) 'flaky Java test | Java sample FAILURE' 'followup-repair-route' 'the event records the reason and evidence diagnosis'
    Assert-TlEqual $frEvents[0].substantive $false 'followup-repair-route' 'the event records the substantive flag'
    Assert-TlEqual ([string]$frTask.failure_signature) 'fp-java' 'followup-repair-route' 'failure_signature mirrors the fingerprint'

    $sameTask = New-FrTask 'fr2' @{
        progress = @(
            [pscustomobject]@{ at = 't'; event = 'checks-failed'; detail = 'x'; fingerprint = 'fp-java'; tip = 'tip-729'; kind = 'deterministic' },
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 1/3: prior'; fingerprint = 'fp-java'; tip = 'tip-729'; kind = 'deterministic' }
        )
    }
    $sameRoute = Invoke-ArchitectRepairRoute $sameTask $frVerdict
    Assert-TlTrue (-not [bool]$sameRoute.Routed) 'followup-repair-route' 'the same fingerprint is refused'
    Assert-TlTrue ([string]$sameRoute.Refusal -like 'this failure signature was already repaired*') 'followup-repair-route' 'the signature refusal is returned'
    Assert-TlEqual ([string]$sameTask.status) 'pending' 'followup-repair-route' 'a refusal mutates nothing'

    $spentTask = New-FrTask 'fr3' @{
        progress = @(
            [pscustomobject]@{ at = 't'; event = 'checks-failed'; detail = 'x'; fingerprint = 'fp-new'; tip = 'tip-729'; kind = 'deterministic' },
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 1/3: a'; fingerprint = 'fp-a' },
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 2/3: b'; fingerprint = 'fp-b' },
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 3/3: c'; fingerprint = 'fp-c' }
        )
    }
    $spentRoute = Invoke-ArchitectRepairRoute $spentTask $frVerdict
    Assert-TlTrue (-not [bool]$spentRoute.Routed) 'followup-repair-route' 'the hard cap is enforced'
    Assert-TlTrue ([string]$spentRoute.Refusal -like 'architect repair budget spent*') 'followup-repair-route' 'the budget refusal is returned'

    $substantiveTask = New-FrTask 'fr4' @{
        progress = @([pscustomobject]@{ at = 't'; event = 'checks-failed'; detail = 'x'; fingerprint = 'fp-java'; tip = 'tip-729'; kind = 'deterministic' })
    }
    $substantiveRoute = Invoke-ArchitectRepairRoute $substantiveTask ([pscustomobject]@{
            Action = 'repair'; Reason = 'needs query-baselines.json regenerated'; Evidence = 'query-baselines.json'; Substantive = $true
        })
    Assert-TlTrue (-not [bool]$substantiveRoute.Routed) 'followup-repair-route' 'substantive evidence is refused'
    Assert-TlTrue ([string]$substantiveRoute.Refusal -like 'substantive*') 'followup-repair-route' 'the substantive refusal is returned'

    $parsedSub = ConvertFrom-PrFollowUpVerdict '{"action":"repair","reason":"r","substantive":false}'
    Assert-TlTrue ($null -ne $parsedSub.PSObject.Properties['Substantive']) 'followup-repair-route' 'the follow-up verdict carries the substantive member'
    Assert-TlTrue ($false -eq [bool]$parsedSub.Substantive) 'followup-repair-route' 'a JSON false substantive parses'
    $parsedYes = ConvertFrom-PrFollowUpVerdict '{"action":"repair","reason":"r","substantive":"yes"}'
    Assert-TlTrue ([bool]$parsedYes.Substantive) 'followup-repair-route' 'the yes spelling parses true'
    $parsedZero = ConvertFrom-PrFollowUpVerdict '{"action":"repair","reason":"r","substantive":"0"}'
    Assert-TlTrue ($false -eq [bool]$parsedZero.Substantive) 'followup-repair-route' 'the 0 spelling parses false'
    $lastWithSub = ConvertFrom-PrFollowUpVerdict ('{"action":"repair","reason":"r","substantive":false}' + "`n" + '{"action":"merge","reason":"m"}')
    Assert-TlEqual $lastWithSub.Action 'merge' 'followup-repair-route' 'the last verdict still wins'

    $script:CiExcerptCache['pr:729'] = ''
    $routeBriefTask = [pscustomobject]@{ id = 'fr5'; branch = 'fix/fr5'; title = 'fr5' }
    $routeBrief = Build-ArchitectPrFollowUpBrief $routeBriefTask '729'
    Assert-TlTrue ($routeBrief -match 'repair brief') 'followup-repair-route' 'the follow-up brief names the repair route'
    Assert-TlTrue ($routeBrief -match 'hard cap 3') 'followup-repair-route' 'the follow-up brief states the repair budget'
    Write-Host 'PASS followup-repair-route'

    # --- triage-gate-scope -------------------------------------------------
    # The triage fix gate is scoped to the changed paths: docs and Java pay a
    # shorter cap and run only the Java CI job's test step; everything else runs
    # the full D3 gate.
    $docsPlan = Get-TriageGatePlan @('docs/developer/queue-lanes.md', 'README.md')
    Assert-TlEqual ([string]$docsPlan.Kind) 'docs' 'triage-gate-scope' 'docs and a root markdown file are a docs change'
    Assert-TlEqual ([int]$docsPlan.TimeoutMinutes) 5 'triage-gate-scope' 'the docs cap is five minutes'
    Assert-TlTrue ([int]$docsPlan.TimeoutMinutes -lt 20) 'triage-gate-scope' 'the docs cap is below twenty'
    $docsCommand = (@($docsPlan.Command) -join ' ')
    Assert-TlTrue ($docsCommand -match 'gate\.ps1' -and $docsCommand -match '-Base origin/main') 'triage-gate-scope' 'the docs command runs the gate against origin/main'

    $javaPlan = Get-TriageGatePlan @('samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcTestSupport.java')
    Assert-TlEqual ([string]$javaPlan.Kind) 'java' 'triage-gate-scope' 'a java-sample path is a java change'
    Assert-TlEqual ([int]$javaPlan.TimeoutMinutes) 12 'triage-gate-scope' 'the java cap is twelve minutes'
    Assert-TlTrue ([int]$javaPlan.TimeoutMinutes -lt 20) 'triage-gate-scope' 'the java cap is below twenty'
    $javaCommand = (@($javaPlan.Command) -join ' ')
    Assert-TlTrue ($javaCommand -match 'mvn -B -f samples/java-sample/pom\.xml verify') 'triage-gate-scope' 'the java command is the CI test step'

    $fullPlan = Get-TriageGatePlan @('sdk/src/lib.rs')
    Assert-TlEqual ([string]$fullPlan.Kind) 'full' 'triage-gate-scope' 'a driver path is a full change'
    Assert-TlEqual ([int]$fullPlan.TimeoutMinutes) 20 'triage-gate-scope' 'the full cap is twenty minutes'

    $mixedPlan = Get-TriageGatePlan @('docs/a.md', 'samples/java-sample/pom.xml')
    Assert-TlEqual ([string]$mixedPlan.Kind) 'full' 'triage-gate-scope' 'a mixed docs and java change is full'

    $emptyPlan = Get-TriageGatePlan @()
    Assert-TlEqual ([string]$emptyPlan.Kind) 'full' 'triage-gate-scope' 'an empty path list is full'

    $scriptPlan = Get-TriageGatePlan @('scripts/queue-runner.ps1')
    Assert-TlEqual ([string]$scriptPlan.Kind) 'scripts' 'triage-gate-scope' 'a scripts path is a scripts change'
    Assert-TlEqual ([int]$scriptPlan.TimeoutMinutes) 10 'triage-gate-scope' 'the scripts cap is ten minutes'
    $scriptCommand = (@($scriptPlan.Command) -join ' ')
    Assert-TlTrue ($scriptCommand -match 'gate\.ps1' -and $scriptCommand -match '-Base origin/main') 'triage-gate-scope' 'the scripts command runs the gate against origin/main'

    $scriptsDocsPlan = Get-TriageGatePlan @('docs/a.md', 'scripts/gate.ps1')
    Assert-TlEqual ([string]$scriptsDocsPlan.Kind) 'scripts' 'triage-gate-scope' 'docs and scripts is a scripts change'

    $scriptsReadmePlan = Get-TriageGatePlan @('scripts/gate.ps1', 'README.md')
    Assert-TlEqual ([string]$scriptsReadmePlan.Kind) 'full' 'triage-gate-scope' 'scripts with root markdown is full'

    $scriptsRustDocPlan = Get-TriageGatePlan @('scripts/gate.ps1', 'docs/tracking/items/2026-12/ARC921-alpha-issue.md')
    Assert-TlEqual ([string]$scriptsRustDocPlan.Kind) 'scripts' 'triage-gate-scope' 'scripts with a docs-only doc is scripts'

    $scriptsSdkPlan = Get-TriageGatePlan @('scripts/gate.ps1', 'sdk/src/lib.rs')
    Assert-TlEqual ([string]$scriptsSdkPlan.Kind) 'full' 'triage-gate-scope' 'scripts with a driver path is full'

    $rustDocPlan = Get-TriageGatePlan @('docs/tracking/items/2026-12/ARC921-alpha-issue.md')
    Assert-TlEqual ([string]$rustDocPlan.Kind) 'docs' 'triage-gate-scope' 'a formerly Rust-read doc is docs-only'

    $gitattributesPlan = Get-TriageGatePlan @('docs/archive/agent-changes/gitattributes-agent-dir-normalize.md')
    Assert-TlEqual ([string]$gitattributesPlan.Kind) 'docs' 'triage-gate-scope' 'a formerly Rust-read agent-changes doc is docs-only'

    $agentsPlan = Get-TriageGatePlan @('AGENTS.md')
    Assert-TlEqual ([string]$agentsPlan.Kind) 'docs' 'triage-gate-scope' 'AGENTS.md is docs-only'

    $contributingPlan = Get-TriageGatePlan @('CONTRIBUTING.md')
    Assert-TlEqual ([string]$contributingPlan.Kind) 'docs' 'triage-gate-scope' 'CONTRIBUTING.md is docs-only'

    $claudePlan = Get-TriageGatePlan @('CLAUDE.md')
    Assert-TlEqual ([string]$claudePlan.Kind) 'full' 'triage-gate-scope' 'CLAUDE.md is a full change'
    Assert-TlEqual ([int]$claudePlan.TimeoutMinutes) 20 'triage-gate-scope' 'the CLAUDE.md cap is twenty minutes'

    $docsClaudePlan = Get-TriageGatePlan @('docs/a.md', 'CLAUDE.md')
    Assert-TlEqual ([string]$docsClaudePlan.Kind) 'full' 'triage-gate-scope' 'docs with CLAUDE.md is a full change'

    foreach ($rustSurfaceDoc in @(
            'sdk/README.md',
            'test-harness/README.md',
            'samples/rust-sample/README.md',
            'crates/flex-odbc-proto/README.md',
            'proto/README.md',
            'test-data/README.md')) {
        $surfaceDocPlan = Get-TriageGatePlan @($rustSurfaceDoc)
        Assert-TlEqual ([string]$surfaceDocPlan.Kind) 'full' 'triage-gate-scope' "$rustSurfaceDoc under a Rust-surface directory is a full change"
        $surfaceDocScriptsPlan = Get-TriageGatePlan @('scripts/gate.ps1', $rustSurfaceDoc)
        Assert-TlEqual ([string]$surfaceDocScriptsPlan.Kind) 'full' 'triage-gate-scope' "$rustSurfaceDoc with a script is a full change"
    }
    Write-Host 'PASS triage-gate-scope'

    # --- triage-gate-refusal-detail ----------------------------------------
    # A refused triage fix names the full commit SHA and branch so the queue
    # never leaves a fix commit unnamed.
    $sha = 'fa3fb2c9' + ('0' * 32)
    $refusalDetail = Format-TriageFixRefusalDetail 'gate timed out after 5 minute(s)' $sha 'fix/java-flake'
    Assert-TlEqual $refusalDetail ('triage escalate: fix refused: gate timed out after 5 minute(s); fix commit {0} remains on fix/java-flake' -f $sha) 'triage-gate-refusal-detail' 'the detail names the full SHA and branch'
    Assert-TlEqual $sha.Length 40 'triage-gate-refusal-detail' 'the test SHA is 40 characters'
    $noCommitDetail = Format-TriageFixRefusalDetail 'fix commit does not exist' '' 'fix/java-flake'
    Assert-TlEqual $noCommitDetail 'triage escalate: fix refused: fix commit does not exist' 'triage-gate-refusal-detail' 'an empty commit has no SHA clause'
    Write-Host 'PASS triage-gate-refusal-detail'

    # --- replay-progress-records -------------------------------------------
    # A runner replay rewrites the recorded fixture/triage-fix/review-fix
    # commits and the reviewer-start tip; unrelated records and events stay
    # untouched.
    $oldFixture = 'a' * 40
    $oldFixtureUnderscore = 'b' * 40
    $oldTriage = 'c' * 40
    $oldReviewFix = '7' * 40
    $oldEarlierTip = '6' * 40
    $oldTip = 'd' * 40
    $oldUnrelated = 'e' * 40
    $newFixture = '1' * 40
    $newFixtureUnderscore = '2' * 40
    $newTriage = '3' * 40
    $newReviewFix = '8' * 40
    $newTip = '4' * 40
    $mappedTip = '5' * 40
    $replayMap = @{
        $oldFixture = $newFixture
        $oldFixtureUnderscore = $newFixtureUnderscore
        $oldTriage = $newTriage
        $oldReviewFix = $newReviewFix
        $oldEarlierTip = $mappedTip
        $oldTip = $mappedTip
    }
    $replayTask = [pscustomobject]@{
        id = 'replay'; progress = @(
            $null,
            [pscustomobject]@{ event = 'fixture-committed'; detail = 'f'; commit = $oldFixture },
            [pscustomobject]@{ event = 'fixture_committed'; detail = 'f'; commit = $oldFixtureUnderscore },
            [pscustomobject]@{ event = 'reviewer-start'; detail = 'earlier'; tip = $oldEarlierTip; status = '' },
            [pscustomobject]@{ event = 'reviewer-start'; detail = 'no tip'; status = '' },
            [pscustomobject]@{ event = 'reviewer-start'; detail = 'last'; tip = $oldTip; status = '' },
            [pscustomobject]@{ event = 'triage-fix'; detail = 't'; commit = $oldTriage },
            [pscustomobject]@{ event = 'review-fix-done'; detail = 'r'; commit = $oldReviewFix },
            [pscustomobject]@{ event = 'fixture-committed'; detail = 'stale'; commit = $oldUnrelated },
            [pscustomobject]@{ event = 'pr-submitted'; detail = 'PR #1'; tip = $oldTip }
        )
    }
    $replayChanged = Update-TaskReplayRecords $replayTask $replayMap $newTip
    Assert-TlTrue ([bool]$replayChanged) 'replay-progress-records' 'a rewritten record reports a change'
    Assert-TlEqual ([string]$replayTask.progress[1].commit) $newFixture 'replay-progress-records' 'fixture-committed commit maps'
    Assert-TlEqual ([string]$replayTask.progress[2].commit) $newFixtureUnderscore 'replay-progress-records' 'fixture_committed commit maps'
    Assert-TlEqual ([string]$replayTask.progress[3].tip) $oldEarlierTip 'replay-progress-records' 'an earlier reviewer-start snapshot keeps its tip'
    Assert-TlTrue (-not $replayTask.progress[4].PSObject.Properties['tip']) 'replay-progress-records' 'a reviewer-start without the field is untouched'
    Assert-TlEqual ([string]$replayTask.progress[5].tip) $newTip 'replay-progress-records' 'the last reviewer-start tip moves to the new branch tip'
    Assert-TlEqual ([string]$replayTask.progress[6].commit) $newTriage 'replay-progress-records' 'triage-fix commit maps'
    Assert-TlEqual ([string]$replayTask.progress[7].commit) $newReviewFix 'replay-progress-records' 'review-fix-done commit maps'
    Assert-TlEqual ([string]$replayTask.progress[8].commit) $oldUnrelated 'replay-progress-records' 'an unmapped commit is untouched'
    Assert-TlEqual ([string]$replayTask.progress[9].tip) $oldTip 'replay-progress-records' 'an unrelated event field is untouched'

    $noMapTask = [pscustomobject]@{
        id = 'no-map'; progress = @(
            [pscustomobject]@{ event = 'fixture-committed'; detail = 'f'; commit = $oldUnrelated },
            [pscustomobject]@{ event = 'reviewer-start'; detail = 'r'; tip = $oldUnrelated; status = '' }
        )
    }
    $noMapChanged = Update-TaskReplayRecords $noMapTask @{ $oldFixture = $newFixture } $newTip
    Assert-TlTrue (-not [bool]$noMapChanged) 'replay-progress-records' 'nothing mapped returns false'
    Assert-TlEqual ([string]$noMapTask.progress[0].commit) $oldUnrelated 'replay-progress-records' 'nothing mapped leaves the commit'
    Assert-TlEqual ([string]$noMapTask.progress[1].tip) $oldUnrelated 'replay-progress-records' 'nothing mapped leaves the tip'
    Write-Host 'PASS replay-progress-records'

    # --- architect-brief-fixture-revision ----------------------------------
    # The architect brief must state the Fixture-Revision trailer rule for
    # commits that touch a frozen path after the fixture commit.
    $briefTask = [pscustomobject]@{
        id = 'brief-fixture-revision'; title = 'brief'; goal = 'goal'; phase = 0
        status = 'claimed'; stage = 'implemented'; attempts = 1; last_error = ''
        touches = @('scripts/'); depends_on = @(); branch = 'fix/brief-fixture-revision'
        pr = $null; notes = ''
    }
    $brief = Build-ArchitectBrief $briefTask (Join-Path ([System.IO.Path]::GetTempPath()) 'flex-odbc-brief-tasks.json') 1
    Assert-TlTrue ($brief -match 'Fixture-Revision:') 'architect-brief-fixture-revision' 'the brief names the Fixture-Revision trailer'
    Assert-TlTrue ($brief -match 'Fixture-Revision:\[ \\t\]\*\\S') 'architect-brief-fixture-revision' 'the brief carries the trailer pattern'
    Assert-TlTrue ($brief -match 'docs/test-specs/') 'architect-brief-fixture-revision' 'the brief names docs/test-specs/'
    Assert-TlTrue ($brief -match 'test-data/expected/') 'architect-brief-fixture-revision' 'the brief names test-data/expected/'
    Assert-TlTrue ($brief -match 'tools/sqlserver-baseline/Scenarios/') 'architect-brief-fixture-revision' 'the brief names the scenario path'
    Assert-TlTrue ($brief -match "re-checkpoint 'fixture-committed'") 'architect-brief-fixture-revision' 'the brief says to re-checkpoint fixture-committed'
    Assert-TlTrue ($brief -match 'do not spawn another reviewer pass when only low findings remain') 'architect-brief-low-findings' 'the brief batches low findings without another review'
    Assert-TlTrue ($brief -match 'Do not rebase, replay, cherry-pick onto origin/main') 'architect-brief-no-replay' 'the brief forbids mid-task replay'
    Assert-TlTrue (-not (Test-ReviewNeedsRereview @('low sdk/src/foo.rs stale comment'))) 'low-only-no-rereview' 'low-only findings do not need re-review'
    Assert-TlTrue (Test-ReviewNeedsRereview @('low one', 'medium two')) 'medium-needs-rereview' 'a medium finding still needs re-review'
    Assert-TlTrue (Test-ReviewNeedsRereview @('security: high sdk/src/ffi.rs')) 'security-needs-rereview' 'a security finding still needs re-review'
    Assert-TlTrue (-not (Test-ReviewNeedsRereview @('pass'))) 'pass-no-rereview' 'a pass finding does not need re-review'
    Assert-TlTrue (-not (Test-ReviewNeedsRereview @('', '   '))) 'empty-no-rereview' 'empty findings do not need re-review'
    Assert-TlTrue (Test-ReviewNeedsRereview @('unclassified finding')) 'unknown-needs-rereview' 'an unknown severity still needs re-review'
    Write-Host 'PASS architect-brief-fixture-revision'

    # --- mailbox-brief -----------------------------------------------------
    # The architect brief and the repair brief point at the per-task mailbox
    # and state the message format, reviewer-fix ownership, and self-fix limits.
    $mailboxBriefQueue = Join-Path ([System.IO.Path]::GetTempPath()) 'flex-odbc-brief-tasks.json'
    $mailboxBrief = Build-ArchitectBrief $briefTask $mailboxBriefQueue 1
    Assert-TlTrue ($mailboxBrief -match 'tasks[\\/][^\\/\s''"]+[\\/]msgs') 'mailbox-brief' 'the brief names the per-task mailbox folder'
    foreach ($field in @('from', 'to', 'type', 'refs', 'size')) {
        Assert-TlTrue ($mailboxBrief -match ('\b' + $field + '\b')) 'mailbox-brief' ("the brief names the message field $field")
    }
    foreach ($kind in @('spec-defect', 'revision', 'finding', 'fix', 'decision')) {
        Assert-TlTrue ($mailboxBrief -match $kind) 'mailbox-brief' ("the brief names message type $kind")
    }
    Assert-TlTrue ($mailboxBrief -match '(?i)absolute') 'mailbox-brief' 'the brief names the absolute mailbox path'
    Assert-TlTrue ($mailboxBrief -match 'persist-reviewer-mailbox') 'mailbox-brief' 'the brief names the reviewer persist helper'
    Assert-TlTrue ($mailboxBrief -match '(?i)short return summary') 'mailbox-brief' 'the brief requires a short return summary'
    foreach ($size in @('trivial', 'small', 'normal')) {
        Assert-TlTrue ($mailboxBrief -match ('\b' + $size + '\b')) 'mailbox-brief' ("the brief names finding size $size")
    }
    Assert-TlTrue ($mailboxBrief -match '(?i)reviewer\b[^\n]{0,80}\bnever (applies|apply|makes|make|edits|edit|fixes|fix)') 'mailbox-brief' 'the brief says the reviewer never applies fixes'
    Assert-TlTrue ($mailboxBrief -match '(?i)fixed by architect in') 'mailbox-brief' 'the brief uses fixed by architect in <sha>'
    Assert-TlTrue ($mailboxBrief -match '(?i)sent to coder') 'mailbox-brief' 'the brief uses sent to coder'
    Assert-TlTrue ($mailboxBrief -match '(?i)\bLow\b') 'mailbox-brief' 'the brief limits self-fix to Low severity'
    Assert-TlTrue ($mailboxBrief -match '(?i)one[- ]or[- ]two[- ]line') 'mailbox-brief' 'the brief limits self-fix to a one- or two-line change'
    Assert-TlTrue ($mailboxBrief -match '(?i)no behavior change|changes? no behavior') 'mailbox-brief' 'the brief limits self-fix to no behavior change'
    Assert-TlTrue ($mailboxBrief -match '(?i)frozen (fixture|path)') 'mailbox-brief' 'the brief excludes frozen fixture paths from self-fix'
    Assert-TlTrue ($mailboxBrief -match '(?i)\bunsafe\b') 'mailbox-brief' 'the brief excludes unsafe code from self-fix'
    Assert-TlTrue ($mailboxBrief -match '(?i)\bFFI\b') 'mailbox-brief' 'the brief excludes FFI code from self-fix'
    Assert-TlTrue ($mailboxBrief -match '(?i)\bwire\b') 'mailbox-brief' 'the brief excludes wire code from self-fix'
    Assert-TlTrue ($mailboxBrief -match '(?i)3[- ]round') 'mailbox-brief' 'the brief keeps the 3-round limit'
    $mailboxRepairBrief = Build-ArchitectRepairBrief $briefTask $mailboxBriefQueue 1
    Assert-TlTrue ($mailboxRepairBrief -match 'tasks[\\/][^\\/\s''"]+[\\/]msgs') 'mailbox-brief' 'the repair brief names the per-task mailbox folder'
    foreach ($field in @('from', 'to', 'type', 'refs', 'size')) {
        Assert-TlTrue ($mailboxRepairBrief -match ('\b' + $field + '\b')) 'mailbox-brief' ("the repair brief names the message field $field")
    }
    foreach ($kind in @('spec-defect', 'revision', 'finding', 'fix')) {
        Assert-TlTrue ($mailboxRepairBrief -match $kind) 'mailbox-brief' ("the repair brief names message type $kind")
    }
    foreach ($size in @('trivial', 'small', 'normal')) {
        Assert-TlTrue ($mailboxRepairBrief -match ('\b' + $size + '\b')) 'mailbox-brief' ("the repair brief names finding size $size")
    }
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)reviewer\b[^\n]{0,80}\bnever (applies|apply|makes|make|edits|edit|fixes|fix)') 'mailbox-brief' 'the repair brief says the reviewer never applies fixes'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)fixed by architect in') 'mailbox-brief' 'the repair brief uses fixed by architect in <sha>'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)sent to coder') 'mailbox-brief' 'the repair brief uses sent to coder'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)\bLow\b') 'mailbox-brief' 'the repair brief limits self-fix to Low severity'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)one[- ]or[- ]two[- ]line') 'mailbox-brief' 'the repair brief limits self-fix to a one- or two-line change'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)no behavior change|changes? no behavior') 'mailbox-brief' 'the repair brief limits self-fix to no behavior change'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)frozen (fixture|path)') 'mailbox-brief' 'the repair brief excludes frozen fixture paths from self-fix'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)\bunsafe\b') 'mailbox-brief' 'the repair brief excludes unsafe code from self-fix'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)\bFFI\b') 'mailbox-brief' 'the repair brief excludes FFI code from self-fix'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)\bwire\b') 'mailbox-brief' 'the repair brief excludes wire code from self-fix'
    Assert-TlTrue ($mailboxRepairBrief -match '(?i)3[- ]round') 'mailbox-brief' 'the repair brief keeps the 3-round limit'
    $mailboxRecoveryBrief = Build-ArchitectRecoveryBrief $briefTask '' $mailboxBriefQueue
    Assert-TlTrue ($mailboxRecoveryBrief -match 'tasks[\\/][^\\/\s''"]+[\\/]msgs') 'mailbox-brief' 'the recovery brief names the per-task mailbox folder'
    foreach ($field in @('from', 'to', 'type')) {
        Assert-TlTrue ($mailboxRecoveryBrief -match ('\b' + $field + '\b')) 'mailbox-brief' ("the recovery brief names the message field $field")
    }
    Assert-TlTrue ($mailboxRecoveryBrief -match '(?i)3[- ]round') 'mailbox-brief' 'the recovery brief keeps the 3-round limit'
    $mailboxConflictBrief = Build-ArchitectConflictRepairBrief $briefTask '77' @('sdk/src/lib.rs') 'abc1234' '' $false $mailboxBriefQueue
    Assert-TlTrue ($mailboxConflictBrief -match 'tasks[\\/][^\\/\s''"]+[\\/]msgs') 'mailbox-brief' 'the conflict repair brief names the per-task mailbox folder'
    foreach ($field in @('from', 'to', 'type')) {
        Assert-TlTrue ($mailboxConflictBrief -match ('\b' + $field + '\b')) 'mailbox-brief' ("the conflict repair brief names the message field $field")
    }
    Assert-TlTrue ($mailboxConflictBrief -match '(?i)3[- ]round') 'mailbox-brief' 'the conflict repair brief keeps the 3-round limit'
    $savedBriefQueuePath = $script:QueuePath
    try {
        $script:QueuePath = ''
        $noMailboxTask = [pscustomobject]@{
            id = ''; title = 'brief'; goal = 'goal'; phase = 0
            status = 'claimed'; stage = 'implemented'; attempts = 1; last_error = ''
            touches = @('scripts/'); depends_on = @(); branch = 'fix/no-mailbox'
            pr = $null; notes = ''
        }
        $noMailboxBriefs = @(
            (Build-ArchitectBrief $noMailboxTask '' 1),
            (Build-ArchitectRepairBrief $noMailboxTask '' 1),
            (Build-ArchitectRecoveryBrief $noMailboxTask '' ''),
            (Build-ArchitectConflictRepairBrief $noMailboxTask '77' @('sdk/src/lib.rs') 'abc1234' '' $false '')
        )
        foreach ($noMailboxBrief in $noMailboxBriefs) {
            Assert-TlTrue ($noMailboxBrief -match 'no mailbox path is available') 'mailbox-brief' 'a brief with no mailbox says the path is unavailable'
            Assert-TlTrue ($noMailboxBrief -match 'Do not invent or construct a mailbox path') 'mailbox-brief' 'a brief with no mailbox does not invent a path'
            Assert-TlTrue ($noMailboxBrief -notmatch 'tasks[\\/][^\\/\s''"]+[\\/]msgs') 'mailbox-brief' 'a brief with no mailbox does not name a made-up mailbox folder'
        }
    } finally {
        $script:QueuePath = $savedBriefQueuePath
    }
    Write-Host 'PASS mailbox-brief'

    # --- mailbox-hook ------------------------------------------------------
    $hookTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-mailbox-hook-' + [guid]::NewGuid().ToString('N'))
    $primaryQueueDir = Join-Path $hookTemp 'primary\.local\queue'
    $worktreeDir = Join-Path $hookTemp 'lane'
    New-Item -ItemType Directory -Force -Path $primaryQueueDir | Out-Null
    New-Item -ItemType Directory -Force -Path $worktreeDir | Out-Null
    $primaryQueue = Join-Path $primaryQueueDir 'tasks.json'
    Set-Content -LiteralPath $primaryQueue -Value '{}' -Encoding utf8
    $savedHookQueue = $script:QueuePath
    $savedTaskEnv = $env:FLEX_ODBC_QUEUE_TASK
    $savedPathEnv = $env:FLEX_ODBC_QUEUE_PATH
    try {
        $script:QueuePath = $primaryQueue
        $env:FLEX_ODBC_QUEUE_TASK = 'task-x'
        $env:FLEX_ODBC_QUEUE_PATH = $primaryQueue
        $findingBlock = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:12 commit:abc1234'
            'severity: low'
            'size: trivial'
            ''
            'rename the local'
            '```'
        ) -join "`n"
        $summary = "status: findings`ncount: 1`nsecurity: none`noutcome: one low finding`nlow trivial sdk/src/lib.rs:12 rename"
        $transcript = Join-Path $hookTemp 'agent-transcript.jsonl'
        $rows = @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review round 1' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $findingBlock } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $summary } } | ConvertTo-Json -Compress)
        )
        Set-Content -LiteralPath $transcript -Value $rows -Encoding utf8
        $hookInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev1'
            transcript_path = (Join-Path $hookTemp 'parent.jsonl')
            agent_transcript_path = $transcript
            last_assistant_message = $summary
        } | ConvertTo-Json -Compress
        $hookExe = (Get-Process -Id $PID).Path
        $hookScript = Join-Path $script:RepoRoot 'scripts\queue-runner\persist-reviewer-mailbox-hook.ps1'
        Push-Location $worktreeDir
        try {
            $hookInput | & $hookExe -NoProfile -File $hookScript | Out-Null
            Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'the hook persists findings from the subagent transcript'
        } finally {
            Pop-Location
        }
        $primaryMailbox = Get-TaskMailboxDirectory 'task-x' $primaryQueue
        $findingFiles = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue)
        Assert-TlEqual $findingFiles.Count 1 'mailbox-hook' 'lane worktree saves the finding to the primary mailbox'
        Assert-TlTrue (-not (Test-Path -LiteralPath (Join-Path $worktreeDir '.local\queue'))) 'mailbox-hook' 'the hook does not write a worktree mailbox'
        $receipt = Read-ReviewerMailboxPersistReceipt 'task-x' $primaryQueue 'task-reviewer' 'rev1'
        Assert-TlEqual $receipt.status 'findings' 'mailbox-hook' 'the persist receipt records findings'
        Assert-TlEqual $receipt.agent_id 'rev1' 'mailbox-hook' 'the persist receipt is tied to the reviewer agent'
        $hookInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        $findingFiles = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue)
        Assert-TlEqual $findingFiles.Count 1 'mailbox-hook' 'a repeated hook run does not duplicate findings'

        $cleanSummary = "status: clean`ncount: 0`nsecurity: none`noutcome: pass"
        $cleanTranscript = Join-Path $hookTemp 'clean.jsonl'
        Set-Content -LiteralPath $cleanTranscript -Encoding utf8 -Value @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $cleanSummary } } | ConvertTo-Json -Compress)
        )
        $cleanInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev-clean'
            agent_transcript_path = $cleanTranscript
            last_assistant_message = $cleanSummary
        } | ConvertTo-Json -Compress
        $cleanInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'a clean review exits 0'
        $receipt = Read-ReviewerMailboxPersistReceipt 'task-x' $primaryQueue 'task-reviewer' 'rev-clean'
        Assert-TlEqual $receipt.status 'clean' 'mailbox-hook' 'a clean review writes a clean receipt'
        $stale = Read-ReviewerMailboxPersistReceipt 'task-x' $primaryQueue 'task-reviewer' 'rev1'
        Assert-TlEqual $stale.status 'findings' 'mailbox-hook' 'an earlier reviewer receipt is not overwritten by the next review'

        $badTranscript = Join-Path $hookTemp 'bad.jsonl'
        $badBlock = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: a:1'
            ''
            'missing severity and size'
            '```'
        ) -join "`n"
        Set-Content -LiteralPath $badTranscript -Encoding utf8 -Value @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $badBlock } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = "status: findings`ncount: 1`nsecurity: none`noutcome: bad" } } | ConvertTo-Json -Compress)
        )
        $badInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev-bad'
            agent_transcript_path = $badTranscript
            last_assistant_message = "status: findings`ncount: 1`nsecurity: none`noutcome: bad"
        } | ConvertTo-Json -Compress
        $badInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlTrue ($LASTEXITCODE -ne 0) 'mailbox-hook' 'a malformed block fails the hook'
        $receipt = Read-ReviewerMailboxPersistReceipt 'task-x' $primaryQueue 'task-reviewer' 'rev-bad'
        Assert-TlEqual $receipt.status 'failed' 'mailbox-hook' 'a malformed block writes a failed receipt'

        $resumeTranscript = Join-Path $hookTemp 'resume.jsonl'
        $round2Block = @(
            '```mailbox'
            'from: task-reviewer'
            'to: task-architect'
            'type: finding'
            'refs: sdk/src/lib.rs:40 commit:def5678'
            'severity: medium'
            'size: small'
            ''
            'check the second site'
            '```'
        ) -join "`n"
        $round2Summary = "status: findings`ncount: 1`nsecurity: none`noutcome: one medium finding"
        Set-Content -LiteralPath $resumeTranscript -Encoding utf8 -Value @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review round 1' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $findingBlock } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $summary } } | ConvertTo-Json -Compress)
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review round 2' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $round2Block } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $round2Summary } } | ConvertTo-Json -Compress)
        )
        $resumeInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev2'
            agent_transcript_path = $resumeTranscript
            last_assistant_message = $round2Summary
        } | ConvertTo-Json -Compress
        $resumeInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'a resumed review persists only the current round'
        $findingFiles = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue)
        Assert-TlEqual $findingFiles.Count 2 'mailbox-hook' 'the resumed review adds only the new finding'

        $otherInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-coder'
            agent_id = 'coder1'
            agent_transcript_path = $transcript
            last_assistant_message = 'done'
        } | ConvertTo-Json -Compress
        $otherInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'an unrelated subagent is ignored'

        $toolSummary = "status: findings`ncount: 1`nsecurity: none`noutcome: one low finding"
        $toolTranscript = Join-Path $hookTemp 'tool-round.jsonl'
        $toolRows = @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review with tools' } } | ConvertTo-Json -Compress -Depth 6)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = @(@{ type = 'text'; text = $findingBlock }, @{ type = 'tool_use'; id = 'toolu_1'; name = 'Read'; input = @{ file_path = 'sdk/src/lib.rs' } }) } } | ConvertTo-Json -Compress -Depth 8)
            (@{ type = 'user'; message = @{ role = 'user'; content = @(@{ type = 'tool_result'; tool_use_id = 'toolu_1'; content = 'fn example() {}' }) } } | ConvertTo-Json -Compress -Depth 8)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = @(@{ type = 'text'; text = $toolSummary }) } } | ConvertTo-Json -Compress -Depth 6)
        )
        Set-Content -LiteralPath $toolTranscript -Value $toolRows -Encoding utf8
        $toolInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev-tool'
            agent_transcript_path = $toolTranscript
            last_assistant_message = $toolSummary
        } | ConvertTo-Json -Compress
        $beforeTool = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue).Count
        $toolInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'a tool result does not drop findings written before the tool call'
        $afterTool = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue).Count
        Assert-TlEqual $afterTool $beforeTool 'mailbox-hook' 'the tool-call review dedupes the same finding'

        $resumeToolTranscript = Join-Path $hookTemp 'resume-tool.jsonl'
        $resumeToolSummary = "status: findings`ncount: 1`nsecurity: none`noutcome: one medium finding"
        $resumeToolBlock = $round2Block -replace 'sdk/src/lib.rs:40', 'sdk/src/lib.rs:55'
        Set-Content -LiteralPath $resumeToolTranscript -Encoding utf8 -Value @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review round 1' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $findingBlock } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $summary } } | ConvertTo-Json -Compress)
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review round 2' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = @(@{ type = 'text'; text = $resumeToolBlock }, @{ type = 'tool_use'; id = 'toolu_2'; name = 'Grep'; input = @{ pattern = 'second' } }) } } | ConvertTo-Json -Compress -Depth 8)
            (@{ type = 'user'; message = @{ role = 'user'; content = @(@{ type = 'tool_result'; tool_use_id = 'toolu_2'; content = 'sdk/src/lib.rs:40' }) } } | ConvertTo-Json -Compress -Depth 8)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $resumeToolSummary } } | ConvertTo-Json -Compress)
        )
        $resumeToolInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev-resume-tool'
            agent_transcript_path = $resumeToolTranscript
            last_assistant_message = $resumeToolSummary
        } | ConvertTo-Json -Compress
        $resumeToolInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'a resumed review with a later tool call persists the current-round finding'
        $findingFiles = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue)
        Assert-TlEqual $findingFiles.Count 3 'mailbox-hook' 'the resumed tool-call review adds only the new finding'

        $incompleteTranscript = Join-Path $hookTemp 'incomplete.jsonl'
        Set-Content -LiteralPath $incompleteTranscript -Encoding utf8 -Value @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $findingBlock } } | ConvertTo-Json -Compress)
        )
        $incompleteInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev-incomplete'
            agent_transcript_path = $incompleteTranscript
            last_assistant_message = $summary
        } | ConvertTo-Json -Compress
        $incompleteInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlTrue ($LASTEXITCODE -ne 0) 'mailbox-hook' 'an incomplete transcript fails the hook'
        $receipt = Read-ReviewerMailboxPersistReceipt 'task-x' $primaryQueue 'task-reviewer' 'rev-incomplete'
        Assert-TlEqual $receipt.status 'failed' 'mailbox-hook' 'an incomplete transcript writes a failed receipt'

        $startInput = @{
            hook_event_name = 'SubagentStart'
            agent_type = 'task-reviewer'
            agent_id = 'rev-pending'
        } | ConvertTo-Json -Compress
        $startInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'reviewer start writes a pending receipt'
        $pending = Read-ReviewerMailboxPersistReceipt 'task-x' $primaryQueue 'task-reviewer' ''
        Assert-TlEqual $pending.status 'pending' 'mailbox-hook' 'the latest reviewer receipt is pending until stop'
        Assert-TlEqual $pending.agent_id 'rev-pending' 'mailbox-hook' 'the pending receipt names the current reviewer'

        $alertScript = Join-Path $script:RepoRoot 'scripts\queue-runner\alert-reviewer-mailbox-hook.ps1'
        $alertInput = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = $cleanSummary
        } | ConvertTo-Json -Compress -Depth 5
        $alertOut = $alertInput | & $hookExe -NoProfile -File $alertScript
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'the parent alert hook exits 0'
        Assert-TlTrue (($alertOut | Out-String) -match 'not a clean review') 'mailbox-hook' 'a pending receipt is reported to the parent architect'

        $objectAlert = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = @{
                status = 'completed'
                agentId = 'rev-pending'
                content = @(@{ type = 'text'; text = $cleanSummary })
            }
        } | ConvertTo-Json -Compress -Depth 6
        $objectOut = $objectAlert | & $hookExe -NoProfile -File $alertScript
        Assert-TlTrue (($objectOut | Out-String) -match 'not a clean review') 'mailbox-hook' 'an object Agent response reports a pending receipt'

        $invalidAlert = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = @{
                status = 'completed'
                agentId = 'rev-clean'
                content = 'pass'
            }
        } | ConvertTo-Json -Compress -Depth 6
        $invalidOut = $invalidAlert | & $hookExe -NoProfile -File $alertScript
        Assert-TlTrue (($invalidOut | Out-String) -match 'not a clean review') 'mailbox-hook' 'an invalid reviewer summary is reported to the architect'

        $backgroundAlert = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = @{
                status = 'async_launched'
                agentId = 'rev-pending'
                description = 'review'
                prompt = 'review'
                outputFile = 'out.txt'
            }
        } | ConvertTo-Json -Compress -Depth 6
        $backgroundOut = $backgroundAlert | & $hookExe -NoProfile -File $alertScript
        Assert-TlTrue (-not (($backgroundOut | Out-String) -match 'not a clean review')) 'mailbox-hook' 'a background launch does not treat a pending receipt as a finished review'

        $typeOnlyPath = Get-ReviewerMailboxPersistReceiptPath 'task-x' $primaryQueue 'task-reviewer' ''
        $savedTypeOnly = Get-Content -LiteralPath $typeOnlyPath -Raw
        $emptyIdReceipt = @{
            status = 'clean'
            agent_id = ''
            agent_type = 'task-reviewer'
            finding_count = 0
            detail = ''
            written_at = [DateTime]::UtcNow.ToString('o')
        } | ConvertTo-Json -Compress
        [System.IO.File]::WriteAllText($typeOnlyPath, $emptyIdReceipt)
        $emptyIdAlert = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = @{
                status = 'completed'
                agentId = 'rev-clean'
                content = @(@{ type = 'text'; text = $cleanSummary })
            }
        } | ConvertTo-Json -Compress -Depth 6
        $idOnlyPath = Get-ReviewerMailboxPersistReceiptPath 'task-x' $primaryQueue 'task-reviewer' 'rev-clean'
        $savedIdReceipt = $null
        if (Test-Path -LiteralPath $idOnlyPath) {
            $savedIdReceipt = Get-Content -LiteralPath $idOnlyPath -Raw
            Remove-Item -LiteralPath $idOnlyPath -Force
        }
        try {
            $emptyIdOut = $emptyIdAlert | & $hookExe -NoProfile -File $alertScript
            Assert-TlTrue (($emptyIdOut | Out-String) -match 'receipt .* is missing') 'mailbox-hook' 'a type-only receipt with an empty agent id is not tied to the current reviewer'
        } finally {
            [System.IO.File]::WriteAllText($typeOnlyPath, $savedTypeOnly)
            if ($null -ne $savedIdReceipt) { [System.IO.File]::WriteAllText($idOnlyPath, $savedIdReceipt) }
        }

        $legacyReceipt = @{
            status = 'clean'
            agent_id = ''
            agent_type = 'task-reviewer'
            finding_count = 0
            detail = ''
            written_at = [DateTime]::UtcNow.ToString('o')
        } | ConvertTo-Json -Compress
        $savedTypeOnly = Get-Content -LiteralPath $typeOnlyPath -Raw
        [System.IO.File]::WriteAllText($typeOnlyPath, $legacyReceipt)
        $legacyAlert = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = $cleanSummary
        } | ConvertTo-Json -Compress -Depth 5
        try {
            $legacyOut = $legacyAlert | & $hookExe -NoProfile -File $alertScript
            Assert-TlTrue (-not (($legacyOut | Out-String) -match 'not a clean review')) 'mailbox-hook' 'a legacy string response can use the type-only receipt'
        } finally {
            [System.IO.File]::WriteAllText($typeOnlyPath, $savedTypeOnly)
        }

        $unknownAlert = @{
            hook_event_name = 'PostToolUse'
            tool_name = 'Agent'
            agent_type = 'task-architect'
            tool_input = @{ subagent_type = 'task-reviewer' }
            tool_response = @{
                status = 'completed'
                agentId = 'rev-clean'
                unexpected = 'shape'
            }
        } | ConvertTo-Json -Compress -Depth 6
        $unknownOut = $unknownAlert | & $hookExe -NoProfile -File $alertScript
        $unknownText = $unknownOut | Out-String
        Assert-TlTrue ($unknownText -match 'unrecognized') 'mailbox-hook' 'an unrecognized Agent response shape is reported as unrecognized'
        Assert-TlTrue ($unknownText -notmatch 'not a valid status, count, security, outcome summary') 'mailbox-hook' 'an unrecognized Agent response shape is not reported as an invalid summary'

        if (Test-Path -LiteralPath $idOnlyPath) { Remove-Item -LiteralPath $idOnlyPath -Force }
        $savedTypeOnly = Get-Content -LiteralPath $typeOnlyPath -Raw
        Remove-Item -LiteralPath $typeOnlyPath -Force
        try {
            $unknownMissingOut = $unknownAlert | & $hookExe -NoProfile -File $alertScript
            Assert-TlTrue (($unknownMissingOut | Out-String) -match 'receipt .* is missing') 'mailbox-hook' 'an unrecognized shape still reports a missing receipt'
        } finally {
            [System.IO.File]::WriteAllText($typeOnlyPath, $savedTypeOnly)
            if ($null -ne $savedIdReceipt) { [System.IO.File]::WriteAllText($idOnlyPath, $savedIdReceipt) }
        }

        $metaSummary = "status: findings`ncount: 1`nsecurity: none`noutcome: one low finding"
        $metaBlock = $findingBlock -replace 'sdk/src/lib.rs:12', 'sdk/src/lib.rs:77'
        $metaTranscript = Join-Path $hookTemp 'meta.jsonl'
        Set-Content -LiteralPath $metaTranscript -Encoding utf8 -Value @(
            (@{ type = 'user'; message = @{ role = 'user'; content = 'review' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $metaBlock } } | ConvertTo-Json -Compress)
            (@{ type = 'user'; isMeta = $true; message = @{ role = 'user'; content = 'injected reminder' } } | ConvertTo-Json -Compress)
            (@{ type = 'system'; message = @{ role = 'user'; content = 'system note' } } | ConvertTo-Json -Compress)
            (@{ type = 'assistant'; message = @{ role = 'assistant'; content = $metaSummary } } | ConvertTo-Json -Compress)
        )
        $metaInput = @{
            hook_event_name = 'SubagentStop'
            agent_type = 'task-reviewer'
            agent_id = 'rev-meta'
            agent_transcript_path = $metaTranscript
            last_assistant_message = $metaSummary
        } | ConvertTo-Json -Compress
        $beforeMeta = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue).Count
        $metaInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'an injected meta row does not drop earlier findings'
        $afterMeta = @(Get-ChildItem -LiteralPath $primaryMailbox -Filter '*-finding.md' -ErrorAction SilentlyContinue).Count
        Assert-TlEqual $afterMeta ($beforeMeta + 1) 'mailbox-hook' 'the meta-row review persists the finding written before the injected row'

        Remove-Item Env:FLEX_ODBC_QUEUE_PATH -ErrorAction SilentlyContinue
        $hookInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlTrue ($LASTEXITCODE -ne 0) 'mailbox-hook' 'missing queue path fails visibly'
        Remove-Item Env:FLEX_ODBC_QUEUE_TASK -ErrorAction SilentlyContinue
        $hookInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlEqual $LASTEXITCODE 0 'mailbox-hook' 'a review outside the queue skips quietly'
        $env:FLEX_ODBC_QUEUE_PATH = $primaryQueue
        $hookInput | & $hookExe -NoProfile -File $hookScript | Out-Null
        Assert-TlTrue ($LASTEXITCODE -ne 0) 'mailbox-hook' 'queue path without a task fails visibly'
        $env:FLEX_ODBC_QUEUE_TASK = 'task-x'

        $kept = Join-Path $primaryMailbox 'keep-me.md'
        Set-Content -LiteralPath $kept -Value 'keep' -Encoding utf8
        $folderExists = Test-Path -LiteralPath (Split-Path -Parent $primaryMailbox)
        Assert-TlTrue $folderExists 'mailbox-hook' 'an in-flight mailbox folder exists before a simulated unblock reclaim'
        Initialize-TaskMailbox 'task-x' $primaryQueue | Out-Null
        Assert-TlTrue (Test-Path -LiteralPath $kept) 'mailbox-hook' '-Unblock reclaim keeps existing mailbox messages'
    } finally {
        $script:QueuePath = $savedHookQueue
        if ($null -eq $savedTaskEnv) { Remove-Item Env:FLEX_ODBC_QUEUE_TASK -ErrorAction SilentlyContinue } else { $env:FLEX_ODBC_QUEUE_TASK = $savedTaskEnv }
        if ($null -eq $savedPathEnv) { Remove-Item Env:FLEX_ODBC_QUEUE_PATH -ErrorAction SilentlyContinue } else { $env:FLEX_ODBC_QUEUE_PATH = $savedPathEnv }
        Remove-Item -LiteralPath $hookTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS mailbox-hook'

    # --- mailbox-docs ------------------------------------------------------
    $mailboxDevDoc = Get-Content -LiteralPath (Join-Path $script:RepoRoot 'docs\developer\ai-assisted-development.md') -Raw
    $mailboxAgentDoc = Get-Content -LiteralPath (Join-Path $script:RepoRoot 'docs\developer\agent-briefs.md') -Raw
    Assert-TlTrue (-not (Test-Path -LiteralPath (Join-Path $script:RepoRoot 'docs\developer\wfl117-mailbox-agent-docs.md'))) 'mailbox-docs' 'the separate operator draft is removed'
    foreach ($docPair in @(@('ai-assisted-development.md', $mailboxDevDoc), @('agent-briefs.md', $mailboxAgentDoc))) {
        $docName = $docPair[0]
        $docText = $docPair[1]
        Assert-TlTrue ($docText -match '\.local[\\/]queue[\\/]tasks[\\/]<id>[\\/]msgs') 'mailbox-docs' ("$docName defines the mailbox folder .local/queue/tasks/<id>/msgs/")
        foreach ($field in @('from', 'to', 'type', 'refs')) {
            Assert-TlTrue ($docText -match ('\b' + $field + '\b')) 'mailbox-docs' ("$docName names the message field $field")
        }
        foreach ($kind in @('spec-defect', 'revision', 'finding', 'fix', 'decision')) {
            Assert-TlTrue ($docText -match $kind) 'mailbox-docs' ("$docName names message type $kind")
        }
        Assert-TlTrue ($docText -match '(?i)\bsize\b') 'mailbox-docs' ("$docName names the finding size field")
        foreach ($size in @('trivial', 'small', 'normal')) {
            Assert-TlTrue ($docText -match ('\b' + $size + '\b')) 'mailbox-docs' ("$docName names finding size $size")
        }
        Assert-TlTrue ($docText -match '(?i)reviewer\b[^\n]{0,80}\bnever (applies|apply|makes|make|edits|edit|fixes|fix)') 'mailbox-docs' ("$docName says the reviewer never applies fixes")
        Assert-TlTrue ($docText -match '(?i)architect (decides|chooses) who fixes') 'mailbox-docs' ("$docName says the architect decides who fixes each finding")
        Assert-TlTrue ($docText -match '(?i)fixed by architect in') 'mailbox-docs' ("$docName uses fixed by architect in <sha>")
        Assert-TlTrue ($docText -match '(?i)sent to coder') 'mailbox-docs' ("$docName uses sent to coder")
        Assert-TlTrue ($docText -match '(?i)\bLow\b') 'mailbox-docs' ("$docName restricts self-fix to Low")
        Assert-TlTrue ($docText -match '(?i)one[- ]or[- ]two[- ]line') 'mailbox-docs' ("$docName restricts self-fix to one or two lines")
        Assert-TlTrue ($docText -match '(?i)no behavior change|changes? no behavior') 'mailbox-docs' ("$docName restricts self-fix to no behavior change")
        Assert-TlTrue ($docText -match '(?i)frozen (fixture|path)') 'mailbox-docs' ("$docName excludes frozen fixture paths from self-fix")
        Assert-TlTrue ($docText -match '(?i)\bunsafe\b') 'mailbox-docs' ("$docName excludes unsafe code from self-fix")
        Assert-TlTrue ($docText -match '(?i)\bFFI\b') 'mailbox-docs' ("$docName excludes FFI code from self-fix")
        Assert-TlTrue ($docText -match '(?i)\bwire\b') 'mailbox-docs' ("$docName excludes wire code from self-fix")
        Assert-TlTrue ($docText -match '(?i)3[- ]round') 'mailbox-docs' ("$docName keeps the 3-round limit")
        Assert-TlTrue ($docText -match '(?i)immutable') 'mailbox-docs' ("$docName requires immutable message files")
        Assert-TlTrue ($docText -match '(?i)short summary|short return summary') 'mailbox-docs' ("$docName requires a short return summary")
        Assert-TlTrue ($docText -match 'persist-reviewer-mailbox') 'mailbox-docs' ("$docName names the reviewer persist helper")
    }
    Assert-TlTrue ($mailboxDevDoc -notmatch 'who relays the discussion') 'mailbox-docs' 'ai-assisted-development.md drops the relay wording'
    Assert-TlTrue ($mailboxAgentDoc -notmatch 'relay the answer') 'mailbox-docs' 'agent-briefs.md drops the relay wording'
    foreach ($agentFile in @('task-architect.md', 'task-coder.md', 'task-tester.md', 'task-reviewer.md', 'second-family-reviewer.md')) {
        $agentPath = Join-Path $script:RepoRoot (Join-Path '.claude\agents' $agentFile)
        Assert-TlTrue (Test-Path -LiteralPath $agentPath) 'mailbox-docs' ("$agentFile exists")
        $agentText = Get-Content -LiteralPath $agentPath -Raw
        Assert-TlTrue ($agentText -match '(?i)mailbox') 'mailbox-docs' ("$agentFile names the mailbox")
        if ($agentFile -eq 'task-architect.md') {
            Assert-TlTrue ($agentText -match '(?i)exact absolute mailbox path') 'mailbox-docs' 'task-architect.md uses the mailbox path from the brief'
            Assert-TlTrue ($agentText -match '(?i)status, count, security, and outcome') 'mailbox-docs' 'task-architect.md requires the reviewer summary fields'
            Assert-TlTrue ($agentText -notmatch '40-line reports') 'mailbox-docs' 'task-architect.md drops the old 40-line report wording'
        } else {
            Assert-TlTrue ($agentText -match '(?i)short summary|short return summary') 'mailbox-docs' ("$agentFile requires a short summary")
        }
        if ($agentFile -eq 'task-architect.md') {
            Assert-TlTrue ($agentText -notmatch 'one-line fallout') 'mailbox-docs' 'task-architect.md drops the one-line fallout fix'
            Assert-TlTrue ($agentText -notmatch 'relay the questions') 'mailbox-docs' 'task-architect.md drops the relay wording'
            Assert-TlTrue ($agentText -notmatch 'minimal, targeted repair') 'mailbox-docs' 'task-architect.md drops the broad minimal targeted repair rule'
            Assert-TlTrue ($agentText -match '(?i)reviewer-fix ownership|mailbox self-fix') 'mailbox-docs' 'task-architect.md uses the reviewer-fix ownership rule'
            Assert-TlTrue ($agentText -match 'review-persist-') 'mailbox-docs' 'task-architect.md checks the current reviewer receipt'
            Assert-TlTrue ($agentText -notmatch '\.\.') 'mailbox-docs' 'task-architect.md has no doubled period'
        }
        if ($agentFile -eq 'task-coder.md') {
            Assert-TlTrue ($agentText -match 'spec-defect') 'mailbox-docs' 'task-coder.md writes spec-defect mailbox messages'
        }
        if ($agentFile -eq 'task-tester.md') {
            Assert-TlTrue ($agentText -match 'revision') 'mailbox-docs' 'task-tester.md writes revision mailbox messages'
        }
        if ($agentFile -eq 'task-reviewer.md' -or $agentFile -eq 'second-family-reviewer.md') {
            Assert-TlTrue ($agentText -match '(?i)read-only|Read and test only|Read only') 'mailbox-docs' ("$agentFile stays read-only")
            Assert-TlTrue ($agentText -match '```mailbox|mailbox` finding|mailbox finding') 'mailbox-docs' ("$agentFile puts findings in an earlier mailbox message")
            Assert-TlTrue ($agentText -match 'count: 0') 'mailbox-docs' ("$agentFile requires count 0 on a clean review")
            Assert-TlTrue ($agentText -notmatch 'Report in 40 lines') 'mailbox-docs' ("$agentFile drops the old 40-line report")
            Assert-TlTrue ($agentText -match 'security: <severity>') 'mailbox-docs' ("$agentFile keeps the security: <severity> marker")
        }
    }
    Write-Host 'PASS mailbox-docs'

    # --- mailbox-docs-followups ---------------------------------------------
    # Both docs state the structured fields, strict severity, Windows id
    # handling, manual cleanup, and the tighter size definitions.
    foreach ($docPair in @(
            @('ai-assisted-development.md', (Get-Content -LiteralPath (Join-Path $script:RepoRoot 'docs\developer\ai-assisted-development.md') -Raw)),
            @('agent-briefs.md', (Get-Content -LiteralPath (Join-Path $script:RepoRoot 'docs\developer\agent-briefs.md') -Raw)))) {
        $docName = $docPair[0]
        $docText = $docPair[1]
        foreach ($field in @('attempt', 'round', 'in_reply_to')) {
            Assert-TlTrue ($docText -match ('\b' + $field + '\b')) 'mailbox-docs-followups' ("$docName names the message field $field")
        }
        Assert-TlTrue ($docText -match '(?i)\bseverity\b[^\n]{0,120}\blow\b[^\n]{0,40}\bmedium\b[^\n]{0,40}\bhigh\b[^\n]{0,40}\bcritical\b[^\n]{0,80}lowercase') 'mailbox-docs-followups' ("$docName requires lowercase severity low|medium|high|critical")
        Assert-TlTrue ($docText -match '(?i)\btrivial\b[^\n]{0,120}one[- ]or[- ]two[- ]line[^\n]{0,120}no (behavior|functional) change') 'mailbox-docs-followups' ("$docName defines trivial as one or two lines with no behavior change")
        Assert-TlTrue ($docText -match '(?i)\bsmall\b[^\n]{0,120}(one file|single file)[^\n]{0,120}(API|wire)') 'mailbox-docs-followups' ("$docName defines small as localized to one file or function with no API or wire change")
        Assert-TlTrue ($docText -match '(?i)\bnormal\b[^\n]{0,120}(multiple files|everything else)') 'mailbox-docs-followups' ("$docName defines normal as multiple files or everything else")
        Assert-TlTrue ($docText -match '(?i)trailing[- ]dot') 'mailbox-docs-followups' ("$docName states the trailing-dot Windows id handling")
        Assert-TlTrue ($docText -match '(?i)reserved[^\n]{0,120}\bCON\b[^\n]{0,120}\bPRN\b') 'mailbox-docs-followups' ("$docName names reserved Windows device ids")
        Assert-TlTrue ($docText -match 'CON\.txt') 'mailbox-docs-followups' ("$docName names reserved ids with an extension")
        Assert-TlTrue ($docText -match '(?i)all[- ]dots') 'mailbox-docs-followups' ("$docName states that all-dots ids are rejected")
        Assert-TlTrue ($docText -match '(?i)-Done[^\n]{0,40}-Remove[^\n]{0,120}mailbox') 'mailbox-docs-followups' ("$docName states that manual -Done and -Remove clean the mailbox")
    }
    Write-Host 'PASS mailbox-docs-followups'

    # --- grouped-task-brief-closes -----------------------------------------
    # A task with a closes array gets each tracking item's full text in the
    # architect context and the grouped-task instructions in the brief.
    $groupedTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-grouped-brief-' + [guid]::NewGuid().ToString('N'))
    $groupedItems = Join-Path $groupedTemp 'docs\tracking\items\2026-12'
    New-Item -ItemType Directory -Path $groupedItems -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $groupedItems 'ARC921-alpha-issue.md') -Encoding utf8 -Value @(
        '---'
        'id: ARC921-alpha-issue'
        'kind: def'
        'state: open'
        'title: Alpha'
        '---'
        ''
        '- Alpha sub-item body marker.'
    )
    Set-Content -LiteralPath (Join-Path $groupedItems 'ARC922-beta-issue.md') -Encoding utf8 -Value @(
        '---'
        'id: ARC922-beta-issue'
        'kind: def'
        'state: open'
        'title: Beta'
        '---'
        ''
        '- Beta sub-item body marker.'
    )
    Set-Content -LiteralPath (Join-Path $groupedItems 'ARC931-group-item.md') -Encoding utf8 -Value @(
        '---'
        'id: ARC931-group-item'
        'kind: issue'
        'state: open'
        'title: ARC931-group-item'
        '---'
        ''
        '- ARC931-group-item sub-item body marker.'
    )
    $savedGroupedRepoRoot = $script:RepoRoot
    try {
        $script:RepoRoot = $groupedTemp
        $groupedTask = [pscustomobject]@{
            id = 'grouped-brief'; title = 'grouped'; goal = 'close sub-items'; phase = 0
            status = 'pending'; stage = 'new'; attempts = 0; last_error = ''
            touches = @('scripts/'); depends_on = @(); branch = 'feat/grouped-brief'
            pr = $null; notes = ''
            closes = @('ARC921-alpha-issue', 'ARC922-beta-issue', 'ARC931-group-item', 'ARC923-missing-issue')
        }
        $groupedContext = Get-ArchitectContext $groupedTask (Join-Path $groupedTemp 'tasks.json')
        $groupedBrief = Build-ArchitectBrief $groupedTask (Join-Path $groupedTemp 'tasks.json') 1
        Assert-TlTrue ($groupedContext -match 'Alpha sub-item body marker') 'grouped-task-brief-closes' 'the context carries the first sub-item entry'
        Assert-TlTrue ($groupedContext -match 'Beta sub-item body marker') 'grouped-task-brief-closes' 'the context carries the second sub-item entry'
        Assert-TlTrue ($groupedContext -match 'ARC931-group-item sub-item body marker') 'grouped-task-brief-closes' 'the context carries a non-DEF item entry'
        Assert-TlTrue ($groupedContext -match 'ARC923-missing-issue') 'grouped-task-brief-closes' 'a missing sub-item id is still listed'
        Assert-TlTrue ($groupedContext -match 'not found in docs/tracking/items') 'grouped-task-brief-closes' 'a missing sub-item is flagged'
        Assert-TlTrue ($groupedBrief -match 'Grouped task:') 'grouped-task-brief-closes' 'the brief names the grouped-task rule'
        Assert-TlTrue ($groupedBrief -match '-ExcludeSubItem') 'grouped-task-brief-closes' 'the brief names the exclusion command'
        Assert-TlTrue ($groupedBrief -match 'task-tester must add a spec/test case per sub-item') 'grouped-task-brief-closes' 'the brief requires a test per sub-item'
        $plainTask = [pscustomobject]@{
            id = 'plain-brief'; title = 'plain'; goal = 'no sub-items'; phase = 0
            status = 'pending'; stage = 'new'; attempts = 0; last_error = ''
            touches = @('scripts/'); depends_on = @(); branch = 'feat/plain-brief'
            pr = $null; notes = ''
        }
        $plainContext = Get-ArchitectContext $plainTask (Join-Path $groupedTemp 'tasks.json')
        Assert-TlTrue ($plainContext -match 'Sub-items to close[^\n]*\n\(none\)') 'grouped-task-brief-closes' 'a task without closes shows (none)'
    } finally {
        $script:RepoRoot = $savedGroupedRepoRoot
        Remove-Item -LiteralPath $groupedTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS grouped-task-brief-closes'

    # --- delivery-guard-freeze-prefix --------------------------------------
    # check-fixture-freeze.ps1 already prefixes its output with
    # 'fixture freeze: '; Test-DeliveryGuard must not double it.
    $prefixTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-guard-prefix-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $prefixTemp -Force | Out-Null
    $savedPrefixRepoRoot = $script:RepoRoot
    $savedPrefixQueuePath = $script:QueuePath
    try {
        $prefixRepo = Join-Path $prefixTemp 'repo'
        New-Item -ItemType Directory -Path $prefixRepo -Force | Out-Null
        & git -C $prefixRepo init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $prefixRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $prefixRepo add -- base.txt
        & git -C $prefixRepo commit -q -m 'base'
        Set-Content -LiteralPath (Join-Path $prefixRepo 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $prefixRepo add -- fixture.txt
        & git -C $prefixRepo commit -q -m 'fixture commit'
        $prefixFixture = ((& git -C $prefixRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $prefixRepo checkout -q -b feat/prefix
        $prefixExpected = Join-Path $prefixRepo 'test-data\expected'
        New-Item -ItemType Directory -Path $prefixExpected -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $prefixExpected 'function-baselines.json') -Value '{}' -Encoding utf8
        & git -C $prefixRepo add -- test-data/expected/function-baselines.json
        & git -C $prefixRepo commit -q -m 'baseline change'
        $prefixQueue = Join-Path $prefixTemp 'tasks.json'
        $prefixTask = [pscustomobject]@{
            id = 'freeze-prefix'; title = 'freeze-prefix'; status = 'claimed'; stage = 'reviewed'
            attempts = 1; queue = 1; branch = 'feat/prefix'; claimed_at = '2026-12-12T00:00:00Z'
            claimed_by_pid = 1234; last_error = $null; notes = ''
            progress = @([pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $prefixFixture })
        }
        $prefixQueueObject = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($prefixTask) }
        Set-Content -LiteralPath $prefixQueue -Value ($prefixQueueObject | ConvertTo-Json -Depth 12) -Encoding utf8
        $script:RepoRoot = $prefixRepo
        $script:QueuePath = $prefixQueue
        $guard = Test-DeliveryGuard 'freeze-prefix'
        $blocked = Find-Task (Read-Queue) 'freeze-prefix'
        Assert-TlTrue ((-not $guard.Ok) -and ([string]$guard.Message).StartsWith('fixture freeze: ')) 'delivery-guard-freeze-prefix' ("expected a fixture-freeze block; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-TlTrue (-not ([string]$guard.Message).StartsWith('fixture freeze: fixture freeze:')) 'delivery-guard-freeze-prefix' ("the message must carry one prefix; got $($guard.Message)")
        Assert-TlTrue (-not ([string]$blocked.last_error).StartsWith('fixture freeze: fixture freeze:')) 'delivery-guard-freeze-prefix' ("last_error must carry one prefix; got $($blocked.last_error)")
        Assert-TlEqual ([string]$blocked.progress[-1].event) 'fixture-freeze-blocked' 'delivery-guard-freeze-prefix' 'the progress event is fixture-freeze-blocked'

        # A guard reason that lacks the prefix still gets one.
        $noFixtureTask = [pscustomobject]@{
            id = 'freeze-no-commit'; title = 'freeze-no-commit'; status = 'claimed'; stage = 'reviewed'
            attempts = 1; queue = 1; branch = 'feat/prefix'; claimed_at = '2026-12-12T00:00:00Z'
            claimed_by_pid = 1234; last_error = $null; notes = ''; progress = @()
        }
        $noFixtureQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($noFixtureTask) }
        Set-Content -LiteralPath $prefixQueue -Value ($noFixtureQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $guard = Test-DeliveryGuard 'freeze-no-commit'
        Assert-TlTrue ((-not $guard.Ok) -and ([string]$guard.Message) -eq 'fixture freeze: no recorded fixture commit (fixture-committed event has no commit)') 'delivery-guard-freeze-prefix' ("expected one prefix on a bare reason; got $($guard.Message)")

        # A task whose declared touches overlap no frozen path (for example an
        # ADR task touching only docs/adr/) has no fixture commit to freeze and
        # must pass the delivery guard.
        $adrTask = [pscustomobject]@{
            id = 'freeze-adr'; title = 'freeze-adr'; status = 'claimed'; stage = 'reviewed'
            attempts = 1; queue = 1; branch = 'feat/prefix'; claimed_at = '2026-12-12T00:00:00Z'
            claimed_by_pid = 1234; last_error = $null; notes = ''; progress = @()
            touches = @('docs/adr/')
        }
        $adrQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($adrTask) }
        Set-Content -LiteralPath $prefixQueue -Value ($adrQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $guard = Test-DeliveryGuard 'freeze-adr'
        Assert-TlTrue $guard.Ok 'delivery-guard-no-frozen-touch' ("expected the guard to pass; got Ok=$($guard.Ok) Message=$($guard.Message)")

        # A touch that overlaps a frozen path still requires a fixture commit.
        $specTask = [pscustomobject]@{
            id = 'freeze-spec'; title = 'freeze-spec'; status = 'claimed'; stage = 'reviewed'
            attempts = 1; queue = 1; branch = 'feat/prefix'; claimed_at = '2026-12-12T00:00:00Z'
            claimed_by_pid = 1234; last_error = $null; notes = ''; progress = @()
            touches = @('docs/test-specs/phase-3/')
        }
        $specQueue = [pscustomobject]@{ version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($specTask) }
        Set-Content -LiteralPath $prefixQueue -Value ($specQueue | ConvertTo-Json -Depth 12) -Encoding utf8
        $guard = Test-DeliveryGuard 'freeze-spec'
        Assert-TlTrue ((-not $guard.Ok) -and ([string]$guard.Message) -eq 'fixture freeze: no recorded fixture commit (fixture-committed event has no commit)') 'delivery-guard-frozen-touch' ("expected a fixture-freeze block; got Ok=$($guard.Ok) Message=$($guard.Message)")
    } finally {
        $script:RepoRoot = $savedPrefixRepoRoot
        $script:QueuePath = $savedPrefixQueuePath
        Remove-Item -LiteralPath $prefixTemp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS delivery-guard-freeze-prefix'

    # --- codeowners-merge-guard-parse --------------------------------------
    # .github/CODEOWNERS parses to patterns (comments and blank lines ignored;
    # first token only). Directory prefixes, globs, exact files, **, and nested
    # bare filenames match; unrelated paths do not.
    Assert-TlTrue ($null -ne (Get-Command Get-CodeOwnersPatterns -CommandType Function -ErrorAction SilentlyContinue)) 'codeowners-merge-guard-parse' 'delivery.ps1 must define Get-CodeOwnersPatterns'
    Assert-TlTrue ($null -ne (Get-Command Test-CodeOwnersPathMatch -CommandType Function -ErrorAction SilentlyContinue)) 'codeowners-merge-guard-parse' 'delivery.ps1 must define Test-CodeOwnersPathMatch'
    $parsedPatterns = @(Get-CodeOwnersPatterns -Lines @(
            '# a comment',
            '',
            '   ',
            '  .claude/ @xsgao-github  ',
            'scripts/queue-*.ps1 @xsgao-github',
            'CLAUDE.md @xsgao-github',
            '# .github/workflows/ @xsgao-github'
        ))
    Assert-TlEqual ($parsedPatterns -join ',') '.claude/,scripts/queue-*.ps1,CLAUDE.md' 'codeowners-merge-guard-parse' 'comments and blank lines are ignored and only the pattern token is kept'
    Assert-TlEqual (@(Get-CodeOwnersPatterns -Lines @()).Count) 0 'codeowners-merge-guard-parse' 'an empty line list parses to no patterns'
    Assert-TlEqual (@(Get-CodeOwnersPatterns -Lines @('# only a comment', '   ')).Count) 0 'codeowners-merge-guard-parse' 'a comment-only list parses to no patterns'

    $ownerPatterns = @(Get-CodeOwnersPatterns -Lines @(
            '.github/CODEOWNERS @xsgao-github',
            '.claude/ @xsgao-github',
            'CLAUDE.md @xsgao-github',
            '.github/workflows/ @xsgao-github',
            'scripts/queue-*.ps1 @xsgao-github',
            'proto/ @xsgao-github',
            'sdk/src/odbc/ffi/ @xsgao-github',
            'deny.toml @xsgao-github',
            'Cargo.toml @xsgao-github'
        ))
    foreach ($candidate in @(
            '.github/CODEOWNERS',
            '.claude/agents/task-coder.md',
            '.claude/settings.local.json',
            'CLAUDE.md',
            '.github/workflows/ci.yml',
            'scripts/queue-runner.ps1',
            'scripts/queue-control.ps1',
            'proto/driver.proto',
            'proto/sub/x.proto',
            'sdk/src/odbc/ffi/statement.rs',
            'deny.toml',
            'Cargo.toml',
            'sdk/Cargo.toml',
            'scripts\queue-runner.ps1'
        )) {
        Assert-TlTrue (Test-CodeOwnersPathMatch -Path $candidate -Patterns $ownerPatterns) 'codeowners-merge-guard-parse' "expected '$candidate' to match a CODEOWNERS pattern"
    }
    foreach ($candidate in @(
            'docs/developer/ai-assisted-development.md',
            'README.md',
            'scripts/other.ps1',
            'scripts/queue-runner/delivery.ps1',
            'scripts/queue-runner/delivery.txt',
            'proto.txt',
            'not-proto/driver.proto'
        )) {
        Assert-TlTrue (-not (Test-CodeOwnersPathMatch -Path $candidate -Patterns $ownerPatterns)) 'codeowners-merge-guard-parse' "expected '$candidate' not to match a CODEOWNERS pattern"
    }
    Assert-TlTrue (Test-CodeOwnersPathMatch -Path '.claude/agents/task-coder.md' -Patterns @('.claude/**')) 'codeowners-merge-guard-parse' 'a ** glob matches across directories'
    Write-Host 'PASS codeowners-merge-guard-parse'

    # --- codeowners-merge-guard-decision -----------------------------------
    # A CODEOWNERS path refuses auto-merge; a non-matching diff is allowed; an
    # unreadable pattern list or unknown changed-file list fails closed; the
    # refusal becomes an operator block that triage does not retry.
    Assert-TlTrue ($null -ne (Get-Command Get-CodeOwnersMergeDecision -CommandType Function -ErrorAction SilentlyContinue)) 'codeowners-merge-guard-decision' 'delivery.ps1 must define Get-CodeOwnersMergeDecision'
    $guardPatterns = @(Get-CodeOwnersPatterns -Lines @(
            '.claude/ @xsgao-github',
            'scripts/queue-*.ps1 @xsgao-github',
            'scripts/queue-runner/ @xsgao-github',
            'CLAUDE.md @xsgao-github',
            'Cargo.toml @xsgao-github',
            'deny.toml @xsgao-github',
            '.github/CODEOWNERS @xsgao-github'
        ))
    $refused = Get-CodeOwnersMergeDecision -ChangedPaths @('docs/developer/queue-lanes.md', 'scripts/queue-runner/delivery.ps1') -Patterns $guardPatterns
    Assert-TlTrue (-not [bool]$refused.AllowAutoMerge) 'codeowners-merge-guard-decision' 'a PR touching a CODEOWNERS path must not auto-merge'
    Assert-TlEqual (@($refused.MatchedPaths) -join ',') 'scripts/queue-runner/delivery.ps1' 'codeowners-merge-guard-decision' 'the matched path is reported'
    Assert-TlEqual ([string]$refused.Reason) 'CODEOWNERS path touched: scripts/queue-runner/delivery.ps1' 'codeowners-merge-guard-decision' 'the refusal reason names the matched path'

    $allowed = Get-CodeOwnersMergeDecision -ChangedPaths @('docs/developer/queue-lanes.md', 'docs/developer/ai-assisted-development.md') -Patterns $guardPatterns
    Assert-TlTrue ([bool]$allowed.AllowAutoMerge) 'codeowners-merge-guard-decision' 'a PR touching no CODEOWNERS path is allowed to auto-merge'
    Assert-TlEqual (@($allowed.MatchedPaths).Count) 0 'codeowners-merge-guard-decision' 'no matched paths when allowed'
    Assert-TlEqual ([string]$allowed.Reason) '' 'codeowners-merge-guard-decision' 'the allowed decision has an empty reason'

    $noPatterns = Get-CodeOwnersMergeDecision -ChangedPaths @('docs/developer/queue-lanes.md') -Patterns @()
    Assert-TlTrue (-not [bool]$noPatterns.AllowAutoMerge) 'codeowners-merge-guard-decision' 'an empty pattern list refuses auto-merge'
    Assert-TlEqual ([string]$noPatterns.Reason) 'CODEOWNERS could not be read or has no patterns; refusing to auto-merge' 'codeowners-merge-guard-decision' 'the empty-pattern refusal names CODEOWNERS'
    $noPaths = Get-CodeOwnersMergeDecision -ChangedPaths @() -Patterns $guardPatterns
    Assert-TlTrue (-not [bool]$noPaths.AllowAutoMerge) 'codeowners-merge-guard-decision' 'an empty changed-file list refuses auto-merge'
    Assert-TlEqual ([string]$noPaths.Reason) 'the changed-file list is empty or could not be read; refusing to auto-merge' 'codeowners-merge-guard-decision' 'the empty-path refusal names the changed-file list'

    $operatorBlock = [pscustomobject]@{ status = 'blocked'; last_error = ('operator block: ' + [string]$refused.Reason); progress = @() }
    Assert-TlTrue (-not (Test-TaskNeedsTriage $operatorBlock)) 'codeowners-merge-guard-decision' 'a CODEOWNERS merge refusal is an operator block that triage does not retry'
    Write-Host 'PASS codeowners-merge-guard-decision'

    # --- w26-codeowners-runner-paths ---------------------------------------
    # WFL026-codeowners-queue-runner-glob: the live CODEOWNERS covers scripts/queue-runner/ and every runner
    # script, while the existing queue-*.ps1 glob still covers the entry point.
    $repoCodeOwnersPath = Join-Path $script:RepoRoot '.github\CODEOWNERS'
    Assert-TlTrue (Test-Path -LiteralPath $repoCodeOwnersPath -PathType Leaf) 'w26-codeowners-runner-paths' ('.github/CODEOWNERS is missing at ' + $repoCodeOwnersPath)
    $repoPatterns = @(Get-CodeOwnersPatterns -Lines @(Get-Content -LiteralPath $repoCodeOwnersPath))
    Assert-TlTrue ($repoPatterns -contains 'scripts/queue-runner/') 'w26-codeowners-runner-paths' 'CODEOWNERS must list scripts/queue-runner/'
    Assert-TlTrue (Test-CodeOwnersPathMatch -Path 'scripts/queue-runner/delivery.ps1' -Patterns $repoPatterns) 'w26-codeowners-runner-paths' 'the new CODEOWNERS entry must match scripts/queue-runner/delivery.ps1'
    $runnerDir = Join-Path $script:RepoRoot 'scripts\queue-runner'
    $runnerFiles = @(Get-ChildItem -LiteralPath $runnerDir -Filter '*.ps1' -File | Sort-Object Name)
    Assert-TlTrue ($runnerFiles.Count -ge 1) 'w26-codeowners-runner-paths' 'scripts/queue-runner/ must contain runner scripts'
    foreach ($runnerFile in $runnerFiles) {
        $runnerPath = 'scripts/queue-runner/' + $runnerFile.Name
        Assert-TlTrue (Test-CodeOwnersPathMatch -Path $runnerPath -Patterns $repoPatterns) 'w26-codeowners-runner-paths' ("expected '$runnerPath' to match CODEOWNERS")
    }
    Assert-TlTrue (Test-CodeOwnersPathMatch -Path 'scripts/queue-runner.ps1' -Patterns $repoPatterns) 'w26-codeowners-runner-paths' 'the existing scripts/queue-*.ps1 glob still matches scripts/queue-runner.ps1'
    Assert-TlTrue (-not (Test-CodeOwnersPathMatch -Path 'docs/developer/queue-lanes.md' -Patterns $repoPatterns)) 'w26-codeowners-runner-paths' 'a docs path is not CODEOWNERS-protected'
    Write-Host 'PASS w26-codeowners-runner-paths'

    # --- codeowners-branch-protection-operator-applied ---------------------
    # The external branch-protection requirement is recorded as operator-applied
    # in the guide and the tracking items; WFL026-codeowners-queue-runner-glob is closed by this task.
    $guidePath = Join-Path $script:RepoRoot 'docs\developer\ai-assisted-development.md'
    $guideText = if (Test-Path -LiteralPath $guidePath -PathType Leaf) { [string](Get-Content -LiteralPath $guidePath -Raw) } else { '' }
    $safetyMatch = [regex]::Match($guideText, '(?s)## 8\. Safety rails.*?(?=## 9\.)')
    Assert-TlTrue $safetyMatch.Success 'codeowners-branch-protection-operator-applied' 'docs/developer/ai-assisted-development.md must have a §8 Safety rails section'
    $safety = $safetyMatch.Value
    Assert-TlTrue ($safety.Contains('scripts/queue-runner/')) 'codeowners-branch-protection-operator-applied' '§8 CODEOWNERS surfaces must list scripts/queue-runner/'
    Assert-TlTrue ($safety.Contains('Require review from Code Owners')) 'codeowners-branch-protection-operator-applied' '§8 must name the Require review from Code Owners branch-protection rule'
    Assert-TlTrue ($safety -match 'operator-applied') 'codeowners-branch-protection-operator-applied' '§8 must record the branch-protection requirement as operator-applied'

    $w26Path = Join-Path $script:RepoRoot 'docs\tracking\items\2026-12\WFL026-codeowners-queue-runner-glob.md'
    $w26Text = if (Test-Path -LiteralPath $w26Path -PathType Leaf) { [string](Get-Content -LiteralPath $w26Path -Raw) } else { '' }
    Assert-TlTrue ($w26Text -match '(?m)^state:\s*resolved\s*$') 'codeowners-branch-protection-operator-applied' 'WFL026-codeowners-queue-runner-glob tracking item must be closed (state: resolved)'
    Assert-TlTrue ($w26Text -match '(?m)^status_text:\s*resolved\b') 'codeowners-branch-protection-operator-applied' 'WFL026-codeowners-queue-runner-glob status_text must start with resolved'
    Assert-TlTrue ($w26Text -match 'scripts/queue-runner/') 'codeowners-branch-protection-operator-applied' 'WFL026-codeowners-queue-runner-glob must record the scripts/queue-runner/ CODEOWNERS entry'

    $g723Path = Join-Path $script:RepoRoot 'docs\tracking\items\2026-12\WFL057-no-server-side-rulebook-protection.md'
    $g723Text = if (Test-Path -LiteralPath $g723Path -PathType Leaf) { [string](Get-Content -LiteralPath $g723Path -Raw) } else { '' }
    Assert-TlTrue ($g723Text -match '(?m)^state:\s*resolved\s*$') 'codeowners-branch-protection-operator-applied' 'WFL057-no-server-side-rulebook-protection tracking item must be closed (state: resolved)'
    $g723Status = [regex]::Match($g723Text, '(?m)^status_text:\s*(.*?)\s*$')
    Assert-TlTrue $g723Status.Success 'codeowners-branch-protection-operator-applied' 'WFL057-no-server-side-rulebook-protection must carry a status_text'
    $g723StatusText = $g723Status.Groups[1].Value
    Assert-TlTrue ($g723StatusText -match '^resolved\b') 'codeowners-branch-protection-operator-applied' ("WFL057-no-server-side-rulebook-protection status_text must start with resolved; got '$g723StatusText'")
    Assert-TlTrue ($g723StatusText -match 'operator-applied') 'codeowners-branch-protection-operator-applied' ("WFL057-no-server-side-rulebook-protection status_text must record operator-applied; got '$g723StatusText'")
    Assert-TlTrue ($g723StatusText -match '(?i)require review from code owners|branch protection') 'codeowners-branch-protection-operator-applied' ("WFL057-no-server-side-rulebook-protection status_text must name the branch-protection requirement; got '$g723StatusText'")
    Write-Host 'PASS codeowners-branch-protection-operator-applied'

    # --- save-queue-retry --------------------------------------------------
    # A reader that holds tasks.json open without delete sharing (Read-Queue's
    # Get-Content, the backlog dashboard's Python read_text) makes File.Move
    # fail with access denied. Save-Queue retries briefly so a transient reader
    # does not kill the runner.
    $savedRetryQueuePath = $script:QueuePath
    $retryDir = Join-Path $env:TEMP ('flex-odbc-save-queue-retry-' + [guid]::NewGuid().ToString('N'))
    $holder = $null
    try {
        New-Item -ItemType Directory -Path $retryDir -Force | Out-Null
        $script:QueuePath = Join-Path $retryDir 'tasks.json'
        $queue = [pscustomobject]@{
            updated_at = ''
            tasks      = @([pscustomobject]@{ id = 'r1'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1 })
        }
        Save-Queue $queue
        $holderScript = Join-Path $retryDir 'hold.ps1'
        Set-Content -LiteralPath $holderScript -Encoding utf8 -Value @'
param([string]$Path, [string]$Marker)
$fs = [System.IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
try {
    Set-Content -LiteralPath $Marker -Value 'ready'
    Start-Sleep -Milliseconds 500
} finally {
    $fs.Dispose()
}
'@
        $marker = Join-Path $retryDir 'ready.txt'
        $pwshPath = Join-Path $PSHOME 'pwsh.exe'
        $holder = Start-Process -FilePath $pwshPath -ArgumentList @('-NoProfile', '-NonInteractive', '-File', ('"{0}"' -f $holderScript), ('"{0}"' -f $script:QueuePath), ('"{0}"' -f $marker)) -PassThru -WindowStyle Hidden
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        while (-not (Test-Path -LiteralPath $marker)) {
            if ([DateTime]::UtcNow -gt $deadline) { throw 'FAIL save-queue-retry: the holder process did not open tasks.json' }
            Start-Sleep -Milliseconds 20
        }
        $queue.tasks[0].status = 'claimed'
        Save-Queue $queue
        Assert-TlEqual ([string](Find-Task (Read-Queue) 'r1').status) 'claimed' 'save-queue-retry' 'the write lands while a reader holds tasks.json open'
    } finally {
        if ($holder -and -not $holder.HasExited) {
            try { [void]$holder.WaitForExit(5000) } catch { }
            if (-not $holder.HasExited) { try { $holder.Kill() } catch { } }
        }
        $script:QueuePath = $savedRetryQueuePath
        Remove-Item -LiteralPath $retryDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS save-queue-retry'

    # --- release-branch-other-worktree -------------------------------------
    # A rebalanced task can leave its branch checked out in the source lane
    # worktree; git refuses to check out a branch in two worktrees. The helper
    # detaches the other worktree, skips the primary checkout and the current
    # worktree, prunes a prunable holder, and Invoke-Delivery releases the
    # branch before checking it out.
    $releaseTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-release-' + [guid]::NewGuid().ToString('N'))
    $savedReleaseRoot = $script:RepoRoot
    $savedReleaseQueue = $script:QueuePath
    try {
        $releaseRepo = Join-Path $releaseTemp 'repo'
        New-Item -ItemType Directory -Path $releaseRepo -Force | Out-Null
        & git -C $releaseRepo init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $releaseRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $releaseRepo add -- base.txt
        & git -C $releaseRepo commit -q -m 'base'
        $releaseBase = ((& git -C $releaseRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $releaseRepo 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $releaseRepo add -- fixture.txt
        & git -C $releaseRepo commit -q -m 'fixture commit'
        & git -C $releaseRepo checkout -q -b feat/ff
        Set-Content -LiteralPath (Join-Path $releaseRepo 'impl.txt') -Value 'impl' -Encoding utf8
        & git -C $releaseRepo add -- impl.txt
        & git -C $releaseRepo commit -q -m 'implementation'
        & git -C $releaseRepo checkout -q main

        # A linked worktree holds the task branch.
        $releaseHolder = Join-Path $releaseTemp 'holder'
        & git -C $releaseRepo worktree add -q $releaseHolder feat/ff
        $released = @(Release-BranchFromOtherWorktrees 'feat/ff' -RepoRoot $releaseRepo)
        Assert-TlEqual $released.Count 1 'release-branch-other-worktree' 'the linked holder is released'
        Assert-TlEqual ([System.IO.Path]::GetFullPath($released[0])) ([System.IO.Path]::GetFullPath($releaseHolder)) 'release-branch-other-worktree' 'the released path is the holder'
        $holderHead = ([string](& git -C $releaseHolder rev-parse --abbrev-ref HEAD 2>$null)).Trim()
        Assert-TlEqual $holderHead 'HEAD' 'release-branch-other-worktree' 'the holder is detached'

        # The current worktree is never detached.
        & git -C $releaseRepo checkout -q feat/ff
        $released = @(Release-BranchFromOtherWorktrees 'feat/ff' -RepoRoot $releaseRepo)
        Assert-TlEqual $released.Count 0 'release-branch-other-worktree' 'the current worktree is not released'
        $currentHead = ([string](& git -C $releaseRepo rev-parse --abbrev-ref HEAD 2>$null)).Trim()
        Assert-TlEqual $currentHead 'feat/ff' 'release-branch-other-worktree' 'the current worktree stays on the branch'

        # The primary checkout is never detached: call from a linked worktree
        # while the primary holds the branch.
        $releaseCaller = Join-Path $releaseTemp 'caller'
        & git -C $releaseRepo worktree add -q --detach $releaseCaller $releaseBase
        $released = @(Release-BranchFromOtherWorktrees 'feat/ff' -RepoRoot $releaseCaller)
        Assert-TlEqual $released.Count 0 'release-branch-other-worktree' 'the primary checkout is not released'
        $primaryHead = ([string](& git -C $releaseRepo rev-parse --abbrev-ref HEAD 2>$null)).Trim()
        Assert-TlEqual $primaryHead 'feat/ff' 'release-branch-other-worktree' 'the primary checkout stays on the branch'

        # A prunable holder is pruned so the branch is released.
        & git -C $releaseRepo checkout -q main
        $pruneHolder = Join-Path $releaseTemp 'prune-holder'
        & git -C $releaseRepo worktree add -q $pruneHolder feat/ff
        Remove-Item -LiteralPath $pruneHolder -Recurse -Force
        $released = @(Release-BranchFromOtherWorktrees 'feat/ff' -RepoRoot $releaseRepo)
        Assert-TlEqual $released.Count 1 'release-branch-other-worktree' 'the prunable holder is released'
        & git -C $releaseRepo checkout -q feat/ff
        Assert-TlEqual $LASTEXITCODE 0 'release-branch-other-worktree' 'the branch can be checked out after pruning'

        # A non-repository path is a no-op.
        $notRepo = Join-Path $releaseTemp 'not-a-repo'
        New-Item -ItemType Directory -Path $notRepo -Force | Out-Null
        $released = @(Release-BranchFromOtherWorktrees 'feat/ff' -RepoRoot $notRepo)
        Assert-TlEqual $released.Count 0 'release-branch-other-worktree' 'a non-repository path releases nothing'
        Write-Host 'PASS release-branch-other-worktree'
    } finally {
        $script:RepoRoot = $savedReleaseRoot
        $script:QueuePath = $savedReleaseQueue
        Remove-Item -LiteralPath $releaseTemp -Recurse -Force -ErrorAction SilentlyContinue
    }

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

    function Get-GsDecision([bool]$Signal, [bool]$InFlight, [int]$Interrupts) {
        Get-GracefulStopDecision -StopSignal $Signal -TaskInFlight $InFlight -InterruptCount $Interrupts
    }

    # --- continue-when-idle -------------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false 0) 'continue' 'continue-when-idle' 'no signal and no task keeps claiming'
    Write-Host 'PASS continue-when-idle'

    # --- continue-with-task -------------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $true 0) 'continue' 'continue-with-task' 'a task in flight does not stop the loop'
    Write-Host 'PASS continue-with-task'

    # --- signal-no-task-exits -----------------------------------------------
    Assert-GsEqual (Get-GsDecision $true $false 0) 'exit' 'signal-no-task-exits' 'a stop file with nothing in flight exits at the loop check'
    Write-Host 'PASS signal-no-task-exits'

    # --- signal-in-flight-drains --------------------------------------------
    Assert-GsEqual (Get-GsDecision $true $true 0) 'drain' 'signal-in-flight-drains' 'a stop file with a task in flight drains'
    Write-Host 'PASS signal-in-flight-drains'

    # --- first-interrupt-drains ---------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $true 1) 'drain' 'first-interrupt-drains' 'the first Ctrl+C drains an in-flight task'
    Write-Host 'PASS first-interrupt-drains'

    # --- first-interrupt-idle-exits -----------------------------------------
    Assert-GsEqual (Get-GsDecision $false $false 1) 'exit' 'first-interrupt-idle-exits' 'the first Ctrl+C exits an idle lane'
    Write-Host 'PASS first-interrupt-idle-exits'

    # --- second-interrupt-aborts --------------------------------------------
    Assert-GsEqual (Get-GsDecision $false $true 2) 'abort' 'second-interrupt-aborts' 'the second Ctrl+C aborts an in-flight task'
    Assert-GsEqual (Get-GsDecision $false $false 2) 'abort' 'second-interrupt-aborts' 'the second Ctrl+C aborts an idle lane'
    Write-Host 'PASS second-interrupt-aborts'

    # --- lane-stop-path -----------------------------------------------------
    $queuePath = Join-Path ([System.IO.Path]::GetTempPath()) 'tasks.json'
    $queueDir = Split-Path -Parent $queuePath
    Assert-GsEqual (Get-LaneStopPath $queuePath 1) (Join-Path $queueDir 'lane1.stop') 'lane-stop-path' 'lane 1 sentinel beside the queue'
    Assert-GsEqual (Get-LaneStopPath $queuePath 2) (Join-Path $queueDir 'lane2.stop') 'lane-stop-path' 'lane 2 sentinel beside the queue'
    Assert-GsEqual (Get-LaneStopPath $queuePath 1) (Get-LaneStopPath $queuePath 1) 'lane-stop-path' 'the path is stable'
    Write-Host 'PASS lane-stop-path'
}

function Invoke-ProcessReapSelfTests {
    function Assert-PrTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Test-PrAlive([int]$ProcessId) {
        try { $null = Get-Process -Id $ProcessId -ErrorAction Stop; return $true } catch { return $false }
    }

    $pwshPath = (Get-Process -Id $PID).Path
    $root = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-reap-' + [guid]::NewGuid().ToString('N'))
    $lane = Join-Path $root 'lane1'
    $outside = Join-Path $root 'outside'
    New-Item -ItemType Directory -Force -Path (Join-Path $lane 'target'), $outside | Out-Null
    $job = [IntPtr]::Zero
    $parent = $null
    $inside = $null
    $outsideProc = $null
    try {
        # --- job-object-grandchild ------------------------------------------
        # The parent joins the job before it spawns the grandchild, so the
        # grandchild inherits job membership; the parent then exits. Closing
        # the last job handle must kill the surviving grandchild.
        $goFile = Join-Path $root 'go'
        $gcPidFile = Join-Path $root 'grandchild.pid'
        $escapedPwsh = $pwshPath -replace "'", "''"
        $parentScript = @"
while (-not (Test-Path -LiteralPath '$goFile')) { Start-Sleep -Milliseconds 50 }
`$psi = [System.Diagnostics.ProcessStartInfo]::new()
`$psi.FileName = '$escapedPwsh'
`$psi.ArgumentList.Add('-NoProfile')
`$psi.ArgumentList.Add('-Command')
`$psi.ArgumentList.Add('Start-Sleep -Seconds 60')
`$psi.UseShellExecute = `$false
`$gc = [System.Diagnostics.Process]::Start(`$psi)
Set-Content -LiteralPath '$gcPidFile' -Value `$gc.Id
"@
        $encoded = [Convert]::ToBase64String([System.Text.Encoding]::Unicode.GetBytes($parentScript))
        $job = New-FlexJobObject
        $parent = Start-Process -FilePath $pwshPath `
            -ArgumentList @('-NoProfile', '-EncodedCommand', $encoded) -PassThru -WindowStyle Hidden
        Assert-PrTrue (Add-ProcessToFlexJobObject $job $parent) 'job-object-grandchild' 'the parent joins the job object'
        Set-Content -LiteralPath $goFile -Value 'go'
        Assert-PrTrue ($parent.WaitForExit(10000)) 'job-object-grandchild' 'the parent exits after spawning the grandchild'

        $deadline = [DateTime]::UtcNow.AddSeconds(10)
        while (-not (Test-Path -LiteralPath $gcPidFile) -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 100
        }
        Assert-PrTrue (Test-Path -LiteralPath $gcPidFile) 'job-object-grandchild' 'the grandchild writes its PID'
        $grandchild = [int]((Get-Content -LiteralPath $gcPidFile -Raw).Trim())
        Assert-PrTrue (Test-PrAlive $grandchild) 'job-object-grandchild' 'the grandchild survives its parent'

        [void][FlexOdbcJobObject]::CloseHandle($job)
        $job = [IntPtr]::Zero
        $deadline = [DateTime]::UtcNow.AddSeconds(10)
        while ((Test-PrAlive $grandchild) -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 100
        }
        Assert-PrTrue (-not (Test-PrAlive $grandchild)) 'job-object-grandchild' 'closing the job handle kills the grandchild'
        Write-Host 'PASS job-object-grandchild'

        # --- sweep-lane-scoped ----------------------------------------------
        # An identically named image under this lane's target is stopped; the
        # one outside the lane is left alone.
        $ping = Join-Path $env:SystemRoot 'System32\ping.exe'
        $laneExe = Join-Path $lane 'target\flex_odbc-selftest.exe'
        $outsideExe = Join-Path $outside 'flex_odbc-selftest.exe'
        Copy-Item -LiteralPath $ping -Destination $laneExe -Force
        Copy-Item -LiteralPath $ping -Destination $outsideExe -Force
        $inside = Start-Process -FilePath $laneExe -ArgumentList @('-n', '60', '127.0.0.1') -PassThru -WindowStyle Hidden
        $outsideProc = Start-Process -FilePath $outsideExe -ArgumentList @('-n', '60', '127.0.0.1') -PassThru -WindowStyle Hidden
        Start-Sleep -Milliseconds 300
        $stopped = @(Invoke-LanePreflightSweep -LaneRoot $lane)
        Assert-PrTrue (@($stopped | Where-Object { $_.Id -eq $inside.Id }).Count -eq 1) 'sweep-lane-scoped' 'the sweep stops the process under the lane target'
        Assert-PrTrue (-not (Test-PrAlive $inside.Id)) 'sweep-lane-scoped' 'the lane process is gone'
        Assert-PrTrue (Test-PrAlive $outsideProc.Id) 'sweep-lane-scoped' 'an identically named process outside the lane survives'
        Write-Host 'PASS sweep-lane-scoped'

        # --- sweep-no-match -------------------------------------------------
        $stopped = @(Invoke-LanePreflightSweep -LaneRoot $lane)
        Assert-PrTrue ($stopped.Count -eq 0) 'sweep-no-match' 'a sweep with nothing to stop is a no-op'
        Write-Host 'PASS sweep-no-match'
    } finally {
        if ($job -ne [IntPtr]::Zero) {
            try { [void][FlexOdbcJobObject]::CloseHandle($job) } catch { }
        }
        foreach ($process in @($parent, $inside, $outsideProc)) {
            if ($process) {
                try { if (-not $process.HasExited) { $process.Kill($true) } } catch { }
            }
        }
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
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

    # --- triage-guard-and-budget -------------------------------------------
    $blocked = [pscustomobject]@{ id = 't'; status = 'blocked'; stage = 'new'; attempts = 3; last_error = 'x' }
    Assert-TrTrue (Test-TaskNeedsTriage $blocked) 'triage-guard-and-budget' 'a blocked task with no progress needs triage'
    foreach ($verdict in @('triage skip: permanent', 'triage defer: needs ADR', 'triage escalate: operator')) {
        $settled = [pscustomobject]@{
            id = 's'; status = 'blocked'; stage = 'new'; attempts = 3; last_error = 'x'
            progress = @([pscustomobject]@{ event = 'triage'; detail = $verdict })
        }
        Assert-TrTrue (-not (Test-TaskNeedsTriage $settled)) 'triage-guard-and-budget' ('a settled verdict does not re-triage: ' + $verdict)
    }
    $invalid = [pscustomobject]@{
        id = 'i'; status = 'blocked'; stage = 'new'; attempts = 3; last_error = 'x'
        progress = @([pscustomobject]@{ event = 'triage-invalid'; detail = 'triage invalid: triage timed out after 40 minutes' })
    }
    Assert-TrTrue (Test-TaskNeedsTriage $invalid) 'triage-guard-and-budget' 'an invalid or timed-out triage stays eligible for triage'
    $pending = [pscustomobject]@{ id = 'p'; status = 'pending'; stage = 'new'; attempts = 0 }
    Assert-TrTrue (-not (Test-TaskNeedsTriage $pending)) 'triage-guard-and-budget' 'a non-blocked task is never triaged'
    $retried = [pscustomobject]@{ id = 'r'; status = 'blocked'; stage = 'new'; attempts = 3 }
    $retried | Add-Member -NotePropertyName progress -NotePropertyValue @(
        [pscustomobject]@{ event = 'triage'; detail = 'triage retry 1/2: flake' },
        [pscustomobject]@{ event = 'claimed'; detail = 'attempt 1 at stage new' },
        [pscustomobject]@{ event = 'blocked'; detail = 'again' }
    )
    Assert-TrEqual (Get-TriageRetryCount $retried) 1 'triage-guard-and-budget' 'one prior retry is counted'
    $retried.progress = @($retried.progress) + [pscustomobject]@{ event = 'triage'; detail = 'triage retry 2/2: flake' }
    Assert-TrEqual (Get-TriageRetryCount $retried) 2 'triage-guard-and-budget' 'two prior retries are counted; the third draws the budget'
    $twoInvalid = [pscustomobject]@{
        id = 'ii'; status = 'blocked'; stage = 'new'; attempts = 3; last_error = 'x'
        progress = @(
            [pscustomobject]@{ event = 'triage-invalid'; detail = 'triage invalid: one' },
            [pscustomobject]@{ event = 'triage-invalid'; detail = 'triage invalid: two' }
        )
    }
    Assert-TrEqual (Get-ConsecutiveInvalidTriageCount $twoInvalid) 2 'triage-guard-and-budget' 'two trailing invalid verdicts are counted'
    $twoInvalid.progress = @($twoInvalid.progress) + [pscustomobject]@{ event = 'triage'; detail = 'triage invalid budget exhausted: two' }
    Assert-TrEqual (Get-ConsecutiveInvalidTriageCount $twoInvalid) 0 'triage-guard-and-budget' 'a settling triage event breaks the invalid run'
    Assert-TrTrue (-not (Test-TaskNeedsTriage $twoInvalid)) 'triage-guard-and-budget' 'the invalid budget settles the task'
    Write-Host 'PASS triage-guard-and-budget'

    # --- triage-brief-agent ------------------------------------------------
    # Recovery is architect-led: the runner starts task-architect, which may
    # spawn task-triage. The brief names the architect and carries the verdict
    # contract the runner parses.
    $briefTask = [pscustomobject]@{
        id = 'tb'; status = 'blocked'; stage = 'pr_open'; attempts = 2
        branch = 'feat/brief'; title = 'brief'; last_error = 'checks failed'
    }
    $triageBrief = Build-ArchitectRecoveryBrief $briefTask ''
    Assert-TrTrue ($triageBrief -match 'You are the task architect in blocked-task recovery mode') 'triage-brief-agent' 'the brief names architect recovery'
    Assert-TrTrue ($triageBrief -match 'overrides the task-architect agent prompt') 'triage-brief-agent' 'the brief overrides the agent prompt'
    Assert-TrTrue ($triageBrief -match 'spawn task-triage') 'triage-brief-agent' 'the brief lets the architect spawn task-triage'
    Assert-TrTrue ($triageBrief -match 'task-pr-watcher') 'triage-brief-agent' 'the brief lets the architect spawn task-pr-watcher'
    Assert-TrTrue ($triageBrief -match 'Return strict JSON only') 'triage-brief-agent' 'the brief carries the verdict contract'
    Assert-TrTrue ($triageBrief -match 'Task record \(JSON\)') 'triage-brief-agent' 'the brief still carries the task context'
    # The runner starts task-triage directly; its brief names the leaf role,
    # carries the same verdict contract and context, and never tells the child
    # to spawn another agent.
    $triageLeafBrief = Build-TriageBrief $briefTask ''
    Assert-TrTrue ($triageLeafBrief -match 'You are task-triage') 'triage-brief-agent' 'the triage brief names task-triage'
    Assert-TrTrue ($triageLeafBrief -match 'never spawn further agents') 'triage-brief-agent' 'the triage brief forbids spawning'
    Assert-TrTrue ($triageLeafBrief -match 'Return strict JSON only') 'triage-brief-agent' 'the triage brief carries the verdict contract'
    Assert-TrTrue ($triageLeafBrief -match 'Task record \(JSON\)') 'triage-brief-agent' 'the triage brief carries the task context'
    Assert-TrTrue ($triageLeafBrief -notmatch 'spawn task-triage') 'triage-brief-agent' 'the triage brief does not tell the child to spawn task-triage'
    Assert-TrTrue ($triageLeafBrief -match 'operator-fixed') 'triage-brief-agent' 'the triage brief names the operator-fixed settlement'
    Assert-TrTrue ($triageLeafBrief -match 'reviewer tree changed during review') 'triage-brief-agent' 'the triage brief names the reviewer-tree violation'
    Assert-TrTrue ($triageLeafBrief -match 'do not run\s+cargo check --workspace') 'triage-brief-agent' 'the triage brief forbids the workspace check'
    Write-Host 'PASS triage-brief-agent'

    # --- escalate-keeps-lane-running ---------------------------------------
    # An escalation settles the record as blocked; it must not stop the lane.
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    $selftestDir = Join-Path $script:RepoRoot ('.local\selftest-escalate-' + [guid]::NewGuid().ToString('N'))
    try {
        New-Item -ItemType Directory -Force -Path $selftestDir | Out-Null
        $script:QueuePath = Join-Path $selftestDir 'tasks.json'
        $script:LogPath = ''
        @{
            updated_at = (Get-UtcNow)
            tasks = @(
                [pscustomobject]@{
                    id = 'esc'; status = 'blocked'; stage = 'pr_open'
                    attempts = 1; last_error = 'checks failed'
                }
            )
        } | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $script:QueuePath -Encoding utf8
        Invoke-TriageVerdict 'esc' ([pscustomobject]@{
                Action = 'escalate'; Reason = 'needs an operator'; Evidence = 'e'
            }) ''
        $record = Find-Task (Read-Queue) 'esc'
        Assert-TrEqual ([string]$record.status) 'blocked' 'escalate-keeps-lane-running' 'the task stays blocked'
        Assert-TrTrue ($record.last_error -like 'triage escalate: *') 'escalate-keeps-lane-running' 'the escalation reason is recorded'
        Assert-TrTrue (-not (Test-TaskNeedsTriage $record)) 'escalate-keeps-lane-running' 'the settled task is not triaged again'
    } finally {
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
        Remove-Item -LiteralPath $selftestDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS escalate-keeps-lane-running'

    # --- triage-repair-routing ---------------------------------------------
    # A repair verdict routes a delivery-stage block back to the architect with
    # one architect-repair event and no trailing triage event. Each case uses a
    # throwaway queue so the real locked write path is exercised.
    function Invoke-RepairTriageCase($Fields, $VerdictFields, $QueueExtras = $null) {
        $dir = Join-Path $script:RepoRoot ('.local\selftest-repair-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $queuePath = Join-Path $dir 'tasks.json'
        $queueObject = @{ updated_at = (Get-UtcNow); tasks = @([pscustomobject]$Fields) }
        if ($QueueExtras) { foreach ($key in $QueueExtras.Keys) { $queueObject[$key] = $QueueExtras[$key] } }
        $queueObject | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $queuePath -Encoding utf8
        $savedQueuePath = $script:QueuePath
        $savedLogPath = $script:LogPath
        try {
            $script:QueuePath = $queuePath
            $script:LogPath = ''
            Invoke-TriageVerdict ([string]$Fields.id) ([pscustomobject]$VerdictFields) ''
            Find-Task (Read-Queue) ([string]$Fields.id)
        } finally {
            $script:QueuePath = $savedQueuePath
            $script:LogPath = $savedLogPath
            Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    $record = Invoke-RepairTriageCase @{
        id = 'rep1'; status = 'blocked'; stage = 'pr_open'; attempts = 2
        claimed_at = '2026-12-10T00:00:00Z'; claimed_by_pid = 999
        last_error = 'PR #1 checks failed: Build FAILURE'; queue = 1
        failure_signature = 'fp-rep1'
    } @{ Action = 'repair'; Reason = 'merged tree does not build'; Evidence = 'Build FAILURE' }
    Assert-TrEqual $record.status 'pending' 'triage-repair-routing' 'an allowed repair goes pending'
    Assert-TrEqual $record.stage 'implemented' 'triage-repair-routing' 'an allowed repair restarts at implemented'
    Assert-TrEqual ([int]$record.attempts) 0 'triage-repair-routing' 'attempts are reset'
    Assert-TrTrue ($null -eq $record.claimed_at) 'triage-repair-routing' 'the claim is cleared'
    Assert-TrTrue ($null -eq $record.claimed_by_pid) 'triage-repair-routing' 'the claim pid is cleared'
    Assert-TrTrue ($null -eq $record.last_error) 'triage-repair-routing' 'last_error is cleared'
    $events = @($record.progress)
    Assert-TrEqual (@($events | Where-Object { [string]$_.event -eq 'architect-repair' }).Count) 1 'triage-repair-routing' 'one architect-repair event is recorded'
    Assert-TrEqual (@($events | Where-Object { [string]$_.event -eq 'triage' }).Count) 0 'triage-repair-routing' 'no trailing triage event is recorded'
    $repairEvent = @($events | Where-Object { [string]$_.event -eq 'architect-repair' })[0]
    Assert-TrTrue ([string]$repairEvent.detail -like 'architect repair 1/3: *') 'triage-repair-routing' 'the repair detail counts the budget'
    Assert-TrEqual (Get-ArchitectRepairCount $record) 1 'triage-repair-routing' 'the budget count is one'

    $record = Invoke-RepairTriageCase @{
        id = 'rep2'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; last_error = 'checks failed'; queue = 1
        failure_signature = 'fp-a'
        progress = @([pscustomobject]@{ at = '2026-12-10T00:00:00Z'; event = 'architect-repair'; detail = 'architect repair 1/3: prior'; fingerprint = 'fp-a' })
    } @{ Action = 'repair'; Reason = 'build still fails'; Evidence = 'e' }
    Assert-TrEqual $record.status 'blocked' 'triage-repair-routing' 'a repeated failure signature keeps the task blocked'
    Assert-TrTrue ([string]$record.last_error -like 'triage escalate: architect repair refused: *') 'triage-repair-routing' 'the signature refusal is recorded'
    Assert-TrEqual (Get-ArchitectRepairCount $record) 1 'triage-repair-routing' 'the budget is not extended'
    Assert-TrEqual (@($record.progress | Where-Object { [string]$_.event -eq 'triage' }).Count) 1 'triage-repair-routing' 'a settling triage event is recorded'

    $record = Invoke-RepairTriageCase @{
        id = 'rep2b'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; last_error = 'checks failed'; queue = 1
        progress = @(
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 1/3: a'; fingerprint = 'fp-a' },
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 2/3: b'; fingerprint = 'fp-b' },
            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 3/3: c'; fingerprint = 'fp-c' }
        )
    } @{ Action = 'repair'; Reason = 'build still fails'; Evidence = 'e' }
    Assert-TrEqual $record.status 'blocked' 'triage-repair-routing' 'the hard cap keeps the task blocked'
    Assert-TrTrue ([string]$record.last_error -like 'triage escalate: architect repair refused: *budget*') 'triage-repair-routing' 'the hard-cap refusal is recorded'

    $record = Invoke-RepairTriageCase @{
        id = 'rep3'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; last_error = 'checks failed'; queue = 1
    } @{ Action = 'repair'; Reason = 'needs query-baselines.json regenerated'; Evidence = 'query-baselines.json' }
    Assert-TrEqual $record.status 'blocked' 'triage-repair-routing' 'a substantive item keeps the task blocked'
    Assert-TrTrue ([string]$record.last_error -like 'triage escalate: architect repair refused: *') 'triage-repair-routing' 'the substantive refusal is recorded'
    Assert-TrEqual (Get-ArchitectRepairCount $record) 0 'triage-repair-routing' 'a refused repair spends no budget'

    $record = Invoke-RepairTriageCase @{
        id = 'rep4'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; last_error = 'checks failed'; queue = 1
        progress = @(
            [pscustomobject]@{ at = 't'; event = 'pr-conflict'; detail = 'PR #1 conflicts in sdk/x.rs' },
            [pscustomobject]@{ at = 't'; event = 'pr-repair'; detail = 'PR #1 repair 1/1: failed' },
            [pscustomobject]@{ at = 't'; event = 'conflict_repair'; detail = 'attempt' }
        )
    } @{ Action = 'repair'; Reason = 'merged tree does not build'; Evidence = 'Build FAILURE' } @{ conflict_repair_attempts = 3 }
    Assert-TrEqual $record.status 'pending' 'triage-repair-routing' 'conflict repair state does not spend the architect budget'
    Assert-TrEqual (Get-ArchitectRepairCount $record) 1 'triage-repair-routing' 'one architect-repair event follows conflict repair'

    $record = Invoke-RepairTriageCase @{
        id = 'rep5'; status = 'blocked'; stage = 'new'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; last_error = 'build failed'; queue = 1
    } @{ Action = 'repair'; Reason = 'build'; Evidence = 'e' }
    Assert-TrEqual $record.status 'blocked' 'triage-repair-routing' 'a non-delivery stage is refused'
    Assert-TrTrue ([string]$record.last_error -like '*not a delivery-stage*') 'triage-repair-routing' 'the non-delivery refusal is recorded'
    Assert-TrEqual (Get-ArchitectRepairCount $record) 0 'triage-repair-routing' 'a non-delivery refusal spends no budget'

    $record = Invoke-RepairTriageCase @{
        id = 'rep6'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; last_error = 'checks failed'; queue = 1
    } @{ Action = 'repair'; Reason = 'build failed'; Evidence = 'e' }
    Assert-TrEqual $record.status 'blocked' 'triage-repair-routing' 'a repair with no recorded failure signal keeps the task blocked'
    Assert-TrTrue ([string]$record.last_error -like '*architect repair refused: *failure signal*') 'triage-repair-routing' 'the missing-signal refusal is recorded'
    Assert-TrEqual (Get-ArchitectRepairCount $record) 0 'triage-repair-routing' 'a missing-signal refusal spends no budget'
    Assert-TrEqual (@($record.progress | Where-Object { [string]$_.event -eq 'triage' }).Count) 1 'triage-repair-routing' 'a missing-signal refusal records one settling triage event'
    Write-Host 'PASS triage-repair-routing'

    # --- repair-no-fix-block ------------------------------------------------
    # A repair run that exits without a change blocks once with an operator
    # marker instead of retrying the same brief; the operator fixes the branch
    # outside the queue and runs -MarkReady to resume delivery.
    $rnfDir = Join-Path $script:RepoRoot ('.local\selftest-repairblock-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $rnfDir | Out-Null
    $rnfQueue = Join-Path $rnfDir 'tasks.json'
    @{ updated_at = (Get-UtcNow); tasks = @([pscustomobject]@{
                id = 'rnf'; status = 'claimed'; stage = 'implemented'; attempts = 1; queue = 1
                claimed_at = '2026-12-10T00:00:00Z'; claimed_by_pid = 999; last_error = $null
                progress = @([pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 1/3: checks failed' })
            })
    } | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $rnfQueue -Encoding utf8
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    try {
        $script:QueuePath = $rnfQueue
        $script:LogPath = ''
        Set-TaskRepairBlock 'rnf' 'architect repair made no change; fix the branch outside the queue and run -MarkReady rnf' 'architect repair exited without a change at stage implemented'
        $record = Find-Task (Read-Queue) 'rnf'
        Assert-TrEqual $record.status 'blocked' 'repair-no-fix-block' 'a repair with no change blocks the task'
        Assert-TrTrue ([string]$record.last_error -like 'operator block: *') 'repair-no-fix-block' 'the block is an operator block'
        Assert-TrTrue ($null -eq $record.claimed_at) 'repair-no-fix-block' 'the claim is cleared'
        Assert-TrEqual (@($record.progress | Where-Object { [string]$_.event -eq 'repair-no-fix' }).Count) 1 'repair-no-fix-block' 'the repair-no-fix marker is recorded'
        Assert-TrTrue (-not (Test-TaskNeedsTriage $record)) 'repair-no-fix-block' 'an operator repair block is not triaged'
    } finally {
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
        Remove-Item -LiteralPath $rnfDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS repair-no-fix-block'

    # --- triage-tooling-routing --------------------------------------------
    function Invoke-ToolingTriageCase($Fields, $VerdictFields) {
        $dir = Join-Path $script:RepoRoot ('.local\selftest-tooling-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $queuePath = Join-Path $dir 'tasks.json'
        @{ updated_at = (Get-UtcNow); tasks = @([pscustomobject]$Fields) } | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $queuePath -Encoding utf8
        $savedQueuePath = $script:QueuePath
        $savedLogPath = $script:LogPath
        try {
            $script:QueuePath = $queuePath
            $script:LogPath = ''
            Invoke-TriageVerdict ([string]$Fields.id) ([pscustomobject]$VerdictFields) ''
            $queue = Read-Queue
            [pscustomobject]@{ Task = (Find-Task $queue ([string]$Fields.id)); Queue = $queue }
        } finally {
            $script:QueuePath = $savedQueuePath
            $script:LogPath = $savedLogPath
            Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    $case = Invoke-ToolingTriageCase @{
        id = 'tool1'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1
        last_error = 'delivery failed: Error formatting a string near offset 7'
    } @{ Action = 'tooling'; Reason = 'runner format crash'; Evidence = 'scripts/queue-runner.ps1:1863 -f {owner}' }
    Assert-TrEqual ([string]$case.Task.status) 'blocked' 'triage-tooling' 'the blocked task stays blocked'
    Assert-TrTrue ([string]$case.Task.last_error -like 'triage tooling: fix queued as tooling-fix-tool1-1') 'triage-tooling' 'the fix is named in last_error'
    $fix = @($case.Queue.tasks | Where-Object { $_.id -eq 'tooling-fix-tool1-1' })
    Assert-TrEqual $fix.Count 1 'triage-tooling' 'one fix task is queued'
    Assert-TrEqual ([string]$fix[0].status) 'pending' 'triage-tooling' 'the fix task is pending'
    Assert-TrEqual ([string]$fix[0].branch) 'fix/tooling-tool1-1' 'triage-tooling' 'the fix task uses a fix/ branch'
    Assert-TrEqual ([string]$fix[0].tooling_fix_for) 'tool1' 'triage-tooling' 'the fix task records its origin'
    Assert-TrEqual (@($case.Task.progress | Where-Object { [string]$_.event -eq 'tooling-fix-queued' }).Count) 1 'triage-tooling' 'one queued event is recorded'
    Assert-TrEqual (@($case.Task.progress | Where-Object { [string]$_.event -eq 'triage' }).Count) 1 'triage-tooling' 'the triage verdict settles'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool2'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'runner crash'
        progress = @([pscustomobject]@{ at = 't'; event = 'tooling-fix-queued'; detail = 'triage tooling: fix queued as tooling-fix-tool2-1' })
    } @{ Action = 'tooling'; Reason = 'crash again'; Evidence = 'scripts/queue-runner.ps1' }
    Assert-TrTrue ([string]$case.Task.last_error -like 'triage escalate: tooling repair refused: *budget*') 'triage-tooling' 'a spent budget refuses the repair'
    Assert-TrEqual (@($case.Queue.tasks | Where-Object { $_.id -like 'tooling-fix-tool2-*' }).Count) 0 'triage-tooling' 'no second fix task is queued'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool3'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'runner crash'
    } @{ Action = 'tooling'; Reason = 'fix needs a new baseline'; Evidence = 'test-data/expected/function-baselines.json' }
    Assert-TrTrue ([string]$case.Task.last_error -like '*substantive item*') 'triage-tooling' 'substantive evidence is refused'
    Assert-TrEqual (@($case.Queue.tasks).Count) 1 'triage-tooling' 'a refused repair queues nothing'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool4'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'runner crash'
    } @{ Action = 'tooling'; Reason = 'CI wiring bug'; Evidence = 'this is a CI wiring bug, not a test-data/expected/ change' }
    Assert-TrEqual ([string]$case.Task.status) 'blocked' 'triage-tooling' 'a negated marker keeps the task blocked while the fix is queued'
    Assert-TrTrue ([string]$case.Task.last_error -like 'triage tooling: fix queued as tooling-fix-tool4-1') 'triage-tooling' 'the negated-marker fix is named in last_error'
    Assert-TrEqual (@($case.Queue.tasks | Where-Object { $_.id -eq 'tooling-fix-tool4-1' }).Count) 1 'triage-tooling' 'exactly one negated-marker fix task is queued'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool5'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'runner crash'
    } @{ Action = 'tooling'; Reason = 'baseline change'; Evidence = 'the fix needs a new baseline: test-data/expected/function-baselines.json' }
    Assert-TrTrue ([string]$case.Task.last_error -like '*substantive item*') 'triage-tooling' 'an asserted marker is refused'
    Assert-TrEqual (@($case.Queue.tasks | Where-Object { $_.id -like 'tooling-fix-tool5-*' }).Count) 0 'triage-tooling' 'an asserted marker queues no fix task'

    # A negation in one evidence field must not neutralize a real marker in
    # another field: each field is evaluated separately.
    $case = Invoke-ToolingTriageCase @{
        id = 'tool8'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'the merged tree does not build'
    } @{ Action = 'tooling'; Reason = 'build fix'; Evidence = 'test-data/expected/function-baselines.json' }
    Assert-TrTrue ([string]$case.Task.last_error -like '*substantive item*') 'triage-tooling' 'a cross-field negated marker is still refused'
    Assert-TrEqual (@($case.Queue.tasks | Where-Object { $_.id -like 'tooling-fix-tool8-*' }).Count) 0 'triage-tooling' 'a cross-field negated marker queues no fix task'

    # A task whose own title names the CodeQL dismissal policy can be blocked
    # by an unrelated runner crash; a verdict that echoes the title is not
    # substantive evidence.
    $case = Invoke-ToolingTriageCase @{
        id = 'tool9'; status = 'blocked'; stage = 'reviewed'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1
        title = '`Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy'
        last_error = 'You cannot call a method on a null-valued expression.'
    } @{ Action = 'tooling'; Reason = 'delivery crash'; Evidence = 'scripts/queue-runner/delivery.ps1 Get-DeliveryPushState line 1783; task `Get-TriageFixRefusal` does not forbid the CodeQL dismissal policy' }
    Assert-TrTrue ([string]$case.Task.last_error -like 'triage tooling: fix queued as tooling-fix-tool9-1') 'triage-tooling' 'a title echo does not refuse the tooling fix'
    Assert-TrEqual (@($case.Queue.tasks | Where-Object { $_.id -eq 'tooling-fix-tool9-1' }).Count) 1 'triage-tooling' 'the title-echo fix task is queued'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool10'; status = 'blocked'; stage = 'reviewed'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1
        title = 'unrelated task'; last_error = 'runner crash'
    } @{ Action = 'tooling'; Reason = 'update the policy'; Evidence = 'change the CodeQL dismissal policy in docs/developer/security-review.md' }
    Assert-TrTrue ([string]$case.Task.last_error -like '*substantive item*') 'triage-tooling' 'a policy change is still refused'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool6'; status = 'blocked'; stage = 'new'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'runner crash'
    } @{ Action = 'tooling'; Reason = 'crash'; Evidence = 'scripts/queue-runner.ps1' }
    Assert-TrTrue ([string]$case.Task.last_error -like '*not a delivery-stage*') 'triage-tooling' 'a non-delivery stage is refused'

    $case = Invoke-ToolingTriageCase @{
        id = 'tool7'; status = 'blocked'; stage = 'pr_open'; attempts = 1
        claimed_at = $null; claimed_by_pid = $null; queue = 1; last_error = 'tooling fix PR #9 refused: paths outside scripts/ and docs/: sdk/x.rs'
        tooling_fix_for = 'tool1'
    } @{ Action = 'tooling'; Reason = 'guardrail refused'; Evidence = 'scripts/queue-runner.ps1' }
    Assert-TrTrue ([string]$case.Task.last_error -like '*itself a tooling fix*') 'triage-tooling' 'a tooling fix cannot queue another tooling fix'
    Assert-TrEqual (@($case.Queue.tasks).Count) 1 'triage-tooling' 'no recursive fix task is queued'
    Write-Host 'PASS triage-tooling-routing'

    # --- verdict-parsing ---------------------------------------------------
    foreach ($action in @('retry', 'skip', 'defer', 'escalate', 'repair', 'tooling')) {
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

    # --- pr-followup-parsing -----------------------------------------------
    # After submission the runner starts task-architect in follow-up mode; the
    # architect spawns task-pr-watcher and returns one of five actions.
    foreach ($action in @('merge', 'pending', 'repair', 'blocked', 'escalate')) {
        $parsed = ConvertFrom-PrFollowUpVerdict ('{"action":"' + $action + '","reason":"r","evidence":"e"}')
        Assert-TrEqual $parsed.Action $action 'pr-followup-parsing' ('valid follow-up action ' + $action)
        Assert-TrEqual $parsed.Reason 'r' 'pr-followup-parsing' 'reason is carried'
    }
    Assert-TrEqual (ConvertFrom-PrFollowUpVerdict '{"action":"fix","reason":"r"}') $null 'pr-followup-parsing' 'a triage-only action is rejected'
    Assert-TrEqual (ConvertFrom-PrFollowUpVerdict 'no verdict here') $null 'pr-followup-parsing' 'missing JSON is rejected'
    $script:CiExcerptCache['pr:42'] = ''
    $followBriefTask = [pscustomobject]@{ id = 'fu'; branch = 'feat/fu'; title = 'fu' }
    $followBrief = Build-ArchitectPrFollowUpBrief $followBriefTask '42'
    Assert-TrTrue ($followBrief -match 'task architect in delivery follow-up mode') 'pr-followup-parsing' 'the follow-up brief names the architect mode'
    Assert-TrTrue ($followBrief -match 'Spawn task-pr-watcher') 'pr-followup-parsing' 'the follow-up brief spawns the watcher'
    Assert-TrTrue ($followBrief -match 'PR: #42') 'pr-followup-parsing' 'the follow-up brief carries the PR number'
    Assert-TrTrue ($followBrief -match 'merge\|pending\|repair\|blocked\|escalate') 'pr-followup-parsing' 'the follow-up brief carries the verdict contract'
    $followDenied = @(Get-PrFollowUpDeniedTools)
    Assert-TrTrue ($followDenied -contains 'Write') 'pr-followup-parsing' 'the follow-up cannot edit files'
    Assert-TrTrue ($followDenied -contains 'Bash(git push:*)') 'pr-followup-parsing' 'the follow-up cannot push'
    Assert-TrTrue ($followDenied -contains 'Bash(gh pr merge:*)') 'pr-followup-parsing' 'the follow-up cannot merge'
    Assert-TrTrue ($followDenied -contains 'Bash(git checkout -B:*)') 'pr-followup-parsing' 'the follow-up cannot recreate the branch'
    Assert-TrTrue ($followDenied -contains 'Bash(git branch -f:*)') 'pr-followup-parsing' 'the follow-up cannot force the branch'
    Assert-TrTrue ($followDenied -contains 'MultiEdit') 'pr-followup-parsing' 'the follow-up cannot multi-edit files'
    Assert-TrTrue ($followDenied -contains 'NotebookEdit') 'pr-followup-parsing' 'the follow-up cannot edit notebooks'
    Assert-TrTrue ($followDenied -contains 'Bash(git worktree:*)') 'pr-followup-parsing' 'the follow-up cannot manage worktrees (Bash)'
    Assert-TrTrue ($followDenied -contains 'PowerShell(git worktree:*)') 'pr-followup-parsing' 'the follow-up cannot manage worktrees (PowerShell)'
    Write-Host 'PASS pr-followup-parsing'

    # --- triage-log-path ---------------------------------------------------
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    try {
        $script:QueuePath = Join-Path $script:RepoRoot ('.local\selftest-triage-{0}\tasks.json' -f [guid]::NewGuid().ToString('N'))
        $script:LogPath = Join-Path $script:RepoRoot '.local\other-task-attempt1.log'
        $triagePath = Get-TriageLogPath 'task-x'
        Assert-TrTrue ($triagePath -like '*\logs\task-x-triage.log') 'triage-log-path' 'no attempt log falls back to a task-specific triage log'
        Assert-TrTrue ($triagePath -ne $script:LogPath) 'triage-log-path' 'another task''s attempt log is never used'
        Assert-TrEqual (Get-TriageLogPath '') '' 'triage-log-path' 'an empty task id has no log path'
    } finally {
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
    }
    Write-Host 'PASS triage-log-path'

    # --- triage-fix-routing ------------------------------------------------
    # A `fix` verdict is accepted only for a real new commit on the task
    # branch, a clean tree, and a green gate; then the task is routed straight
    # to delivery. Exercise the real git verification in a throwaway repo.
    $fixDir = Join-Path $script:RepoRoot ('.local\selftest-triage-fix-' + [guid]::NewGuid().ToString('N'))
    $savedRepoRoot = $script:RepoRoot
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    $savedGatePath = $script:TriageFixGatePath
    try {
        New-Item -ItemType Directory -Force -Path $fixDir | Out-Null
        & git -C $fixDir init -q 2>$null
        Add-Content -LiteralPath (Join-Path $fixDir '.git/info/exclude') -Value 'tasks.json*'
        Add-Content -LiteralPath (Join-Path $fixDir '.git/info/exclude') -Value 'gate-ok.ps1'
        Add-Content -LiteralPath (Join-Path $fixDir '.git/info/exclude') -Value 'gate-fail.ps1'
        & git -C $fixDir checkout -q -b 'feat/fix' 2>$null
        Set-Content -LiteralPath (Join-Path $fixDir 'file.txt') -Value 'one' -NoNewline
        & git -C $fixDir add file.txt
        & git -C $fixDir commit -q -m 'base'
        $oldTip = [string](& git -C $fixDir rev-parse HEAD)
        Set-Content -LiteralPath (Join-Path $fixDir 'file.txt') -Value 'two' -NoNewline
        & git -C $fixDir add file.txt
        & git -C $fixDir commit -q -m 'fix'
        $newTip = [string](& git -C $fixDir rev-parse HEAD)
        $script:RepoRoot = $fixDir
        $script:QueuePath = Join-Path $fixDir 'tasks.json'
        $script:LogPath = ''
        $gateOk = Join-Path $fixDir 'gate-ok.ps1'
        Set-Content -LiteralPath $gateOk -Value 'exit 0'
        $script:TriageFixGatePath = $gateOk
        @{
            updated_at = (Get-UtcNow)
            tasks      = @([pscustomobject]@{
                    id = 'fix1'; status = 'blocked'; stage = 'pr_open'; attempts = 1
                    branch = 'feat/fix'; queue = 1; last_error = 'checks failed'
                    claimed_at = $null; claimed_by_pid = $null; progress = @()
                })
        } | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $script:QueuePath -Encoding utf8
        Invoke-TriageVerdict 'fix1' ([pscustomobject]@{
                Action = 'fix'; Reason = 'one-line'; Evidence = 'e'
                Commit = $newTip; Gate = 'gate.ps1 pass'; Substantive = $false
            }) '' $oldTip
        $record = Find-Task (Read-Queue) 'fix1'
        Assert-TrEqual ([string]$record.status) 'pending' 'triage-fix-routing' 'a verified fix goes pending'
        Assert-TrEqual ([string]$record.stage) 'reviewed' 'triage-fix-routing' 'a verified fix goes to reviewed'
        Assert-TrEqual ([int]$record.attempts) 0 'triage-fix-routing' 'a verified fix resets attempts'
        $fixEvent = @($record.progress | Where-Object { [string]$_.event -eq 'triage-fix' })
        Assert-TrEqual $fixEvent.Count 1 'triage-fix-routing' 'one triage-fix event is recorded'
        Assert-TrEqual ([string]$fixEvent[0].commit) $newTip 'triage-fix-routing' 'the event records the commit'
        Assert-TrEqual ([string]$fixEvent[0].gate) 'gate pass' 'triage-fix-routing' 'the event records the runner gate'

        # A failing runner gate rejects the fix even when the child claims one.
        $gateFail = Join-Path $fixDir 'gate-fail.ps1'
        Set-Content -LiteralPath $gateFail -Value 'Write-Output "boom"; exit 1'
        $script:TriageFixGatePath = $gateFail
        $gateResult = Invoke-TriageFixGate $newTip
        Assert-TrTrue (-not $gateResult.Ok) 'triage-fix-routing' 'a failing runner gate is rejected'
        Assert-TrTrue ([string]$gateResult.Message -like 'gate exit 1*') 'triage-fix-routing' 'the gate failure names the exit code'

        # A refused fix must settle the task: otherwise the idle poll
        # repeatedly respawns triage and re-runs the gate.
        $queue = Read-Queue
        $queue.tasks = @($queue.tasks) + [pscustomobject]@{
            id = 'fix2'; status = 'blocked'; stage = 'pr_open'; attempts = 1
            branch = 'feat/fix'; queue = 1; last_error = 'checks failed'
            claimed_at = $null; claimed_by_pid = $null; progress = @()
        }
        Save-Queue $queue
        $script:TriageFixGatePath = $gateOk
        Invoke-TriageVerdict 'fix2' ([pscustomobject]@{
                Action = 'fix'; Reason = 'bad commit'; Evidence = 'e'
                Commit = '0000000000000000000000000000000000000000'; Gate = ''; Substantive = $false
            }) '' $oldTip
        $record2 = Find-Task (Read-Queue) 'fix2'
        Assert-TrEqual ([string]$record2.status) 'blocked' 'triage-fix-routing' 'a refused fix stays blocked'
        Assert-TrTrue (-not (Test-TaskNeedsTriage $record2)) 'triage-fix-routing' 'a refused fix is settled'
        Assert-TrEqual (@($record2.progress | Where-Object { [string]$_.event -eq 'triage' }).Count) 1 'triage-fix-routing' 'a refused fix records a settling triage event'

        # A forbidden non-ASCII path must reach the forbidden-path check raw,
        # not quoted by git's default core.quotepath.
        New-Item -ItemType Directory -Path (Join-Path $fixDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $fixDir 'docs/test-specs/é.md') -Value 'forbidden' -Encoding utf8
        & git -C $fixDir add -- 'docs/test-specs/é.md'
        & git -C $fixDir commit -q -m 'forbidden non-ascii path'
        $nonAsciiTip = ((& git -C $fixDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $queue = Read-Queue
        $queue.tasks = @($queue.tasks) + [pscustomobject]@{
            id = 'fix3'; status = 'blocked'; stage = 'pr_open'; attempts = 1
            branch = 'feat/fix'; queue = 1; last_error = 'checks failed'
            claimed_at = $null; claimed_by_pid = $null; progress = @()
        }
        Save-Queue $queue
        Invoke-TriageVerdict 'fix3' ([pscustomobject]@{
                Action = 'fix'; Reason = 'forbidden path'; Evidence = 'e'
                Commit = $nonAsciiTip; Gate = ''; Substantive = $false
            }) '' $newTip
        $record3 = Find-Task (Read-Queue) 'fix3'
        Assert-TrEqual ([string]$record3.status) 'blocked' 'triage-fix-routing' 'a forbidden non-ASCII path fix stays blocked'
        Assert-TrTrue ([string]$record3.last_error -like 'triage escalate: fix refused: fix touches a forbidden path: docs/test-specs/*') 'triage-fix-routing' ("a forbidden non-ASCII path is refused raw; got: $($record3.last_error)")

        # A pure commit-message amend of the tip (for example adding a missing
        # Fixture-Revision trailer) is accepted even though it does not descend
        # from the pre-triage tip; the runner re-records the review-fix commit
        # so the reviewer-tree and fixture-freeze guards pass.
        & git -C $fixDir checkout -q -b feat/amend $newTip
        New-Item -ItemType Directory -Path (Join-Path $fixDir 'docs/test-specs/phase-10') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $fixDir 'docs/test-specs/phase-10/spec.md') -Value 'spec' -Encoding utf8
        & git -C $fixDir add -- docs/test-specs/phase-10/spec.md
        & git -C $fixDir commit -q -m 'review fix without trailer'
        $amendOldTip = ((& git -C $fixDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $fixDir commit -q --amend -m "review fix without trailer`n`nFixture-Revision: add the missing trailer"
        $amendNewTip = ((& git -C $fixDir rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-TrTrue (Test-TipCommitAmend $amendOldTip $amendNewTip) 'triage-fix-routing' 'a message-only amend is detected'
        $queue = Read-Queue
        $queue.tasks = @($queue.tasks) + [pscustomobject]@{
            id = 'fix4'; status = 'blocked'; stage = 'reviewed'; attempts = 1
            branch = 'feat/amend'; queue = 1; last_error = 'fixture freeze: docs/test-specs/phase-10/spec.md changed after fixture commit'
            claimed_at = $null; claimed_by_pid = $null
            progress = @(
                [pscustomobject]@{ at = '2026-12-21T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $newTip },
                [pscustomobject]@{ at = '2026-12-21T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $newTip; status = '' },
                [pscustomobject]@{ at = '2026-12-21T00:02:00Z'; event = 'review-fix-done'; detail = 'architect: fixed; gate pass'; commit = $amendOldTip }
            )
        }
        Save-Queue $queue
        Invoke-TriageVerdict 'fix4' ([pscustomobject]@{
                Action = 'fix'; Reason = 'add Fixture-Revision trailer'; Evidence = 'e'
                Commit = $amendNewTip; Gate = 'runner-verifies'; Substantive = $false
            }) '' $amendOldTip
        $record4 = Find-Task (Read-Queue) 'fix4'
        Assert-TrEqual ([string]$record4.status) 'pending' 'triage-fix-routing' 'a verified tip amend goes pending'
        Assert-TrEqual ([string]$record4.stage) 'reviewed' 'triage-fix-routing' 'a verified tip amend goes to reviewed'
        $amendEvent = @($record4.progress | Where-Object { [string]$_.event -eq 'triage-fix' })
        Assert-TrEqual $amendEvent.Count 1 'triage-fix-routing' 'one triage-fix event is recorded for the amend'
        Assert-TrEqual ([string]$amendEvent[0].commit) $amendNewTip 'triage-fix-routing' 'the amend event records the new commit'
        Assert-TrTrue ([bool]$amendEvent[0].amend) 'triage-fix-routing' 'the amend event is marked as an amend'
        $reviewFixEvent = @($record4.progress | Where-Object { [string]$_.event -eq 'review-fix-done' })[-1]
        Assert-TrEqual ([string]$reviewFixEvent.commit) $amendNewTip 'triage-fix-routing' 'the review-fix commit follows the amend'
        $reviewGuard = Test-ReviewerTreeUnchanged $record4
        Assert-TrTrue ([bool]$reviewGuard.Ok) 'triage-fix-routing' ("the reviewer-tree guard passes after the amend; reason: {0}" -f $reviewGuard.Reason)
        $freezeGuard = Test-FixtureFreezeForTask $record4
        Assert-TrTrue ([bool]$freezeGuard.Ok) 'triage-fix-routing' ("the fixture-freeze guard passes after the amend; reason: {0}" -f $freezeGuard.Reason)

        # A rewrite that changes the tree is not an amend and is still refused.
        & git -C $fixDir checkout -q -b feat/rewrite $newTip
        Set-Content -LiteralPath (Join-Path $fixDir 'rewrite.txt') -Value 'rewrite' -Encoding utf8
        & git -C $fixDir add -- rewrite.txt
        & git -C $fixDir commit -q -m 'rewrite'
        $rewriteTip = ((& git -C $fixDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $queue = Read-Queue
        $queue.tasks = @($queue.tasks) + [pscustomobject]@{
            id = 'fix5'; status = 'blocked'; stage = 'reviewed'; attempts = 1
            branch = 'feat/rewrite'; queue = 1; last_error = 'fixture freeze'
            claimed_at = $null; claimed_by_pid = $null; progress = @()
        }
        Save-Queue $queue
        Invoke-TriageVerdict 'fix5' ([pscustomobject]@{
                Action = 'fix'; Reason = 'rewrite'; Evidence = 'e'
                Commit = $rewriteTip; Gate = ''; Substantive = $false
            }) '' $amendOldTip
        $record5 = Find-Task (Read-Queue) 'fix5'
        Assert-TrEqual ([string]$record5.status) 'blocked' 'triage-fix-routing' 'a non-amend rewrite stays blocked'
        Assert-TrTrue ([string]$record5.last_error -like '*does not descend*') 'triage-fix-routing' ("a non-amend rewrite is refused; got: $($record5.last_error)")
    } finally {
        $script:RepoRoot = $savedRepoRoot
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
        $script:TriageFixGatePath = $savedGatePath
        Remove-Item -LiteralPath $fixDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS triage-fix-routing'

    # --- triage-fix-own-paths ----------------------------------------------
    # A triage fix may merge origin/main; paths the merge brings in unchanged
    # from origin/main are not the fix's own changes.
    function Initialize-OwnRepo([string]$Path) {
        New-Item -ItemType Directory -Path $Path -Force | Out-Null
        & git -C $Path init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $Path 'base.txt') -Value 'base' -Encoding utf8
        & git -C $Path add -- base.txt
        & git -C $Path commit -q -m 'base'
        return ((& git -C $Path rev-parse HEAD) | Select-Object -First 1).Trim()
    }

    function Get-OwnChangedPaths([string]$Path, [string]$From, [string]$To) {
        $raw = Get-GitUtf8Text $Path @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', ("{0}..{1}" -f $From, $To))
        return @(([string]$raw) -split "`0" | Where-Object { $_ })
    }

    $ownRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-own-' + [guid]::NewGuid().ToString('N'))
    $savedRepoRoot = $script:RepoRoot
    try {
        # A merge of origin/main excludes upstream paths and keeps the fix's own.
        $ownDir = Join-Path $ownRoot 'merge'
        [void](Initialize-OwnRepo $ownDir)
        & git -C $ownDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $ownDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $ownDir add -- branch.txt
        & git -C $ownDir commit -q -m 'branch commit'
        $oldTip = ((& git -C $ownDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ownDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $ownDir 'scripts') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $ownDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $ownDir 'scripts/check-adr-grill.ps1') -Value 'upstream' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $ownDir 'docs/test-specs/x.md') -Value 'upstream' -Encoding utf8
        & git -C $ownDir add -- scripts/check-adr-grill.ps1 docs/test-specs/x.md
        & git -C $ownDir commit -q -m 'upstream'
        $mainSha = ((& git -C $ownDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ownDir update-ref refs/remotes/origin/main $mainSha
        & git -C $ownDir checkout -q feat/own
        & git -C $ownDir merge -q --no-commit --no-ff origin/main 2>$null
        Set-Content -LiteralPath (Join-Path $ownDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $ownDir add -- own.txt
        & git -C $ownDir commit -q -m 'merge origin/main and fix'
        $fixCommit = ((& git -C $ownDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $changed = @(Get-OwnChangedPaths $ownDir $oldTip $fixCommit)
        $script:RepoRoot = $ownDir
        $own = @(Get-TriageFixOwnPaths $oldTip $fixCommit $changed)
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'the fix''s own changed path is kept'
        Assert-TrTrue ($own -notcontains 'scripts/check-adr-grill.ps1') 'triage-fix-own-paths' 'an upstream scripts/ path is excluded'
        Assert-TrTrue ($own -notcontains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'an upstream docs/test-specs/ path is excluded'
        Assert-TrEqual $own.Count 1 'triage-fix-own-paths' 'only the fix''s own path remains'

        # Get-GitUtf8Text returns $null on a non-zero exit by default and
        # returns stdout plus the exit code when -AllowNonZero is set.
        $missingRef = Get-GitUtf8Text $ownDir @('rev-parse', '--verify', '--quiet', 'refs/heads/no-such-ref')
        Assert-TrTrue ($null -eq $missingRef) 'triage-fix-own-paths' 'Get-GitUtf8Text returns null on a non-zero exit by default'
        $missingExit = 0
        $allowedRef = Get-GitUtf8Text $ownDir @('rev-parse', '--verify', '--quiet', 'refs/heads/no-such-ref') -AllowNonZero -ExitCode ([ref]$missingExit)
        Assert-TrTrue (($null -ne $allowedRef) -and ($missingExit -ne 0)) 'triage-fix-own-paths' 'Get-GitUtf8Text returns stdout and the exit code with -AllowNonZero'

        # The documented triage workflow merges origin/main and then commits
        # the fix on top, so the merge commit is not the tip.
        $pullDir = Join-Path $ownRoot 'pull'
        [void](Initialize-OwnRepo $pullDir)
        & git -C $pullDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $pullDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $pullDir add -- branch.txt
        & git -C $pullDir commit -q -m 'branch commit'
        $pullOldTip = ((& git -C $pullDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $pullDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $pullDir 'scripts') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $pullDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $pullDir 'scripts/check-adr-grill.ps1') -Value 'upstream' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $pullDir 'docs/test-specs/x.md') -Value 'upstream' -Encoding utf8
        & git -C $pullDir add -- scripts/check-adr-grill.ps1 docs/test-specs/x.md
        & git -C $pullDir commit -q -m 'upstream'
        $pullMain = ((& git -C $pullDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $pullDir update-ref refs/remotes/origin/main $pullMain
        & git -C $pullDir checkout -q feat/own
        & git -C $pullDir merge -q --no-commit --no-ff origin/main 2>$null
        & git -C $pullDir commit -q -m 'merge origin/main'
        Set-Content -LiteralPath (Join-Path $pullDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $pullDir add -- own.txt
        & git -C $pullDir commit -q -m 'fix commit after merge'
        $pullFix = ((& git -C $pullDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $pullChanged = @(Get-OwnChangedPaths $pullDir $pullOldTip $pullFix)
        $script:RepoRoot = $pullDir
        $own = @(Get-TriageFixOwnPaths $pullOldTip $pullFix $pullChanged)
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'a fix commit after a merge keeps its own path'
        Assert-TrTrue ($own -notcontains 'scripts/check-adr-grill.ps1') 'triage-fix-own-paths' 'a fix commit after a merge excludes upstream scripts/ paths'
        Assert-TrTrue ($own -notcontains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'a fix commit after a merge excludes upstream docs/test-specs/ paths'
        Assert-TrEqual $own.Count 1 'triage-fix-own-paths' 'a fix commit after a merge leaves only the fix''s own path'

        # A fix commit after a merge that modifies an upstream path keeps it as
        # its own.
        $pullModDir = Join-Path $ownRoot 'pull-modified'
        [void](Initialize-OwnRepo $pullModDir)
        & git -C $pullModDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $pullModDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $pullModDir add -- branch.txt
        & git -C $pullModDir commit -q -m 'branch commit'
        $pullModOldTip = ((& git -C $pullModDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $pullModDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $pullModDir 'scripts') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $pullModDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $pullModDir 'scripts/check-adr-grill.ps1') -Value 'upstream' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $pullModDir 'docs/test-specs/x.md') -Value 'upstream' -Encoding utf8
        & git -C $pullModDir add -- scripts/check-adr-grill.ps1 docs/test-specs/x.md
        & git -C $pullModDir commit -q -m 'upstream'
        $pullModMain = ((& git -C $pullModDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $pullModDir update-ref refs/remotes/origin/main $pullModMain
        & git -C $pullModDir checkout -q feat/own
        & git -C $pullModDir merge -q --no-commit --no-ff origin/main 2>$null
        & git -C $pullModDir commit -q -m 'merge origin/main'
        Set-Content -LiteralPath (Join-Path $pullModDir 'scripts/check-adr-grill.ps1') -Value 'fix' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $pullModDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $pullModDir add -- scripts/check-adr-grill.ps1 own.txt
        & git -C $pullModDir commit -q -m 'fix commit modifies upstream path'
        $pullModFix = ((& git -C $pullModDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $pullModChanged = @(Get-OwnChangedPaths $pullModDir $pullModOldTip $pullModFix)
        $script:RepoRoot = $pullModDir
        $own = @(Get-TriageFixOwnPaths $pullModOldTip $pullModFix $pullModChanged)
        Assert-TrTrue ($own -contains 'scripts/check-adr-grill.ps1') 'triage-fix-own-paths' 'a fix commit after a merge that modifies an upstream path keeps it as own'
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'the fix''s own path is kept beside the modified upstream path after a merge'
        Assert-TrTrue ($own -notcontains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'an unchanged upstream path is still excluded after a merge'
        Assert-TrEqual $own.Count 2 'triage-fix-own-paths' 'only the modified upstream path and the own path remain after a merge'

        # origin/main moved forward after the merge: the merged parent is now
        # behind origin/main and is still recognized as upstream.
        $script:RepoRoot = $ownDir
        & git -C $ownDir checkout -q main
        Set-Content -LiteralPath (Join-Path $ownDir 'later.txt') -Value 'later' -Encoding utf8
        & git -C $ownDir add -- later.txt
        & git -C $ownDir commit -q -m 'later upstream'
        $laterMain = ((& git -C $ownDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ownDir update-ref refs/remotes/origin/main $laterMain
        $own = @(Get-TriageFixOwnPaths $oldTip $fixCommit $changed)
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'a moved origin/main keeps the fix''s own path'
        Assert-TrTrue ($own -notcontains 'scripts/check-adr-grill.ps1') 'triage-fix-own-paths' 'a moved origin/main still excludes upstream scripts/ paths'
        Assert-TrTrue ($own -notcontains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'a moved origin/main still excludes upstream docs/test-specs/ paths'
        Assert-TrEqual $own.Count 1 'triage-fix-own-paths' 'a moved origin/main leaves only the fix''s own path'

        # A merged parent ahead of origin/main is not upstream: a forbidden path
        # it smuggles stays the fix's own and is checked.
        $smuggleDir = Join-Path $ownRoot 'smuggle'
        [void](Initialize-OwnRepo $smuggleDir)
        & git -C $smuggleDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $smuggleDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $smuggleDir add -- branch.txt
        & git -C $smuggleDir commit -q -m 'branch commit'
        $smuggleOldTip = ((& git -C $smuggleDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $smuggleDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $smuggleDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $smuggleDir 'docs/test-specs/upstream.md') -Value 'upstream' -Encoding utf8
        & git -C $smuggleDir add -- docs/test-specs/upstream.md
        & git -C $smuggleDir commit -q -m 'upstream'
        $smuggleMain = ((& git -C $smuggleDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $smuggleDir update-ref refs/remotes/origin/main $smuggleMain
        Set-Content -LiteralPath (Join-Path $smuggleDir 'docs/test-specs/smuggled.md') -Value 'smuggled' -Encoding utf8
        & git -C $smuggleDir add -- docs/test-specs/smuggled.md
        & git -C $smuggleDir commit -q -m 'smuggled forbidden path'
        & git -C $smuggleDir checkout -q feat/own
        & git -C $smuggleDir merge -q --no-commit --no-ff main 2>$null
        Set-Content -LiteralPath (Join-Path $smuggleDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $smuggleDir add -- own.txt
        & git -C $smuggleDir commit -q -m 'merge ahead of origin/main'
        $smuggleFix = ((& git -C $smuggleDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $smuggleChanged = @(Get-OwnChangedPaths $smuggleDir $smuggleOldTip $smuggleFix)
        $script:RepoRoot = $smuggleDir
        $own = @(Get-TriageFixOwnPaths $smuggleOldTip $smuggleFix $smuggleChanged)
        Assert-TrTrue ($own -contains 'docs/test-specs/smuggled.md') 'triage-fix-own-paths' 'a parent ahead of origin/main is not treated as upstream'
        Assert-TrTrue ($own -contains 'docs/test-specs/upstream.md') 'triage-fix-own-paths' 'a parent ahead of origin/main keeps all merged paths as own'
        Assert-TrEqual $own.Count $smuggleChanged.Count 'triage-fix-own-paths' 'a parent ahead of origin/main returns every changed path'

        # A fix that modifies an upstream path keeps it as its own.
        $modifiedDir = Join-Path $ownRoot 'modified'
        [void](Initialize-OwnRepo $modifiedDir)
        & git -C $modifiedDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $modifiedDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $modifiedDir add -- branch.txt
        & git -C $modifiedDir commit -q -m 'branch commit'
        $modifiedOldTip = ((& git -C $modifiedDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $modifiedDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $modifiedDir 'scripts') -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $modifiedDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $modifiedDir 'scripts/check-adr-grill.ps1') -Value 'upstream' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $modifiedDir 'docs/test-specs/x.md') -Value 'upstream' -Encoding utf8
        & git -C $modifiedDir add -- scripts/check-adr-grill.ps1 docs/test-specs/x.md
        & git -C $modifiedDir commit -q -m 'upstream'
        $modifiedMain = ((& git -C $modifiedDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $modifiedDir update-ref refs/remotes/origin/main $modifiedMain
        & git -C $modifiedDir checkout -q feat/own
        & git -C $modifiedDir merge -q --no-commit --no-ff origin/main 2>$null
        Set-Content -LiteralPath (Join-Path $modifiedDir 'scripts/check-adr-grill.ps1') -Value 'fix' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $modifiedDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $modifiedDir add -- scripts/check-adr-grill.ps1 own.txt
        & git -C $modifiedDir commit -q -m 'merge and modify upstream path'
        $modifiedFix = ((& git -C $modifiedDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $modifiedChanged = @(Get-OwnChangedPaths $modifiedDir $modifiedOldTip $modifiedFix)
        $script:RepoRoot = $modifiedDir
        $own = @(Get-TriageFixOwnPaths $modifiedOldTip $modifiedFix $modifiedChanged)
        Assert-TrTrue ($own -contains 'scripts/check-adr-grill.ps1') 'triage-fix-own-paths' 'a modified upstream path is the fix''s own'
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'the fix''s own path is kept beside a modified upstream path'
        Assert-TrTrue ($own -notcontains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'an unchanged upstream path is still excluded'
        Assert-TrEqual $own.Count 2 'triage-fix-own-paths' 'only the modified upstream path and the own path remain'

        # A non-merge commit returns all paths.
        $nonMergeDir = Join-Path $ownRoot 'nonmerge'
        [void](Initialize-OwnRepo $nonMergeDir)
        & git -C $nonMergeDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $nonMergeDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $nonMergeDir add -- branch.txt
        & git -C $nonMergeDir commit -q -m 'branch commit'
        $nonMergeOldTip = ((& git -C $nonMergeDir rev-parse HEAD) | Select-Object -First 1).Trim()
        New-Item -ItemType Directory -Path (Join-Path $nonMergeDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $nonMergeDir 'docs/test-specs/x.md') -Value 'x' -Encoding utf8
        & git -C $nonMergeDir add -- docs/test-specs/x.md
        & git -C $nonMergeDir commit -q -m 'non-merge fix'
        $nonMergeFix = ((& git -C $nonMergeDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $nonMergeChanged = @(Get-OwnChangedPaths $nonMergeDir $nonMergeOldTip $nonMergeFix)
        $script:RepoRoot = $nonMergeDir
        $own = @(Get-TriageFixOwnPaths $nonMergeOldTip $nonMergeFix $nonMergeChanged)
        Assert-TrTrue ($own -contains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'a non-merge commit returns all paths'
        Assert-TrEqual $own.Count $nonMergeChanged.Count 'triage-fix-own-paths' 'a non-merge commit keeps every changed path'

        # A fast-forward merge is a single-parent commit and returns all paths.
        $ffDir = Join-Path $ownRoot 'ff'
        $ffBase = Initialize-OwnRepo $ffDir
        & git -C $ffDir checkout -q -b feat/own
        & git -C $ffDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $ffDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $ffDir 'docs/test-specs/x.md') -Value 'x' -Encoding utf8
        & git -C $ffDir add -- docs/test-specs/x.md
        & git -C $ffDir commit -q -m 'upstream'
        $ffMain = ((& git -C $ffDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ffDir update-ref refs/remotes/origin/main $ffMain
        & git -C $ffDir checkout -q feat/own
        & git -C $ffDir merge -q --ff-only main 2>$null
        $ffFix = ((& git -C $ffDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $ffChanged = @(Get-OwnChangedPaths $ffDir $ffBase $ffFix)
        $script:RepoRoot = $ffDir
        $own = @(Get-TriageFixOwnPaths $ffBase $ffFix $ffChanged)
        Assert-TrTrue ($own -contains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'a fast-forward merge returns all paths'
        Assert-TrEqual $own.Count $ffChanged.Count 'triage-fix-own-paths' 'a fast-forward merge keeps every changed path'

        # A non-ASCII path is not quoted and a fix's own change to a forbidden
        # non-ASCII path that origin/main also changed stays its own.
        $nonAsciiDir = Join-Path $ownRoot 'nonascii'
        [void](Initialize-OwnRepo $nonAsciiDir)
        & git -C $nonAsciiDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $nonAsciiDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $nonAsciiDir add -- branch.txt
        & git -C $nonAsciiDir commit -q -m 'branch commit'
        $nonAsciiOldTip = ((& git -C $nonAsciiDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $nonAsciiDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $nonAsciiDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $nonAsciiDir 'docs/test-specs/é.md') -Value 'upstream' -Encoding utf8
        & git -C $nonAsciiDir add -- 'docs/test-specs/é.md'
        & git -C $nonAsciiDir commit -q -m 'upstream non-ascii'
        $nonAsciiMain = ((& git -C $nonAsciiDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $nonAsciiDir update-ref refs/remotes/origin/main $nonAsciiMain
        & git -C $nonAsciiDir checkout -q feat/own
        & git -C $nonAsciiDir merge -q --no-commit --no-ff origin/main 2>$null
        Set-Content -LiteralPath (Join-Path $nonAsciiDir 'docs/test-specs/é.md') -Value 'fix' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $nonAsciiDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $nonAsciiDir add -- 'docs/test-specs/é.md' own.txt
        & git -C $nonAsciiDir commit -q -m 'merge and modify non-ascii path'
        $nonAsciiFix = ((& git -C $nonAsciiDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $nonAsciiChanged = @(Get-OwnChangedPaths $nonAsciiDir $nonAsciiOldTip $nonAsciiFix)
        Assert-TrTrue ($nonAsciiChanged -contains 'docs/test-specs/é.md') 'triage-fix-own-paths' 'Get-GitUtf8Text decodes a non-ASCII path raw'
        $nonAsciiPath = @($nonAsciiChanged | Where-Object { $_ -like 'docs/test-specs/*' }) | Select-Object -First 1
        Assert-TrTrue ([bool]$nonAsciiPath -and -not ([string]$nonAsciiPath).StartsWith('"')) 'triage-fix-own-paths' 'a non-ASCII path is not quoted'
        $script:RepoRoot = $nonAsciiDir
        $own = @(Get-TriageFixOwnPaths $nonAsciiOldTip $nonAsciiFix $nonAsciiChanged)
        Assert-TrTrue ($own -contains $nonAsciiPath) 'triage-fix-own-paths' 'a modified non-ASCII upstream path is the fix''s own'
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'the fix''s own path is kept beside a non-ASCII path'
        Assert-TrEqual $own.Count 2 'triage-fix-own-paths' 'the non-ASCII path and the own path remain'

        # A mode-only change to an upstream path is the fix's own.
        $modeDir = Join-Path $ownRoot 'mode'
        [void](Initialize-OwnRepo $modeDir)
        & git -C $modeDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $modeDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $modeDir add -- branch.txt
        & git -C $modeDir commit -q -m 'branch commit'
        $modeOldTip = ((& git -C $modeDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $modeDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $modeDir 'scripts') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $modeDir 'scripts/mode.sh') -Value 'echo' -Encoding utf8
        & git -C $modeDir add -- scripts/mode.sh
        & git -C $modeDir commit -q -m 'upstream mode'
        $modeMain = ((& git -C $modeDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $modeDir update-ref refs/remotes/origin/main $modeMain
        & git -C $modeDir checkout -q feat/own
        & git -C $modeDir merge -q --no-commit --no-ff origin/main 2>$null
        & git -C $modeDir update-index --chmod=+x -- scripts/mode.sh
        Set-Content -LiteralPath (Join-Path $modeDir 'own.txt') -Value 'own' -Encoding utf8
        & git -C $modeDir add -- own.txt
        & git -C $modeDir commit -q -m 'merge and chmod upstream path'
        $modeFix = ((& git -C $modeDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $modeChanged = @(Get-OwnChangedPaths $modeDir $modeOldTip $modeFix)
        $script:RepoRoot = $modeDir
        $own = @(Get-TriageFixOwnPaths $modeOldTip $modeFix $modeChanged)
        Assert-TrTrue ($own -contains 'scripts/mode.sh') 'triage-fix-own-paths' 'a mode-only change to an upstream path is the fix''s own'
        Assert-TrTrue ($own -contains 'own.txt') 'triage-fix-own-paths' 'the fix''s own path is kept beside a mode-only change'
        Assert-TrEqual $own.Count 2 'triage-fix-own-paths' 'the mode-only path and the own path remain'

        # A merge resolution that deletes an upstream path is invisible in
        # diff OldTip..Commit; it is still the fix's own path.
        $deleteDir = Join-Path $ownRoot 'delete'
        [void](Initialize-OwnRepo $deleteDir)
        & git -C $deleteDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $deleteDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $deleteDir add -- branch.txt
        & git -C $deleteDir commit -q -m 'branch commit'
        $deleteOldTip = ((& git -C $deleteDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $deleteDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $deleteDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $deleteDir 'docs/test-specs/x.md') -Value 'upstream' -Encoding utf8
        & git -C $deleteDir add -- docs/test-specs/x.md
        & git -C $deleteDir commit -q -m 'upstream'
        $deleteMain = ((& git -C $deleteDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $deleteDir update-ref refs/remotes/origin/main $deleteMain
        & git -C $deleteDir checkout -q feat/own
        & git -C $deleteDir merge -q --no-commit --no-ff origin/main 2>$null
        & git -C $deleteDir rm -q -f -- docs/test-specs/x.md
        & git -C $deleteDir commit -q -m 'merge and delete upstream path'
        $deleteFix = ((& git -C $deleteDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $deleteChanged = @(Get-OwnChangedPaths $deleteDir $deleteOldTip $deleteFix)
        Assert-TrEqual $deleteChanged.Count 0 'triage-fix-own-paths' 'a merge resolution that deletes an upstream path is invisible in the net diff'
        $script:RepoRoot = $deleteDir
        $own = @(Get-TriageFixOwnPaths $deleteOldTip $deleteFix $deleteChanged)
        Assert-TrTrue ($own -contains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'a merge resolution that deletes an upstream path is the fix''s own'
        Assert-TrEqual $own.Count 1 'triage-fix-own-paths' 'only the deleted upstream path remains'
        # End to end: the empty net diff plus the non-empty own paths reaches
        # the forbidden-path check instead of "the fix changed no files".
        $deleteTask = [pscustomobject]@{ id = 'delete-fix'; branch = 'feat/own'; stage = 'pr_open' }
        $deleteVerdict = [pscustomobject]@{ Action = 'fix'; Commit = $deleteFix; Gate = 'runner-verifies'; Reason = 'r'; Evidence = 'e' }
        $deleteRefusal = Get-TriageFixRefusal $deleteTask $deleteVerdict $deleteOldTip $deleteFix $deleteChanged $true $true $true $true $own
        Assert-TrTrue ($deleteRefusal -like 'fix touches a forbidden path: docs/test-specs/x.md*') 'triage-fix-own-paths' ("a merge-resolution delete of a forbidden path is refused by the forbidden-path check; got: $deleteRefusal")

        # Merging an old ancestor of origin/main whose forbidden path was
        # deleted at the origin/main tip keeps the re-added path as own.
        $ancestorDir = Join-Path $ownRoot 'ancestor'
        [void](Initialize-OwnRepo $ancestorDir)
        & git -C $ancestorDir checkout -q -b feat/own
        Set-Content -LiteralPath (Join-Path $ancestorDir 'branch.txt') -Value 'branch' -Encoding utf8
        & git -C $ancestorDir add -- branch.txt
        & git -C $ancestorDir commit -q -m 'branch commit'
        $ancestorOldTip = ((& git -C $ancestorDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ancestorDir checkout -q main
        New-Item -ItemType Directory -Path (Join-Path $ancestorDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $ancestorDir 'docs/test-specs/x.md') -Value 'upstream' -Encoding utf8
        & git -C $ancestorDir add -- docs/test-specs/x.md
        & git -C $ancestorDir commit -q -m 'upstream adds forbidden path'
        $ancestorMain = ((& git -C $ancestorDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ancestorDir rm -q -- docs/test-specs/x.md
        & git -C $ancestorDir commit -q -m 'upstream deletes forbidden path'
        $ancestorTip = ((& git -C $ancestorDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $ancestorDir update-ref refs/remotes/origin/main $ancestorTip
        & git -C $ancestorDir checkout -q feat/own
        & git -C $ancestorDir merge -q --no-commit --no-ff $ancestorMain 2>$null
        & git -C $ancestorDir commit -q -m 'merge old upstream ancestor'
        $ancestorFix = ((& git -C $ancestorDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $ancestorChanged = @(Get-OwnChangedPaths $ancestorDir $ancestorOldTip $ancestorFix)
        $script:RepoRoot = $ancestorDir
        $own = @(Get-TriageFixOwnPaths $ancestorOldTip $ancestorFix $ancestorChanged)
        Assert-TrTrue ($own -contains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'merging an ancestor of origin/main keeps a path origin/main deleted as own'
        Assert-TrEqual $own.Count 1 'triage-fix-own-paths' 'only the re-added forbidden path remains'

        # A rename of a forbidden path lists both the old and new paths
        # (--no-renames), so the forbidden old path is not hidden.
        $renameDir = Join-Path $ownRoot 'rename'
        [void](Initialize-OwnRepo $renameDir)
        & git -C $renameDir checkout -q -b feat/own
        New-Item -ItemType Directory -Path (Join-Path $renameDir 'docs/test-specs') -Force | Out-Null
        Set-Content -LiteralPath (Join-Path $renameDir 'docs/test-specs/x.md') -Value 'forbidden' -Encoding utf8
        & git -C $renameDir add -- docs/test-specs/x.md
        & git -C $renameDir commit -q -m 'branch forbidden path'
        $renameOldTip = ((& git -C $renameDir rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $renameDir mv -- docs/test-specs/x.md docs/foo.md
        & git -C $renameDir commit -q -m 'rename forbidden path'
        $renameFix = ((& git -C $renameDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $renameChanged = @(Get-OwnChangedPaths $renameDir $renameOldTip $renameFix)
        Assert-TrTrue ($renameChanged -contains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'a rename lists the forbidden old path'
        Assert-TrTrue ($renameChanged -contains 'docs/foo.md') 'triage-fix-own-paths' 'a rename lists the new path'
        $script:RepoRoot = $renameDir
        $own = @(Get-TriageFixOwnPaths $renameOldTip $renameFix $renameChanged)
        Assert-TrTrue ($own -contains 'docs/test-specs/x.md') 'triage-fix-own-paths' 'the renamed forbidden path stays the fix''s own'
        Assert-TrTrue ($own -contains 'docs/foo.md') 'triage-fix-own-paths' 'the rename target stays the fix''s own'
    } finally {
        $script:RepoRoot = $savedRepoRoot
        if (Test-Path -LiteralPath $ownRoot) { Remove-Item -LiteralPath $ownRoot -Recurse -Force -ErrorAction SilentlyContinue }
    }
    Write-Host 'PASS triage-fix-own-paths'

    # --- triage-brief-agent (role boundary) --------------------------------
    # The recovery brief limits direct architect/triage repair to scripts/,
    # docs/, and configuration; driver, mock, and sample code go through
    # task-coder. Appended after the existing cases so a red boundary does not
    # skip them.
    $boundaryBrief = Build-ArchitectRecoveryBrief $briefTask ''
    Assert-TrTrue ($boundaryBrief -match '(?m)^.*samples/.*task-coder.*$') 'triage-brief-agent' 'the recovery brief names task-coder for samples/'
    Assert-TrTrue ($boundaryBrief -match 'scripts/') 'triage-brief-agent' 'the recovery brief names the scripts/ limit'
    Assert-TrTrue ($boundaryBrief -match 'docs/') 'triage-brief-agent' 'the recovery brief names the docs/ limit'
    Write-Host 'PASS triage-brief-agent (role boundary)'

    # --- triage-repair-brief-agent -----------------------------------------
    $repairBriefTask = [pscustomobject]@{
        id = 'rb'; status = 'blocked'; stage = 'pr_open'; attempts = 2
        branch = 'feat/rb'; title = 'rb'; last_error = 'checks failed'
    }
    $repairBrief = Build-ArchitectRepairBrief $repairBriefTask '' 1
    Assert-TrTrue ($repairBrief -match '(?m)^.*samples/.*task-coder.*$') 'triage-repair-brief-agent' 'the repair brief names task-coder for samples/'
    Assert-TrTrue ($repairBrief -match 'scripts/') 'triage-repair-brief-agent' 'the repair brief names the scripts/ limit'
    Assert-TrTrue ($repairBrief -match 'docs/') 'triage-repair-brief-agent' 'the repair brief names the docs/ limit'
    Assert-TrTrue ($repairBrief -match 'review-fix-done') 'triage-repair-brief-agent' 'the repair brief instructs checkpointing review-fix-done so the repair commit is recorded'
    Write-Host 'PASS triage-repair-brief-agent'

    # --- triage-abandoned-verdict ------------------------------------------
    # A verdict that arrives after the task stopped needing triage is dropped.
    # When the task is no longer blocked, the drop is recorded so the commit or
    # action is not lost; a blocked-but-settled task is left alone so its
    # settling triage event stays last.
    function Invoke-AbandonCase($Fields, [string]$Kind, $VerdictFields) {
        $dir = Join-Path $script:RepoRoot ('.local\selftest-abandon-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $queuePath = Join-Path $dir 'tasks.json'
        @{ updated_at = (Get-UtcNow); tasks = @([pscustomobject]$Fields) } |
            ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $queuePath -Encoding utf8
        $savedQueuePath = $script:QueuePath
        $savedLogPath = $script:LogPath
        try {
            $script:QueuePath = $queuePath
            $script:LogPath = ''
            if ($Kind -eq 'fix') {
                Invoke-TriageFixVerdict ([string]$Fields.id) ([pscustomobject]$VerdictFields) '' ''
            } else {
                Invoke-TriageVerdict ([string]$Fields.id) ([pscustomobject]$VerdictFields) ''
            }
            Find-Task (Read-Queue) ([string]$Fields.id)
        } finally {
            $script:QueuePath = $savedQueuePath
            $script:LogPath = $savedLogPath
            Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    $record = Invoke-AbandonCase @{
        id = 'ab1'; status = 'pending'; stage = 'reviewed'; attempts = 0
        last_error = $null; branch = 'feat/ab1'
    } 'verdict' @{ Action = 'escalate'; Reason = 'late'; Evidence = 'e' }
    Assert-TrEqual $record.status 'pending' 'triage-abandoned-verdict' 'a late verdict leaves a pending task pending'
    Assert-TrEqual ([string]$record.progress[-1].event) 'triage-abandoned' 'triage-abandoned-verdict' 'a late verdict records triage-abandoned'
    Assert-TrEqual ([string]$record.progress[-1].detail) 'task is pending; escalate verdict dropped' 'triage-abandoned-verdict' 'the abandoned detail names the status and action'
    Assert-TrEqual (@($record.progress | Where-Object { [string]$_.event -eq 'triage' }).Count) 0 'triage-abandoned-verdict' 'a late verdict records no settling triage event'

    $record = Invoke-AbandonCase @{
        id = 'ab2'; status = 'pending'; stage = 'reviewed'; attempts = 0
        last_error = $null; branch = 'feat/ab2'
    } 'fix' @{ Action = 'fix'; Reason = 'late'; Evidence = 'e'; Commit = 'abc1234' }
    Assert-TrEqual $record.status 'pending' 'triage-abandoned-verdict' 'a late fix leaves a pending task pending'
    Assert-TrEqual ([string]$record.progress[-1].event) 'triage-fix-abandoned' 'triage-abandoned-verdict' 'a late fix records triage-fix-abandoned'
    Assert-TrEqual ([string]$record.progress[-1].detail) 'task is pending; fix dropped (commit abc1234)' 'triage-abandoned-verdict' 'the abandoned fix detail names the status and commit'

    $settledProgress = @(
        [pscustomobject]@{ at = 't'; event = 'triage'; detail = 'triage skip: settled' }
    )
    $record = Invoke-AbandonCase @{
        id = 'ab3'; status = 'blocked'; stage = 'reviewed'; attempts = 0
        last_error = 'x'; branch = 'feat/ab3'; progress = $settledProgress
    } 'verdict' @{ Action = 'skip'; Reason = 'late'; Evidence = 'e' }
    Assert-TrEqual $record.status 'blocked' 'triage-abandoned-verdict' 'a late verdict leaves a settled blocked task blocked'
    Assert-TrEqual @($record.progress).Count 1 'triage-abandoned-verdict' 'a late verdict on a settled blocked task records no new event'
    Assert-TrTrue (-not (Test-TaskNeedsTriage $record)) 'triage-abandoned-verdict' 'the settled task stays settled'

    $record = Invoke-AbandonCase @{
        id = 'ab4'; status = 'blocked'; stage = 'reviewed'; attempts = 0
        last_error = 'x'; branch = 'feat/ab4'; progress = $settledProgress
    } 'fix' @{ Action = 'fix'; Reason = 'late'; Evidence = 'e'; Commit = 'abc1234' }
    Assert-TrEqual @($record.progress).Count 1 'triage-abandoned-verdict' 'a late fix on a settled blocked task records no new event'
    Assert-TrTrue (-not (Test-TaskNeedsTriage $record)) 'triage-abandoned-verdict' 'the settled task stays settled after a late fix'
    Write-Host 'PASS triage-abandoned-verdict'

    # --- triage-operator-settlement ----------------------------------------
    # An operator -MarkReady records operator-fixed with the branch tip. If the
    # tip moves afterwards (for example a triage child merged origin/main), the
    # reviewer-tree guard blocks again; the runner must not spawn another child
    # and must tell the operator to re-run -MarkReady with the current tip.
    $settleDir = Join-Path $script:RepoRoot ('.local\selftest-settle-' + [guid]::NewGuid().ToString('N'))
    $savedRepoRoot = $script:RepoRoot
    $savedQueuePath = $script:QueuePath
    $savedLogPath = $script:LogPath
    $savedTriageEnabled = $script:TriageEnabled
    $savedDrainRequested = $script:DrainRequested
    $savedInterruptCount = $script:InterruptCount
    try {
        New-Item -ItemType Directory -Force -Path $settleDir | Out-Null
        & git -C $settleDir init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $settleDir 'base.txt') -Value 'base' -Encoding utf8
        & git -C $settleDir add -- base.txt
        & git -C $settleDir commit -q -m 'base'
        & git -C $settleDir checkout -q -b feat/settle
        Set-Content -LiteralPath (Join-Path $settleDir 'one.txt') -Value 'one' -Encoding utf8
        & git -C $settleDir add -- one.txt
        & git -C $settleDir commit -q -m 'reviewed tip'
        $settleCommit = ((& git -C $settleDir rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $settleDir 'two.txt') -Value 'two' -Encoding utf8
        & git -C $settleDir add -- two.txt
        & git -C $settleDir commit -q -m 'moved after mark-ready'
        $settleTip = ((& git -C $settleDir rev-parse HEAD) | Select-Object -First 1).Trim()
        $script:RepoRoot = $settleDir

        $settleTask = [pscustomobject]@{
            id = 'settle'; status = 'blocked'; stage = 'reviewed'; attempts = 0
            branch = 'feat/settle'; last_error = ('reviewer tree changed during review: tip {0} -> {1}' -f $settleCommit, $settleTip)
            progress = @(
                [pscustomobject]@{ at = 't'; event = 'reviewer-start'; detail = 'reviewer'; tip = $settleCommit; status = '' },
                [pscustomobject]@{ at = 't'; event = 'operator-fixed'; detail = 'operator: ready'; commit = $settleCommit },
                [pscustomobject]@{ at = 't'; event = 'reviewer-tree-violation'; detail = 'reviewer tree changed during review' }
            )
        }
        $settlement = Get-TriageOperatorSettlement $settleTask
        $expectedSettlement = 'operator-fixed commit {0} is an ancestor of tip {1}; re-run -MarkReady settle with the current tip' -f $settleCommit.Substring(0, 12), $settleTip.Substring(0, 12)
        Assert-TrEqual $settlement $expectedSettlement 'triage-operator-settlement' 'the reviewer-tree block with a moved tip names the re-mark-ready instruction'

        $otherBlock = [pscustomobject]@{
            id = 'other'; status = 'blocked'; stage = 'pr_open'; attempts = 0
            branch = 'feat/settle'; last_error = 'PR #1 checks failed: Build FAILURE'
            progress = $settleTask.progress
        }
        Assert-TrEqual (Get-TriageOperatorSettlement $otherBlock) '' 'triage-operator-settlement' 'a checks-failed block is not an operator settlement'

        $noOperator = [pscustomobject]@{
            id = 'noop'; status = 'blocked'; stage = 'reviewed'; attempts = 0
            branch = 'feat/settle'; last_error = $settleTask.last_error
            progress = @([pscustomobject]@{ at = 't'; event = 'reviewer-tree-violation'; detail = 'x' })
        }
        Assert-TrEqual (Get-TriageOperatorSettlement $noOperator) '' 'triage-operator-settlement' 'a reviewer-tree block without operator-fixed is not a settlement'

        $sameTip = [pscustomobject]@{
            id = 'same'; status = 'blocked'; stage = 'reviewed'; attempts = 0
            branch = 'feat/settle'; last_error = $settleTask.last_error
            progress = @([pscustomobject]@{ at = 't'; event = 'operator-fixed'; detail = 'operator: ready'; commit = $settleTip })
        }
        Assert-TrEqual (Get-TriageOperatorSettlement $sameTip) '' 'triage-operator-settlement' 'an unchanged tip is not a settlement'

        $unrelated = [pscustomobject]@{
            id = 'unrel'; status = 'blocked'; stage = 'reviewed'; attempts = 0
            branch = 'feat/settle'; last_error = $settleTask.last_error
            progress = @([pscustomobject]@{ at = 't'; event = 'operator-fixed'; detail = 'operator: ready'; commit = ('0' * 40) })
        }
        Assert-TrEqual (Get-TriageOperatorSettlement $unrelated) '' 'triage-operator-settlement' 'a non-ancestor operator-fixed commit is not a settlement'

        $settleQueueDir = Join-Path $settleDir 'queue'
        New-Item -ItemType Directory -Force -Path $settleQueueDir | Out-Null
        $script:QueuePath = Join-Path $settleQueueDir 'tasks.json'
        $script:LogPath = ''
        $script:TriageEnabled = $true
        $script:DrainRequested = $false
        $script:InterruptCount = 0
        @{ updated_at = (Get-UtcNow); tasks = @($settleTask) } |
            ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $script:QueuePath -Encoding utf8
        Invoke-TriageForTask 'settle'
        $record = Find-Task (Read-Queue) 'settle'
        Assert-TrEqual $record.status 'blocked' 'triage-operator-settlement' 'the task stays blocked'
        Assert-TrEqual ([string]$record.progress[-1].event) 'triage' 'triage-operator-settlement' 'a settling triage event is recorded'
        Assert-TrTrue (([string]$record.progress[-1].detail) -like 'triage escalate: operator-fixed commit *; re-run -MarkReady settle with the current tip') 'triage-operator-settlement' 'the settling detail carries the re-mark-ready instruction'
        Assert-TrTrue (-not (Test-TaskNeedsTriage $record)) 'triage-operator-settlement' 'the settled task is not triaged again'
    } finally {
        $script:RepoRoot = $savedRepoRoot
        $script:QueuePath = $savedQueuePath
        $script:LogPath = $savedLogPath
        $script:TriageEnabled = $savedTriageEnabled
        $script:DrainRequested = $savedDrainRequested
        $script:InterruptCount = $savedInterruptCount
        Remove-Item -LiteralPath $settleDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host 'PASS triage-operator-settlement'

    # --- triage-child-abort ------------------------------------------------
    # A running triage child is killed as soon as the task stops needing
    # triage: pending, done, removed, operator-blocked, or settled.
    $abortBlocked = [pscustomobject]@{ id = 'a'; status = 'blocked'; stage = 'pr_open'; last_error = 'checks failed' }
    Assert-TrTrue (-not (Test-TriageChildAborted $abortBlocked)) 'triage-child-abort' 'a blocked task awaiting triage keeps the child running'
    $abortPending = [pscustomobject]@{ id = 'a'; status = 'pending'; stage = 'reviewed'; last_error = $null }
    Assert-TrTrue (Test-TriageChildAborted $abortPending) 'triage-child-abort' 'a pending task aborts the child'
    $abortDone = [pscustomobject]@{ id = 'a'; status = 'done'; stage = 'merged'; last_error = $null }
    Assert-TrTrue (Test-TriageChildAborted $abortDone) 'triage-child-abort' 'a done task aborts the child'
    $abortSettled = [pscustomobject]@{
        id = 'a'; status = 'blocked'; stage = 'pr_open'; last_error = 'x'
        progress = @([pscustomobject]@{ event = 'triage'; detail = 'triage skip: x' })
    }
    Assert-TrTrue (Test-TriageChildAborted $abortSettled) 'triage-child-abort' 'a settled blocked task aborts the child'
    $abortOperator = [pscustomobject]@{ id = 'a'; status = 'blocked'; stage = 'pr_open'; last_error = 'operator block: x' }
    Assert-TrTrue (Test-TriageChildAborted $abortOperator) 'triage-child-abort' 'an operator block aborts the child'
    Assert-TrTrue (Test-TriageChildAborted $null) 'triage-child-abort' 'a removed task aborts the child'
    Write-Host 'PASS triage-child-abort'
}

function Invoke-FixtureFreezeSelfTests {
    function Assert-FfTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-FfEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function New-FfRepo([string]$Path, [switch]$Violation) {
        New-Item -ItemType Directory -Path $Path -Force | Out-Null
        & git -C $Path init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $Path 'base.txt') -Value 'base' -Encoding utf8
        & git -C $Path add -- base.txt
        & git -C $Path commit -q -m 'base'
        $base = ((& git -C $Path rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $Path 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $Path add -- fixture.txt
        & git -C $Path commit -q -m 'fixture commit'
        $fixture = ((& git -C $Path rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $Path 'impl.txt') -Value 'impl' -Encoding utf8
        & git -C $Path add -- impl.txt
        & git -C $Path commit -q -m 'implementation'
        $head = ((& git -C $Path rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $Path checkout -q -b feat/ff
        if ($Violation) {
            $expectedDir = Join-Path $Path 'test-data\expected'
            New-Item -ItemType Directory -Path $expectedDir -Force | Out-Null
            Set-Content -LiteralPath (Join-Path $expectedDir 'function-baselines.json') -Value '{}' -Encoding utf8
            & git -C $Path add -- test-data/expected/function-baselines.json
            & git -C $Path commit -q -m 'baseline change'
        }
        [pscustomobject]@{ Base = $base; Fixture = $fixture; Head = $head }
    }

    function New-FfTask([string]$Id, [string]$Stage, [object[]]$Progress) {
        [pscustomobject]@{
            id = $Id; title = $Id; status = 'claimed'; stage = $Stage; attempts = 1; queue = 1
            branch = 'feat/ff'; claimed_at = '2026-12-12T00:00:00Z'; claimed_by_pid = 1234
            last_error = $null; notes = ''; progress = @($Progress)
        }
    }

    function Write-FfQueue([object[]]$Tasks) {
        $queue = [pscustomobject]@{
            version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @($Tasks)
        }
        Set-Content -LiteralPath $QueuePath -Value ($queue | ConvertTo-Json -Depth 12) -Encoding utf8
    }

    # A temp repo with a bare origin and a .github/CODEOWNERS that can differ
    # between origin/main (the protected base) and the checked-out task branch.
    function New-CodeOwnersDeliveryRepo {
        param(
            [string]$Path,
            [bool]$MainHasCodeOwners = $true,
            [string]$MainCodeOwners = '',
            [string]$BranchAction = 'keep',
            [string]$BranchCodeOwners = ''
        )
        $origin = $Path + '-origin.git'
        & git init --bare -q $origin 2>$null
        New-Item -ItemType Directory -Path $Path -Force | Out-Null
        & git -C $Path init -q -b main 2>$null
        Set-Content -LiteralPath (Join-Path $Path 'base.txt') -Value 'base' -Encoding utf8
        if ($MainHasCodeOwners) {
            New-Item -ItemType Directory -Path (Join-Path $Path '.github') -Force | Out-Null
            Set-Content -LiteralPath (Join-Path $Path '.github\CODEOWNERS') -Value $MainCodeOwners -Encoding utf8
        }
        & git -C $Path add -A
        & git -C $Path commit -q -m 'base'
        Set-Content -LiteralPath (Join-Path $Path 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $Path add -- fixture.txt
        & git -C $Path commit -q -m 'fixture commit'
        $fixture = ((& git -C $Path rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $Path remote add origin $origin
        & git -C $Path push -q -u origin main 2>$null
        & git -C $Path checkout -q -b feat/ff
        Set-Content -LiteralPath (Join-Path $Path 'impl.txt') -Value 'impl' -Encoding utf8
        & git -C $Path add -- impl.txt
        & git -C $Path commit -q -m 'implementation'
        if ($BranchAction -eq 'replace') {
            New-Item -ItemType Directory -Path (Join-Path $Path '.github') -Force | Out-Null
            Set-Content -LiteralPath (Join-Path $Path '.github\CODEOWNERS') -Value $BranchCodeOwners -Encoding utf8
            & git -C $Path add -- .github/CODEOWNERS
            & git -C $Path commit -q -m 'branch codeowners'
        }
        # The PR exists before delivery, so its branch is already pushed.
        & git -C $Path push -q -u origin feat/ff 2>$null
        $head = ((& git -C $Path rev-parse HEAD) | Select-Object -First 1).Trim()
        [pscustomobject]@{ Origin = $origin; Fixture = $fixture; Head = $head }
    }

    function Invoke-CodeOwnersDeliveryCase {
        param(
            [string]$Name,
            [string]$RepoPath,
            [object]$RepoInfo,
            [string[]]$ChangedPaths,
            [int]$PrNumber = 30
        )
        $script:RepoRoot = $RepoPath
        Set-Content -LiteralPath $env:FAKE_GH_DIFF_FILE -Value ($ChangedPaths -join "`r`n") -Encoding utf8
        Set-Content -LiteralPath $env:FAKE_GH_LOG -Value '' -Encoding ascii
        $task = New-FfTask $Name 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $RepoInfo.Fixture },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $RepoInfo.Head; status = '' }
        )
        $task | Add-Member -NotePropertyName pr -NotePropertyValue ('https://github.com/flex-connect/flex-odbc/pull/' + $PrNumber) -Force
        Write-FfQueue @($task)
        $delivery = Invoke-Delivery $Name
        $current = Find-Task (Read-Queue) $Name
        $calls = @()
        if (Test-Path -LiteralPath $env:FAKE_GH_LOG) {
            $calls = @(Get-Content -LiteralPath $env:FAKE_GH_LOG | Where-Object { $_ })
        }
        [pscustomobject]@{ Delivery = $delivery; Task = $current; Calls = $calls }
    }

    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-ff-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp -Force | Out-Null
    $savedRepoRoot = $script:RepoRoot
    $savedQueuePath = $QueuePath
    $savedPathEnv = $env:PATH
    $savedClaudePath = $script:ClaudePath
    $savedLogPath = $script:LogPath
    $savedReloadCheckPending = $script:ReloadCheckPending
    $savedFakeGhLog = $env:FAKE_GH_LOG
    $savedFakeGhDiff = $env:FAKE_GH_DIFF_FILE
    try {
        $repo = Join-Path $temp 'repo'
        $info = New-FfRepo $repo
        $violationRepo = Join-Path $temp 'violation'
        $violationInfo = New-FfRepo $violationRepo -Violation
        $script:RepoRoot = $repo
        $QueuePath = Join-Path $temp 'tasks.json'

        # --- reviewer-tree-unchanged ----------------------------------------
        $noEvent = New-FfTask 'no-event' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture }
        )
        $r = Test-ReviewerTreeUnchanged $noEvent $repo
        Assert-FfTrue ($r.Ok -and $r.Skipped -and $r.Reason -eq 'no reviewer-start') 'reviewer-tree-no-event' ("expected skipped/ok; got Ok=$($r.Ok) Skipped=$($r.Skipped) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-no-event'

        $match = New-FfTask 'match' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $match $repo
        Assert-FfTrue ($r.Ok -and -not $r.Skipped) 'reviewer-tree-match' ("expected ok; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-match'

        $tipChanged = New-FfTask 'tip-changed' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Base; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $tipChanged $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq ("tip {0} -> {1}" -f $info.Base, $info.Head)) 'reviewer-tree-tip-changed' ("expected tip diff; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-tip-changed'

        Set-Content -LiteralPath (Join-Path $repo 'dirty.txt') -Value 'dirty' -Encoding utf8
        $untrackedTask = New-FfTask 'untracked' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $untrackedTask $repo
        Assert-FfTrue ($r.Ok -and -not $r.Skipped) 'reviewer-tree-untracked-ignored' ("expected ok; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Remove-Item -LiteralPath (Join-Path $repo 'dirty.txt') -Force
        Write-Host 'PASS reviewer-tree-untracked-ignored'

        Set-Content -LiteralPath (Join-Path $repo 'impl.txt') -Value 'changed' -Encoding utf8
        $statusChanged = New-FfTask 'status-changed' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $statusChanged $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'working tree changed during review') 'reviewer-tree-status-changed' ("expected status diff; got Ok=$($r.Ok) Reason=$($r.Reason)")
        & git -C $repo checkout -- impl.txt
        Write-Host 'PASS reviewer-tree-status-changed'

        $missingTip = New-FfTask 'missing-tip' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $missingTip $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'reviewer-start has no recorded tip/status') 'reviewer-tree-missing-fields' ("missing tip: Ok=$($r.Ok) Reason=$($r.Reason)")
        $missingStatus = New-FfTask 'missing-status' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head }
        )
        $r = Test-ReviewerTreeUnchanged $missingStatus $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'reviewer-start has no recorded tip/status') 'reviewer-tree-missing-fields' ("missing status: Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-missing-fields'

        $lastWins = New-FfTask 'last-wins' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'first'; tip = $info.Base; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'second'; tip = $info.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $lastWins $repo
        Assert-FfTrue $r.Ok 'reviewer-tree-last-wins' ("last matching event should win; got Ok=$($r.Ok) Reason=$($r.Reason)")
        $lastWinsBad = New-FfTask 'last-wins-bad' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'first'; tip = $info.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'second'; tip = $info.Base; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $lastWinsBad $repo
        Assert-FfTrue (-not $r.Ok) 'reviewer-tree-last-wins' ("last changed event should win; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-last-wins'

        $unresolvableBranch = New-FfTask 'unresolvable-branch' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        $unresolvableBranch.branch = 'feat/missing'
        $r = Test-ReviewerTreeUnchanged $unresolvableBranch $repo
        Assert-FfTrue ((-not $r.Ok) -and (-not $r.Skipped) -and $r.Reason -eq "cannot resolve task branch 'feat/missing'") 'reviewer-tree-unresolvable-branch' ("expected unresolvable branch; got Ok=$($r.Ok) Skipped=$($r.Skipped) Reason=$($r.Reason)")
        $missingBranch = New-FfTask 'missing-branch' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        $missingBranch.PSObject.Properties.Remove('branch')
        $r = Test-ReviewerTreeUnchanged $missingBranch $repo
        Assert-FfTrue ((-not $r.Ok) -and (-not $r.Skipped) -and $r.Reason -eq "cannot resolve task branch ''") 'reviewer-tree-missing-branch' ("expected missing branch; got Ok=$($r.Ok) Skipped=$($r.Skipped) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-unresolvable-branch'

        # --- fixture-freeze-for-task ----------------------------------------
        $okTask = New-FfTask 'ff-ok' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture }
        )
        $r = Test-FixtureFreezeForTask $okTask $repo
        Assert-FfTrue $r.Ok 'fixture-freeze-ok' ("expected ok; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-ok'

        $noCommit = New-FfTask 'ff-no-commit' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture' }
        )
        $r = Test-FixtureFreezeForTask $noCommit $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'no recorded fixture commit (fixture-committed event has no commit)') 'fixture-freeze-no-commit' ("expected fail closed; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-no-commit'

        # A tooling fix task skips the tester and fixture stages, so it has no
        # fixture-committed event. The guard must not block its delivery.
        $toolingTask = New-FfTask 'ff-tooling' 'reviewed' @()
        $toolingTask | Add-Member -NotePropertyName tooling_fix_for -NotePropertyValue 'origin-task'
        $r = Test-FixtureFreezeForTask $toolingTask $repo
        Assert-FfTrue ($r.Ok -and $r.Skipped) 'fixture-freeze-tooling-skip' ("expected skipped/ok; got Ok=$($r.Ok) Skipped=$($r.Skipped) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-tooling-skip'

        # A task whose declared touches overlap no frozen path (for example an
        # ADR task touching only docs/adr/) has no fixture commit to freeze.
        $adrTask = New-FfTask 'ff-adr' 'reviewed' @()
        $adrTask | Add-Member -NotePropertyName touches -NotePropertyValue @('docs/adr/')
        $r = Test-FixtureFreezeForTask $adrTask $repo
        Assert-FfTrue ($r.Ok -and $r.Skipped -and $r.Reason -eq 'task touches no frozen path') 'fixture-freeze-no-frozen-touch' ("expected skipped/ok; got Ok=$($r.Ok) Skipped=$($r.Skipped) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-no-frozen-touch'

        # A touch that overlaps a frozen path still requires a fixture commit.
        foreach ($frozenCase in @(
                @{ Name = 'spec'; Touches = @('docs/test-specs/phase-3/') },
                @{ Name = 'broad-docs'; Touches = @('docs/') },
                @{ Name = 'baseline'; Touches = @('test-data/expected/function-baselines.json') },
                @{ Name = 'scenario'; Touches = @('tools/sqlserver-baseline/Scenarios/Foo.cs') },
                @{ Name = 'dot-slash'; Touches = @('./docs/test-specs/') },
                @{ Name = 'double-slash'; Touches = @('docs//test-specs/') },
                @{ Name = 'parent-segment'; Touches = @('docs/../test-data/expected/') },
                @{ Name = 'empty'; Touches = @() }
            )) {
            $frozenTask = New-FfTask ("ff-frozen-" + $frozenCase.Name) 'reviewed' @()
            $frozenTask | Add-Member -NotePropertyName touches -NotePropertyValue @($frozenCase.Touches)
            $r = Test-FixtureFreezeForTask $frozenTask $repo
            Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'no recorded fixture commit (fixture-committed event has no commit)') ("fixture-freeze-frozen-touch-" + $frozenCase.Name) ("expected fail closed; got Ok=$($r.Ok) Reason=$($r.Reason)")
        }
        Write-Host 'PASS fixture-freeze-frozen-touch'

        # A recorded fixture commit always runs the freeze check, even when the
        # declared touches overlap no frozen path.
        $adrViolation = New-FfTask 'ff-adr-violation' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $violationInfo.Fixture }
        )
        $adrViolation | Add-Member -NotePropertyName touches -NotePropertyValue @('docs/adr/')
        $r = Test-FixtureFreezeForTask $adrViolation $violationRepo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -match '^fixture freeze: test-data/expected/function-baselines\.json changed after fixture commit') 'fixture-freeze-recorded-commit' ("expected violation reason; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-recorded-commit'

        # The runner's frozen-prefix list must match check-fixture-freeze.ps1.
        $freezeScriptText = Get-Content -LiteralPath (Join-Path $script:ScriptRoot 'check-fixture-freeze.ps1') -Raw
        $prefixMatch = [regex]::Match($freezeScriptText, '(?s)\$script:FrozenPrefixes\s*=\s*@\((.*?)\)')
        Assert-FfTrue $prefixMatch.Success 'fixture-freeze-prefix-list' 'check-fixture-freeze.ps1 defines $script:FrozenPrefixes'
        $scriptPrefixes = @([regex]::Matches($prefixMatch.Groups[1].Value, "'([^']+)'") | ForEach-Object { $_.Groups[1].Value })
        Assert-FfEqual ((Get-FixtureFrozenPrefixes) -join ',') ($scriptPrefixes -join ',') 'fixture-freeze-prefix-list' 'the runner frozen prefixes match check-fixture-freeze.ps1'
        Write-Host 'PASS fixture-freeze-prefix-list'

        $noEvent = New-FfTask 'ff-no-event' 'reviewed' @()
        $r = Test-FixtureFreezeForTask $noEvent $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'no recorded fixture commit (fixture-committed event has no commit)') 'fixture-freeze-no-event' ("expected fail closed; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-no-event'

        $violationTask = New-FfTask 'ff-violation' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $violationInfo.Fixture }
        )
        $r = Test-FixtureFreezeForTask $violationTask $violationRepo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -match '^fixture freeze: test-data/expected/function-baselines\.json changed after fixture commit') 'fixture-freeze-violation' ("expected violation reason; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-violation'

        $unresolvableFreeze = New-FfTask 'ff-unresolvable-branch' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture }
        )
        $unresolvableFreeze.branch = 'feat/missing'
        $r = Test-FixtureFreezeForTask $unresolvableFreeze $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq "cannot resolve task branch 'feat/missing'") 'fixture-freeze-unresolvable-branch' ("expected unresolvable branch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        $missingFreeze = New-FfTask 'ff-missing-branch' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture }
        )
        $missingFreeze.PSObject.Properties.Remove('branch')
        $r = Test-FixtureFreezeForTask $missingFreeze $repo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq "cannot resolve task branch ''") 'fixture-freeze-missing-branch' ("expected missing branch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS fixture-freeze-unresolvable-branch'

        # --- runner behavior: reviewed with a changed tree ------------------
        $reviewedDirty = New-FfTask 'reviewed-dirty' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        Write-FfQueue @($reviewedDirty)
        Set-Content -LiteralPath (Join-Path $repo 'base.txt') -Value 'changed' -Encoding utf8
        $delivery = Invoke-Delivery 'reviewed-dirty'
        $task = Find-Task (Read-Queue) 'reviewed-dirty'
        Assert-FfTrue ((-not $delivery.Ok) -and ([string]$delivery.Message).StartsWith('reviewer tree changed during review:')) 'runner-reviewed-dirty' ("expected reviewer-tree block; got Ok=$($delivery.Ok) Message=$($delivery.Message)")
        Assert-FfEqual $task.status 'blocked' 'runner-reviewed-dirty' 'the task is blocked'
        Assert-FfTrue (([string]$task.last_error).StartsWith('reviewer tree changed during review:')) 'runner-reviewed-dirty' ("last_error: $($task.last_error)")
        Assert-FfEqual ([string]$task.progress[-1].event) 'reviewer-tree-violation' 'runner-reviewed-dirty' 'the progress event is reviewer-tree-violation'
        Assert-FfTrue ($null -eq $task.claimed_at -and $null -eq $task.claimed_by_pid) 'runner-reviewed-dirty' 'the claim is cleared'
        Assert-FfTrue (-not ($task.PSObject.Properties['pr'] -and $task.pr)) 'runner-reviewed-dirty' 'no PR was opened'
        & git -C $repo checkout -- base.txt
        Write-Host 'PASS runner-reviewed-dirty'

        # --- runner behavior: reviewed with an unchanged tree ---------------
        $reviewedClean = New-FfTask 'reviewed-clean' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        Write-FfQueue @($reviewedClean)
        $guard = Test-DeliveryGuard 'reviewed-clean'
        $task = Find-Task (Read-Queue) 'reviewed-clean'
        Assert-FfTrue $guard.Ok 'runner-reviewed-clean' ("expected the guard to pass; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-FfEqual $task.status 'claimed' 'runner-reviewed-clean' 'the task is not blocked'
        Write-Host 'PASS runner-reviewed-clean'

        # --- runner behavior: tooling fix task with no fixture commit --------
        # A tooling fix task skips the fixture stage; the delivery guard must
        # not block it for a missing fixture commit.
        $toolingReviewed = New-FfTask 'tooling-reviewed' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        $toolingReviewed | Add-Member -NotePropertyName tooling_fix_for -NotePropertyValue 'origin-task'
        Write-FfQueue @($toolingReviewed)
        $guard = Test-DeliveryGuard 'tooling-reviewed'
        $task = Find-Task (Read-Queue) 'tooling-reviewed'
        Assert-FfTrue $guard.Ok 'runner-tooling-reviewed' ("expected the guard to pass; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-FfEqual $task.status 'claimed' 'runner-tooling-reviewed' 'the task is not blocked'
        Write-Host 'PASS runner-tooling-reviewed'

        # --- runner behavior: pr_open resumed with a changed tree -----------
        $prOpenDirty = New-FfTask 'pr-open-dirty' 'pr_open' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $info.Head; status = '' }
        )
        Write-FfQueue @($prOpenDirty)
        Set-Content -LiteralPath (Join-Path $repo 'base.txt') -Value 'changed' -Encoding utf8
        $delivery = Invoke-Delivery 'pr-open-dirty'
        $task = Find-Task (Read-Queue) 'pr-open-dirty'
        Assert-FfTrue ((-not $delivery.Ok) -and ([string]$delivery.Message).StartsWith('reviewer tree changed during review:')) 'runner-pr-open-dirty' ("expected reviewer-tree block; got Ok=$($delivery.Ok) Message=$($delivery.Message)")
        Assert-FfEqual $task.status 'blocked' 'runner-pr-open-dirty' 'the task is blocked'
        Assert-FfEqual ([string]$task.progress[-1].event) 'reviewer-tree-violation' 'runner-pr-open-dirty' 'the progress event is reviewer-tree-violation'
        & git -C $repo checkout -- base.txt
        Write-Host 'PASS runner-pr-open-dirty'

        # --- runner behavior: no reviewer-start proceeds --------------------
        $noReviewer = New-FfTask 'no-reviewer' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $info.Fixture }
        )
        Write-FfQueue @($noReviewer)
        $guard = Test-DeliveryGuard 'no-reviewer'
        $task = Find-Task (Read-Queue) 'no-reviewer'
        Assert-FfTrue $guard.Ok 'runner-no-reviewer' ("expected the guard to pass; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-FfEqual $task.status 'claimed' 'runner-no-reviewer' 'the task is not blocked'
        Write-Host 'PASS runner-no-reviewer'

        # --- runner behavior: fixture-freeze violation ----------------------
        $freezeViolation = New-FfTask 'freeze-violation' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $violationInfo.Fixture }
        )
        Write-FfQueue @($freezeViolation)
        $script:RepoRoot = $violationRepo
        $delivery = Invoke-Delivery 'freeze-violation'
        $task = Find-Task (Read-Queue) 'freeze-violation'
        Assert-FfTrue ((-not $delivery.Ok) -and ([string]$delivery.Message).StartsWith('fixture freeze:') -and (-not ([string]$delivery.Message).StartsWith('fixture freeze: fixture freeze:'))) 'runner-freeze-violation' ("expected fixture-freeze block with one prefix; got Ok=$($delivery.Ok) Message=$($delivery.Message)")
        Assert-FfEqual $task.status 'blocked' 'runner-freeze-violation' 'the task is blocked'
        Assert-FfTrue (([string]$task.last_error).StartsWith('fixture freeze:') -and (-not ([string]$task.last_error).StartsWith('fixture freeze: fixture freeze:'))) 'runner-freeze-violation' ("last_error: $($task.last_error)")
        Assert-FfEqual ([string]$task.progress[-1].event) 'fixture-freeze-blocked' 'runner-freeze-violation' 'the progress event is fixture-freeze-blocked'
        Write-Host 'PASS runner-freeze-violation'

        # --- runner behavior: task branch not checked out -------------------
        # The lane worktree can be left on another branch when delivery
        # resumes; the guard must evaluate the task branch, not the worktree
        # HEAD.
        $otherRepo = Join-Path $temp 'other-branch'
        $otherInfo = New-FfRepo $otherRepo
        & git -C $otherRepo checkout -q -b feat/other $otherInfo.Base
        $script:RepoRoot = $otherRepo
        $otherTask = New-FfTask 'other-branch' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $otherInfo.Fixture },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $otherInfo.Head; status = '' }
        )
        Write-FfQueue @($otherTask)
        $guard = Test-DeliveryGuard 'other-branch'
        $task = Find-Task (Read-Queue) 'other-branch'
        Assert-FfTrue $guard.Ok 'runner-other-branch' ("expected the guard to pass; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-FfEqual $task.status 'claimed' 'runner-other-branch' 'the task is not blocked'
        Write-Host 'PASS runner-other-branch'

        # --- runner behavior: dirty worktree on another branch --------------
        # The pre-delivery guard skips the status snapshot when the worktree
        # is on another branch; Invoke-Delivery checks out the task branch and
        # the post-checkout guard catches the dirty tree.
        $dirtyOtherTask = New-FfTask 'other-branch-dirty' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $otherInfo.Fixture },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $otherInfo.Head; status = '' }
        )
        Write-FfQueue @($dirtyOtherTask)
        Set-Content -LiteralPath (Join-Path $otherRepo 'base.txt') -Value 'changed' -Encoding utf8
        $guard = Test-DeliveryGuard 'other-branch-dirty'
        $task = Find-Task (Read-Queue) 'other-branch-dirty'
        Assert-FfTrue $guard.Ok 'runner-other-branch-dirty' ("expected the pre-delivery guard to pass; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-FfEqual $task.status 'claimed' 'runner-other-branch-dirty' 'the task is not blocked before checkout'
        $delivery = Invoke-Delivery 'other-branch-dirty'
        $task = Find-Task (Read-Queue) 'other-branch-dirty'
        Assert-FfTrue ((-not $delivery.Ok) -and ([string]$delivery.Message).StartsWith('reviewer tree changed during review:')) 'runner-other-branch-dirty' ("expected reviewer-tree block after checkout; got Ok=$($delivery.Ok) Message=$($delivery.Message)")
        Assert-FfEqual $task.status 'blocked' 'runner-other-branch-dirty' 'the task is blocked after checkout'
        Assert-FfEqual ([string]$task.progress[-1].event) 'reviewer-tree-violation' 'runner-other-branch-dirty' 'the progress event is reviewer-tree-violation'
        & git -C $otherRepo checkout -- base.txt
        Write-Host 'PASS runner-other-branch-dirty'

        # --- runner behavior: violation on the task branch while another branch is checked out
        $violationOtherRepo = Join-Path $temp 'violation-other'
        $violationOtherInfo = New-FfRepo $violationOtherRepo -Violation
        & git -C $violationOtherRepo checkout -q -b feat/other $violationOtherInfo.Base
        $script:RepoRoot = $violationOtherRepo
        $violationOtherTask = New-FfTask 'violation-other' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'fixture-committed'; detail = 'fixture'; commit = $violationOtherInfo.Fixture }
        )
        Write-FfQueue @($violationOtherTask)
        $guard = Test-DeliveryGuard 'violation-other'
        $task = Find-Task (Read-Queue) 'violation-other'
        Assert-FfTrue ((-not $guard.Ok) -and ([string]$guard.Message) -match 'test-data/expected/function-baselines\.json changed after fixture commit' -and (-not ([string]$guard.Message).StartsWith('fixture freeze: fixture freeze:'))) 'runner-violation-other-branch' ("expected fixture-freeze violation with one prefix; got Ok=$($guard.Ok) Message=$($guard.Message)")
        Assert-FfEqual $task.status 'blocked' 'runner-violation-other-branch' 'the task is blocked'
        Assert-FfEqual ([string]$task.progress[-1].event) 'fixture-freeze-blocked' 'runner-violation-other-branch' 'the progress event is fixture-freeze-blocked'
        Write-Host 'PASS runner-violation-other-branch'

        # --- runner behavior: triage fix after reviewer-start ----------------
        # A runner-recorded triage fix advances the branch tip past the last
        # reviewer-start snapshot. The guard accepts the gated fix commit.
        $triageFixRepo = Join-Path $temp 'triage-fix'
        $triageFixInfo = New-FfRepo $triageFixRepo
        Set-Content -LiteralPath (Join-Path $triageFixRepo 'fix.txt') -Value 'fix' -Encoding utf8
        & git -C $triageFixRepo add -- fix.txt
        & git -C $triageFixRepo commit -q -m 'triage fix'
        $triageFixTip = ((& git -C $triageFixRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $script:RepoRoot = $triageFixRepo
        $triageFixTask = New-FfTask 'triage-fix' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $triageFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'triage-fix'; detail = 'triage fix'; commit = $triageFixTip }
        )
        $r = Test-ReviewerTreeUnchanged $triageFixTask $triageFixRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-triage-fix' ("expected the gated fix commit to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-triage-fix'

        # A triage-fix event before the last reviewer-start does not bypass the
        # guard: the reviewer-start snapshot is newer.
        $staleFixTask = New-FfTask 'triage-fix-stale' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'triage-fix'; detail = 'triage fix'; commit = $triageFixTip },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $triageFixInfo.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $staleFixTask $triageFixRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-triage-fix-stale' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-triage-fix-stale'

        # A triage-fix event whose commit is not the branch tip still fails.
        Set-Content -LiteralPath (Join-Path $triageFixRepo 'later.txt') -Value 'later' -Encoding utf8
        & git -C $triageFixRepo add -- later.txt
        & git -C $triageFixRepo commit -q -m 'later commit'
        $r = Test-ReviewerTreeUnchanged $triageFixTask $triageFixRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-triage-fix-later' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-triage-fix-later'

        # A triage-fix commit that does not descend from the reviewed snapshot
        # (an amend or rebase) is refused even when it is the branch tip.
        $triageRewriteRepo = Join-Path $temp 'triage-fix-rewrite'
        $triageRewriteInfo = New-FfRepo $triageRewriteRepo
        & git -C $triageRewriteRepo checkout -q -b feat/triage-rewritten $triageRewriteInfo.Base
        Set-Content -LiteralPath (Join-Path $triageRewriteRepo 'rewritten.txt') -Value 'rewritten' -Encoding utf8
        & git -C $triageRewriteRepo add -- rewritten.txt
        & git -C $triageRewriteRepo commit -q -m 'rewritten triage fix'
        $triageRewrittenTip = ((& git -C $triageRewriteRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $triageRewriteTask = New-FfTask 'triage-fix-rewrite' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $triageRewriteInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'triage-fix'; detail = 'triage fix'; commit = $triageRewrittenTip }
        )
        $triageRewriteTask.branch = 'feat/triage-rewritten'
        $r = Test-ReviewerTreeUnchanged $triageRewriteTask $triageRewriteRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-triage-fix-non-descendant' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-triage-fix-non-descendant'

        # --- runner behavior: review-fix-done after reviewer-start ----------
        # A review-fix-done event recorded after the last reviewer-start
        # advances the branch tip past the reviewed snapshot.
        $reviewFixRepo = Join-Path $temp 'review-fix'
        $reviewFixInfo = New-FfRepo $reviewFixRepo
        Set-Content -LiteralPath (Join-Path $reviewFixRepo 'review-fix.txt') -Value 'fix' -Encoding utf8
        & git -C $reviewFixRepo add -- review-fix.txt
        & git -C $reviewFixRepo commit -q -m 'review fix'
        $reviewFixTip = ((& git -C $reviewFixRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $script:RepoRoot = $reviewFixRepo
        $reviewFixTask = New-FfTask 'review-fix-done' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass'; commit = $reviewFixTip }
        )
        $r = Test-ReviewerTreeUnchanged $reviewFixTask $reviewFixRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-review-fix-done' ("expected the recorded review-fix commit to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-done'

        # A delivery repair records architect-repair, then the repair architect
        # commits the fix and checkpoints review-fix-done (recording the commit)
        # before reviewed. The guard accepts the repair tip.
        $repairFlowTask = New-FfTask 'architect-repair-flow' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'architect-repair'; detail = 'architect repair 1/3: checks failed' },
            [pscustomobject]@{ at = '2026-12-12T00:02:00Z'; event = 'review-fix-done'; detail = 'architect: fixed; gate pass'; commit = $reviewFixTip }
        )
        $r = Test-ReviewerTreeUnchanged $repairFlowTask $reviewFixRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-architect-repair-flow' ("expected the repair fix commit to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-architect-repair-flow'

        # An operator fix outside the queue records operator-fixed with the
        # branch tip; the guard accepts it like a review-fix commit.
        $operatorFixedTask = New-FfTask 'operator-fixed-flow' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'architect-repair'; detail = 'architect repair 1/3: checks failed' },
            [pscustomobject]@{ at = '2026-12-12T00:02:00Z'; event = 'operator-fixed'; detail = 'operator: replayed onto main; gate pass'; commit = $reviewFixTip }
        )
        $r = Test-ReviewerTreeUnchanged $operatorFixedTask $reviewFixRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-operator-fixed-flow' ("expected the operator fix commit to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-operator-fixed-flow'

        # A stale runner's reviewer-tree-violation event recorded after the
        # review-fix-done does not invalidate the recorded fix commit: the
        # guard scans past the violation to the review-fix-done event.
        $violationReviewFixTask = New-FfTask 'review-fix-done-violation' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass'; commit = $reviewFixTip },
            [pscustomobject]@{ at = '2026-12-12T00:02:00Z'; event = 'reviewer-tree-violation'; detail = 'reviewer tree changed during review: tip old -> new' }
        )
        $r = Test-ReviewerTreeUnchanged $violationReviewFixTask $reviewFixRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-review-fix-done-violation' ("expected the recorded review-fix commit to pass after a violation event; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-done-violation'

        $legacyReviewFixTask = New-FfTask 'review-fix-done-legacy' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass' }
        )
        $r = Test-ReviewerTreeUnchanged $legacyReviewFixTask $reviewFixRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-review-fix-done-legacy' ("expected a descendant tip to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-done-legacy'

        $mismatchReviewFixTask = New-FfTask 'review-fix-done-mismatch' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass'; commit = $reviewFixInfo.Head }
        )
        $r = Test-ReviewerTreeUnchanged $mismatchReviewFixTask $reviewFixRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-review-fix-done-mismatch' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-done-mismatch'

        # A review-fix commit that does not descend from the reviewed snapshot
        # (an amend or rebase) is refused even when it is the branch tip.
        $rewriteRepo = Join-Path $temp 'review-fix-rewrite'
        $rewriteInfo = New-FfRepo $rewriteRepo
        & git -C $rewriteRepo checkout -q -b feat/rewritten $rewriteInfo.Base
        Set-Content -LiteralPath (Join-Path $rewriteRepo 'rewritten.txt') -Value 'rewritten' -Encoding utf8
        & git -C $rewriteRepo add -- rewritten.txt
        & git -C $rewriteRepo commit -q -m 'rewritten review fix'
        $rewrittenTip = ((& git -C $rewriteRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $rewriteTask = New-FfTask 'review-fix-rewrite' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $rewriteInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass'; commit = $rewrittenTip }
        )
        $rewriteTask.branch = 'feat/rewritten'
        $r = Test-ReviewerTreeUnchanged $rewriteTask $rewriteRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-review-fix-non-descendant' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-non-descendant'

        # A legacy review-fix-done with an unchanged tip must still run the
        # working-tree status check.
        $legacyDirtyRepo = Join-Path $temp 'review-fix-legacy-dirty'
        $legacyDirtyInfo = New-FfRepo $legacyDirtyRepo
        $legacyDirtyTask = New-FfTask 'review-fix-legacy-dirty' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $legacyDirtyInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass' }
        )
        Set-Content -LiteralPath (Join-Path $legacyDirtyRepo 'base.txt') -Value 'dirty' -Encoding utf8
        $r = Test-ReviewerTreeUnchanged $legacyDirtyTask $legacyDirtyRepo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'working tree changed during review') 'reviewer-tree-review-fix-legacy-dirty' ("expected a status mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        & git -C $legacyDirtyRepo checkout -- base.txt
        $legacyCleanTask = New-FfTask 'review-fix-legacy-clean' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $legacyDirtyInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass' }
        )
        $r = Test-ReviewerTreeUnchanged $legacyCleanTask $legacyDirtyRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-review-fix-legacy-clean' ("expected an unchanged clean tip to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-legacy-dirty'

        # A review-fix-done whose recorded commit equals the recorded tip does
        # not bypass the working-tree status check.
        $equalTipReviewRepo = Join-Path $temp 'review-fix-equal-tip-dirty'
        $equalTipReviewInfo = New-FfRepo $equalTipReviewRepo
        $equalTipReviewTask = New-FfTask 'review-fix-equal-tip-dirty' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $equalTipReviewInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass'; commit = $equalTipReviewInfo.Head }
        )
        Set-Content -LiteralPath (Join-Path $equalTipReviewRepo 'base.txt') -Value 'dirty' -Encoding utf8
        $r = Test-ReviewerTreeUnchanged $equalTipReviewTask $equalTipReviewRepo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'working tree changed during review') 'reviewer-tree-review-fix-equal-tip-dirty' ("expected a status mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        & git -C $equalTipReviewRepo checkout -- base.txt
        Write-Host 'PASS reviewer-tree-review-fix-equal-tip-dirty'

        # A triage-fix whose recorded commit equals the recorded tip does not
        # bypass the working-tree status check either.
        $equalTipTriageRepo = Join-Path $temp 'triage-fix-equal-tip-dirty'
        $equalTipTriageInfo = New-FfRepo $equalTipTriageRepo
        $equalTipTriageTask = New-FfTask 'triage-fix-equal-tip-dirty' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $equalTipTriageInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'triage-fix'; detail = 'triage fix'; commit = $equalTipTriageInfo.Head }
        )
        Set-Content -LiteralPath (Join-Path $equalTipTriageRepo 'base.txt') -Value 'dirty' -Encoding utf8
        $r = Test-ReviewerTreeUnchanged $equalTipTriageTask $equalTipTriageRepo
        Assert-FfTrue ((-not $r.Ok) -and $r.Reason -eq 'working tree changed during review') 'reviewer-tree-triage-fix-equal-tip-dirty' ("expected a status mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        & git -C $equalTipTriageRepo checkout -- base.txt
        Write-Host 'PASS reviewer-tree-triage-fix-equal-tip-dirty'

        # --- runner behavior: pr-link commit after reviewer-start ------------
        # The runner records the PR link in the closed tracking items after the
        # PR is open; the guard accepts that docs-only commit.
        $prLinkRepo = Join-Path $temp 'pr-link'
        $prLinkInfo = New-FfRepo $prLinkRepo
        Set-Content -LiteralPath (Join-Path $prLinkRepo 'pr-link.txt') -Value 'link' -Encoding utf8
        & git -C $prLinkRepo add -- pr-link.txt
        & git -C $prLinkRepo commit -q -m 'Record PR #42 in tracking items'
        $prLinkTip = ((& git -C $prLinkRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $script:RepoRoot = $prLinkRepo
        $prLinkTask = New-FfTask 'pr-link' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $prLinkInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'pr-link'; detail = 'recorded PR #42'; commit = $prLinkTip }
        )
        $r = Test-ReviewerTreeUnchanged $prLinkTask $prLinkRepo
        Assert-FfTrue $r.Ok 'reviewer-tree-pr-link' ("expected the PR-link commit to pass; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-pr-link'

        # A pr-link commit that does not descend from the reviewed snapshot is
        # refused even when it is the branch tip.
        $prLinkRewriteRepo = Join-Path $temp 'pr-link-rewrite'
        $prLinkRewriteInfo = New-FfRepo $prLinkRewriteRepo
        & git -C $prLinkRewriteRepo checkout -q -b feat/pr-link-rewritten $prLinkRewriteInfo.Base
        Set-Content -LiteralPath (Join-Path $prLinkRewriteRepo 'pr-link-rewritten.txt') -Value 'link' -Encoding utf8
        & git -C $prLinkRewriteRepo add -- pr-link-rewritten.txt
        & git -C $prLinkRewriteRepo commit -q -m 'Record PR #42 in tracking items'
        $prLinkRewrittenTip = ((& git -C $prLinkRewriteRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $prLinkRewriteTask = New-FfTask 'pr-link-rewrite' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $prLinkRewriteInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'pr-link'; detail = 'recorded PR #42'; commit = $prLinkRewrittenTip }
        )
        $prLinkRewriteTask.branch = 'feat/pr-link-rewritten'
        $r = Test-ReviewerTreeUnchanged $prLinkRewriteTask $prLinkRewriteRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-pr-link-non-descendant' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-pr-link-non-descendant'

        # A legacy review-fix-done followed by more than one commit is refused.
        Set-Content -LiteralPath (Join-Path $reviewFixRepo 'later.txt') -Value 'later' -Encoding utf8
        & git -C $reviewFixRepo add -- later.txt
        & git -C $reviewFixRepo commit -q -m 'later unrelated commit'
        $r = Test-ReviewerTreeUnchanged $legacyReviewFixTask $reviewFixRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-review-fix-legacy-later' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-legacy-later'

        # A review-fix-done before the last reviewer-start is ignored.
        $staleReviewRepo = Join-Path $temp 'review-fix-stale'
        $staleReviewInfo = New-FfRepo $staleReviewRepo
        Set-Content -LiteralPath (Join-Path $staleReviewRepo 'review-fix.txt') -Value 'fix' -Encoding utf8
        & git -C $staleReviewRepo add -- review-fix.txt
        & git -C $staleReviewRepo commit -q -m 'review fix'
        $staleReviewTip = ((& git -C $staleReviewRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $staleReviewTask = New-FfTask 'review-fix-stale' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass'; commit = $staleReviewTip },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $staleReviewInfo.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $staleReviewTask $staleReviewRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-review-fix-stale' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        $staleLegacyTask = New-FfTask 'review-fix-stale-legacy' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $staleReviewInfo.Head; status = '' }
        )
        $r = Test-ReviewerTreeUnchanged $staleLegacyTask $staleReviewRepo
        Assert-FfTrue ((-not $r.Ok) -and ([string]$r.Reason).StartsWith('tip ')) 'reviewer-tree-review-fix-stale-legacy' ("expected a tip mismatch; got Ok=$($r.Ok) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-stale'

        # A review-fix-done in a non-git directory is handled without throwing.
        $nonGitDir = Join-Path $temp 'review-fix-nongit'
        New-Item -ItemType Directory -Path $nonGitDir -Force | Out-Null
        $nonGitTask = New-FfTask 'review-fix-nongit' 'reviewed' @(
            [pscustomobject]@{ at = '2026-12-12T00:00:00Z'; event = 'reviewer-start'; detail = 'review'; tip = $reviewFixInfo.Head; status = '' },
            [pscustomobject]@{ at = '2026-12-12T00:01:00Z'; event = 'review-fix-done'; detail = 'task-coder: fixed; gate pass' }
        )
        $r = Test-ReviewerTreeUnchanged $nonGitTask $nonGitDir
        Assert-FfTrue ((-not $r.Ok) -and (-not $r.Skipped) -and $r.Reason -eq "cannot resolve task branch 'feat/ff'") 'reviewer-tree-review-fix-nongit' ("expected an unresolvable branch; got Ok=$($r.Ok) Skipped=$($r.Skipped) Reason=$($r.Reason)")
        Write-Host 'PASS reviewer-tree-review-fix-nongit'

        # --- runner behavior: PR link recorded in closed tracking items ------
        # The architect closes the items before the PR exists; the runner adds
        # the PR link after the PR is open, regenerates the views, and commits.
        $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
        $t1Text = @"
---
id: TST931-task-one
kind: task
state: resolved
status_text: resolved (2026-12-31, task TST931-task-one)
title: closed parent item
date: 2026-12-31
track: workflow
updated: 2026-12-31
---

- Function: tooling
- Resolved (2026-12-31): done.
"@
        $t2Text = @"
---
id: TST932-task-two
kind: task
state: resolved
status_text: resolved (2026-12-31, task TST931-task-one)
title: closed child item
date: 2026-12-31
track: workflow
updated: 2026-12-31
---

- Function: tooling
- Resolved (2026-12-31): done.
"@
        $t3Text = @"
---
id: TST933-task-three
kind: task
state: open
status_text: open
title: open item
date: 2026-12-31
track: workflow
priority: low
effort: S
rationale: still open
evidence: none
action: keep open
updated: 2026-12-31
---

- Function: tooling
- Needed: keep open.
"@
        $prLinkTrackRepo = Join-Path $temp 'tracking-pr-link'
        New-Item -ItemType Directory -Path (Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12') -Force | Out-Null
        & git -C $prLinkTrackRepo init -q -b main 2>$null
        [System.IO.File]::WriteAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12\TST931-task-one.md'), $t1Text, $utf8NoBom)
        [System.IO.File]::WriteAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12\TST932-task-two.md'), $t2Text, $utf8NoBom)
        [System.IO.File]::WriteAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12\TST933-task-three.md'), $t3Text, $utf8NoBom)
        & (Join-Path $script:ScriptRoot 'update-tracking.ps1') -Root $prLinkTrackRepo | Out-Null
        & git -C $prLinkTrackRepo add -A
        & git -C $prLinkTrackRepo commit -q -m 'tracking items'
        $script:RepoRoot = $prLinkTrackRepo
        $prLinkQueueTask = [pscustomobject]@{
            id = 'TST931-task-one'; title = 'TST931-task-one'; status = 'claimed'; stage = 'reviewed'; attempts = 1; queue = 1
            branch = 'feat/ff'; closes = @('TST932-task-two'); claimed_at = '2026-12-31T00:00:00Z'; claimed_by_pid = 1234
            last_error = $null; notes = ''; progress = @()
        }
        Write-FfQueue @($prLinkQueueTask)
        $link = Update-TrackingPrLink 'TST931-task-one' '42' -RepoRoot $prLinkTrackRepo -Today '2026-12-31'
        Assert-FfTrue ([bool]$link.Committed) 'tracking-pr-link-commit' ("expected a PR-link commit; got Detail=$($link.Detail)")
        $linkHead = ((& git -C $prLinkTrackRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Assert-FfEqual ([string]$link.Commit) $linkHead 'tracking-pr-link-commit' 'the recorded commit is the branch tip'
        $t1After = [System.IO.File]::ReadAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12\TST931-task-one.md'))
        $t2After = [System.IO.File]::ReadAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12\TST932-task-two.md'))
        $t3After = [System.IO.File]::ReadAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items\2026-12\TST933-task-three.md'))
        Assert-FfTrue ($t1After -match '(?m)^- PR: #42$' -and $t1After -match 'status_text: resolved \(2026-12-31, task TST931-task-one, PR #42\)') 'tracking-pr-link-item' ("expected the PR link in TST931-task-one; got: $t1After")
        Assert-FfTrue ($t1After.IndexOf('- PR: #42') -lt $t1After.IndexOf('- Resolved')) 'tracking-pr-link-order' 'the PR link sits before the Resolved bullet'
        Assert-FfTrue ($t2After -match '(?m)^- Task: TST931-task-one$' -and $t2After -match '(?m)^- PR: #42$') 'tracking-pr-link-child' ("expected the task and PR links in TST932-task-two; got: $t2After")
        Assert-FfTrue ($t3After -notmatch '(?m)^- PR:' -and $t3After -notmatch 'PR #42') 'tracking-pr-link-open-untouched' 'an open item is not linked'
        $csvAfter = [System.IO.File]::ReadAllText((Join-Path $prLinkTrackRepo 'docs\tracking\items.csv'))
        Assert-FfTrue ($csvAfter -match 'TST931-task-one,.*#42') 'tracking-pr-link-view' 'the regenerated CSV carries the PR link'
        $again = Update-TrackingPrLink 'TST931-task-one' '42' -RepoRoot $prLinkTrackRepo -Today '2026-12-31'
        Assert-FfTrue (-not [bool]$again.Committed) 'tracking-pr-link-idempotent' 'a second call makes no commit'
        Write-Host 'PASS tracking-pr-link'

        # A tracking check failure restores the files and skips the commit.
        $prLinkBadRepo = Join-Path $temp 'tracking-pr-link-bad'
        New-Item -ItemType Directory -Path (Join-Path $prLinkBadRepo 'docs\tracking\items\2026-12') -Force | Out-Null
        & git -C $prLinkBadRepo init -q -b main 2>$null
        [System.IO.File]::WriteAllText((Join-Path $prLinkBadRepo 'docs\tracking\items\2026-12\TST931-task-one.md'), $t1Text, $utf8NoBom)
        $badOpen = @"
---
id: TST934-task-four
kind: task
state: open
status_text: open
title: broken open item
date: 2026-12-31
track: workflow
---

- Function: tooling
"@
        [System.IO.File]::WriteAllText((Join-Path $prLinkBadRepo 'docs\tracking\items\2026-12\TST934-task-four.md'), $badOpen, $utf8NoBom)
        & (Join-Path $script:ScriptRoot 'update-tracking.ps1') -Root $prLinkBadRepo | Out-Null
        & git -C $prLinkBadRepo add -A
        & git -C $prLinkBadRepo commit -q -m 'tracking items'
        $script:RepoRoot = $prLinkBadRepo
        Write-FfQueue @($prLinkQueueTask)
        $badLink = Update-TrackingPrLink 'TST931-task-one' '42' -RepoRoot $prLinkBadRepo -Today '2026-12-31'
        Assert-FfTrue ((-not [bool]$badLink.Committed) -and ([string]$badLink.Detail) -match 'check-tracking failed') 'tracking-pr-link-check-failure' ("expected a check-tracking refusal; got Committed=$($badLink.Committed) Detail=$($badLink.Detail)")
        $t1Restored = [System.IO.File]::ReadAllText((Join-Path $prLinkBadRepo 'docs\tracking\items\2026-12\TST931-task-one.md'))
        Assert-FfEqual $t1Restored $t1Text 'tracking-pr-link-check-failure' 'the item file is restored'
        $dirty = @(& git -C $prLinkBadRepo status --porcelain)
        Assert-FfEqual (@($dirty | Where-Object { $_ }).Count) 0 'tracking-pr-link-check-failure' 'the working tree is clean after the restore'
        Write-Host 'PASS tracking-pr-link-check-failure'

        # An item that already carries a different PR link is left unchanged.
        $prLinkExistingRepo = Join-Path $temp 'tracking-pr-link-existing'
        New-Item -ItemType Directory -Path (Join-Path $prLinkExistingRepo 'docs\tracking\items\2026-12') -Force | Out-Null
        & git -C $prLinkExistingRepo init -q -b main 2>$null
        $existingText = @"
---
id: TST931-task-one
kind: task
state: resolved
status_text: resolved (2026-12-31, task TST931-task-one)
title: existing link
date: 2026-12-31
track: workflow
updated: 2026-12-31
---

- PR: #41
- Resolved: 2026-12-31.
"@
        [System.IO.File]::WriteAllText((Join-Path $prLinkExistingRepo 'docs\tracking\items\2026-12\TST931-task-one.md'), $existingText, $utf8NoBom)
        & (Join-Path $script:ScriptRoot 'update-tracking.ps1') -Root $prLinkExistingRepo | Out-Null
        & git -C $prLinkExistingRepo add -A
        & git -C $prLinkExistingRepo commit -q -m 'tracking items'
        $script:RepoRoot = $prLinkExistingRepo
        Write-FfQueue @($prLinkQueueTask)
        $existingLink = Update-TrackingPrLink 'TST931-task-one' '42' -RepoRoot $prLinkExistingRepo -Today '2026-12-31'
        $existingAfter = [System.IO.File]::ReadAllText((Join-Path $prLinkExistingRepo 'docs\tracking\items\2026-12\TST931-task-one.md'))
        Assert-FfTrue ((-not [bool]$existingLink.Committed) -and $existingAfter -eq $existingText) 'tracking-pr-link-existing-pr' 'an item with a different PR link is left unchanged'
        Write-Host 'PASS tracking-pr-link-existing-pr'

        # CRLF input and a status_text without parentheses still get the link.
        $prLinkCrlfRepo = Join-Path $temp 'tracking-pr-link-crlf'
        New-Item -ItemType Directory -Path (Join-Path $prLinkCrlfRepo 'docs\tracking\items\2026-12') -Force | Out-Null
        & git -C $prLinkCrlfRepo init -q -b main 2>$null
        $crlfText = "---`r`nid: TST931-task-one`r`nkind: task`r`nstate: resolved`r`nstatus_text: resolved 2026-12-31`r`ntitle: crlf item`r`ndate: 2026-12-31`r`ntrack: workflow`r`nupdated: 2026-12-30`r`n---`r`n`r`n- Resolved: 2026-12-31.`r`n"
        [System.IO.File]::WriteAllText((Join-Path $prLinkCrlfRepo 'docs\tracking\items\2026-12\TST931-task-one.md'), $crlfText, $utf8NoBom)
        & (Join-Path $script:ScriptRoot 'update-tracking.ps1') -Root $prLinkCrlfRepo | Out-Null
        & git -C $prLinkCrlfRepo add -A
        & git -C $prLinkCrlfRepo commit -q -m 'tracking items'
        $script:RepoRoot = $prLinkCrlfRepo
        Write-FfQueue @($prLinkQueueTask)
        $crlfLink = Update-TrackingPrLink 'TST931-task-one' '42' -RepoRoot $prLinkCrlfRepo -Today '2026-12-31'
        $crlfAfter = [System.IO.File]::ReadAllText((Join-Path $prLinkCrlfRepo 'docs\tracking\items\2026-12\TST931-task-one.md'))
        Assert-FfTrue ([bool]$crlfLink.Committed) 'tracking-pr-link-crlf' ("expected a PR-link commit; got Detail=$($crlfLink.Detail)")
        Assert-FfTrue ($crlfAfter -match '(?m)^- PR: #42$' -and $crlfAfter -match 'status_text: resolved 2026-12-31 \(PR #42\)' -and $crlfAfter -match '(?m)^updated: 2026-12-31$') 'tracking-pr-link-crlf' ("expected the link, parenthesized status_text, and updated date; got: $crlfAfter")
        Write-Host 'PASS tracking-pr-link-crlf'

        # A throwing update-tracking restores the files and skips the commit.
        $prLinkThrowRepo = Join-Path $temp 'tracking-pr-link-throw'
        New-Item -ItemType Directory -Path (Join-Path $prLinkThrowRepo 'docs\tracking\items\2026-12') -Force | Out-Null
        & git -C $prLinkThrowRepo init -q -b main 2>$null
        [System.IO.File]::WriteAllText((Join-Path $prLinkThrowRepo 'docs\tracking\items\2026-12\TST931-task-one.md'), $t1Text, $utf8NoBom)
        [System.IO.File]::WriteAllText((Join-Path $prLinkThrowRepo 'docs\tracking\items\2026-12\BROKEN.md'), "no frontmatter`n", $utf8NoBom)
        & git -C $prLinkThrowRepo add -A
        & git -C $prLinkThrowRepo commit -q -m 'tracking items'
        $script:RepoRoot = $prLinkThrowRepo
        Write-FfQueue @($prLinkQueueTask)
        $throwLink = Update-TrackingPrLink 'TST931-task-one' '42' -RepoRoot $prLinkThrowRepo -Today '2026-12-31'
        Assert-FfTrue ((-not [bool]$throwLink.Committed) -and ([string]$throwLink.Detail) -match 'update-tracking failed') 'tracking-pr-link-update-throw' ("expected an update-tracking refusal; got Committed=$($throwLink.Committed) Detail=$($throwLink.Detail)")
        $throwRestored = [System.IO.File]::ReadAllText((Join-Path $prLinkThrowRepo 'docs\tracking\items\2026-12\TST931-task-one.md'))
        Assert-FfEqual $throwRestored $t1Text 'tracking-pr-link-update-throw' 'the item file is restored after the throw'
        $throwDirty = @(& git -C $prLinkThrowRepo status --porcelain)
        Assert-FfEqual (@($throwDirty | Where-Object { $_ }).Count) 0 'tracking-pr-link-update-throw' 'the working tree is clean after the throw restore'
        Write-Host 'PASS tracking-pr-link-update-throw'

        # --- runner behavior: Invoke-Delivery CODEOWNERS merge guard ---------
        # Hermetic fake gh on PATH records every call; the repo's origin/main
        # carries the protected CODEOWNERS base.
        $ghBin = Join-Path $temp 'fake-gh'
        New-Item -ItemType Directory -Path $ghBin -Force | Out-Null
        $ghLog = Join-Path $temp 'gh-calls.log'
        $ghDiff = Join-Path $temp 'gh-diff.txt'
        $ghLines = @(
            '@echo off',
            'echo %*>>"%FAKE_GH_LOG%"',
            'if "%1"=="api" exit /b 1',
            'if "%1"=="run" exit /b 1',
            'if not "%1"=="pr" exit /b 0',
            'if "%2"=="merge" exit /b 0',
            'if "%2"=="diff" goto diff',
            'if "%2"=="checks" goto checks',
            'if "%2"=="view" goto view',
            'exit /b 0',
            ':diff',
            'type "%FAKE_GH_DIFF_FILE%"',
            'exit /b 0',
            ':checks',
            'echo [{"name":"ci","state":"SUCCESS","bucket":"pass","link":""}]',
            'exit /b 0',
            ':view',
            'echo %* | findstr /C:"statusCheckRollup" >nul',
            'if not errorlevel 1 goto rollup',
            'echo %* | findstr /C:"mergeable" >nul',
            'if not errorlevel 1 goto mergeable',
            'echo %* | findstr /C:"baseRefName" >nul',
            'if not errorlevel 1 goto base',
            'echo %* | findstr /C:"state" >nul',
            'if not errorlevel 1 goto open',
            'echo {}',
            'exit /b 0',
            ':rollup',
            'echo {"statusCheckRollup":[{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}]}',
            'exit /b 0',
            ':mergeable',
            'echo {"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN"}',
            'exit /b 0',
            ':base',
            'echo main',
            'exit /b 0',
            ':open',
            'echo OPEN',
            'exit /b 0'
        )
        Set-Content -LiteralPath (Join-Path $ghBin 'gh.cmd') -Value $ghLines -Encoding ascii
        $env:FAKE_GH_LOG = $ghLog
        $env:FAKE_GH_DIFF_FILE = $ghDiff
        $env:PATH = $ghBin + ';' + $savedPathEnv
        $script:ClaudePath = Join-Path $env:SystemRoot 'System32\where.exe'
        $script:LogPath = ''
        $script:ReloadCheckPending = $false

        $ownersMain = "scripts/queue-runner/ @xsgao-github`n"
        $weakenedBranch = "assets/ @xsgao-github`n"

        $refusalRepo = Join-Path $temp 'codeowners-refusal'
        $refusalInfo = New-CodeOwnersDeliveryRepo $refusalRepo -MainCodeOwners $ownersMain -BranchAction 'keep'
        $r = Invoke-CodeOwnersDeliveryCase 'codeowners-refusal' $refusalRepo $refusalInfo @('docs/developer/queue-lanes.md', 'scripts/queue-runner/delivery.ps1')
        Assert-FfTrue (-not [bool]$r.Delivery.Ok) 'codeowners-merge-guard-delivery-refusal' ("expected a CODEOWNERS refusal; got Ok=$($r.Delivery.Ok) Message=$($r.Delivery.Message)")
        Assert-FfEqual ([string]$r.Delivery.Message) 'operator block: CODEOWNERS path touched: scripts/queue-runner/delivery.ps1' 'codeowners-merge-guard-delivery-refusal' 'the delivery message is the operator block'
        Assert-FfEqual ([string]$r.Task.status) 'blocked' 'codeowners-merge-guard-delivery-refusal' 'the task is blocked'
        Assert-FfEqual ([string]$r.Task.last_error) 'operator block: CODEOWNERS path touched: scripts/queue-runner/delivery.ps1' 'codeowners-merge-guard-delivery-refusal' 'last_error starts with the operator block prefix'
        Assert-FfTrue ($null -eq $r.Task.claimed_at -and $null -eq $r.Task.claimed_by_pid) 'codeowners-merge-guard-delivery-refusal' 'the claim is cleared'
        Assert-FfEqual ([string]$r.Task.progress[-1].event) 'codeowners-merge-refused' 'codeowners-merge-guard-delivery-refusal' 'the progress event is codeowners-merge-refused'
        Assert-FfEqual ([string]$r.Task.progress[-1].detail) 'CODEOWNERS path touched: scripts/queue-runner/delivery.ps1' 'codeowners-merge-guard-delivery-refusal' 'the progress detail is the refusal reason'
        Assert-FfEqual (@($r.Calls | Where-Object { $_ -match '^pr merge\b' }).Count) 0 'codeowners-merge-guard-delivery-refusal' 'gh pr merge must not be called'
        Write-Host 'PASS codeowners-merge-guard-delivery-refusal'

        $allowedRepo = Join-Path $temp 'codeowners-allowed'
        $allowedInfo = New-CodeOwnersDeliveryRepo $allowedRepo -MainCodeOwners $ownersMain -BranchAction 'keep'
        $r = Invoke-CodeOwnersDeliveryCase 'codeowners-allowed' $allowedRepo $allowedInfo @('docs/developer/queue-lanes.md')
        Assert-FfTrue ([bool]$r.Delivery.Ok) 'codeowners-merge-guard-delivery-allowed' ("expected an allowed delivery; got Ok=$($r.Delivery.Ok) Message=$($r.Delivery.Message)")
        Assert-FfEqual ([string]$r.Task.status) 'done' 'codeowners-merge-guard-delivery-allowed' 'the task is done'
        Assert-FfEqual ([string]$r.Task.stage) 'merged' 'codeowners-merge-guard-delivery-allowed' 'the task stage is merged'
        Assert-FfTrue (@($r.Calls | Where-Object { $_ -match '^pr merge\b' }).Count -ge 1) 'codeowners-merge-guard-delivery-allowed' 'gh pr merge is called for a non-matching diff'
        Write-Host 'PASS codeowners-merge-guard-delivery-allowed'

        $missingRepo = Join-Path $temp 'codeowners-origin-missing'
        $missingInfo = New-CodeOwnersDeliveryRepo $missingRepo -MainHasCodeOwners $false -BranchAction 'replace' -BranchCodeOwners $weakenedBranch
        $r = Invoke-CodeOwnersDeliveryCase 'codeowners-origin-missing' $missingRepo $missingInfo @('docs/developer/queue-lanes.md')
        Assert-FfTrue (-not [bool]$r.Delivery.Ok) 'codeowners-merge-guard-delivery-origin-failclosed' ("missing origin/main CODEOWNERS must fail closed; got Ok=$($r.Delivery.Ok) Message=$($r.Delivery.Message)")
        Assert-FfEqual ([string]$r.Task.last_error) 'operator block: CODEOWNERS could not be read or has no patterns; refusing to auto-merge' 'codeowners-merge-guard-delivery-origin-failclosed' 'missing origin/main CODEOWNERS records the fail-closed operator block'
        Assert-FfEqual ([string]$r.Task.progress[-1].event) 'codeowners-merge-refused' 'codeowners-merge-guard-delivery-origin-failclosed' 'missing origin/main CODEOWNERS records codeowners-merge-refused'
        Assert-FfTrue ($null -eq $r.Task.claimed_at -and $null -eq $r.Task.claimed_by_pid) 'codeowners-merge-guard-delivery-origin-failclosed' 'missing origin/main CODEOWNERS clears the claim'
        Assert-FfEqual (@($r.Calls | Where-Object { $_ -match '^pr merge\b' }).Count) 0 'codeowners-merge-guard-delivery-origin-failclosed' 'gh pr merge must not be called when origin/main CODEOWNERS is missing'

        $emptyRepo = Join-Path $temp 'codeowners-origin-empty'
        $emptyInfo = New-CodeOwnersDeliveryRepo $emptyRepo -MainHasCodeOwners $true -MainCodeOwners '' -BranchAction 'replace' -BranchCodeOwners $weakenedBranch
        $r = Invoke-CodeOwnersDeliveryCase 'codeowners-origin-empty' $emptyRepo $emptyInfo @('docs/developer/queue-lanes.md')
        Assert-FfTrue (-not [bool]$r.Delivery.Ok) 'codeowners-merge-guard-delivery-origin-failclosed' ("empty origin/main CODEOWNERS must fail closed; got Ok=$($r.Delivery.Ok) Message=$($r.Delivery.Message)")
        Assert-FfEqual ([string]$r.Task.last_error) 'operator block: CODEOWNERS could not be read or has no patterns; refusing to auto-merge' 'codeowners-merge-guard-delivery-origin-failclosed' 'empty origin/main CODEOWNERS records the fail-closed operator block'
        Assert-FfEqual ([string]$r.Task.progress[-1].event) 'codeowners-merge-refused' 'codeowners-merge-guard-delivery-origin-failclosed' 'empty origin/main CODEOWNERS records codeowners-merge-refused'
        Assert-FfTrue ($null -eq $r.Task.claimed_at -and $null -eq $r.Task.claimed_by_pid) 'codeowners-merge-guard-delivery-origin-failclosed' 'empty origin/main CODEOWNERS clears the claim'
        Assert-FfEqual (@($r.Calls | Where-Object { $_ -match '^pr merge\b' }).Count) 0 'codeowners-merge-guard-delivery-origin-failclosed' 'gh pr merge must not be called when origin/main CODEOWNERS is empty'
        Write-Host 'PASS codeowners-merge-guard-delivery-origin-failclosed'

        $weakenedRepo = Join-Path $temp 'codeowners-branch-weakened'
        $weakenedInfo = New-CodeOwnersDeliveryRepo $weakenedRepo -MainCodeOwners $ownersMain -BranchAction 'replace' -BranchCodeOwners $weakenedBranch
        $r = Invoke-CodeOwnersDeliveryCase 'codeowners-branch-weakened' $weakenedRepo $weakenedInfo @('scripts/queue-runner/delivery.ps1')
        Assert-FfTrue (-not [bool]$r.Delivery.Ok) 'codeowners-merge-guard-delivery-branch-weakened' ("a branch weakening CODEOWNERS must still refuse; got Ok=$($r.Delivery.Ok) Message=$($r.Delivery.Message)")
        Assert-FfEqual ([string]$r.Delivery.Message) 'operator block: CODEOWNERS path touched: scripts/queue-runner/delivery.ps1' 'codeowners-merge-guard-delivery-branch-weakened' 'origin/main patterns refuse the protected path'
        Assert-FfEqual ([string]$r.Task.status) 'blocked' 'codeowners-merge-guard-delivery-branch-weakened' 'the task is blocked'
        Assert-FfTrue ($null -eq $r.Task.claimed_at -and $null -eq $r.Task.claimed_by_pid) 'codeowners-merge-guard-delivery-branch-weakened' 'the claim is cleared'
        Assert-FfEqual ([string]$r.Task.progress[-1].event) 'codeowners-merge-refused' 'codeowners-merge-guard-delivery-branch-weakened' 'the progress event is codeowners-merge-refused'
        Assert-FfEqual (@($r.Calls | Where-Object { $_ -match '^pr merge\b' }).Count) 0 'codeowners-merge-guard-delivery-branch-weakened' 'gh pr merge must not be called'
        Write-Host 'PASS codeowners-merge-guard-delivery-branch-weakened'

        # --- runner behavior: delivery releases a branch held elsewhere ------
        # Invoke-Delivery must release the task branch from another worktree
        # before checking it out in the lane worktree.
        $releasedRepo = Join-Path $temp 'delivery-released-branch'
        $releasedInfo = New-CodeOwnersDeliveryRepo $releasedRepo -MainCodeOwners $ownersMain -BranchAction 'keep'
        $releasedHolder = Join-Path $temp 'delivery-released-holder'
        & git -C $releasedRepo checkout -q main
        & git -C $releasedRepo worktree add -q $releasedHolder feat/ff
        $r = Invoke-CodeOwnersDeliveryCase 'delivery-released-branch' $releasedRepo $releasedInfo @('docs/developer/queue-lanes.md')
        Assert-FfTrue ([bool]$r.Delivery.Ok) 'delivery-released-branch' ("expected delivery to release the branch from the other worktree; got Ok=$($r.Delivery.Ok) Message=$($r.Delivery.Message)")
        Assert-FfEqual ([string]$r.Task.status) 'done' 'delivery-released-branch' 'the task is done'
        $releasedHolderHead = ([string](& git -C $releasedHolder rev-parse --abbrev-ref HEAD 2>$null)).Trim()
        Assert-FfEqual $releasedHolderHead 'HEAD' 'delivery-released-branch' 'the other worktree is detached'
        Write-Host 'PASS delivery-released-branch'
    } finally {
        $script:RepoRoot = $savedRepoRoot
        $QueuePath = $savedQueuePath
        $env:PATH = $savedPathEnv
        $script:ClaudePath = $savedClaudePath
        $script:LogPath = $savedLogPath
        $script:ReloadCheckPending = $savedReloadCheckPending
        if ($null -eq $savedFakeGhLog) { Remove-Item -Path 'Env:FAKE_GH_LOG' -ErrorAction SilentlyContinue } else { $env:FAKE_GH_LOG = $savedFakeGhLog }
        if ($null -eq $savedFakeGhDiff) { Remove-Item -Path 'Env:FAKE_GH_DIFF_FILE' -ErrorAction SilentlyContinue } else { $env:FAKE_GH_DIFF_FILE = $savedFakeGhDiff }
        if (Test-Path -LiteralPath $temp) {
            Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

function Invoke-SplitSelfTests {
    function Assert-SpTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-SpEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    function Get-SpAst([string]$Path) {
        $tokens = $null
        $errors = $null
        $ast = [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$errors)
        if ($errors.Count -gt 0) { throw "FAIL split-function-coverage: parse error in ${Path}: $($errors[0].Message)" }
        return $ast
    }

    function Get-SpTopLevelFunctions($Ast) {
        if ($null -eq $Ast.EndBlock) { return @() }
        @($Ast.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] } | ForEach-Object { $_.Name })
    }

    function Invoke-SpBoundedChild([string]$FilePath, [string[]]$Arguments, [int]$TimeoutMs, [string]$ReadyPath = '') {
        $psi = [System.Diagnostics.ProcessStartInfo]::new()
        $psi.FileName = $FilePath
        foreach ($arg in $Arguments) { $psi.ArgumentList.Add($arg) }
        $psi.UseShellExecute = $false
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.CreateNoWindow = $true
        $proc = [System.Diagnostics.Process]::Start($psi)
        try {
            $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
            $stderrTask = $proc.StandardError.ReadToEndAsync()
            if ($ReadyPath) {
                # Wait for the child to signal readiness (startup under load)
                # before the bounded timeout starts.
                $readyTimer = [System.Diagnostics.Stopwatch]::StartNew()
                while (-not (Test-Path -LiteralPath $ReadyPath)) {
                    if ($proc.HasExited) { throw "child pwsh exited before writing readiness file" }
                    if ($readyTimer.ElapsedMilliseconds -ge 60000) {
                        try { $proc.Kill($true) } catch { try { $proc.Kill() } catch { } }
                        try { if (-not $proc.WaitForExit(5000)) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } } catch { }
                        throw "child pwsh did not become ready after 60000 ms"
                    }
                    Start-Sleep -Milliseconds 25
                }
            }
            $timer = [System.Diagnostics.Stopwatch]::StartNew()
            while (-not $proc.WaitForExit(50)) {
                if ($timer.ElapsedMilliseconds -ge $TimeoutMs) {
                    try { $proc.Kill($true) } catch { try { $proc.Kill() } catch { } }
                    try { if (-not $proc.WaitForExit(5000)) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } } catch { }
                    throw "child pwsh timed out after $TimeoutMs ms"
                }
            }
            $proc.WaitForExit()
            $stdout = ''
            if ($stdoutTask.Wait(5000)) { try { $stdout = $stdoutTask.GetAwaiter().GetResult() } catch { } }
            $stderr = ''
            if ($stderrTask.Wait(5000)) { try { $stderr = $stderrTask.GetAwaiter().GetResult() } catch { } }
            return [pscustomobject]@{
                ExitCode = $proc.ExitCode
                Stdout = $stdout
                Stderr = $stderr
            }
        } finally {
            $proc.Dispose()
        }
    }

    $expectedByModule = [ordered]@{
        'queue-store.ps1' = @(
            'Assert-QueueNumber', 'Get-TaskLane', 'Get-TaskBranchError', 'Get-UtcNow',
            'Get-LogTimestamp', 'Get-TextShortHash', 'Format-LogLine', 'Format-TaskBoundary', 'Write-Stamped',
            'Ensure-QueueDirectory', 'Get-LogDirectory', 'Ensure-LogDirectory',
            'Get-SafeTaskLogId', 'Start-TaskLog', 'Write-RunnerLog', 'Write-TaskBoundary',
            'Remove-CredentialText', 'Read-Queue', 'Get-TaskDependencyIds',
            'Find-DependencyCycle', 'Get-NormalizedTaskOrder', 'Save-Queue', 'Get-Tasks',
            'Find-Task', 'Get-QueueTaskCloses', 'ConvertTo-QueueTaskCloses', 'Add-QueueTaskRecord',
            'Get-TaskTouches', 'Test-PathPrefixOverlap',
            'Test-TouchesDisjoint', 'Test-TaskRunnable', 'Get-MaxAttempts', 'Get-TaskTimeout',
            'Get-StageTimeout', 'Get-CheckWaitMinutes', 'Get-ConflictRepairAttempts',
            'Get-LeaseMinutes', 'ConvertTo-UtcDateTime', 'Get-ClaudePath', 'Enter-QueueLock',
            'Get-TaskAttemptLogPath', 'Get-TriageLogPath', 'Get-RepoHeadAndStatus',
            'Get-TaskMailboxId', 'Get-TaskMailboxDirectory', 'Initialize-TaskMailbox',
            'Initialize-TaskMailboxForClaim',
            'Get-TaskMailboxMessageTypes', 'ConvertTo-TaskMailboxToken',
            'Write-TaskMailboxMessage', 'ConvertFrom-TaskMailboxMessage',
            'Save-ReviewerMailboxFindings', 'ConvertFrom-TaskMailboxText',
            'Get-TaskMailboxFindingFingerprint', 'Get-ReviewerMailboxPersistReceiptPath',
            'Write-ReviewerMailboxPersistReceipt', 'Read-ReviewerMailboxPersistReceipt',
            'Get-SubagentTranscriptAssistantTexts', 'ConvertFrom-ReviewerSummary',
            'Get-ReviewerSummaryCount', 'Clear-TaskMailbox'
        )
        'task-state.ps1' = @(
            'Get-ArchitectBlockReason', 'Format-ArchitectBlockReason', 'Get-TaskDisplayState',
            'Get-TaskStatusColor', 'Get-ReviewFixActor', 'Get-EventLogFields',
            'Add-TaskProgressEvent', 'Set-TaskCheckpoint', 'Set-TaskBlocked', 'Set-TaskDone',
            'Clear-FailureFields', 'Add-DeliveryProgress', 'Get-MeaningfulError',
            'Get-TaskBranchTip', 'Get-CiFailureExcerpt', 'Get-NormalizedFailureLine',
            'Get-CiFailureFingerprint', 'Add-ChecksFailedProgress', 'Get-DeliveryFailureInfo',
            'Get-IdenticalDeliveryBlock', 'Test-SensitivePath', 'Test-NegatedPrefix',
            'Get-SensitiveDeliverableReason', 'Set-TaskFailure', 'Set-TaskRepairBlock'
        )
        'claude-invoke.ps1' = @(
            'Write-ProcessOutput', 'New-FlexJobObject', 'Add-ProcessToFlexJobObject',
            'Invoke-LanePreflightSweep', 'ConvertFrom-ClaudeOutput', 'Get-UsageNumber',
            'Add-ClaudeUsage', 'Format-UsageTotal', 'Invoke-Claude'
        )
        'lane-loop.ps1' = @(
            'Get-LaneStopPath', 'Get-GracefulStopDecision', 'Sync-LocalSettings',
            'Use-LaneWorktree', 'Release-BranchFromOtherWorktrees', 'Reset-StaleClaims',
            'Block-Exhausted', 'Get-RunnableTask',
            'Get-StealableTask', 'Get-RunnerReloadDecision', 'Test-RunnerScriptChanged',
            'Sync-PrimaryMain', 'Sync-LaneEnvironment', 'Get-RunnerScriptHash'
        )
        'delivery.ps1' = @(
            'Get-CheckVerdict', 'Test-RustLineInCfgTestModule', 'Get-CodeQlAlertLocationClass',
            'Find-CodeQlCheck', 'Get-CodeQlOnlyFailure', 'Get-CodeQlDismissalDecision',
            'Get-CodeQlAlertDismissUrl', 'Invoke-CodeQlAlertDismissal',
            'Wait-ForCodeQlCheckRestart', 'Get-MissingCheckContexts',
            'Get-RequiredCheckContexts', 'Get-ReportedCheckNames', 'Get-MissingRequiredChecks',
            'Wait-ForCheckRegistration', 'Get-MergeConflictState', 'Resolve-MergeConflictState',
            'Test-PrConflicting', 'Get-PrConflictPaths', 'Get-ConflictMergeRef', 'Get-ConflictPathsFromMergeTree',
            'Get-ConflictingPaths', 'Get-ReplayMergeCheck', 'Get-BranchCommitRecords', 'Get-BranchCommitSubjects',
            'Test-CommitIsMerge', 'Test-MergeSecondParentIsOriginMain', 'Test-IsRunnerMainCatchUpMerge',
            'Test-CatchUpBase', 'Test-IsRunnerRemoteTipFastForward', 'Test-ReviewerWorkingTreeUnchanged',
            'Test-CommitUpstreamSubsumed', 'Get-MissingReplaySubjects', 'Get-MissingReplayCommits',
            'Get-RepairReplayPlan', 'Get-KnownReplayFailure', 'Get-CombinedReplayFixPaths', 'Get-CombinedReplayFixRefusal',
            'Invoke-ArchitectConflictRepair', 'Test-ConflictRepairRace', 'Get-ConflictRepairBudgetDecision',
            'Get-ConflictRepairStateUpdate', 'Invoke-ConflictRepairCycle', 'Get-CommitRewriteKey',
            'Get-CommitSubject', 'Get-ReplayedCommit', 'Get-DeliveryCommitPatchId',
            'Merge-OriginMainIntoBranch', 'Restore-LaneBranchTip', 'Sync-LaneBranchFastForward', 'Update-TaskReplayRecords',
            'Get-TaskReplayCommitMap', 'Sync-TaskReplayProgress', 'Sync-ReplayedTaskProgress', 'Get-UpstreamEquivalentCommits', 'Get-DeliveryPushState',
            'Invoke-PlainDeliveryPush', 'Push-BranchWithLease', 'Invoke-AmendedTipReplay',
            'Sync-DeliveryBranch', 'Test-BranchBehindBase', 'Get-StaleBaseRefreshDecision',
            'Invoke-StaleBaseRefresh', 'Invoke-ArchitectPrFollowUp', 'Wait-ForChecks',
            'Test-EarlyPrSubmit', 'Invoke-EarlyPrSubmit', 'Get-EarlyPrSubmitAction', 'Get-EarlyPrConflictProbe',
            'Invoke-EarlyPrConflictRepair', 'Get-EarlyPrRepairDecision', 'Test-ConflictRepairFailure',
            'Get-FixtureFrozenPrefixes',
            'Test-TaskTouchesFrozenPath', 'Test-FixtureFreezeForTask',
            'Test-ReviewerTreeUnchanged', 'Set-TaskGuardBlock', 'Test-DeliveryGuard',
            'Update-TrackingPrLink', 'Invoke-Delivery', 'Get-CodeOwnersPatterns', 'Test-CodeOwnersPathMatch',
            'Get-CodeOwnersMergeDecision'
        )
        'triage.ps1' = @(
            'Get-GitUtf8Text', 'Get-TriageFixOwnPaths', 'Test-TipCommitAmend', 'Update-TaskAmendRecords',
            'Get-TriageFixRefusal', 'Test-SubstantiveMarker', 'Get-ArchitectRepairFingerprints',
            'Get-ToolingRepairRefusal', 'Get-ToolingFixSlug', 'New-ToolingFixTask',
            'Test-ToolingFixDiff', 'Test-PendingArchitectRepair', 'Get-ArchitectBriefKind',
            'Get-ArchitectRepairRefusal', 'Invoke-ArchitectRepairRoute', 'Get-TriageGatePlan',
            'Format-TriageFixRefusalDetail', 'Invoke-TriageFixGate', 'Get-JsonObjectFromText',
            'Get-JsonObjectsFromText', 'ConvertFrom-TriageVerdict',
            'ConvertFrom-PrFollowUpVerdict', 'Get-PrFollowUpDeliveryStop', 'Add-AttemptLogLine',
            'Add-TriageOutputToLog', 'Invoke-TriageFixVerdict', 'Invoke-TriageVerdict',
            'Register-InvalidTriageVerdict', 'Get-TriageDeniedTools', 'Invoke-TriageTask', 'Get-TriageCandidates',
            'Invoke-TriageForTask', 'Invoke-TriageCycle', 'Test-LastProgressTriage',
            'Test-TaskNeedsTriage', 'Test-TriageChildAborted', 'Get-TriageOperatorSettlement',
            'Get-TriageRetryCount', 'Get-ConsecutiveInvalidTriageCount',
            'Get-ArchitectRepairCount', 'Get-ToolingRepairCount'
        )
        'briefs.ps1' = @(
            'Build-ArchitectRepairBrief', 'Build-ArchitectBrief',
            'Build-ArchitectConflictRepairBrief', 'Test-ArchitectConflictRepairBrief',
            'Test-ReviewNeedsRereview',
            'Build-ArchitectPrFollowUpBrief', 'Get-BaseDeniedTools',
            'Get-ConflictRepairDeniedTools', 'Get-PrFollowUpDeniedTools',
            'Get-ArchitectMailboxInstruction', 'Build-ArchitectRecoveryBrief', 'Build-TriageBrief', 'Get-RecoveryContext',
            'Get-TriageVerdictContract', 'Get-ArchitectContext', 'Get-TaskCompact',
            'Get-TrackingItemTexts', 'Get-TriageTimeline', 'Get-LastCiConclusion'
        )
        'progress.ps1' = @(
            'Write-Tail', 'Format-TimeSpan', 'Get-TaskProgress', 'Get-ProgressTime',
            'Get-FirstProgressIndex', 'Get-LastProgressIndex', 'Get-ProgressInterval',
            'Get-PrCommitHash', 'Get-TaskSamplesFlag', 'Get-AttemptSummary',
            'Test-ProgressCheckWaitDetail', 'Test-ProgressRemediationEvent',
            'Get-ProgressFailingContexts', 'Test-ProgressAllContextsRetired',
            'Get-ProgressDetailPrNumber', 'Find-ProgressRecovery',
            'Get-ProgressDeliveryClassification', 'Format-ChecksClassification',
            'Get-ChecksSummaryText', 'Write-ChecksSummary', 'Write-CompletionSummary',
            'Write-ProgressReport', 'Get-DependencyOrder', 'Test-TransitivelyDepends',
            'Get-DiagramLaneOrder', 'Get-DiagramLaneCell', 'Get-DiagramLines',
            'Write-StatusDiagram'
        )
        'selftest.ps1' = @(
            'Invoke-CheckWaitSelfTests', 'Invoke-RebalanceSelfTests',
            'Invoke-LaneWorktreeSelfTests', 'Invoke-RepairSelfTests',
            'Invoke-ToolingSelfTests', 'Invoke-GracefulStopSelfTests',
            'Invoke-ProcessReapSelfTests', 'Invoke-TriageSelfTests',
            'Invoke-FixtureFreezeSelfTests', 'Invoke-SplitSelfTests'
        )
    }

    $entryPath = $script:RunnerScriptPath
    $scriptRoot = $script:ScriptRoot
    $subDir = Join-Path $scriptRoot 'queue-runner'
    $entryAst = Get-SpAst $entryPath
    $entryFuncs = @(Get-SpTopLevelFunctions $entryAst)
    # Standalone entry scripts live beside the submodules but are not
    # dot-sourced by queue-runner.ps1.
    $standaloneScripts = @('alert-reviewer-mailbox-hook.ps1', 'persist-reviewer-mailbox-hook.ps1', 'persist-reviewer-mailbox.ps1')
    foreach ($standalone in $standaloneScripts) {
        Assert-SpTrue (Test-Path -LiteralPath (Join-Path $subDir $standalone)) 'split-function-coverage' ("standalone script $standalone exists")
    }
    $subFiles = @(Get-ChildItem -LiteralPath $subDir -Filter '*.ps1' -File | Where-Object { $standaloneScripts -notcontains $_.Name } | Sort-Object Name)

    # --- split-function-coverage -------------------------------------------
    Assert-SpEqual ($entryFuncs -join ',') 'Invoke-QueueRunnerMain' 'split-function-coverage' 'the entry point defines only Invoke-QueueRunnerMain'
    Assert-SpEqual $subFiles.Count 9 'split-function-coverage' 'there are nine submodules'
    $allNames = New-Object System.Collections.Generic.List[string]
    foreach ($n in $entryFuncs) { $allNames.Add($n) }
    foreach ($file in $subFiles) {
        $ast = Get-SpAst $file.FullName
        $names = @(Get-SpTopLevelFunctions $ast)
        Assert-SpTrue ($names.Count -ge 1) 'split-function-coverage' ("submodule $($file.Name) defines no functions")
        Assert-SpTrue ($expectedByModule.Contains($file.Name)) 'split-function-coverage' ("unexpected submodule $($file.Name)")
        $expected = @($expectedByModule[$file.Name])
        Assert-SpEqual (@($names | Sort-Object) -join ',') (@($expected | Sort-Object) -join ',') 'split-function-coverage' ("functions in $($file.Name) do not match the mapping")
        foreach ($n in $names) { $allNames.Add($n) }
    }
    $expectedAll = New-Object System.Collections.Generic.List[string]
    $expectedAll.Add('Invoke-QueueRunnerMain')
    foreach ($m in $expectedByModule.Keys) {
        foreach ($n in $expectedByModule[$m]) { $expectedAll.Add($n) }
    }
    Assert-SpEqual $allNames.Count $expectedAll.Count 'split-function-coverage' 'the total function count is 286'
    $dupes = @($allNames | Group-Object | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Name })
    Assert-SpTrue ($dupes.Count -eq 0) 'split-function-coverage' ("duplicate functions: $($dupes -join ', ')")
    $missing = @($expectedAll | Where-Object { $allNames -notcontains $_ })
    Assert-SpTrue ($missing.Count -eq 0) 'split-function-coverage' ("missing functions: $($missing -join ', ')")
    $unexpected = @($allNames | Where-Object { $expectedAll -notcontains $_ })
    Assert-SpTrue ($unexpected.Count -eq 0) 'split-function-coverage' ("unexpected functions: $($unexpected -join ', ')")
    Write-Host 'PASS split-function-coverage'

    # --- split-submodule-purity --------------------------------------------
    foreach ($file in $subFiles) {
        $ast = Get-SpAst $file.FullName
        Assert-SpTrue ($null -eq $ast.ParamBlock) 'split-submodule-purity' ("$($file.Name) has a param block")
        Assert-SpTrue ($null -eq $ast.BeginBlock) 'split-submodule-purity' ("$($file.Name) has a begin block")
        Assert-SpTrue ($null -eq $ast.ProcessBlock) 'split-submodule-purity' ("$($file.Name) has a process block")
        Assert-SpTrue ($null -eq $ast.DynamicParamBlock) 'split-submodule-purity' ("$($file.Name) has a dynamic param block")
        Assert-SpTrue ($null -eq $ast.ScriptRequirements) 'split-submodule-purity' ("$($file.Name) has a #requires statement")
        Assert-SpTrue ($null -eq $ast.UsingStatements -or @($ast.UsingStatements).Count -eq 0) 'split-submodule-purity' ("$($file.Name) has a using statement")
        $stmts = if ($null -eq $ast.EndBlock) { @() } else { @($ast.EndBlock.Statements) }
        $nonFunc = @($stmts | Where-Object { $_ -isnot [System.Management.Automation.Language.FunctionDefinitionAst] })
        Assert-SpTrue ($nonFunc.Count -eq 0) 'split-submodule-purity' ("$($file.Name) has top-level executable statements")
    }
    Write-Host 'PASS split-submodule-purity'

    # --- split-entrypoint-contract -----------------------------------------
    $entryText = [System.IO.File]::ReadAllText($entryPath)
    $lines = [System.IO.File]::ReadAllLines($entryPath)
    Assert-SpTrue ($entryText.TrimStart().StartsWith('<#')) 'split-entrypoint-contract' 'the entry point starts with comment-based help'
    Assert-SpTrue ($entryText -match '(?s)^\s*<#.*?\.SYNOPSIS') 'split-entrypoint-contract' 'the help has .SYNOPSIS'
    Assert-SpTrue ($entryText -match '\[CmdletBinding\(\)\]') 'split-entrypoint-contract' 'the entry point has [CmdletBinding()]'
    $paramNames = @($entryAst.ParamBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath })
    $expectedParams = @('QueuePath', 'ClaudePath', 'QueueNumber', 'SelfTestCheckWait', 'SelfTestRebalance', 'SelfTestLaneWorktree', 'SelfTestRepair', 'SelfTestTooling', 'SelfTestTriage', 'SelfTestGracefulStop', 'SelfTestProcessReap', 'SelfTestFixtureFreeze', 'SelfTestSplit', 'NoTriageOnBlock', 'StopAfterCurrent', 'GracefullyStop', 'Once', 'Status', 'All', 'Diagram', 'Progress')
    Assert-SpEqual $paramNames.Count 21 'split-entrypoint-contract' 'the param block has 21 parameters'
    Assert-SpEqual ($paramNames -join ',') ($expectedParams -join ',') 'split-entrypoint-contract' 'the param block matches the expected 21 parameters'
    Assert-SpTrue ($entryText -match '(?m)^#requires -Version 7\s*$') 'split-entrypoint-contract' 'the entry point has #requires -Version 7'
    Assert-SpTrue ($entryText.Contains("`$ErrorActionPreference = 'Stop'")) 'split-entrypoint-contract' 'the entry point sets ErrorActionPreference'
    $gitEnvNames = @('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_COMMON_DIR', 'GIT_PREFIX')
    $gitEnvArray = ($gitEnvNames | ForEach-Object { "'$_'" }) -join ', '
    Assert-SpTrue ($entryText.Contains("foreach (`$gitEnvName in @($gitEnvArray))")) 'split-entrypoint-contract' 'the git env cleanup loop lists the five variables'
    Assert-SpTrue ($entryText.Contains('Remove-Item -Path "Env:$gitEnvName" -ErrorAction SilentlyContinue')) 'split-entrypoint-contract' 'the git env cleanup loop removes each variable'
    $stateAssignments = @(
        "`$script:LogPath = ''",
        '$script:PrCommitCache = @{}',
        '$script:CiExcerptCache = @{}',
        '$script:DrainRequested = $false',
        '$script:InterruptCount = 0',
        "`$script:CurrentTaskId = ''",
        '$script:TriageEnabled = -not [bool]$NoTriageOnBlock',
        '$script:ArchitectRepairLimit = 3',
        '$script:IdenticalDeliveryFingerprints = 2',
        '$script:CiExcerptMaxChars = 3000',
        '$script:ToolingRepairLimit = 1',
        '$script:ReloadCheckPending = $false',
        '$script:FlexJobObjectTypeLoaded = $false',
        '$script:MergeConflictWaitSeconds = 60',
        '$script:MergeConflictPollSeconds = 10',
        '$script:ConflictRepairRaceRetries = 2',
        "`$script:RetiredCheckContexts = @('build-test', 'rust-sample', 'csharp-sample', 'java-sample')"
    )
    foreach ($assignment in $stateAssignments) {
        $pattern = '(?m)^[ \t]*' + [regex]::Escape($assignment) + '[ \t]*$'
        Assert-SpTrue ($entryText -match $pattern) 'split-entrypoint-contract' ("missing entry point assignment: $assignment")
    }
    Assert-SpTrue ($entryText -match "\.\s*\(Join-Path\s+\`$PSScriptRoot\s+'harness-invocation\.ps1'\)") 'split-entrypoint-contract' 'the entry point dot-sources harness-invocation.ps1'
    foreach ($needle in @('$script:ScriptRoot = $PSScriptRoot', '$RepoRoot = Split-Path -Parent $PSScriptRoot', '$script:PrimaryRoot = Split-Path -Parent $PSScriptRoot', '$script:RunnerScriptPath = $PSCommandPath', '$script:RunnerScriptHash = Get-RunnerScriptHash', '$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($QueuePath)', '$script:QueueNumberSet = $PSBoundParameters.ContainsKey(''QueueNumber'')')) {
        Assert-SpTrue ($entryText.Contains($needle)) 'split-entrypoint-contract' ("missing entry point statement: $needle")
    }
    $moduleOrder = @('queue-store.ps1', 'task-state.ps1', 'claude-invoke.ps1', 'lane-loop.ps1', 'delivery.ps1', 'triage.ps1', 'briefs.ps1', 'progress.ps1', 'selftest.ps1')
    $dotLineByModule = @{}
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match "^\s*\.\s*\(Join-Path\s+\`$PSScriptRoot\s+'queue-runner\\(?<name>[^']+\.ps1)'\)\s*$") {
            $name = $Matches['name']
            Assert-SpTrue (-not $dotLineByModule.ContainsKey($name)) 'split-entrypoint-contract' ("duplicate dot-source for $name")
            $dotLineByModule[$name] = $i
        }
    }
    Assert-SpEqual $dotLineByModule.Count 9 'split-entrypoint-contract' 'exactly nine submodule dot-sources'
    $lastDot = -1
    foreach ($m in $moduleOrder) {
        Assert-SpTrue ($dotLineByModule.ContainsKey($m)) 'split-entrypoint-contract' ("missing dot-source for $m")
        $idx = $dotLineByModule[$m]
        Assert-SpTrue ($idx -gt $lastDot) 'split-entrypoint-contract' ("submodule dot-source order is wrong at $m")
        $lastDot = $idx
    }
    $hashLine = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^\s*\$script:RunnerScriptHash = Get-RunnerScriptHash\s*$') { $hashLine = $i; break }
    }
    Assert-SpTrue ($hashLine -gt $lastDot) 'split-entrypoint-contract' 'the runner hash is computed after the submodule dot-sources'
    Assert-SpTrue ($entryFuncs -contains 'Invoke-QueueRunnerMain') 'split-entrypoint-contract' 'Invoke-QueueRunnerMain is defined in the entry point'
    $nonEmpty = @($lines | Where-Object { $_.Trim() -ne '' })
    Assert-SpEqual $nonEmpty[-1].Trim() "if (`$MyInvocation.InvocationName -ne '.') { Invoke-QueueRunnerMain }" 'split-entrypoint-contract' 'the final guard is present'
    Write-Host 'PASS split-entrypoint-contract'

    # --- split-dot-source-contract -----------------------------------------
    foreach ($scriptName in @('queue-control.ps1', 'queue-proposer.ps1', 'queue-monitor.ps1', 'audit.ps1')) {
        $path = Join-Path $scriptRoot $scriptName
        $text = [System.IO.File]::ReadAllText($path)
        Assert-SpTrue ($text -match "(?m)^\s*\.\s*\(Join-Path\s+\`$PSScriptRoot\s+'queue-runner\.ps1'\)\s*$") 'split-dot-source-contract' ("$scriptName does not dot-source queue-runner.ps1")
    }
    $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-split-dot-' + [guid]::NewGuid().ToString('N'))
    try {
        New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
        $namesPath = Join-Path $tempDir 'names.json'
        $expectedAll = @('Invoke-QueueRunnerMain') + @($expectedByModule.Values | ForEach-Object { $_ })
        Set-Content -LiteralPath $namesPath -Value ($expectedAll | ConvertTo-Json) -Encoding utf8
        $childPath = Join-Path $tempDir 'child.ps1'
        $tempQueuePath = Join-Path $tempDir 'tasks.json'
        $entryEscaped = $entryPath.Replace("'", "''")
        $namesEscaped = $namesPath.Replace("'", "''")
        $tempQueueEscaped = $tempQueuePath.Replace("'", "''")
        $childScript = @"
`$ErrorActionPreference = 'Stop'
`$entry = '$entryEscaped'
`$namesPath = '$namesEscaped'
`$queuePath = '$tempQueueEscaped'
`$names = @(Get-Content -LiteralPath `$namesPath -Raw | ConvertFrom-Json)
if (Test-Path -LiteralPath `$queuePath) {
    Write-Error 'temp queue path already exists'
    exit 2
}
. `$entry -QueuePath `$queuePath
if (Test-Path -LiteralPath `$queuePath) {
    Write-Error 'queue file created during dot-source'
    exit 2
}
`$missing = @()
foreach (`$name in `$names) {
    if (-not (Get-Command -Name `$name -CommandType Function -ErrorAction SilentlyContinue)) { `$missing += `$name }
}
if (`$missing.Count -gt 0) {
    Write-Error ('missing functions: ' + (`$missing -join ', '))
    exit 3
}
Write-Output 'SPLIT_DOT_SOURCE_OK'
exit 0
"@
        Set-Content -LiteralPath $childPath -Value $childScript -Encoding utf8
        $pwshPath = Join-Path $PSHOME 'pwsh.exe'
        if (-not (Test-Path -LiteralPath $pwshPath)) { $pwshPath = (Get-Command pwsh -ErrorAction Stop).Source }
        try {
            $result = Invoke-SpBoundedChild $pwshPath @('-NoProfile', '-NonInteractive', '-File', $childPath) 60000
        } catch {
            throw "FAIL split-dot-source-contract: $($_.Exception.Message)"
        }
        Assert-SpEqual $result.ExitCode 0 'split-dot-source-contract' ("child pwsh exited $($result.ExitCode): $($result.Stderr)")
        Assert-SpTrue ($result.Stdout -match 'SPLIT_DOT_SOURCE_OK') 'split-dot-source-contract' 'the child printed the sentinel after dot-sourcing'
        $sleepChild = Join-Path $tempDir 'sleep-child.ps1'
        $sleepPidPath = Join-Path $tempDir 'sleep-child.pid'
        $sleepPidEscaped = $sleepPidPath.Replace("'", "''")
        $sleepScript = @"
`$PID | Set-Content -LiteralPath '$sleepPidEscaped'
Start-Sleep -Seconds 10
"@
        Set-Content -LiteralPath $sleepChild -Value $sleepScript -Encoding utf8
        $timeoutMessage = ''
        try {
            Invoke-SpBoundedChild $pwshPath @('-NoProfile', '-NonInteractive', '-File', $sleepChild) 4000 $sleepPidPath | Out-Null
        } catch {
            $timeoutMessage = $_.Exception.Message
        }
        Assert-SpTrue ($timeoutMessage -match 'timed out') 'split-dot-source-contract' ("expected a timeout throw; got '$timeoutMessage'")
        Assert-SpTrue (Test-Path -LiteralPath $sleepPidPath) 'split-dot-source-contract' 'the sleeping child started and wrote its pid'
        $sleepPid = [int](Get-Content -LiteralPath $sleepPidPath -Raw).Trim()
        $reaped = $false
        for ($attempt = 0; $attempt -lt 20; $attempt++) {
            if (-not (Get-Process -Id $sleepPid -ErrorAction SilentlyContinue)) { $reaped = $true; break }
            Start-Sleep -Milliseconds 100
        }
        Assert-SpTrue $reaped 'split-dot-source-contract' 'the timed-out child is reaped'
    } finally {
        if (Test-Path -LiteralPath $tempDir) { Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue }
    }
    Write-Host 'PASS split-dot-source-contract'

    # --- split-reload-coverage ---------------------------------------------
    Assert-SpTrue (Test-RunnerScriptChanged @('scripts/queue-runner.ps1')) 'split-reload-coverage' 'entry path triggers reload'
    Assert-SpTrue (Test-RunnerScriptChanged @('scripts/queue-runner/delivery.ps1')) 'split-reload-coverage' 'submodule path triggers reload'
    Assert-SpTrue (Test-RunnerScriptChanged @('scripts\queue-runner\delivery.ps1')) 'split-reload-coverage' 'backslash submodule path triggers reload'
    Assert-SpTrue (-not (Test-RunnerScriptChanged @('scripts/other.ps1'))) 'split-reload-coverage' 'other scripts file does not reload'
    Assert-SpTrue (-not (Test-RunnerScriptChanged @('scripts/queue-runner/readme.txt'))) 'split-reload-coverage' 'non-ps1 file does not reload'
    Assert-SpTrue (-not (Test-RunnerScriptChanged @('scripts/queue-runner-other/x.ps1'))) 'split-reload-coverage' 'sibling directory does not reload'
    Assert-SpTrue (-not (Test-RunnerScriptChanged @('docs/x.md'))) 'split-reload-coverage' 'docs file does not reload'
    Assert-SpTrue (-not (Test-RunnerScriptChanged @())) 'split-reload-coverage' 'empty list does not reload'
    Assert-SpTrue (Test-RunnerScriptChanged @('scripts/harness-invocation.ps1')) 'split-reload-coverage' 'harness helper path triggers reload'
    Assert-SpTrue (Test-RunnerScriptChanged @('scripts/tracking/lib.ps1')) 'split-reload-coverage' 'tracking helper path triggers reload'
    $hash = Get-RunnerScriptHash
    Assert-SpTrue ($hash -match '^[0-9A-Fa-f]{64}$') 'split-reload-coverage' 'the runner hash is 64 hex characters'
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-split-hash-' + [guid]::NewGuid().ToString('N'))
    try {
        $tempScripts = Join-Path $tempRoot 'scripts'
        $tempSub = Join-Path $tempScripts 'queue-runner'
        New-Item -ItemType Directory -Path $tempSub -Force | Out-Null
        Copy-Item -LiteralPath $entryPath -Destination (Join-Path $tempScripts 'queue-runner.ps1')
        Copy-Item -LiteralPath (Join-Path $scriptRoot 'harness-invocation.ps1') -Destination (Join-Path $tempScripts 'harness-invocation.ps1')
        New-Item -ItemType Directory -Path (Join-Path $tempScripts 'tracking') -Force | Out-Null
        Copy-Item -LiteralPath (Join-Path $scriptRoot 'tracking\lib.ps1') -Destination (Join-Path $tempScripts 'tracking\lib.ps1')
        foreach ($file in (Get-ChildItem -LiteralPath $subDir -Filter '*.ps1' -File)) {
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $tempSub $file.Name)
        }
        $tempEntry = Join-Path $tempScripts 'queue-runner.ps1'
        $baseHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Add-Content -LiteralPath $tempEntry -Value '# changed entry'
        $entryHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-SpTrue ($entryHash -ne $baseHash) 'split-reload-coverage' 'modifying the entry point changes the hash'
        Add-Content -LiteralPath (Join-Path $tempSub 'delivery.ps1') -Value '# changed'
        $modifiedHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-SpTrue ($modifiedHash -ne $entryHash) 'split-reload-coverage' 'modifying a submodule changes the hash'
        $added = Join-Path $tempSub 'extra.ps1'
        Set-Content -LiteralPath $added -Value 'function Test-Extra { }'
        $addedHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-SpTrue ($addedHash -ne $modifiedHash) 'split-reload-coverage' 'adding a submodule changes the hash'
        Remove-Item -LiteralPath $added -Force
        $removedHash = Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $tempEntry
        Assert-SpTrue ($removedHash -ne $addedHash) 'split-reload-coverage' 'removing a submodule changes the hash'
        $missingEntry = Join-Path $tempRoot 'missing-entry.ps1'
        $threwMissingEntry = $false
        try {
            Get-RunnerScriptHash -ScriptRoot $tempScripts -EntryPath $missingEntry | Out-Null
        } catch {
            $threwMissingEntry = $true
        }
        Assert-SpTrue $threwMissingEntry 'split-reload-coverage' 'a missing entry script throws'
        $noSubScripts = Join-Path $tempRoot 'nosub\scripts'
        New-Item -ItemType Directory -Path $noSubScripts -Force | Out-Null
        $noSubEntry = Join-Path $noSubScripts 'queue-runner.ps1'
        Set-Content -LiteralPath $noSubEntry -Value '# entry'
        Set-Content -LiteralPath (Join-Path $noSubScripts 'harness-invocation.ps1') -Value '# harness'
        $threwMissingSub = $false
        try {
            Get-RunnerScriptHash -ScriptRoot $noSubScripts -EntryPath $noSubEntry | Out-Null
        } catch {
            $threwMissingSub = $true
        }
        Assert-SpTrue $threwMissingSub 'split-reload-coverage' 'a missing submodule directory throws'
        $noHarnessScripts = Join-Path $tempRoot 'noharness\scripts'
        $noHarnessSub = Join-Path $noHarnessScripts 'queue-runner'
        New-Item -ItemType Directory -Path $noHarnessSub -Force | Out-Null
        $noHarnessEntry = Join-Path $noHarnessScripts 'queue-runner.ps1'
        Set-Content -LiteralPath $noHarnessEntry -Value '# entry'
        $threwMissingHarness = $false
        try {
            Get-RunnerScriptHash -ScriptRoot $noHarnessScripts -EntryPath $noHarnessEntry | Out-Null
        } catch {
            $threwMissingHarness = $true
        }
        Assert-SpTrue $threwMissingHarness 'split-reload-coverage' 'a missing harness helper throws'
    } finally {
        if (Test-Path -LiteralPath $tempRoot) { Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue }
    }
    Write-Host 'PASS split-reload-coverage'

    # --- split-selftest-switches -------------------------------------------
    $selfTestParams = @($paramNames | Where-Object { $_ -like 'SelfTest*' })
    $expectedSwitches = @('SelfTestCheckWait', 'SelfTestRebalance', 'SelfTestLaneWorktree', 'SelfTestRepair', 'SelfTestTooling', 'SelfTestTriage', 'SelfTestGracefulStop', 'SelfTestProcessReap', 'SelfTestFixtureFreeze', 'SelfTestSplit')
    Assert-SpEqual $selfTestParams.Count 10 'split-selftest-switches' 'the entry point declares ten SelfTest switches'
    Assert-SpEqual (@($selfTestParams | Sort-Object) -join ',') (@($expectedSwitches | Sort-Object) -join ',') 'split-selftest-switches' 'the SelfTest switches match the expected ten'
    $mainFunc = $entryAst.EndBlock.Statements | Where-Object { $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq 'Invoke-QueueRunnerMain' } | Select-Object -First 1
    Assert-SpTrue ($null -ne $mainFunc) 'split-selftest-switches' 'Invoke-QueueRunnerMain is defined'
    $dispatch = @{}
    $walkDispatch = $null
    $walkDispatch = {
        param($statements)
        foreach ($stmt in @($statements)) {
            if ($stmt -is [System.Management.Automation.Language.IfStatementAst]) {
                $cond = $stmt.Clauses[0].Item1.Extent.Text.Trim()
                if ($cond -cmatch '^\$SelfTest[A-Z]\w*$') {
                    $dispatch[$cond.Substring(1)] = $stmt.Clauses[0].Item2.Extent.Text
                }
                foreach ($clause in $stmt.Clauses) { & $walkDispatch $clause.Item2.Statements }
                if ($stmt.ElseClause) { & $walkDispatch $stmt.ElseClause.Statements }
            } elseif ($stmt -is [System.Management.Automation.Language.TryStatementAst]) {
                & $walkDispatch $stmt.Body.Statements
                foreach ($catchClause in $stmt.CatchClauses) { & $walkDispatch $catchClause.Body.Statements }
                if ($stmt.Finally) { & $walkDispatch $stmt.Finally.Statements }
            }
        }
    }
    & $walkDispatch $mainFunc.Body.EndBlock.Statements
    Assert-SpEqual $dispatch.Count 10 'split-selftest-switches' 'the entry point dispatches exactly ten SelfTest switches'
    $expectedDispatch = @{
        SelfTestCheckWait = 'Invoke-CheckWaitSelfTests'
        SelfTestRebalance = 'Invoke-RebalanceSelfTests'
        SelfTestLaneWorktree = 'Invoke-LaneWorktreeSelfTests'
        SelfTestRepair = 'Invoke-RepairSelfTests'
        SelfTestTooling = 'Invoke-ToolingSelfTests'
        SelfTestTriage = 'Invoke-TriageSelfTests'
        SelfTestGracefulStop = 'Invoke-GracefulStopSelfTests'
        SelfTestProcessReap = 'Invoke-ProcessReapSelfTests'
        SelfTestFixtureFreeze = 'Invoke-FixtureFreezeSelfTests'
        SelfTestSplit = 'Invoke-SplitSelfTests'
    }
    foreach ($sw in $expectedDispatch.Keys) {
        Assert-SpTrue ($dispatch.ContainsKey($sw)) 'split-selftest-switches' ("missing dispatch for $sw")
        Assert-SpTrue ($dispatch[$sw] -match [regex]::Escape($expectedDispatch[$sw])) 'split-selftest-switches' ("$sw does not dispatch to $($expectedDispatch[$sw])")
    }
    Write-Host 'PASS split-selftest-switches'
}
