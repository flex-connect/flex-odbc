# Replay every scenario in the Power BI scenario manifest, one OS process per
# scenario. Separate processes keep the process-global sidecar configuration
# (`FLEX_ODBC_ODBCINST_ROOT`, the mock's environment) isolated, so `-Parallel`
# is safe.
#
#   .\scripts\replay-scenarios.ps1                       # all scenarios, serial
#   .\scripts\replay-scenarios.ps1 -Parallel             # all scenarios at once
#   .\scripts\replay-scenarios.ps1 -Scenario power-bi-import
#   .\scripts\replay-scenarios.ps1 -Manifest .\tools\client-simulator\power-bi\scenarios.json
#   .\scripts\replay-scenarios.ps1 -ScenarioTimeoutSeconds 600
#   .\scripts\replay-scenarios.ps1 -Parallel -SkipBuild  # reuse staged binaries
#
# Builds the simulator and the mock once, writes one log per scenario under
# .local\client-simulator\, and exits non-zero if any replay fails. Each replay
# runs with --summary --strict, so a DIFF fails the scenario as well.
# `-SkipBuild` skips the cargo build and requires the staged
# target\debug\client-simulator.exe and target\debug\flex-odbc-mock-sidecar.exe.
#
# `-ScenarioTimeoutSeconds` bounds each scenario (positive, default 300 s). On
# expiry the whole process tree is killed, the log header records exit 124 and
# the timeout, and the scenario fails instead of hanging the run.
[CmdletBinding()]
param(
    [switch]$Parallel,
    [string]$Scenario = '',
    [string]$Manifest = '',
    [ValidateRange(1, 2147483)]
    [int]$ScenarioTimeoutSeconds = 300,
    # Reuse the staged simulator and mock sidecar instead of running cargo.
    [switch]$SkipBuild,
    # Acceptance self-test for the per-scenario timeout (no build, no sidecar,
    # no manifest). Hermetic: a throwaway directory under the temp path.
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Simulator = Join-Path $RepoRoot 'target\debug\client-simulator.exe'
$Sidecar = Join-Path $RepoRoot 'target\debug\flex-odbc-mock-sidecar.exe'
$LogDirectory = Join-Path $RepoRoot '.local\client-simulator'

function Fail([string]$Message) {
    Write-Host "FAIL: $Message" -ForegroundColor Red
    exit 1
}

# Return the first missing staged binary message, or $null when both exist.
# -SkipBuild names the staged artifact; the default build path reports a
# missing output after cargo.
function Get-MissingStagedBinary {
    param(
        [string]$SimulatorPath,
        [string]$SidecarPath,
        [switch]$SkipBuild
    )
    foreach ($path in @($SimulatorPath, $SidecarPath)) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            if ($SkipBuild) {
                return "$path is missing; -SkipBuild requires the staged artifact (run without -SkipBuild or stage it first)"
            }
            return "$path is missing after the build"
        }
    }
    return $null
}

# Read an async pipe drain within a budget. A descendant that inherited a
# redirected pipe can hold its write end open after the child exits (or after
# a kill), so the wait is bounded: on expiry the reader is closed and the read
# faults, returning whatever text is available (empty on fault) instead of
# hanging.
function Get-BoundedReadResult {
    param(
        $Task,
        [System.IO.TextReader]$Reader,
        [int]$BudgetSeconds
    )
    if ($null -eq $Task) { return '' }
    if ([System.Threading.Tasks.Task]::WaitAny(@($Task), $BudgetSeconds * 1000) -lt 0) {
        try { $Reader.Dispose() } catch { }
        if ([System.Threading.Tasks.Task]::WaitAny(@($Task), 1000) -lt 0) { return '' }
    }
    try { return [string]($Task.GetAwaiter().GetResult()) } catch { return '' }
}

