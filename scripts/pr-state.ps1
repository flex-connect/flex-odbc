# Read-only PR state watcher for the flex-odbc task queue.
#
# Waits for `gh pr checks --watch` within a budget, then reads the PR rollup
# with `gh pr view` and prints one compact JSON line:
#   {"state":"...","mergeable":"...","failing":[...],"pending":[...],"url":"..."}
# Exit codes: 0 terminal state printed, 3 budget expired with pending printed,
# 1 gh failed or output unparseable (no JSON), 2 usage error.
param(
    [int]$PrNumber = 0,
    [int]$BudgetSeconds = 300,
    [int]$IntervalSeconds = 15,
    [string]$GhPath = 'gh',
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

function Get-SortedUnique([string[]]$Items) {
    $set = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    foreach ($item in $Items) {
        if ($null -ne $item) { [void]$set.Add([string]$item) }
    }
    $arr = [string[]]@($set)
    [Array]::Sort($arr, [System.StringComparer]::Ordinal)
    return ,$arr
}

function Get-PrStateFromJson([string]$Json) {
    $data = $Json | ConvertFrom-Json
    $state = ''
    if ($data.PSObject.Properties['state']) { $state = [string]$data.state }
    $mergeable = 'UNKNOWN'
    if ($data.PSObject.Properties['mergeable'] -and -not [string]::IsNullOrWhiteSpace([string]$data.mergeable)) {
        $mergeable = [string]$data.mergeable
    }
    $mergeStateStatus = ''
    if ($data.PSObject.Properties['mergeStateStatus']) { $mergeStateStatus = [string]$data.mergeStateStatus }
    $url = ''
    if ($data.PSObject.Properties['url']) { $url = [string]$data.url }
    $checks = @()
    if ($data.PSObject.Properties['statusCheckRollup'] -and $null -ne $data.statusCheckRollup) {
        $checks = @($data.statusCheckRollup)
    }
    $failing = [System.Collections.Generic.List[string]]::new()
    $pending = [System.Collections.Generic.List[string]]::new()
    foreach ($check in $checks) {
        if ($null -eq $check) { continue }
        $type = ''
        if ($check.PSObject.Properties['__typename']) { $type = [string]$check.__typename }
        $name = ''
        if ($check.PSObject.Properties['name'] -and $check.name) { $name = [string]$check.name }
        elseif ($check.PSObject.Properties['context'] -and $check.context) { $name = [string]$check.context }
        if (-not $name) { $name = '(unnamed)' }
        if ($type -eq 'StatusContext') {
            $checkState = ''
            if ($check.PSObject.Properties['state']) { $checkState = [string]$check.state }
            if ($checkState -in @('ERROR', 'FAILURE')) { $failing.Add($name) }
            elseif ($checkState -in @('PENDING', 'EXPECTED')) { $pending.Add($name) }
            elseif ($checkState -ne 'SUCCESS') { $pending.Add($name) }
        } else {
            $status = ''
            if ($check.PSObject.Properties['status']) { $status = [string]$check.status }
            $conclusion = ''
            if ($check.PSObject.Properties['conclusion']) { $conclusion = [string]$check.conclusion }
            if ($status -in @('IN_PROGRESS', 'QUEUED', 'PENDING', 'EXPECTED')) {
                $pending.Add($name)
            } elseif ($status -eq 'COMPLETED') {
                if ($conclusion -notin @('SUCCESS', 'SKIPPED', 'NEUTRAL')) { $failing.Add($name) }
            } elseif ($status -eq '') {
                if ($conclusion -in @('SUCCESS', 'SKIPPED', 'NEUTRAL')) { }
                elseif ($conclusion -in @('FAILURE', 'TIMED_OUT', 'CANCELLED', 'ACTION_REQUIRED', 'STARTUP_FAILURE', 'STALE')) { $failing.Add($name) }
                else { $pending.Add($name) }
            } else {
                $pending.Add($name)
            }
        }
    }
    $failingArr = Get-SortedUnique $failing.ToArray()
    $pendingArr = Get-SortedUnique $pending.ToArray()
    $computed = 'green'
    if ($state -eq 'MERGED') { $computed = 'merged' }
    elseif ($state -eq 'CLOSED') { $computed = 'closed' }
    elseif ($mergeable -eq 'CONFLICTING' -or $mergeStateStatus -eq 'DIRTY') { $computed = 'conflict' }
    elseif ($failingArr.Count -gt 0) { $computed = 'failed' }
    elseif ($pendingArr.Count -gt 0) { $computed = 'pending' }
    return [pscustomobject]@{
        state     = $computed
        mergeable = $mergeable
        failing   = @($failingArr)
        pending   = @($pendingArr)
        url       = $url
    }
}

function Format-PrStateJson($State) {
    $ordered = [ordered]@{
        state     = [string]$State.state
        mergeable = [string]$State.mergeable
        failing   = @($State.failing)
        pending   = @($State.pending)
        url       = [string]$State.url
    }
    return ($ordered | ConvertTo-Json -Compress -Depth 5)
}

function Start-GhChild([string]$GhPath, [string[]]$Arguments) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    if ($GhPath -match '\.ps1$') {
        $psi.FileName = (Get-Process -Id $PID).Path
        $psi.ArgumentList.Add('-NoProfile')
        $psi.ArgumentList.Add('-File')
        $psi.ArgumentList.Add($GhPath)
        foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
    } elseif ($GhPath -match '\.(cmd|bat)$') {
        $psi.FileName = $env:ComSpec
        $psi.ArgumentList.Add('/c')
        $psi.ArgumentList.Add($GhPath)
        foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
    } else {
        $psi.FileName = $GhPath
        foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
    }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    return [pscustomobject]@{ Process = $proc; OutTask = $outTask; ErrTask = $errTask }
}

