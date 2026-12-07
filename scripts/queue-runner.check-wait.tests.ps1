#requires -Version 7
# Standalone check-wait self-tests for scripts/queue-runner.ps1.
#
# Invoked by `queue-runner.ps1 -SelfTestCheckWait` with `&` from the runner
# script's scope, so the runner's Get-CheckVerdict, Get-CheckWaitMinutes, and
# Wait-ForCheckRegistration are visible here. No Pester, no gh, no real sleep,
# no queue file, no network: Probe/Sleep/UtcNow are deterministic fakes.
#
# Prints `PASS <case>` as each case passes and throws on the first failure.

foreach ($name in 'Get-CheckVerdict', 'Get-CheckWaitMinutes', 'Wait-ForCheckRegistration') {
    if (-not (Get-Command -Name $name -ErrorAction SilentlyContinue)) {
        throw "check-wait self-tests must run through queue-runner.ps1 -SelfTestCheckWait (missing $name)"
    }
}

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

# --- first-probe-registers -------------------------------------------------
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

# --- registration-succeeds-after-retries -----------------------------------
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

# --- registration-budget-expires -------------------------------------------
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

# --- setting-precedence ----------------------------------------------------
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

# --- completed-failure-blocks ----------------------------------------------
$failure = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'COMPLETED'; conclusion = 'FAILURE' }
$verdict = Get-CheckVerdict -Rollup @($failure)
Assert-CwTrue (-not $verdict.Ok) 'completed-failure-blocks' 'COMPLETED/FAILURE must block'
$success = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'COMPLETED'; conclusion = 'SUCCESS' }
$verdict = Get-CheckVerdict -Rollup @($success)
Assert-CwTrue ($verdict.Ok) 'completed-failure-blocks' 'COMPLETED/SUCCESS must pass'
$pending = [pscustomobject]@{ __typename = 'CheckRun'; name = 'build'; status = 'IN_PROGRESS'; conclusion = $null }
$verdict = Get-CheckVerdict -Rollup @($pending)
Assert-CwTrue (-not $verdict.Ok) 'completed-failure-blocks' 'non-COMPLETED must block'
Write-Host 'PASS completed-failure-blocks'

# --- missing-rollup-blocks -------------------------------------------------
$verdict = Get-CheckVerdict -Rollup $null
Assert-CwTrue (-not $verdict.Ok) 'missing-rollup-blocks' 'null rollup must block'
$verdict = Get-CheckVerdict -Rollup @()
Assert-CwTrue (-not $verdict.Ok) 'missing-rollup-blocks' 'empty rollup must block'
Write-Host 'PASS missing-rollup-blocks'