function Complete-Scenario {
    param(
        $Run,
        [ValidateRange(1, 2147483)]
        [int]$TimeoutSeconds = 300
    )

    $process = $Run.Process
    $timeoutMs = [int][Math]::Min([int64]$TimeoutSeconds * 1000, [int]::MaxValue)
    $timedOut = -not $process.WaitForExit($timeoutMs)
    if ($timedOut) {
        try { $process.Kill($true) } catch { }
        # Wait for the killed process so the exit and pipes settle; bounded so a
        # stuck handle cannot hang the run.
        try { $null = $process.WaitForExit(15000) } catch { }
    }
    $exitCode = if ($timedOut) { 124 } else { $process.ExitCode }
    $header = if ($timedOut) {
        "# client-simulator scenario '$($Run.Name)' exit 124 (timeout after ${TimeoutSeconds}s)"
    } else {
        "# client-simulator scenario '$($Run.Name)' exit $exitCode"
    }
    Set-Content -LiteralPath $Run.Log -Value $header
    $readBudget = if ($timedOut) { 10 } else { 60 }
    $stdout = Get-BoundedReadResult $Run.StandardOutput $process.StandardOutput $readBudget
    if ($stdout) {
        Add-Content -LiteralPath $Run.Log -Value $stdout
    }
    $stderr = Get-BoundedReadResult $Run.StandardError $process.StandardError $readBudget
    if ($stderr) {
        Add-Content -LiteralPath $Run.Log -Value $stderr
    }
    $process.Dispose()
    return [pscustomobject]@{ Name = $Run.Name; ExitCode = $exitCode; Log = $Run.Log }
}

function Start-SelfTestRun {
    param(
        [string]$Name,
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$Log,
        [string]$WorkingDirectory
    )

    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $FilePath
    $info.WorkingDirectory = $WorkingDirectory
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($argument in $Arguments) {
        $info.ArgumentList.Add($argument)
    }
    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $info
    if (-not $process.Start()) {
        throw "could not start $FilePath"
    }
    [pscustomobject]@{
        Name = $Name
        Log = $Log
        Process = $process
        StandardOutput = $process.StandardOutput.ReadToEndAsync()
        StandardError = $process.StandardError.ReadToEndAsync()
    }
}

