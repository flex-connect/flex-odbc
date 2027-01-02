# Run the script self-tests and queue-runner -SelfTest* switches in parallel
# processes. CI (queue_runner_selftest and scripts_selftest) and the local gate
# both call this script, so the command list, required queue-runner switches,
# throttle, timeout, and log layout cannot drift.
#
# Jobs run as `pwsh -NoProfile -NonInteractive -File <script> <switch>` (python
# self-tests through `python`) from the repository root, at most -Throttle at a
# time (-Sequential forces 1). PSScriptAnalyzer runs as its own job in the same
# wave when the module is installed; otherwise it is skipped. Each job writes
# `.local/script-selftest-logs/<stamp>-<PID>-<guid>/<job>.log`; a timed-out job is killed as
# a process tree and reported as exit 124. Every job still runs on failure and
# all failures are reported before a non-zero exit.
#
# -Plan prints the command list and queue-runner switch truth as JSON without
# running anything. -QueueRunnerOnly runs only the queue-runner switches;
# -ScriptsOnly runs only the script commands and PSScriptAnalyzer. With
# neither, all jobs run.
#
# -SelfTest runs the hermetic runner self-tests against temporary scripts; it
# parses the repository queue-runner.ps1 param block for plan checks and uses
# no network.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$QueueRunnerPath = '',
    [int]$Throttle = 3,
    [int]$TimeoutSeconds = 600,
    [string]$LogRoot = '',
    [switch]$Sequential,
    [switch]$QueueRunnerOnly,
    [switch]$ScriptsOnly,
    [switch]$SkipPSScriptAnalyzer,
    [switch]$Plan,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'queue-runner\claude-invoke.ps1')

function Get-QueueRunnerSelfTestSwitches {
    param([string]$Path)

    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$errors)
    $switches = @()
    if ($null -ne $ast -and $null -ne $ast.ParamBlock) {
        $switches = @($ast.ParamBlock.Parameters |
            Where-Object { $_.Name.VariablePath.UserPath -match '^SelfTest' } |
            ForEach-Object { '-' + $_.Name.VariablePath.UserPath })
    }
    $requiredSwitches = @(
        '-SelfTestCheckWait', '-SelfTestRebalance', '-SelfTestLaneWorktree',
        '-SelfTestRepair', '-SelfTestTooling', '-SelfTestTriage',
        '-SelfTestGracefulStop', '-SelfTestProcessReap', '-SelfTestFixtureFreeze',
        '-SelfTestSplit'
    )
    foreach ($required in $requiredSwitches) {
        if ($switches -notcontains $required) {
            throw "$Path is missing the $required switch"
        }
    }
    return [pscustomobject]@{
        Switches = $switches
        Required = $requiredSwitches
    }
}