function Invoke-PrState([int]$PrNumber, [int]$BudgetSeconds, [int]$IntervalSeconds, [string]$GhPath) {
    if ($PrNumber -le 0) {
        [Console]::Error.WriteLine('pr-state: -PrNumber must be a positive integer')
        $script:PrStateExitCode = 2; return
    }
    if ($BudgetSeconds -le 0) {
        [Console]::Error.WriteLine('pr-state: -BudgetSeconds must be a positive integer')
        $script:PrStateExitCode = 2; return
    }
    if ($IntervalSeconds -le 0) {
        [Console]::Error.WriteLine('pr-state: -IntervalSeconds must be a positive integer')
        $script:PrStateExitCode = 2; return
    }
    $deadline = [DateTime]::UtcNow.AddSeconds($BudgetSeconds)
    while ($true) {
        $remainingMs = [int][Math]::Max(0, [Math]::Floor(($deadline - [DateTime]::UtcNow).TotalMilliseconds))
        try {
            $watch = Start-GhChild $GhPath @('pr', 'checks', "$PrNumber", '--watch', '--interval', "$IntervalSeconds")
        } catch {
            [Console]::Error.WriteLine("pr-state: cannot run gh: $($_.Exception.Message)")
            $script:PrStateExitCode = 1; return
        }
        try {
            if (-not $watch.Process.WaitForExit($remainingMs)) {
                try { $watch.Process.Kill($true) } catch { }
            }
            try { [void]$watch.OutTask.Wait(1000) } catch { }
            try { [void]$watch.ErrTask.Wait(1000) } catch { }
        } finally {
            try { $watch.Process.Dispose() } catch { }
        }

        $LASTEXITCODE = 0
        try {
            $viewOutput = @(& $GhPath pr view $PrNumber --json 'state,mergeable,mergeStateStatus,statusCheckRollup,url' 2>$null)
            $viewCode = $LASTEXITCODE
        } catch {
            [Console]::Error.WriteLine("pr-state: cannot run gh: $($_.Exception.Message)")
            $script:PrStateExitCode = 1; return
        }
        if ($viewCode -ne 0) {
            [Console]::Error.WriteLine("pr-state: gh pr view failed (exit $viewCode)")
            $script:PrStateExitCode = 1; return
        }
        $jsonText = (@($viewOutput | ForEach-Object { [string]$_ }) -join "`n").Trim()
        if ([string]::IsNullOrWhiteSpace($jsonText)) {
            [Console]::Error.WriteLine('pr-state: gh pr view returned no JSON')
            $script:PrStateExitCode = 1; return
        }
        try {
            $state = Get-PrStateFromJson $jsonText
        } catch {
            [Console]::Error.WriteLine("pr-state: cannot parse gh pr view JSON: $($_.Exception.Message)")
            $script:PrStateExitCode = 1; return
        }
        $out = Format-PrStateJson $state
        if ($state.state -ne 'pending') {
            Write-Output $out
            $script:PrStateExitCode = 0; return
        }
        $remaining = ($deadline - [DateTime]::UtcNow).TotalSeconds
        if ($remaining -le 0) {
            Write-Output $out
            $script:PrStateExitCode = 3; return
        }
        $sleepSeconds = [Math]::Min($IntervalSeconds, [Math]::Max(1, [int][Math]::Ceiling($remaining)))
        Start-Sleep -Seconds $sleepSeconds
        if (([DateTime]::UtcNow) -ge $deadline) {
            Write-Output $out
            $script:PrStateExitCode = 3; return
        }
    }
}