function Invoke-ReplayScenarioSelfTest {
    # Acceptance self-test for the per-scenario timeout. Each case prints PASS or
    # FAIL with a case name; any failure exits non-zero. Hermetic: a throwaway
    # directory under the temp path, removed in finally.
    function Test-ProcessAlive([int]$ProcessId) {
        try { $null = Get-Process -Id $ProcessId -ErrorAction Stop; return $true } catch { return $false }
    }
    function Stop-PidFile([string]$Path) {
        if (-not (Test-Path -LiteralPath $Path)) { return }
        $stray = 0
        if ([int]::TryParse((Get-Content -LiteralPath $Path -Raw).Trim(), [ref]$stray) -and $stray -gt 0) {
            if (Test-ProcessAlive $stray) { Stop-Process -Id $stray -Force -ErrorAction SilentlyContinue }
        }
    }

    $failures = [System.Collections.Generic.List[string]]::new()
    function Invoke-Case {
        param([string]$Case, [scriptblock]$Body)
        try {
            & $Body
            Write-Host "PASS $Case"
        } catch {
            if (-not $failures.Contains($Case)) { $failures.Add($Case) }
            Write-Host "FAIL ${Case}: $($_.Exception.Message)" -ForegroundColor Red
        }
    }

    $dir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-replay-selftest-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $pwshLiteral = $pwshPath.Replace("'", "''")
    try {
        # 1. Timeout: a real child sleeps past the bound; it is killed, the
        #    result is exit 124, alive check fails if not dead, and the log
        #    header names the scenario and the timeout.
        Invoke-Case 'timeout-exit-124' {
            $caseDir = Join-Path $dir 'timeout'
            New-Item -ItemType Directory -Force -Path $caseDir | Out-Null
            $pidFile = Join-Path $caseDir 'child.pid'
            $script = Join-Path $caseDir 'child.ps1'
            $log = Join-Path $caseDir 'scenario.log'
            $pidLiteral = $pidFile.Replace("'", "''")
            Set-Content -LiteralPath $script -Encoding utf8 -Value @(
                "Set-Content -LiteralPath '$pidLiteral' -Value `$PID",
                'Start-Sleep -Seconds 8'
            )
            $run = $null
            try {
                $run = Start-SelfTestRun -Name 'selftest-timeout' -FilePath $pwshPath `
                    -Arguments @('-NoProfile', '-NonInteractive', '-File', $script) `
                    -Log $log -WorkingDirectory $caseDir
                $deadline = [DateTime]::UtcNow.AddSeconds(5)
                while (-not (Test-Path -LiteralPath $pidFile) -and [DateTime]::UtcNow -lt $deadline) {
                    Start-Sleep -Milliseconds 50
                }
                if (-not (Test-Path -LiteralPath $pidFile)) {
                    throw 'the child never wrote its PID'
                }
                $childPid = [int]((Get-Content -LiteralPath $pidFile -Raw).Trim())
                $timer = [System.Diagnostics.Stopwatch]::StartNew()
                $result = Complete-Scenario -Run $run -TimeoutSeconds 1
                $timer.Stop()
                if ($result.ExitCode -ne 124) {
                    throw "expected exit 124, got $($result.ExitCode)"
                }
                if (Test-ProcessAlive $childPid) {
                    throw "child $childPid is still alive after the timeout"
                }
                $expected = "# client-simulator scenario 'selftest-timeout' exit 124 (timeout after 1s)"
                $text = if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Raw } else { '' }
                if (-not $text.Contains($expected)) {
                    throw "the log does not name the scenario and the timeout: '$text'"
                }
                if ($timer.Elapsed.TotalSeconds -gt 10) {
                    throw "the call took $([math]::Round($timer.Elapsed.TotalSeconds, 1))s; expected a prompt return"
                }
            } finally {
                Stop-PidFile $pidFile
                if ($null -ne $run -and $null -ne $run.Process) {
                    try { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } } catch {}
                    try { $run.Process.Dispose() } catch {}
                }
            }
        }

        # 2. Timeout kills the whole process tree: the child spawns a grandchild
        #    that writes its PID and sleeps; both are dead after the timeout.
        Invoke-Case 'timeout-tree-kill' {
            $caseDir = Join-Path $dir 'tree'
            New-Item -ItemType Directory -Force -Path $caseDir | Out-Null
            $childPidFile = Join-Path $caseDir 'child.pid'
            $grandPidFile = Join-Path $caseDir 'grandchild.pid'
            $grandScript = Join-Path $caseDir 'grandchild.ps1'
            $childScript = Join-Path $caseDir 'child.ps1'
            $log = Join-Path $caseDir 'scenario.log'
            $childPidLiteral = $childPidFile.Replace("'", "''")
            $grandPidLiteral = $grandPidFile.Replace("'", "''")
            $grandScriptLiteral = $grandScript.Replace("'", "''")
            Set-Content -LiteralPath $grandScript -Encoding utf8 -Value @(
                "Set-Content -LiteralPath '$grandPidLiteral' -Value `$PID",
                'Start-Sleep -Seconds 10'
            )
            # Start the grandchild through Process.Start with UseShellExecute
            # false so it is a real descendant in the child's process tree.
            Set-Content -LiteralPath $childScript -Encoding utf8 -Value @(
                "Set-Content -LiteralPath '$childPidLiteral' -Value `$PID",
                '$psi = [System.Diagnostics.ProcessStartInfo]::new()',
                "`$psi.FileName = '$pwshLiteral'",
                '$psi.UseShellExecute = $false',
                '$psi.CreateNoWindow = $true',
                "`$psi.ArgumentList.Add('-NoProfile')",
                "`$psi.ArgumentList.Add('-NonInteractive')",
                "`$psi.ArgumentList.Add('-File')",
                "`$psi.ArgumentList.Add('$grandScriptLiteral')",
                '$null = [System.Diagnostics.Process]::Start($psi)',
                'Start-Sleep -Seconds 8'
            )
            $run = $null
            try {
                $run = Start-SelfTestRun -Name 'selftest-tree' -FilePath $pwshPath `
                    -Arguments @('-NoProfile', '-NonInteractive', '-File', $childScript) `
                    -Log $log -WorkingDirectory $caseDir
                $deadline = [DateTime]::UtcNow.AddSeconds(6)
                while ((-not (Test-Path -LiteralPath $childPidFile) -or -not (Test-Path -LiteralPath $grandPidFile)) -and
                    [DateTime]::UtcNow -lt $deadline) {
                    Start-Sleep -Milliseconds 50
                }
                if (-not (Test-Path -LiteralPath $childPidFile)) {
                    throw 'the child never wrote its PID'
                }
                if (-not (Test-Path -LiteralPath $grandPidFile)) {
                    throw 'the grandchild never wrote its PID'
                }
                $childPid = [int]((Get-Content -LiteralPath $childPidFile -Raw).Trim())
                $grandPid = [int]((Get-Content -LiteralPath $grandPidFile -Raw).Trim())
                $timer = [System.Diagnostics.Stopwatch]::StartNew()
                $result = Complete-Scenario -Run $run -TimeoutSeconds 1
                $timer.Stop()
                if ($result.ExitCode -ne 124) {
                    throw "expected exit 124, got $($result.ExitCode)"
                }
                if (Test-ProcessAlive $childPid) {
                    throw "child $childPid is still alive after the timeout"
                }
                if (Test-ProcessAlive $grandPid) {
                    throw "grandchild $grandPid is still alive after the timeout"
                }
                if ($timer.Elapsed.TotalSeconds -gt 10) {
                    throw "the call took $([math]::Round($timer.Elapsed.TotalSeconds, 1))s; expected a prompt return"
                }
            } finally {
                Stop-PidFile $childPidFile
                Stop-PidFile $grandPidFile
                if ($null -ne $run -and $null -ne $run.Process) {
                    try { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } } catch {}
                    try { $run.Process.Dispose() } catch {}
                }
            }
        }

        # 3. Normal exit: exit 0 and the log contains the child's stdout.
        Invoke-Case 'normal-exit' {
            $caseDir = Join-Path $dir 'normal'
            New-Item -ItemType Directory -Force -Path $caseDir | Out-Null
            $script = Join-Path $caseDir 'child.ps1'
            $log = Join-Path $caseDir 'scenario.log'
            Set-Content -LiteralPath $script -Encoding utf8 -Value @(
                "Write-Output 'selftest-stdout-ok'",
                'exit 0'
            )
            $run = $null
            try {
                $run = Start-SelfTestRun -Name 'selftest-normal' -FilePath $pwshPath `
                    -Arguments @('-NoProfile', '-NonInteractive', '-File', $script) `
                    -Log $log -WorkingDirectory $caseDir
                $result = Complete-Scenario -Run $run -TimeoutSeconds 10
                if ($result.ExitCode -ne 0) {
                    throw "expected exit 0, got $($result.ExitCode)"
                }
                $text = if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Raw } else { '' }
                if (-not $text.Contains('selftest-stdout-ok')) {
                    throw "the log does not contain the child's stdout: '$text'"
                }
            } finally {
                if ($null -ne $run -and $null -ne $run.Process) {
                    try { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } } catch {}
                    try { $run.Process.Dispose() } catch {}
                }
            }
        }

        # 4. Non-zero exit: the child's exit code 7 is returned unchanged.
        Invoke-Case 'nonzero-exit' {
            $caseDir = Join-Path $dir 'nonzero'
            New-Item -ItemType Directory -Force -Path $caseDir | Out-Null
            $script = Join-Path $caseDir 'child.ps1'
            $log = Join-Path $caseDir 'scenario.log'
            Set-Content -LiteralPath $script -Encoding utf8 -Value @('exit 7')
            $run = $null
            try {
                $run = Start-SelfTestRun -Name 'selftest-nonzero' -FilePath $pwshPath `
                    -Arguments @('-NoProfile', '-NonInteractive', '-File', $script) `
                    -Log $log -WorkingDirectory $caseDir
                $result = Complete-Scenario -Run $run -TimeoutSeconds 10
                if ($result.ExitCode -ne 7) {
                    throw "expected exit 7, got $($result.ExitCode)"
                }
            } finally {
                if ($null -ne $run -and $null -ne $run.Process) {
                    try { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } } catch {}
                    try { $run.Process.Dispose() } catch {}
                }
            }
        }

        # 5. Drain-budget expiry: a task that never completes and a reader whose
        #    read never returns; Get-BoundedReadResult closes the reader and
        #    returns empty within its budget instead of hanging.
        Invoke-Case 'bounded-drain-expiry' {
            $tcs = [System.Threading.Tasks.TaskCompletionSource[string]]::new()
            $reader = [System.IO.StringReader]::new('')
            $timer = [System.Diagnostics.Stopwatch]::StartNew()
            $result = Get-BoundedReadResult -Task $tcs.Task -Reader $reader -BudgetSeconds 1
            $timer.Stop()
            if ($result -ne '') {
                throw "expected an empty result on drain expiry, got '$result'"
            }
            if ($timer.Elapsed.TotalSeconds -gt 5) {
                throw "the call took $([math]::Round($timer.Elapsed.TotalSeconds, 1))s; expected a prompt return"
            }
        }

        # 6. Invalid timeout: Complete-Scenario rejects 0, and the script rejects
        #    -ScenarioTimeoutSeconds 0 at parameter binding before touching the
        #    manifest or the build.
        Invoke-Case 'invalid-timeout' {
            $threw = $false
            try {
                $null = Complete-Scenario -Run $null -TimeoutSeconds 0
            } catch {
                $threw = $true
                if ($_.Exception.Message -notlike '*TimeoutSeconds*') {
                    throw "expected TimeoutSeconds in the validation message, got '$($_.Exception.Message)'"
                }
            }
            if (-not $threw) {
                throw 'Complete-Scenario -TimeoutSeconds 0 did not throw'
            }

            $caseDir = Join-Path $dir 'invalid-timeout'
            New-Item -ItemType Directory -Force -Path $caseDir | Out-Null
            $log = Join-Path $caseDir 'scenario.log'
            $run = $null
            try {
                $run = Start-SelfTestRun -Name 'selftest-invalid-timeout' -FilePath $pwshPath `
                    -Arguments @('-NoProfile', '-NonInteractive', '-File', $PSCommandPath, '-ScenarioTimeoutSeconds', '0', '-SelfTest') `
                    -Log $log -WorkingDirectory $caseDir
                $result = Complete-Scenario -Run $run -TimeoutSeconds 30
                if ($result.ExitCode -eq 0) {
                    throw 'the script accepted -ScenarioTimeoutSeconds 0'
                }
                $text = if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Raw } else { '' }
                if ($text -notlike '*ScenarioTimeoutSeconds*') {
                    throw "the error does not name ScenarioTimeoutSeconds: '$text'"
                }
            } finally {
                if ($null -ne $run -and $null -ne $run.Process) {
                    try { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } } catch {}
                    try { $run.Process.Dispose() } catch {}
                }
            }
        }

        # 7. Kill race: the process exits between the wait timeout and the kill,
        #    so Kill throws; Complete-Scenario still reports exit 124 and the
        #    timeout header. A fake process drives the path deterministically.
        Invoke-Case 'kill-race' {
            $caseDir = Join-Path $dir 'kill-race'
            New-Item -ItemType Directory -Force -Path $caseDir | Out-Null
            $log = Join-Path $caseDir 'scenario.log'
            $readerOut = [System.IO.StringReader]::new('')
            $readerErr = [System.IO.StringReader]::new('')
            $fake = [pscustomobject]@{
                ExitCode = 0
                StandardOutput = $readerOut
                StandardError = $readerErr
            }
            Add-Member -InputObject $fake -MemberType ScriptMethod -Name WaitForExit -Value {
                param([int]$milliseconds)
                if ($milliseconds -eq 15000) { return $true }
                return $false
            }
            Add-Member -InputObject $fake -MemberType ScriptMethod -Name Kill -Value {
                param([bool]$entireProcessTree)
                throw 'process has already exited'
            }
            Add-Member -InputObject $fake -MemberType ScriptMethod -Name Dispose -Value { }
            $outTcs = [System.Threading.Tasks.TaskCompletionSource[string]]::new()
            $outTcs.SetResult('')
            $errTcs = [System.Threading.Tasks.TaskCompletionSource[string]]::new()
            $errTcs.SetResult('')
            $run = [pscustomobject]@{
                Name = 'selftest-kill-race'
                Log = $log
                Process = $fake
                StandardOutput = $outTcs.Task
                StandardError = $errTcs.Task
            }
            try {
                $result = Complete-Scenario -Run $run -TimeoutSeconds 1
                if ($result.ExitCode -ne 124) {
                    throw "expected exit 124, got $($result.ExitCode)"
                }
                $expected = "# client-simulator scenario 'selftest-kill-race' exit 124 (timeout after 1s)"
                $text = if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Raw } else { '' }
                if (-not $text.Contains($expected)) {
                    throw "the log header is wrong: '$text'"
                }
            } finally {
                $readerOut.Dispose()
                $readerErr.Dispose()
            }
        }

        # 8. -SkipBuild missing: the helper names the staged artifact and the
        #    script exits non-zero before any cargo build when the staged
        #    binaries are absent.
        Invoke-Case 'skip-build-missing' {
            $caseDir = Join-Path $dir 'skip-build-missing'
            $scriptsDir = Join-Path $caseDir 'scripts'
            New-Item -ItemType Directory -Force -Path $scriptsDir | Out-Null
            $scriptCopy = Join-Path $scriptsDir 'replay-scenarios.ps1'
            Copy-Item -LiteralPath $PSCommandPath -Destination $scriptCopy
            $manifest = Join-Path $caseDir 'scenarios.json'
            Set-Content -LiteralPath $manifest -Encoding utf8 -Value '{"scenarios":[{"name":"selftest"}]}'
            $simulator = Join-Path $caseDir 'target\debug\client-simulator.exe'
            $sidecar = Join-Path $caseDir 'target\debug\flex-odbc-mock-sidecar.exe'
            $message = Get-MissingStagedBinary -SimulatorPath $simulator -SidecarPath $sidecar -SkipBuild
            if (-not $message -or -not $message.Contains($simulator) -or -not $message.Contains('-SkipBuild')) {
                throw "the helper message does not name the staged artifact and -SkipBuild: '$message'"
            }
            $log = Join-Path $caseDir 'scenario.log'
            $run = $null
            try {
                $run = Start-SelfTestRun -Name 'selftest-skip-build-missing' -FilePath $pwshPath `
                    -Arguments @('-NoProfile', '-NonInteractive', '-File', $scriptCopy, '-SkipBuild', '-Manifest', $manifest) `
                    -Log $log -WorkingDirectory $caseDir
                $result = Complete-Scenario -Run $run -TimeoutSeconds 30
                if ($result.ExitCode -eq 0) {
                    throw 'the script accepted -SkipBuild with missing staged binaries'
                }
                $text = if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Raw } else { '' }
                if (-not $text.Contains('client-simulator.exe') -or -not $text.Contains('-SkipBuild')) {
                    throw "the failure does not name the staged artifact and -SkipBuild: '$text'"
                }
            } finally {
                if ($null -ne $run -and $null -ne $run.Process) {
                    try { if (-not $run.Process.HasExited) { $run.Process.Kill($true) } } catch {}
                    try { $run.Process.Dispose() } catch {}
                }
            }
        }

        # 9. -SkipBuild present: the helper accepts existing staged binaries and
        #    the default path still reports a missing output after the build.
        Invoke-Case 'skip-build-present' {
            $caseDir = Join-Path $dir 'skip-build-present'
            $debugDir = Join-Path $caseDir 'target\debug'
            New-Item -ItemType Directory -Force -Path $debugDir | Out-Null
            $simulator = Join-Path $debugDir 'client-simulator.exe'
            $sidecar = Join-Path $debugDir 'flex-odbc-mock-sidecar.exe'
            Set-Content -LiteralPath $simulator -Value ''
            Set-Content -LiteralPath $sidecar -Value ''
            $message = Get-MissingStagedBinary -SimulatorPath $simulator -SidecarPath $sidecar -SkipBuild
            if ($null -ne $message) {
                throw "the helper rejected existing staged binaries: '$message'"
            }
            $missing = Join-Path $debugDir 'absent.exe'
            $defaultMessage = Get-MissingStagedBinary -SimulatorPath $missing -SidecarPath $sidecar
            if (-not $defaultMessage -or -not $defaultMessage.Contains('missing after the build')) {
                throw "the default path message is wrong: '$defaultMessage'"
            }
        }
    } finally {
        Stop-PidFile (Join-Path $dir 'timeout\child.pid')
        Stop-PidFile (Join-Path $dir 'tree\child.pid')
        Stop-PidFile (Join-Path $dir 'tree\grandchild.pid')
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($failures.Count -gt 0) {
        Write-Host "FAIL: replay-scenario self-test: $($failures.Count) case(s) failed: $($failures -join ', ')" -ForegroundColor Red
        return 1
    }
    Write-Host 'replay-scenario self-test passed'
    return 0
}