function Get-ScriptSelfTestCommands {
    return @(
        [pscustomobject]@{ Script = 'scripts/test.ps1'; Switch = '-SelfTestJobTimeout' },
        [pscustomobject]@{ Script = 'scripts/run-test-binaries.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/replay-scenarios.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/queue-proposer.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/queue-control.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-fixture-freeze.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-risky-diff.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/pr-state.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/queue-usage.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/queue-monitor.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/build-dev-bundle.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/test-dev-bundle.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-tracking.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/backfill-tracking-pr-links.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/gate.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/cleanup-local.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/build-sdk.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/dm-provisioning.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/test-dm.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/start-sidecar.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-adr-grill.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-agent-docs.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-audit-deliverable.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-docs-export-surface.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-rs-line-budget.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-secrets.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-doc-consistency.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'scripts/check-adr-status.ps1'; Switch = '-SelfTest' },
        [pscustomobject]@{ Script = 'tools/backlog-dashboard/backlog_scan.py'; Switch = '--self-test' },
        [pscustomobject]@{ Script = 'tools/backlog-dashboard/server.py'; Switch = '--self-test' },
        [pscustomobject]@{ Script = 'scripts/run-script-selftests.ps1'; Switch = '-SelfTest' }
    )
}

function Get-SelfTestPlan {
    param(
        [string]$QueueRunnerScriptPath,
        [string]$RepositoryRoot
    )

    if (-not $QueueRunnerScriptPath) {
        $QueueRunnerScriptPath = Join-Path $RepositoryRoot 'scripts\queue-runner.ps1'
    }
    $parsed = Get-QueueRunnerSelfTestSwitches -Path $QueueRunnerScriptPath
    return [pscustomobject]@{
        Run                         = $true
        QueueRunnerSwitches         = @($parsed.Switches)
        RequiredQueueRunnerSwitches = @($parsed.Required)
        Commands                    = @(Get-ScriptSelfTestCommands)
        RunPSScriptAnalyzer         = $true
    }
}

function Get-EffectiveSelfTestThrottle {
    param([int]$RequestedThrottle, [bool]$IsSequential)

    if ($IsSequential -or $RequestedThrottle -lt 1) { return 1 }
    return $RequestedThrottle
}

function Get-PowerShellPath {
    return (Get-Process -Id $PID).Path
}

function New-SelfTestJob {
    param(
        [string]$Name,
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$WorkingDirectory,
        [string]$LogBase,
        [int]$JobTimeoutSeconds = 0
    )

    return @{
        Name             = $Name
        FilePath         = $FilePath
        Arguments        = @($Arguments)
        WorkingDirectory = $WorkingDirectory
        LogBase          = $LogBase
        TimeoutSeconds   = $JobTimeoutSeconds
    }
}

function New-RepoScriptJob {
    param(
        [string]$RepoRoot,
        [string]$Script,
        [string]$Switch,
        [string]$PowerShellPath,
        [string]$NamePrefix = ''
    )

    $scriptPath = Join-Path $RepoRoot $Script
    $base = (($Script -replace '\.ps1$', '') -replace '[^A-Za-z0-9_.-]', '_') + '--' + ($Switch.TrimStart('-') -replace '[^A-Za-z0-9_.-]', '_')
    if ($Script -like '*.py') {
        return @{
            Pending = $true
            Name    = "$Script $Switch"
            Script  = $Script
            Switch  = $Switch
            LogBase = $base
        }
    }
    $name = "$Script $Switch"
    if ($NamePrefix) { $name = "$NamePrefix $name" }
    $job = New-SelfTestJob -Name $name -FilePath $PowerShellPath `
        -Arguments @('-NoProfile', '-NonInteractive', '-File', $scriptPath, $Switch) `
        -WorkingDirectory $RepoRoot -LogBase $base
    $job['Pending'] = $false
    return $job
}

function Resolve-PythonSelfTestJob {
    # Turn a pending python job into a runnable job through `python`, or return
    # a failure message when python is unavailable.
    param($PendingJob, [string]$RepoRoot)

    $python = Get-Command python -ErrorAction SilentlyContinue
    if (-not $python) {
        return [pscustomobject]@{
            Job     = $null
            Failure = "python is required for the $($PendingJob.Script) self-test"
        }
    }
    $scriptPath = Join-Path $RepoRoot $PendingJob.Script
    return [pscustomobject]@{
        Job     = (New-SelfTestJob -Name $PendingJob.Name -FilePath $python.Source `
                -Arguments @($scriptPath, $PendingJob.Switch) `
                -WorkingDirectory $RepoRoot -LogBase $PendingJob.LogBase)
        Failure = ''
    }
}

function New-PSScriptAnalyzerJob {
    param([string]$RepoRoot, [string]$PowerShellPath)

    $scriptsPath = (Join-Path $RepoRoot 'scripts').Replace("'", "''")
    $settingsPath = (Join-Path $RepoRoot 'scripts\PSScriptAnalyzerSettings.psd1').Replace("'", "''")
    $command = "Import-Module PSScriptAnalyzer -ErrorAction Stop; " +
        "`$findings = @(Invoke-ScriptAnalyzer -Path '$scriptsPath' -Recurse -Severity Error,Warning -Settings '$settingsPath'); " +
        "if (`$findings.Count -gt 0) { " +
        "`$findings | Format-Table -AutoSize | Out-String | Write-Output; " +
        "Write-Error ('PSScriptAnalyzer reported ' + `$findings.Count + ' finding(s)'); exit 1 }"
    return New-SelfTestJob -Name 'PSScriptAnalyzer' -FilePath $PowerShellPath `
        -Arguments @('-NoProfile', '-NonInteractive', '-Command', $command) `
        -WorkingDirectory $RepoRoot -LogBase 'PSScriptAnalyzer'
}

function New-UniqueLogDirectory {
    param([string]$BaseRoot)

    if (-not (Test-Path -LiteralPath $BaseRoot)) {
        [void][System.IO.Directory]::CreateDirectory($BaseRoot)
    }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $candidate = Join-Path $BaseRoot ("{0}-{1}-{2}" -f $stamp, $PID, [guid]::NewGuid().ToString('N').Substring(0, 8))
    [void][System.IO.Directory]::CreateDirectory($candidate)
    return $candidate
}

function Close-SelfTestState {
    param($State, [switch]$KillProcess)

    if ($null -ne $State.Process) {
        if ($KillProcess) {
            try {
                if (-not $State.Process.HasExited) { $State.Process.Kill($true) }
            } catch {
                try { Stop-Process -Id $State.Process.Id -Force -ErrorAction SilentlyContinue } catch { }
            }
        }
    }
    if ($null -ne $State.JobHandle) {
        try { [void][FlexOdbcJobObject]::CloseHandle($State.JobHandle) } catch { }
        $State.JobHandle = $null
    }
}

function Read-SelfTestStreamText {
    param($Task, [int]$WaitMilliseconds = 5000)

    if ($null -eq $Task) { return '' }
    try {
        if ($Task.Wait($WaitMilliseconds)) { return [string]$Task.GetAwaiter().GetResult() }
    } catch { }
    return ''
}

function Start-SelfTestProcess {
    param(
        $Job,
        [string]$LogFile
    )

    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = [string]$Job.FilePath
    foreach ($arg in @($Job.Arguments)) {
        $psi.ArgumentList.Add([string]$arg)
    }
    $psi.WorkingDirectory = [string]$Job.WorkingDirectory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($psi)
    $jobHandle = $null
    try {
        $jobHandle = New-FlexJobObject
        if (-not (Add-ProcessToFlexJobObject $jobHandle $process)) {
            try { [void][FlexOdbcJobObject]::CloseHandle($jobHandle) } catch { }
            $jobHandle = $null
        }
    } catch {
        if ($null -ne $jobHandle) {
            try { [void][FlexOdbcJobObject]::CloseHandle($jobHandle) } catch { }
        }
        $jobHandle = $null
    }
    try {
        $state = [pscustomobject]@{
            Process          = $process
            Stdout           = $process.StandardOutput.ReadToEndAsync()
            Stderr           = $process.StandardError.ReadToEndAsync()
            JobHandle        = $jobHandle
            LogFile          = $LogFile
            Job              = $Job
            Started          = [System.Diagnostics.Stopwatch]::StartNew()
            EffectiveTimeout = [int]$Job.TimeoutSeconds
        }
    } catch {
        try { $process.Kill($true) } catch { }
        if ($null -ne $jobHandle) {
            try { [void][FlexOdbcJobObject]::CloseHandle($jobHandle) } catch { }
        }
        try { $process.Dispose() } catch { }
        throw
    }
    return $state
}

function Complete-SelfTestProcess {
    # Close the job object first: kill-on-close reaps descendants that could
    # otherwise hold the inherited stdout/stderr pipes open forever. Then read
    # the streams with a bound, write the log, and return the result object.
    param($State, [bool]$TimedOut, [int]$ExitCode)

    if ($null -ne $State.Process) {
        $jobMissing = $null -eq $State.JobHandle
        try {
            if (-not $State.Process.HasExited) {
                try { $State.Process.Kill($true) } catch {
                    try { Stop-Process -Id $State.Process.Id -Force -ErrorAction SilentlyContinue } catch { }
                }
            } elseif ($jobMissing) {
                # Without a job object, fall back to Kill($true) at completion.
                try { $State.Process.Kill($true) } catch {
                    try { Stop-Process -Id $State.Process.Id -Force -ErrorAction SilentlyContinue } catch { }
                }
            }
        } catch { }
    }
    Close-SelfTestState -State $State
    $stdout = Read-SelfTestStreamText -Task $State.Stdout
    $stderr = Read-SelfTestStreamText -Task $State.Stderr
    try { $State.Process.Dispose() } catch { }
    $State.Started.Stop()

    $lines = @()
    if ($TimedOut) {
        $lines += ("[timeout] {0}: killed after {1}s (process tree)" -f $State.Job.Name, $State.EffectiveTimeout)
    }
    if ($stdout) { $lines += $stdout.TrimEnd() }
    if ($stderr) { $lines += $stderr.TrimEnd() }
    $lines += ("[exit] {0}" -f $ExitCode)
    Set-Content -LiteralPath $State.LogFile -Value ($lines -join "`r`n") -Encoding utf8

    return [pscustomobject]@{
        Name     = [string]$State.Job.Name
        ExitCode = $ExitCode
        TimedOut = $TimedOut
        Log      = $State.LogFile
        Seconds  = [Math]::Round($State.Started.Elapsed.TotalSeconds, 1)
    }
}

function Invoke-SelfTestWave {
    # Run every job at most $Throttle at a time. A timed-out job is killed as a
    # process tree and reported with exit code 124. Every job still runs after a
    # failure; the caller reports all failures and chooses the exit code.
    param(
        [AllowEmptyCollection()][object[]]$Jobs = @(),
        [int]$Throttle = 3,
        [Parameter(Mandatory)][string]$LogDirectory,
        [int]$TimeoutSeconds = 600,
        [switch]$Quiet
    )

    if ($Throttle -lt 1) { $Throttle = 1 }
    if (-not (Test-Path -LiteralPath $LogDirectory)) {
        New-Item -ItemType Directory -Force -Path $LogDirectory | Out-Null
    }
    $pending = [System.Collections.Queue]::new()
    foreach ($job in @($Jobs)) { $pending.Enqueue($job) }
    $running = [System.Collections.Generic.List[object]]::new()
    $results = [System.Collections.Generic.List[object]]::new()
    $usedBases = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)

    try {
        while ($pending.Count -gt 0 -or $running.Count -gt 0) {
            while ($running.Count -lt $Throttle -and $pending.Count -gt 0) {
                $job = $pending.Dequeue()
                $base = if ($job.LogBase) { [string]$job.LogBase } else { ([string]$job.Name -replace '[^A-Za-z0-9_.-]', '_') }
                $uniqueBase = $base
                $suffix = 1
                while ($usedBases.ContainsKey($uniqueBase)) {
                    $uniqueBase = "$base-$suffix"
                    $suffix++
                }
                $usedBases[$uniqueBase] = $true
                if (-not $job.TimeoutSeconds -or [int]$job.TimeoutSeconds -le 0) {
                    $job.TimeoutSeconds = $TimeoutSeconds
                }
                if (-not $Quiet) {
                    Write-Host ("Running {0}..." -f $job.Name) -ForegroundColor Cyan
                }
                $logFile = Join-Path $LogDirectory ($uniqueBase + '.log')
                try {
                    $state = Start-SelfTestProcess -Job $job -LogFile $logFile
                    $running.Add($state)
                } catch {
                    $message = "could not start $($job.FilePath): $($_.Exception.Message)"
                    Set-Content -LiteralPath $logFile -Value @("[start] $message", '[exit] 127') -Encoding utf8
                    $failed = [pscustomobject]@{
                        Name     = [string]$job.Name
                        ExitCode = 127
                        TimedOut = $false
                        Log      = $logFile
                        Seconds  = 0
                        Message  = $message
                    }
                    [void]$results.Add($failed)
                    if (-not $Quiet) {
                        Write-Host ("FAIL {0} (exit 127, start failed) log: {1}" -f $failed.Name, $failed.Log) -ForegroundColor Red
                    }
                }
            }
            for ($i = $running.Count - 1; $i -ge 0; $i--) {
                $state = $running[$i]
                $timedOut = $false
                $exitCode = 0
                if ($state.Process.HasExited) {
                    $state.Process.WaitForExit()
                    $exitCode = $state.Process.ExitCode
                } elseif ($state.EffectiveTimeout -gt 0 -and
                    $state.Started.Elapsed.TotalSeconds -ge $state.EffectiveTimeout) {
                    $timedOut = $true
                    try { $state.Process.Kill($true) } catch {
                        try { Stop-Process -Id $state.Process.Id -Force -ErrorAction SilentlyContinue } catch { }
                    }
                    try {
                        if (-not $state.Process.WaitForExit(5000)) {
                            try { Stop-Process -Id $state.Process.Id -Force -ErrorAction SilentlyContinue } catch { }
                        }
                    } catch { }
                    $exitCode = 124
                } else {
                    continue
                }
                $result = Complete-SelfTestProcess -State $state -TimedOut $timedOut -ExitCode $exitCode
                $running.RemoveAt($i)
                [void]$results.Add($result)
                if (-not $Quiet) {
                    if ($result.ExitCode -eq 0) {
                        Write-Host ("PASS {0} ({1}s)" -f $result.Name, $result.Seconds) -ForegroundColor Green
                    } else {
                        Write-Host ("FAIL {0} (exit {1}, {2}s) log: {3}" -f $result.Name, $result.ExitCode, $result.Seconds, $result.Log) -ForegroundColor Red
                    }
                }
            }
            if ($pending.Count -gt 0 -or $running.Count -gt 0) {
                Start-Sleep -Milliseconds 50
            }
        }
    } finally {
        foreach ($state in @($running)) {
            Close-SelfTestState -State $state -KillProcess
            try { $state.Process.Dispose() } catch { }
        }
    }
    return @($results)
}