function Invoke-PrStateSelfTests {
    function Assert-PrTrue {
        param([bool]$Condition, [string]$Case, [string]$Detail)
        if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
    }

    function Assert-PrEqual {
        param($Actual, $Expected, [string]$Case, [string]$Detail)
        if ($Actual -ne $Expected) {
            throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
        }
    }

    $scriptPath = $PSCommandPath
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-prstate-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp -Force | Out-Null
    $savedViewJson = $env:PRSTATE_VIEW_JSON
    $savedViewFail = $env:PRSTATE_VIEW_FAIL
    $savedWatchExit = $env:PRSTATE_WATCH_EXIT
    try {
        $fixture = Join-Path $temp 'gh-fixture.ps1'
        $fixtureContent = @'
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Rest)
if ($Rest.Count -ge 2 -and $Rest[0] -eq 'pr' -and $Rest[1] -eq 'checks') {
    if ($env:PRSTATE_WATCH_EXIT) { exit [int]$env:PRSTATE_WATCH_EXIT }
    exit 0
}
if ($Rest.Count -ge 2 -and $Rest[0] -eq 'pr' -and $Rest[1] -eq 'view') {
    if ($env:PRSTATE_VIEW_FAIL) { [Console]::Error.WriteLine('view failed'); exit 1 }
    Write-Output $env:PRSTATE_VIEW_JSON
    exit 0
}
exit 1
'@
        Set-Content -LiteralPath $fixture -Value $fixtureContent -Encoding utf8

        function Invoke-PrStateProcess([string[]]$Arguments) {
            $psi = [System.Diagnostics.ProcessStartInfo]::new()
            $psi.FileName = (Get-Process -Id $PID).Path
            $psi.ArgumentList.Add('-NoProfile')
            $psi.ArgumentList.Add('-File')
            $psi.ArgumentList.Add($scriptPath)
            foreach ($a in $Arguments) { $psi.ArgumentList.Add($a) }
            $psi.UseShellExecute = $false
            $psi.RedirectStandardOutput = $true
            $psi.RedirectStandardError = $true
            $psi.CreateNoWindow = $true
            $p = [System.Diagnostics.Process]::Start($psi)
            $outTask = $p.StandardOutput.ReadToEndAsync()
            $errTask = $p.StandardError.ReadToEndAsync()
            $p.WaitForExit()
            $result = [pscustomobject]@{
                ExitCode = $p.ExitCode
                Stdout   = $outTask.Result.Trim()
                Stderr   = $errTask.Result.Trim()
            }
            $p.Dispose()
            return $result
        }

        $url = 'https://example.invalid/pr/1'
        $greenJson = '{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS"},{"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"SKIPPED"},{"__typename":"CheckRun","name":"docs","status":"COMPLETED","conclusion":"NEUTRAL"}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $greenJson
        Assert-PrEqual $s.state 'green' 'green' 'state'
        Assert-PrEqual $s.mergeable 'MERGEABLE' 'green' 'mergeable'
        Assert-PrEqual (@($s.failing).Count) 0 'green' 'failing is empty'
        Assert-PrEqual (@($s.pending).Count) 0 'green' 'pending is empty'
        Assert-PrEqual $s.url $url 'green' 'url'
        Write-Host 'PASS green'

        $pendingJson = '{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"CheckRun","name":"build","status":"IN_PROGRESS","conclusion":""}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $pendingJson
        Assert-PrEqual $s.state 'pending' 'pending' 'state'
        Assert-PrEqual (@($s.pending) -join ',') 'build' 'pending' 'pending list'
        Write-Host 'PASS pending'

        $failedJson = '{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"FAILURE"}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $failedJson
        Assert-PrEqual $s.state 'failed' 'failed' 'state'
        Assert-PrEqual (@($s.failing) -join ',') 'build' 'failed' 'failing list'
        Write-Host 'PASS failed'

        $conflictJson = '{"state":"OPEN","mergeable":"CONFLICTING","mergeStateStatus":"DIRTY","statusCheckRollup":[],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $conflictJson
        Assert-PrEqual $s.state 'conflict' 'conflict' 'state'
        Write-Host 'PASS conflict'

        $closedJson = '{"state":"CLOSED","mergeable":"UNKNOWN","mergeStateStatus":"UNKNOWN","statusCheckRollup":[],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $closedJson
        Assert-PrEqual $s.state 'closed' 'closed' 'state'
        Write-Host 'PASS closed'

        $mergedJson = '{"state":"MERGED","mergeable":"UNKNOWN","mergeStateStatus":"UNKNOWN","statusCheckRollup":[],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $mergedJson
        Assert-PrEqual $s.state 'merged' 'merged' 'state'
        Write-Host 'PASS merged'

        $mixedJson = '{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"CheckRun","name":"fail","status":"COMPLETED","conclusion":"FAILURE"},{"__typename":"CheckRun","name":"wait","status":"IN_PROGRESS","conclusion":""}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $mixedJson
        Assert-PrEqual $s.state 'failed' 'mixed' 'failed wins'
        Assert-PrEqual (@($s.failing) -join ',') 'fail' 'mixed' 'failing list'
        Assert-PrEqual (@($s.pending) -join ',') 'wait' 'mixed' 'pending list'
        Write-Host 'PASS mixed'

        $statusErrorJson = '{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"StatusContext","context":"ci/error","state":"ERROR"}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $statusErrorJson
        Assert-PrEqual $s.state 'failed' 'status-context' 'ERROR is failed'
        Assert-PrEqual (@($s.failing) -join ',') 'ci/error' 'status-context' 'failing list'
        $statusPendingJson = '{"state":"OPEN","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","statusCheckRollup":[{"__typename":"StatusContext","context":"ci/pending","state":"PENDING"}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $statusPendingJson
        Assert-PrEqual $s.state 'pending' 'status-context' 'PENDING is pending'
        Assert-PrEqual (@($s.pending) -join ',') 'ci/pending' 'status-context' 'pending list'
        Write-Host 'PASS status-context'

        $unknownJson = '{"state":"OPEN","statusCheckRollup":[{"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS"}],"url":"' + $url + '"}'
        $s = Get-PrStateFromJson $unknownJson
        Assert-PrEqual $s.state 'green' 'unknown-mergeable' 'state'
        Assert-PrEqual $s.mergeable 'UNKNOWN' 'unknown-mergeable' 'mergeable defaults to UNKNOWN'
        Write-Host 'PASS unknown-mergeable'

        $exact = Format-PrStateJson $s
        Assert-PrEqual $exact ('{"state":"green","mergeable":"UNKNOWN","failing":[],"pending":[],"url":"' + $url + '"}') 'exact-json' 'compact JSON with ordered keys'
        Write-Host 'PASS exact-json'

        # --- process-level cases --------------------------------------------
        $env:PRSTATE_VIEW_JSON = $pendingJson
        $env:PRSTATE_VIEW_FAIL = $null
        $env:PRSTATE_WATCH_EXIT = $null
        $r = Invoke-PrStateProcess @('-PrNumber', '1', '-BudgetSeconds', '1', '-IntervalSeconds', '1', '-GhPath', $fixture)
        Assert-PrEqual $r.ExitCode 3 'budget-expiry' ("exit code; stdout: $($r.Stdout); stderr: $($r.Stderr)")
        Assert-PrTrue ($r.Stdout -match '"state":"pending"') 'budget-expiry' ("stdout: $($r.Stdout)")
        Write-Host 'PASS budget-expiry'

        $env:PRSTATE_VIEW_JSON = $greenJson
        $env:PRSTATE_VIEW_FAIL = '1'
        $r = Invoke-PrStateProcess @('-PrNumber', '1', '-BudgetSeconds', '5', '-IntervalSeconds', '1', '-GhPath', $fixture)
        Assert-PrEqual $r.ExitCode 1 'gh-failure' ("exit code; stderr: $($r.Stderr)")
        Assert-PrEqual $r.Stdout '' 'gh-failure' 'no JSON on stdout'
        Assert-PrTrue ($r.Stderr.Length -gt 0) 'gh-failure' 'an error is printed to stderr'
        Write-Host 'PASS gh-failure'

        $env:PRSTATE_VIEW_FAIL = $null
        $env:PRSTATE_VIEW_JSON = $greenJson
        $env:PRSTATE_WATCH_EXIT = '1'
        $r = Invoke-PrStateProcess @('-PrNumber', '1', '-BudgetSeconds', '5', '-IntervalSeconds', '1', '-GhPath', $fixture)
        Assert-PrEqual $r.ExitCode 0 'watch-nonzero' ("exit code; stderr: $($r.Stderr)")
        Assert-PrEqual $r.Stdout ('{"state":"green","mergeable":"MERGEABLE","failing":[],"pending":[],"url":"' + $url + '"}') 'watch-nonzero' 'the rollup decides'
        Write-Host 'PASS watch-nonzero'

        $env:PRSTATE_WATCH_EXIT = $null
        $r = Invoke-PrStateProcess @('-PrNumber', '0', '-BudgetSeconds', '5', '-IntervalSeconds', '1', '-GhPath', $fixture)
        Assert-PrEqual $r.ExitCode 2 'invalid-args' 'PR number 0'
        Assert-PrTrue ($r.Stderr.Length -gt 0) 'invalid-args' 'stderr message for PR number'
        $r = Invoke-PrStateProcess @('-PrNumber', '1', '-BudgetSeconds', '0', '-IntervalSeconds', '1', '-GhPath', $fixture)
        Assert-PrEqual $r.ExitCode 2 'invalid-args' 'budget 0'
        $r = Invoke-PrStateProcess @('-PrNumber', '1', '-BudgetSeconds', '5', '-IntervalSeconds', '0', '-GhPath', $fixture)
        Assert-PrEqual $r.ExitCode 2 'invalid-args' 'interval 0'
        Write-Host 'PASS invalid-args'
    } finally {
        $env:PRSTATE_VIEW_JSON = $savedViewJson
        $env:PRSTATE_VIEW_FAIL = $savedViewFail
        $env:PRSTATE_WATCH_EXIT = $savedWatchExit
        if (Test-Path -LiteralPath $temp) {
            Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

if ($SelfTest) {
    try {
        Invoke-PrStateSelfTests
        Write-Host 'all pr-state self-tests passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

$script:PrStateExitCode = 0
Invoke-PrState -PrNumber $PrNumber -BudgetSeconds $BudgetSeconds -IntervalSeconds $IntervalSeconds -GhPath $GhPath
exit $script:PrStateExitCode