if ($SelfTest) {
    $selfTestCode = Invoke-ReplayScenarioSelfTest
    exit $selfTestCode
}

if (-not $Manifest) {
    $Manifest = Join-Path $RepoRoot 'tools\client-simulator\power-bi\scenarios.json'
} elseif (-not [System.IO.Path]::IsPathRooted($Manifest)) {
    $Manifest = Join-Path (Get-Location) $Manifest
}
$Manifest = [System.IO.Path]::GetFullPath($Manifest)
if (-not (Test-Path -LiteralPath $Manifest -PathType Leaf)) {
    Fail "manifest not found: $Manifest"
}

# The scenario list is read from the manifest so the runner starts one process
# per entry; each replay also validates and resolves its fixture.
try {
    $manifestJson = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
} catch {
    Fail "could not read $Manifest`: $($_.Exception.Message)"
}
$names = @($manifestJson.scenarios | ForEach-Object { $_.name })
if ($names.Count -eq 0) {
    Fail "$Manifest lists no scenarios"
}
if ($Scenario) {
    if ($names -notcontains $Scenario) {
        Fail "no scenario named '$Scenario'; known scenarios: $($names -join ', ')"
    }
    $names = @($Scenario)
}

if (-not $SkipBuild) {
    Push-Location $RepoRoot
    try {
        & cargo build -q -p client-simulator -p flex-odbc-test-harness
        if ($LASTEXITCODE -ne 0) {
            Fail "cargo build failed with exit code $LASTEXITCODE"
        }
    } finally {
        Pop-Location
    }
}