function Invoke-ScriptSelfTestsMain {
    param(
        [string]$RepositoryRoot,
        [string]$QueueRunnerScriptPath,
        [int]$RequestedThrottle,
        [int]$RequestedTimeoutSeconds,
        [string]$RequestedLogRoot,
        [bool]$OnlyQueueRunner,
        [bool]$OnlyScripts,
        [bool]$SkipAnalyzer
    )

    if ($OnlyQueueRunner -and $OnlyScripts) {
        throw '-QueueRunnerOnly and -ScriptsOnly cannot be combined'
    }
    $plan = Get-SelfTestPlan -QueueRunnerScriptPath $QueueRunnerScriptPath -RepositoryRoot $RepositoryRoot
    $psPath = Get-PowerShellPath
    $jobs = [System.Collections.Generic.List[object]]::new()
    $earlyFailures = [System.Collections.Generic.List[object]]::new()

    if (-not $OnlyScripts) {
        foreach ($switchName in @($plan.QueueRunnerSwitches)) {
            $base = 'queue-runner--' + ($switchName.TrimStart('-') -replace '[^A-Za-z0-9_.-]', '_')
            $job = New-SelfTestJob -Name "scripts/queue-runner.ps1 $switchName" -FilePath $psPath `
                -Arguments @('-NoProfile', '-NonInteractive', '-File', $QueueRunnerScriptPath, $switchName) `
                -WorkingDirectory $RepositoryRoot -LogBase $base
            $jobs.Add($job)
        }
    }

    if (-not $OnlyQueueRunner) {
        $needAnalyzer = [bool]$plan.RunPSScriptAnalyzer -and -not $SkipAnalyzer
        foreach ($command in @($plan.Commands)) {
            $job = New-RepoScriptJob -RepoRoot $RepositoryRoot -Script $command.Script -Switch $command.Switch -PowerShellPath $psPath
            if ($job['Pending']) {
                $resolved = Resolve-PythonSelfTestJob -PendingJob $job -RepoRoot $RepositoryRoot
                if ($resolved.Failure) {
                    $earlyFailures.Add([pscustomobject]@{
                            Name     = [string]$job.Name
                            ExitCode = 127
                            TimedOut = $false
                            Log      = ''
                            Seconds  = 0
                            Message  = $resolved.Failure
                        })
                } else {
                    $jobs.Add($resolved.Job)
                }
            } else {
                $jobs.Add($job)
            }
        }
        if ($needAnalyzer) {
            $module = Get-Module -ListAvailable -Name PSScriptAnalyzer -ErrorAction SilentlyContinue
            if (-not $module) {
                Write-Host 'PSScriptAnalyzer is not installed; skipping the script analyzer check.' -ForegroundColor Yellow
            } else {
                $jobs.Add((New-PSScriptAnalyzerJob -RepoRoot $RepositoryRoot -PowerShellPath $psPath))
            }
        }
    }

    if ($RequestedLogRoot) {
        $logDirectory = $RequestedLogRoot
    } else {
        $logDirectory = New-UniqueLogDirectory -BaseRoot (Join-Path $RepositoryRoot '.local\script-selftest-logs')
    }
    $modeLabel = if ($OnlyQueueRunner) { 'queue-runner' } elseif ($OnlyScripts) { 'script' } else { 'script and queue-runner' }
    Write-Host ("Running {0} {1} self-test job(s), throttle {2}; logs under {3}" -f $jobs.Count, $modeLabel, $RequestedThrottle, $logDirectory) -ForegroundColor Cyan
    $results = @(Invoke-SelfTestWave -Jobs @($jobs) -Throttle $RequestedThrottle -LogDirectory $logDirectory `
            -TimeoutSeconds $RequestedTimeoutSeconds)
    $allResults = @($earlyFailures) + @($results)
    $failures = @($allResults | Where-Object { $_.ExitCode -ne 0 })
    if ($failures.Count -gt 0) {
        Write-Host ("{0} script self-test job(s) failed:" -f $failures.Count) -ForegroundColor Red
        foreach ($failure in $failures) {
            if ($failure.PSObject.Properties['Message'] -and $failure.Message) {
                Write-Host ("  {0}: {1}" -f $failure.Name, $failure.Message) -ForegroundColor Red
            } elseif ($failure.TimedOut) {
                Write-Host ("  {0}: timed out (exit 124); log: {1}" -f $failure.Name, $failure.Log) -ForegroundColor Red
            } else {
                Write-Host ("  {0}: exit {1}; log: {2}" -f $failure.Name, $failure.ExitCode, $failure.Log) -ForegroundColor Red
            }
        }
        return 1
    }
    Write-Host ("all {0} script self-test job(s) passed" -f $allResults.Count) -ForegroundColor Green
    return 0
}

function Invoke-ScriptSelfTestSelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-scriptrunner-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    function Assert-RunnerCase([string]$Name, [bool]$Condition, [string]$Detail) {
        if ($Condition) {
            Write-Output "PASS $Name"
        } else {
            Write-Output "FAIL ${Name}: $Detail"
            $script:RunnerSelfTestFailures++
        }
    }
    $script:RunnerSelfTestFailures = 0
    $psPath = Get-PowerShellPath
    try {
        # --- plan truth ------------------------------------------------------
        $plan = Get-SelfTestPlan -RepositoryRoot $RepoRoot
        $commands = @($plan.Commands)
        $fileSelfTest = @($commands | Where-Object {
                ([string]$_.Script -replace '\\', '/') -eq 'scripts/run-script-selftests.ps1' -and [string]$_.Switch -eq '-SelfTest'
            }).Count -eq 1
        $pythonCommands = @($commands | Where-Object { ([string]$_.Script) -like '*.py' -and [string]$_.Switch -eq '--self-test' }).Count
        Assert-RunnerCase 'plan-commands' (
            $commands.Count -eq 31 -and $fileSelfTest -and $pythonCommands -eq 2 -and [bool]$plan.RunPSScriptAnalyzer
        ) "count=$($commands.Count) self=$fileSelfTest python=$pythonCommands analyzer=$($plan.RunPSScriptAnalyzer)"
        $required = @($plan.RequiredQueueRunnerSwitches)
        Assert-RunnerCase 'plan-queue-switches' (
            (@($plan.QueueRunnerSwitches).Count -eq 10) -and
            ($required.Count -eq 10) -and
            ($required -contains '-SelfTestSplit') -and
            ($required -contains '-SelfTestFixtureFreeze')
        ) "switches=$(@($plan.QueueRunnerSwitches) -join ',') required=$($required -join ',')"

        # --- missing switch throws ------------------------------------------
        $badRunner = Join-Path $tempRoot 'bad-runner.ps1'
        Set-Content -LiteralPath $badRunner -Value 'param([switch]$SelfTest)' -Encoding utf8
        $missingThrew = $false
        try {
            $null = Get-QueueRunnerSelfTestSwitches -Path $badRunner
        } catch {
            $missingThrew = $true
        }
        Assert-RunnerCase 'missing-switch-throws' $missingThrew 'a queue-runner missing a required switch must throw'

        # --- throttle resolution --------------------------------------------
        Assert-RunnerCase 'throttle-sequential' (
            (Get-EffectiveSelfTestThrottle -RequestedThrottle 3 -IsSequential $true) -eq 1 -and
            (Get-EffectiveSelfTestThrottle -RequestedThrottle 3 -IsSequential $false) -eq 3 -and
            (Get-EffectiveSelfTestThrottle -RequestedThrottle 0 -IsSequential $false) -eq 1
        ) 'sequential must force throttle 1 and non-sequential keep the request'

        # --- exit code aggregation and working directory ---------------------
        $passScript = Join-Path $tempRoot 'pass.ps1'
        Set-Content -LiteralPath $passScript -Encoding utf8 -Value @'
param([string]$Marker)
Set-Content -LiteralPath $Marker -Value (Get-Location).Path
exit 0
'@
        $fail7Script = Join-Path $tempRoot 'fail7.ps1'
        Set-Content -LiteralPath $fail7Script -Encoding utf8 -Value @'
param([string]$Marker)
Set-Content -LiteralPath $Marker -Value 'ran'
exit 7
'@
        $fail3Script = Join-Path $tempRoot 'fail3.ps1'
        Set-Content -LiteralPath $fail3Script -Encoding utf8 -Value @'
param([string]$Marker)
Set-Content -LiteralPath $Marker -Value 'ran'
exit 3
'@
        $markerPass = Join-Path $tempRoot 'pass.marker'
        $marker7 = Join-Path $tempRoot 'fail7.marker'
        $marker3 = Join-Path $tempRoot 'fail3.marker'
        $waveJobs = @(
            (New-SelfTestJob -Name 'pass' -FilePath $psPath -Arguments @('-NoProfile', '-NonInteractive', '-File', $passScript, $markerPass) -WorkingDirectory $tempRoot -LogBase 'pass'),
            (New-SelfTestJob -Name 'fail7' -FilePath $psPath -Arguments @('-NoProfile', '-NonInteractive', '-File', $fail7Script, $marker7) -WorkingDirectory $tempRoot -LogBase 'fail7'),
            (New-SelfTestJob -Name 'fail3' -FilePath $psPath -Arguments @('-NoProfile', '-NonInteractive', '-File', $fail3Script, $marker3) -WorkingDirectory $tempRoot -LogBase 'fail3')
        )
        $logDir = Join-Path $tempRoot 'logs'
        $waveResults = @(Invoke-SelfTestWave -Jobs $waveJobs -Throttle 2 -LogDirectory $logDir -TimeoutSeconds 30 -Quiet)
        $byName = @{}
        foreach ($r in $waveResults) { $byName[$r.Name] = $r }
        $passLocation = if (Test-Path -LiteralPath $markerPass) { (Get-Content -LiteralPath $markerPass -Raw).Trim() } else { '' }
        $expectedLocation = (Resolve-Path -LiteralPath $tempRoot).Path.TrimEnd('\')
        Assert-RunnerCase 'wave-aggregates-and-runs-all' (
            $waveResults.Count -eq 3 -and
            $byName['pass'].ExitCode -eq 0 -and
            $byName['fail7'].ExitCode -eq 7 -and
            $byName['fail3'].ExitCode -eq 3 -and
            (Test-Path -LiteralPath $marker7) -and (Test-Path -LiteralPath $marker3) -and
            (Test-Path -LiteralPath $byName['pass'].Log) -and
            (Test-Path -LiteralPath $byName['fail7'].Log)
        ) "results=$($waveResults | ForEach-Object { "$($_.Name)=$($_.ExitCode)" } | Join-String -Separator ', ')"
        Assert-RunnerCase 'job-working-directory' (
            $passLocation.TrimEnd('\') -eq $expectedLocation
        ) "expected '$expectedLocation', got '$passLocation'"
        $failLog = if (Test-Path -LiteralPath $byName['fail7'].Log) { Get-Content -LiteralPath $byName['fail7'].Log -Raw } else { '' }
        Assert-RunnerCase 'log-records-exit-code' ($failLog.Contains('[exit] 7')) "log='$failLog'"

        # --- start failure is isolated and does not stop the wave ------------
        $badStartJob = New-SelfTestJob -Name 'badstart' -FilePath (Join-Path $tempRoot 'missing-program.exe') `
            -Arguments @() -WorkingDirectory $tempRoot -LogBase 'badstart'
        $markerAfter = Join-Path $tempRoot 'after-badstart.marker'
        $afterJob = New-SelfTestJob -Name 'after' -FilePath $psPath `
            -Arguments @('-NoProfile', '-NonInteractive', '-File', $passScript, $markerAfter) `
            -WorkingDirectory $tempRoot -LogBase 'after'
        $badStartResults = @(Invoke-SelfTestWave -Jobs @($badStartJob, $afterJob) -Throttle 2 `
                -LogDirectory (Join-Path $tempRoot 'badstart-logs') -TimeoutSeconds 30 -Quiet)
        $badStartResult = $badStartResults | Where-Object { $_.Name -eq 'badstart' } | Select-Object -First 1
        $afterResult = $badStartResults | Where-Object { $_.Name -eq 'after' } | Select-Object -First 1
        $badStartLog = if ($badStartResult -and (Test-Path -LiteralPath $badStartResult.Log)) { Get-Content -LiteralPath $badStartResult.Log -Raw } else { '' }
        Assert-RunnerCase 'start-failure-does-not-stop-wave' (
            $badStartResults.Count -eq 2 -and $null -ne $badStartResult -and
            $badStartResult.ExitCode -eq 127 -and $badStartLog.Contains('[start]') -and
            $null -ne $afterResult -and $afterResult.ExitCode -eq 0 -and
            (Test-Path -LiteralPath $markerAfter)
        ) "results=$($badStartResults | ForEach-Object { "$($_.Name)=$($_.ExitCode)" } | Join-String -Separator ', ')"

        # --- timeout kills the process tree ----------------------------------
        $timeoutScript = Join-Path $tempRoot 'timeout.ps1'
        $childPid = Join-Path $tempRoot 'timeout-child.pid'
        $childScript = Join-Path $tempRoot 'timeout-child.ps1'
        $childPidLiteral = $childPid.Replace("'", "''")
        $childScriptLiteral = $childScript.Replace("'", "''")
        Set-Content -LiteralPath $childScript -Encoding utf8 -Value 'Start-Sleep -Seconds 30'
        $timeoutScriptText = @"
`$psi = [System.Diagnostics.ProcessStartInfo]::new()
`$psi.FileName = '$($psPath.Replace("'", "''"))'
`$psi.UseShellExecute = `$false
`$psi.CreateNoWindow = `$true
`$psi.ArgumentList.Add('-NoProfile')
`$psi.ArgumentList.Add('-NonInteractive')
`$psi.ArgumentList.Add('-File')
`$psi.ArgumentList.Add('$childScriptLiteral')
`$child = [System.Diagnostics.Process]::Start(`$psi)
Set-Content -LiteralPath '$childPidLiteral' -Value `$child.Id
Start-Sleep -Seconds 30
"@
        Set-Content -LiteralPath $timeoutScript -Encoding utf8 -Value $timeoutScriptText
        $timeoutJob = New-SelfTestJob -Name 'timeout' -FilePath $psPath `
            -Arguments @('-NoProfile', '-NonInteractive', '-File', $timeoutScript) `
            -WorkingDirectory $tempRoot -LogBase 'timeout' -JobTimeoutSeconds 8
        $timeoutTimer = [System.Diagnostics.Stopwatch]::StartNew()
        $timeoutResults = @(Invoke-SelfTestWave -Jobs @($timeoutJob) -Throttle 1 `
                -LogDirectory (Join-Path $tempRoot 'timeout-logs') -TimeoutSeconds 8 -Quiet)
        $timeoutTimer.Stop()
        $timeoutResult = $timeoutResults | Select-Object -First 1
        $reaped = $false
        if (Test-Path -LiteralPath $childPid) {
            $childPidValue = 0
            if ([int]::TryParse((Get-Content -LiteralPath $childPid -Raw).Trim(), [ref]$childPidValue)) {
                $reaped = $true
                for ($attempt = 0; $attempt -lt 30; $attempt++) {
                    if (-not (Get-Process -Id $childPidValue -ErrorAction SilentlyContinue)) { $reaped = $true; break }
                    $reaped = $false
                    Start-Sleep -Milliseconds 100
                }
                if (-not $reaped) { try { Stop-Process -Id $childPidValue -Force } catch { } }
            }
        }
        $timeoutLog = ''
        if ($timeoutResult -and (Test-Path -LiteralPath $timeoutResult.Log)) {
            $timeoutLog = Get-Content -LiteralPath $timeoutResult.Log -Raw
        }
        Assert-RunnerCase 'timeout-kills-tree' (
            $timeoutResults.Count -eq 1 -and $null -ne $timeoutResult -and
            $timeoutResult.TimedOut -and $timeoutResult.ExitCode -eq 124 -and
            (Test-Path -LiteralPath $childPid) -and
            $timeoutLog.Contains('[timeout] timeout: killed after 8s (process tree)') -and
            $reaped
        ) "results=$($timeoutResults | ForEach-Object { "$($_.Name)=$($_.ExitCode)" } | Join-String -Separator ', '); reaped=$reaped; log='$timeoutLog'"
        Assert-RunnerCase 'timeout-prompt' ($timeoutTimer.Elapsed.TotalSeconds -lt 15) `
            "timeout wave took $([math]::Round($timeoutTimer.Elapsed.TotalSeconds, 1))s"

        # --- timeout completion still proceeds when Kill throws ---------------
        $fakeLog = Join-Path $tempRoot 'fake-timeout.log'
        $fakeProcess = [pscustomobject]@{ HasExited = $false; Id = 0 }
        $fakeProcess | Add-Member -MemberType ScriptMethod -Name Kill -Value { param($tree) throw 'kill failed' }
        $fakeProcess | Add-Member -MemberType ScriptMethod -Name Dispose -Value { }
        $fakeState = [pscustomobject]@{
            Process          = $fakeProcess
            Stdout           = [System.Threading.Tasks.Task]::FromResult([string]'')
            Stderr           = [System.Threading.Tasks.Task]::FromResult([string]'')
            JobHandle        = $null
            LogFile          = $fakeLog
            Job              = [pscustomobject]@{ Name = 'fake-timeout' }
            Started          = [System.Diagnostics.Stopwatch]::StartNew()
            EffectiveTimeout = 1
        }
        $fakeResult = Complete-SelfTestProcess -State $fakeState -TimedOut $true -ExitCode 124
        $fakeText = if (Test-Path -LiteralPath $fakeLog) { Get-Content -LiteralPath $fakeLog -Raw } else { '' }
        Assert-RunnerCase 'timeout-kill-throw-still-completes' (
            $null -ne $fakeResult -and $fakeResult.TimedOut -and $fakeResult.ExitCode -eq 124 -and
            $fakeText.Contains('[timeout] fake-timeout: killed after 1s (process tree)') -and
            $fakeText.Contains('[exit] 124')
        ) "result=$($fakeResult | ConvertTo-Json -Compress); log='$fakeText'"
    } finally {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($script:RunnerSelfTestFailures -gt 0) {
        throw ("{0} script runner self-test case(s) failed" -f $script:RunnerSelfTestFailures)
    }
}

if ($SelfTest) {
    try {
        Invoke-ScriptSelfTestSelfTest
        Write-Host 'run-script-selftests self-test passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

if ($Plan) {
    try {
        $planResult = Get-SelfTestPlan -QueueRunnerScriptPath $QueueRunnerPath -RepositoryRoot $RepoRoot
        $planResult | ConvertTo-Json -Depth 6
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

try {
    $effectiveThrottle = Get-EffectiveSelfTestThrottle -RequestedThrottle $Throttle -IsSequential ([bool]$Sequential)
    $planQueueRunnerPath = $QueueRunnerPath
    if (-not $planQueueRunnerPath) { $planQueueRunnerPath = Join-Path $RepoRoot 'scripts\queue-runner.ps1' }
    $code = Invoke-ScriptSelfTestsMain -RepositoryRoot $RepoRoot -QueueRunnerScriptPath $planQueueRunnerPath `
        -RequestedThrottle $effectiveThrottle -RequestedTimeoutSeconds $TimeoutSeconds `
        -RequestedLogRoot $LogRoot `
        -OnlyQueueRunner ([bool]$QueueRunnerOnly) -OnlyScripts ([bool]$ScriptsOnly) `
        -SkipAnalyzer ([bool]$SkipPSScriptAnalyzer)
    exit $code
} catch {
    Write-Host $_.Exception.Message
    exit 1
}