$missingBinary = Get-MissingStagedBinary -SimulatorPath $Simulator -SidecarPath $Sidecar -SkipBuild:$SkipBuild
if ($missingBinary) {
    Fail $missingBinary
}

New-Item -ItemType Directory -Force -Path $LogDirectory | Out-Null

function Start-Scenario {
    param([string]$Name)

    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $Simulator
    $info.WorkingDirectory = $RepoRoot
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($argument in @(
            'replay',
            '--scenario', $Name,
            '--manifest', $Manifest,
            '--direct', '--library',
            # The simulator re-splits this value as a command line, so quote the
            # path; .NET keeps the embedded quotes as one argument.
            '--sidecar', ('"' + $Sidecar + '"'),
            '--summary', '--strict'
        )) {
        $info.ArgumentList.Add($argument)
    }

    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $info
    if (-not $process.Start()) {
        throw "could not start $Simulator for scenario '$Name'"
    }
    $log = Join-Path $LogDirectory (($Name -replace '[^A-Za-z0-9._-]', '_') + '.log')
    [pscustomobject]@{
        Name = $Name
        Log = $log
        Process = $process
        StandardOutput = $process.StandardOutput.ReadToEndAsync()
        StandardError = $process.StandardError.ReadToEndAsync()
    }
}

$runs = @()
foreach ($name in $names) {
    Write-Host "running scenario '$name'"
    if ($Parallel) {
        $runs += Start-Scenario -Name $name
    } else {
        $runs += Complete-Scenario -Run (Start-Scenario -Name $name) -TimeoutSeconds $ScenarioTimeoutSeconds
    }
}
if ($Parallel) {
    $runs = @($runs | ForEach-Object { Complete-Scenario -Run $_ -TimeoutSeconds $ScenarioTimeoutSeconds })
}

$failed = @($runs | Where-Object { $_.ExitCode -ne 0 })
foreach ($run in $runs) {
    $status = if ($run.ExitCode -eq 0) { 'PASS' } else { 'FAIL' }
    Write-Host "scenario '$($run.Name)': $status (exit $($run.ExitCode), log $($run.Log))"
}
if ($failed.Count -gt 0) {
    Write-Host "FAIL: $($failed.Count) of $($runs.Count) scenario(s) failed" -ForegroundColor Red
    exit 1
}
Write-Host "all $($runs.Count) scenario(s) passed"
exit 0
