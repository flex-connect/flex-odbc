# Build, test, and verify the export table of the flex-odbc driver.
# Cargo is quiet via -q and the CARGO_TERM_* variables below. Do not merge or
# discard native stderr (2>&1, 2>$null, *>&1): Windows PowerShell 5.1 turns
# redirected stderr into error records, and $ErrorActionPreference Stop would
# then abort a cargo that exited 0. Gate on $LASTEXITCODE instead.
#
# -Parallel runs the independent test tiers, each harness test target, and the
# harness tiers in separate processes, throttled to -Throttle at a time. This
# script defaults to the sequential run; gate.ps1 passes -Parallel by default.
# The parallel mode covers the same tiers and is for local iteration.
#
# Every sample tier launches the harness through scripts/harness-invocation.ps1,
# which hands one CRT-escaped command line to ProcessStartInfo, so a quoted
# `--sidecar` value survives any workspace path under every host native
# argument-passing mode.
#
# -BuildOnly runs the build (including target\debug\rust-sidecar.exe) and
# build-phase checks, then exits 0 before the suite. -SkipBuild skips the
# build and its build-phase checks, uses the existing artifacts, and requires
# target\debug\rust-sidecar.exe to exist. The two switches conflict. gate.ps1
# runs -BuildOnly concurrently with its docs checks so the suite runs without
# that contention.
param(
    [switch]$Parallel,
    [int]$Throttle = 4,
    # Per-job wall-clock bound for the parallel tiers. -1 keeps the defaults
    # (package jobs 900 s, harness tiers 1200 s); 0 disables the bound.
    [int]$JobTimeoutSeconds = -1,
    # Accepted for compatibility: the reduced Rust and C# starters run the query
    # tier only, so there is no replay wave to skip.
    [switch]$AllowUnsupported,
    # Query bisection names: forwarded as repeated --case to --queries waves.
    [string[]]$Case = @(),
    # Acceptance self-test for the per-job timeout (no build, no network).
    [switch]$SelfTestJobTimeout,
    # Run the build (including target\debug\rust-sidecar.exe) and build-phase
    # checks, then exit 0 before the test suite.
    [switch]$BuildOnly,
    # Use artifacts from an earlier build: skip the build and its build-phase
    # checks and require target\debug\rust-sidecar.exe. Conflicts with
    # -BuildOnly.
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$HarnessInvocation = Join-Path $PSScriptRoot 'harness-invocation.ps1'
. $HarnessInvocation

# Each stage prints one idempotent timing line, so an incomplete stage still
# reports its elapsed time from the finally blocks below.
$script:TimingPrinted = @{}
function Complete-Stage([string]$Stage, $Timer) {
    if ($null -eq $Timer) { return }
    if ($script:TimingPrinted.ContainsKey($Stage)) { return }
    $script:TimingPrinted[$Stage] = $true
    $Timer.Stop()
    $total = [int][Math]::Round($Timer.Elapsed.TotalSeconds)
    $minutes = [int][Math]::Floor($total / 60)
    $seconds = $total % 60
    Write-Host ('[timing] {0} {1:00}:{2:00} ({3}s)' -f $Stage, $minutes, $seconds, $total)
}

function Find-Dumpbin {
    $command = Get-Command dumpbin.exe -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    if (-not (Test-Path $vswhere)) {
        return $null
    }

    $installation = & $vswhere -latest -products * -property installationPath
    if (-not $installation) {
        return $null
    }

    $tools = Join-Path $installation "VC\Tools\MSVC"
    if (-not (Test-Path $tools)) {
        return $null
    }

    $latest = Get-ChildItem $tools -Directory | Sort-Object Name -Descending | Select-Object -First 1
    $candidate = Join-Path $latest.FullName "bin\Hostx64\x64\dumpbin.exe"
    if (Test-Path $candidate) {
        return $candidate
    }
    return $null
}

function Get-DumpbinExports {
    # Actual export names from `dumpbin /exports`, parsed from the table's
    # ordinal/hint/RVA/name rows. Stdout only: see the note at the top.
    param([string]$Dumpbin, [string]$Dll)
    $names = @()
    foreach ($line in (& $Dumpbin /nologo /exports $Dll)) {
        if ($line -match '^\s+\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+(?:\s+(\S+))?') {
            if (-not $Matches[1]) {
                throw "Ordinal-only export without a name in ${Dll}: $line"
            }
            $names += $Matches[1]
        }
    }
    return $names
}

function Read-ExportList {
    # First whitespace-delimited token of each non-blank, non-`#` line.
    param([string]$Path)
    $names = @()
    foreach ($line in Get-Content $Path) {
        $trimmed = $line.Trim()
        if ($trimmed -eq '' -or $trimmed.StartsWith('#')) {
            continue
        }
        $names += ($trimmed -split '\s+')[0]
    }
    return $names
}

function Restore-QuietEnv {
    param([hashtable]$Saved)
    foreach ($name in @($Saved.Keys)) {
        $prior = $Saved[$name]
        if ($null -eq $prior) {
            Remove-Item -Path "Env:$name" -ErrorAction SilentlyContinue
        } else {
            Set-Item -Path "Env:$name" -Value $prior
        }
    }
}

function Invoke-ParallelJobs {
    # Run each job in its own process with the parent environment, at most
    # $Throttle at a time. Per-job logs keep failures readable; throws after
    # every job finishes when any failed. A job's own `TimeoutSeconds` wins;
    # otherwise `-JobTimeoutSeconds` applies (0 means no bound).
    param(
        [array]$Jobs,
        [int]$Throttle = 4,
        [string]$RepoRoot,
        [string]$LogRoot,
        [int]$JobTimeoutSeconds = 0
    )

    if ($Throttle -lt 1) { $Throttle = 1 }
    if (-not $LogRoot) {
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $LogRoot = Join-Path $RepoRoot ".local\test-fast-logs\$stamp"
    }
    New-Item -ItemType Directory -Force -Path $LogRoot | Out-Null

    # Dot-source the shared helper inside the job runspace and launch through
    # ProcessStartInfo, so an already-quoted `--sidecar` value is not exposed to
    # the job's native `&` argument marshalling.
    $runner = {
        param($Job, $ExitFile, $LogFile, $HelperPath, $DefaultTimeoutSeconds)
        . $HelperPath
        if ($Job.ContainsKey('Env') -and $null -ne $Job.Env) {
            foreach ($name in @($Job.Env.Keys)) {
                Set-Item -Path "Env:$name" -Value ([string]$Job.Env[$name])
            }
        }
        $code = 1
        $timeout = if ($Job.ContainsKey('TimeoutSeconds')) { [int]$Job.TimeoutSeconds } else { [int]$DefaultTimeoutSeconds }
        try {
            $code = Invoke-Process -FilePath $Job.FilePath -Arguments @($Job.Args) `
                -WorkingDirectory $Job.WorkingDirectory -LogFile $LogFile `
                -TimeoutSeconds $timeout -JobName $Job.Name
        } catch {
            Set-Content -Path $LogFile -Value $_
        }
        Set-Content -Path $ExitFile -Value $code
        exit $code
    }

    $pending = [System.Collections.Queue]::new()
    foreach ($job in $Jobs) { $pending.Enqueue($job) }
    $running = @()
    $results = @()
    while ($pending.Count -gt 0 -or $running.Count -gt 0) {
        while ($running.Count -lt $Throttle -and $pending.Count -gt 0) {
            $job = $pending.Dequeue()
            if (-not $job.ContainsKey('WorkingDirectory')) {
                $job.WorkingDirectory = $RepoRoot
            }
            $safeName = ($job.Name -replace '[^A-Za-z0-9_.-]', '_')
            $logFile = Join-Path $LogRoot ($safeName + '.log')
            $exitFile = Join-Path $LogRoot ($safeName + '.exit')
            $timeout = if ($job.ContainsKey('TimeoutSeconds')) { [int]$job.TimeoutSeconds } else { [int]$JobTimeoutSeconds }
            $processJob = Start-Job -ScriptBlock $runner -ArgumentList $job, $exitFile, $logFile, $HarnessInvocation, $JobTimeoutSeconds
            $running += [pscustomobject]@{
                Name    = $job.Name
                Job     = $processJob
                Log     = $logFile
                Exit    = $exitFile
                Start   = [DateTime]::UtcNow
                Timeout = $timeout
            }
        }
        if ($running.Count -eq 0) { break }
        # Bounded slices, never an unbounded wait: a helper that wedges inside
        # its runspace must not hold the gate. The in-job Invoke-Process bound
        # is the primary timeout; this loop is the backstop.
        $completed = @(Wait-Job -Job @($running | ForEach-Object { $_.Job }) -Any -Timeout 5)
        foreach ($processJob in $completed) {
            $item = $running | Where-Object { $_.Job.Id -eq $processJob.Id } | Select-Object -First 1
            if (-not $item) { continue }
            $null = Receive-Job -Job $processJob
            Remove-Job -Job $processJob -Force
            $code = if (Test-Path $item.Exit) {
                [int]((Get-Content $item.Exit -Raw).Trim())
            } else {
                1
            }
            $seconds = ([DateTime]::UtcNow - $item.Start).TotalSeconds
            $results += [pscustomobject]@{
                Name     = $item.Name
                ExitCode = $code
                Seconds  = $seconds
                Log      = $item.Log
            }
            $running = @($running | Where-Object { $_.Job.Id -ne $processJob.Id })
            if ($code -eq 0) {
                Write-Host ("  {0,-26} {1,7:N1}s  pass" -f $item.Name, $seconds) -ForegroundColor DarkGray
            } elseif ($code -eq 124) {
                Write-Host ("  {0,-26} {1,7:N1}s  TIMEOUT ({2}s)" -f $item.Name, $seconds, $item.Timeout) -ForegroundColor Red
            } else {
                Write-Host ("  {0,-26} {1,7:N1}s  FAIL ({2})" -f $item.Name, $seconds, $code) -ForegroundColor Red
            }
        }
        # A job past its bound plus a grace is a wedged helper: stop it, name
        # it, and record 124 so the gate fails fast.
        foreach ($item in @($running)) {
            if ($item.Timeout -le 0) { continue }
            $seconds = ([DateTime]::UtcNow - $item.Start).TotalSeconds
            if ($seconds -lt ($item.Timeout + 30)) { continue }
            $jobId = $item.Job.Id
            Stop-Job -Job $item.Job -ErrorAction SilentlyContinue
            Remove-Job -Job $item.Job -Force -ErrorAction SilentlyContinue
            $results += [pscustomobject]@{
                Name     = $item.Name
                ExitCode = 124
                Seconds  = $seconds
                Log      = $item.Log
            }
            Write-Host ("  {0,-26} {1,7:N1}s  TIMEOUT ({2}s)" -f $item.Name, $seconds, $item.Timeout) -ForegroundColor Red
            $running = @($running | Where-Object { $_.Job.Id -ne $jobId })
        }
    }

    $failed = @($results | Where-Object { $_.ExitCode -ne 0 })
    if ($failed.Count -gt 0) {
        foreach ($failure in $failed) {
            Write-Host ""
            Write-Host "--- $($failure.Name) (exit $($failure.ExitCode)) ---" -ForegroundColor Red
            if (Test-Path $failure.Log) {
                Get-Content $failure.Log -Tail 80 | ForEach-Object { Write-Host $_ }
            }
        }
        throw ("parallel jobs failed: {0}" -f (($failed | ForEach-Object { $_.Name }) -join ', '))
    }
    Write-Host "Logs: $LogRoot" -ForegroundColor DarkGray
    return $results
}

function Invoke-JobTimeoutSelfTest {
    # Acceptance self-test for the per-job timeout: a child that writes its PID
    # and sleeps past a 2 s bound must exit 124, leave one log line naming the
    # job and the bound, and leave no live child process. Hermetic: a throwaway
    # directory under the temp path, removed in finally.
    function Test-ProcessAlive([int]$ProcessId) {
        try { $null = Get-Process -Id $ProcessId -ErrorAction Stop; return $true } catch { return $false }
    }

    $dir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-job-timeout-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $pidFile = Join-Path $dir 'child.pid'
    try {
        $pwshPath = (Get-Process -Id $PID).Path
        $logFile = Join-Path $dir 'selftest-sleep.log'
        $childScript = "Set-Content -LiteralPath '$pidFile' -Value `$PID; Start-Sleep -Seconds 30"
        $code = Invoke-Process -FilePath $pwshPath `
            -Arguments @('-NoProfile', '-NonInteractive', '-Command', $childScript) `
            -LogFile $logFile -TimeoutSeconds 2 -JobName 'selftest-sleep'
        if ($code -ne 124) {
            throw "job-timeout self-test: expected exit 124, got $code"
        }

        $deadline = [DateTime]::UtcNow.AddSeconds(5)
        while (-not (Test-Path -LiteralPath $pidFile) -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 100
        }
        if (-not (Test-Path -LiteralPath $pidFile)) {
            throw "job-timeout self-test: the child never wrote its PID"
        }
        $childPid = [int]((Get-Content -LiteralPath $pidFile -Raw).Trim())
        if (Test-ProcessAlive $childPid) {
            throw "job-timeout self-test: child $childPid is still alive after the timeout"
        }

        $log = if (Test-Path -LiteralPath $logFile) { Get-Content -LiteralPath $logFile -Raw } else { '' }
        $expected = '[timeout] selftest-sleep: killed after 2s (process tree)'
        if (-not $log.Contains($expected)) {
            throw "job-timeout self-test: the log does not name the job and the bound: '$log'"
        }
        Write-Host 'PASS job-timeout'
    } finally {
        if (Test-Path -LiteralPath $pidFile) {
            $stray = [int]((Get-Content -LiteralPath $pidFile -Raw).Trim())
            if (Test-ProcessAlive $stray) { Stop-Process -Id $stray -Force -ErrorAction SilentlyContinue }
        }
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Invoke-ParallelEnvSelfTest {
    # Acceptance self-test for per-job Env propagation: a job's Env entry reaches
    # the child process, and a job without Env still inherits the parent
    # environment. Hermetic: a throwaway directory under the temp path.
    $dir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-parallel-env-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $jobOut = Join-Path $dir 'job-env.txt'
    $parentOut = Join-Path $dir 'parent-env.txt'
    $savedParent = [Environment]::GetEnvironmentVariable('FLEX_ODBC_SELFTEST_PARENT')
    $savedJob = [Environment]::GetEnvironmentVariable('FLEX_ODBC_SELFTEST_JOB')
    try {
        $env:FLEX_ODBC_SELFTEST_PARENT = 'parent-value'
        $env:FLEX_ODBC_SELFTEST_JOB = 'parent-value'
        $jobs = @(
            @{
                Name             = 'env-job'
                FilePath         = $pwshPath
                Args             = @('-NoProfile', '-NonInteractive', '-Command', "Set-Content -LiteralPath '$jobOut' -Value `$env:FLEX_ODBC_SELFTEST_JOB")
                WorkingDirectory = $dir
                Env              = @{ FLEX_ODBC_SELFTEST_JOB = 'job-value' }
            },
            @{
                Name             = 'parent-job'
                FilePath         = $pwshPath
                Args             = @('-NoProfile', '-NonInteractive', '-Command', "Set-Content -LiteralPath '$parentOut' -Value `$env:FLEX_ODBC_SELFTEST_PARENT")
                WorkingDirectory = $dir
            }
        )
        $null = Invoke-ParallelJobs -Jobs $jobs -Throttle 2 -RepoRoot $dir -LogRoot (Join-Path $dir 'logs')
        if (-not (Test-Path -LiteralPath $jobOut)) {
            throw 'parallel-env self-test: the Env job wrote no output'
        }
        if (-not (Test-Path -LiteralPath $parentOut)) {
            throw 'parallel-env self-test: the parent-env job wrote no output'
        }
        $jobValue = (Get-Content -LiteralPath $jobOut -Raw).Trim()
        $parentValue = (Get-Content -LiteralPath $parentOut -Raw).Trim()
        if ($jobValue -ne 'job-value') {
            throw "parallel-env self-test: expected the job Env value 'job-value', got '$jobValue'"
        }
        if ($parentValue -ne 'parent-value') {
            throw "parallel-env self-test: expected the inherited parent value 'parent-value', got '$parentValue'"
        }
        Write-Host 'PASS parallel-env'
    } finally {
        if ($null -eq $savedParent) {
            Remove-Item -Path 'Env:FLEX_ODBC_SELFTEST_PARENT' -ErrorAction SilentlyContinue
        } else {
            Set-Item -Path 'Env:FLEX_ODBC_SELFTEST_PARENT' -Value $savedParent
        }
        if ($null -eq $savedJob) {
            Remove-Item -Path 'Env:FLEX_ODBC_SELFTEST_JOB' -ErrorAction SilentlyContinue
        } else {
            Set-Item -Path 'Env:FLEX_ODBC_SELFTEST_JOB' -Value $savedJob
        }
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Invoke-TestTiers {
    param([string]$RepoRoot, [int]$Throttle, [int]$JobTimeoutSeconds = -1)

    # Per-job bounds: package jobs 900 s, harness tiers 1200 s. Both are more
    # than ten times the warm tier, below the CI Unit tests cap, and below the
    # runner's 40-minute stage timeout. -JobTimeoutSeconds overrides both.
    $packageTimeout = if ($JobTimeoutSeconds -ge 0) { $JobTimeoutSeconds } else { 900 }
    $harnessTimeout = if ($JobTimeoutSeconds -ge 0) { $JobTimeoutSeconds } else { 1200 }

    Write-Host "Compiling all test targets..." -ForegroundColor Cyan
    cargo test -q --workspace --exclude flex-odbc-perf --no-run
    if ($LASTEXITCODE -ne 0) {
        throw "cargo test --workspace --no-run failed with exit code $LASTEXITCODE"
    }

    # The harness package is most of the test time and its targets run one
    # after another under a single cargo invocation. Run each target as its
    # own process instead so the gRPC, replay, and deadline tiers overlap.
    # Stdout is captured through a file so native stderr stays unredirected
    # (see the header).
    $harnessRoot = Join-Path $RepoRoot "test-harness"
    $harnessJobs = @()
    $seenExecutables = @{}
    $artifactFile = [System.IO.Path]::GetTempFileName()
    try {
        cargo test -p flex-odbc-test-harness --no-run --message-format=json |
            Out-File -FilePath $artifactFile -Encoding utf8
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test -p flex-odbc-test-harness --no-run failed with exit code $LASTEXITCODE"
        }
        $artifactLines = Get-Content $artifactFile
    } finally {
        Remove-Item $artifactFile -Force -ErrorAction SilentlyContinue
    }
    foreach ($line in $artifactLines) {
        $artifact = $null
        try { $artifact = $line | ConvertFrom-Json } catch { continue }
        if ($artifact.reason -ne 'compiler-artifact') { continue }
        if (-not $artifact.executable) { continue }
        if (-not $artifact.profile.test) { continue }
        if ($seenExecutables.ContainsKey($artifact.executable)) { continue }
        $seenExecutables[$artifact.executable] = $true
        $harnessJobs += @{
            Name             = "harness-$($artifact.target.name)"
            FilePath         = $artifact.executable
            Args             = @('--test-threads=1')
            WorkingDirectory = $harnessRoot
            TimeoutSeconds   = $harnessTimeout
        }
    }

    # Start the longest tiers first so the throttle's tail stays short.
    $slowFirst = @('grpc_conformance', 'function_baseline_replay', 'cancel', 'teardown_deadline', 'ipc_deadline')
    $slowJobs = @($harnessJobs | Where-Object { $slowFirst -contains ($_.Name -replace '^harness-', '') })
    $otherHarnessJobs = @($harnessJobs | Where-Object { $slowFirst -notcontains ($_.Name -replace '^harness-', '') })

    $packages = @(
        'flex-odbc',
        'flex-odbc-abi-tests',
        'client-simulator',
        'flex-odbc-test-support',
        'flex-odbc-proto',
        'flex-odbc-rust-sample',
        'flex-odbc-server',
        'flex-odbc-setup'
    )
    $packageJobs = foreach ($package in $packages) {
        $job = @{
            Name           = "test-$package"
            FilePath       = 'cargo'
            Args           = @('test', '-q', '-p', $package, '--', '--test-threads=1')
            TimeoutSeconds = $packageTimeout
        }
        if ($package -eq 'flex-odbc-proto' -and $env:PROTO_COMPAT_BASE) {
            $job.Env = @{ PROTO_COMPAT_BASE = $env:PROTO_COMPAT_BASE }
        }
        $job
    }

    $jobs = @($slowJobs) + @($packageJobs) + @($otherHarnessJobs)
    $null = Invoke-ParallelJobs -Jobs $jobs -Throttle $Throttle -RepoRoot $RepoRoot
}

function Invoke-HarnessMatrix {
    param(
        [string]$RepoRoot,
        [string]$Dll,
        [string[]]$SampleCommands,
        [int]$Throttle,
        [string[]]$Case = @(),
        [int]$JobTimeoutSeconds = -1
    )

    $harnessTimeout = if ($JobTimeoutSeconds -ge 0) { $JobTimeoutSeconds } else { 1200 }

    $harness = Join-Path $RepoRoot "target\debug\flex-odbc-test-harness.exe"
    if (-not (Test-Path $harness)) {
        throw "flex-odbc-test-harness.exe was not produced by the build."
    }
    $rust = $SampleCommands[0]
    $csharp = $SampleCommands[1]
    $java = $SampleCommands[2]

    # --case rides only query-bearing waves; the Java sample runs the full
    # replay + query + parameter wave, or the strict acceptance bar.
    $caseArgs = @()
    foreach ($name in $Case) { $caseArgs += @('--case', $name) }

    # The reduced Rust and C# starters have no function-replay wave (ADR 0015):
    # their jobs run the query tier only, selecting the caller's cases or the
    # starter's implemented cases.
    $rustCaseArgs = if ($Case.Count -gt 0) { $caseArgs } else { @('--case', 'customer_types', '--case', 'longvarchar_20kb') }
    $csharpCaseArgs = if ($Case.Count -gt 0) { $caseArgs } else { @('--case', 'customer_types', '--case', 'longvarchar_20kb') }

    # With no case selected, the Java sample's catalog covers the full extended
    # query fixture and runs the strict unified acceptance bar; a -Case
    # bisection keeps the filtered alias form.
    $javaArgs = if ($Case.Count -gt 0) {
        @('--replay', '--queries', '--parameters') + $caseArgs
    } else {
        @('--strict-acceptance')
    }

    $jobs = @(
        @{ Name = 'replay-csharp';        FilePath = $harness; Args = @('--library', '--queries') + $csharpCaseArgs + @('--sidecar', $csharp) },
        @{ Name = 'replay-java';          FilePath = $harness; Args = @('--library') + $javaArgs + @('--sidecar', $java) },
        @{ Name = 'replay-rust';          FilePath = $harness; Args = @('--library', '--queries') + $rustCaseArgs + @('--sidecar', $rust) },
        @{ Name = 'lifecycle-csharp';     FilePath = $harness; Args = @('--dll', $Dll, '--queries') + $csharpCaseArgs + @('--sidecar', $csharp) },
        @{ Name = 'lifecycle-java';       FilePath = $harness; Args = @('--dll', $Dll) + $javaArgs + @('--sidecar', $java) },
        @{ Name = 'lifecycle-rust';       FilePath = $harness; Args = @('--dll', $Dll, '--queries') + $rustCaseArgs + @('--sidecar', $rust) },
        @{ Name = 'library-lifecycle';    FilePath = $harness; Args = @('--library', '--queries') + $rustCaseArgs + @('--sidecar', $rust) },
        @{ Name = 'dll-replay-rust';      FilePath = $harness; Args = @('--dll', $Dll, '--queries') + $rustCaseArgs + @('--sidecar', $rust) },
        @{ Name = 'in-process-query';     FilePath = $harness; Args = @('--library', '--queries') + $rustCaseArgs },
        # The ABI query tier CI runs. Its argument list lives in
        # scripts\abi-query-tier.ps1, so the local job and CI cannot drift.
        @{ Name = 'abi-query-tier';       FilePath = 'pwsh'; Args = @('-NoProfile', '-File', (Join-Path $RepoRoot 'scripts\abi-query-tier.ps1'), '-Harness', $harness, '-Dll', $Dll) }
    )
    foreach ($job in $jobs) { $job.TimeoutSeconds = $harnessTimeout }
    $null = Invoke-ParallelJobs -Jobs $jobs -Throttle $Throttle -RepoRoot $RepoRoot
}

function Resolve-BuildRunMode {
    param([bool]$BuildOnly, [bool]$SkipBuild)

    if ($BuildOnly -and $SkipBuild) {
        throw '-BuildOnly and -SkipBuild cannot be used together.'
    }
    if ($BuildOnly) { return 'build-only' }
    if ($SkipBuild) { return 'skip-build' }
    return 'full'
}

function Invoke-BuildSwitchSelfTest {
    # Acceptance self-test for the build switches (hermetic, no build).
    if ((Resolve-BuildRunMode -BuildOnly $false -SkipBuild $false) -ne 'full') {
        throw 'build-switch self-test: expected the full mode'
    }
    if ((Resolve-BuildRunMode -BuildOnly $true -SkipBuild $false) -ne 'build-only') {
        throw 'build-switch self-test: expected the build-only mode'
    }
    if ((Resolve-BuildRunMode -BuildOnly $false -SkipBuild $true) -ne 'skip-build') {
        throw 'build-switch self-test: expected the skip-build mode'
    }
    $conflict = $false
    try {
        $null = Resolve-BuildRunMode -BuildOnly $true -SkipBuild $true
    } catch {
        $conflict = $true
    }
    if (-not $conflict) {
        throw 'build-switch self-test: -BuildOnly with -SkipBuild must fail'
    }
    Write-Host 'PASS build-switch'
}

$RepoRoot = Split-Path -Parent $PSScriptRoot

if ($SelfTestJobTimeout) {
    try {
        Invoke-JobTimeoutSelfTest
        Invoke-ParallelEnvSelfTest
        Invoke-BuildSwitchSelfTest
        Write-Host 'job-timeout self-test passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

$null = Resolve-BuildRunMode -BuildOnly ([bool]$BuildOnly) -SkipBuild ([bool]$SkipBuild)

$savedEnv = @{
    CARGO_TERM_COLOR = [Environment]::GetEnvironmentVariable("CARGO_TERM_COLOR")
    CARGO_TERM_PROGRESS_WHEN = [Environment]::GetEnvironmentVariable("CARGO_TERM_PROGRESS_WHEN")
    RUST_BACKTRACE = [Environment]::GetEnvironmentVariable("RUST_BACKTRACE")
    FLEX_ODBC_DLL = [Environment]::GetEnvironmentVariable("FLEX_ODBC_DLL")
}
$env:CARGO_TERM_COLOR = "never"
$env:CARGO_TERM_PROGRESS_WHEN = "never"
$env:RUST_BACKTRACE = "0"

$pushed = $false
try {
    Push-Location $RepoRoot
    $pushed = $true
    $gateTimer = [System.Diagnostics.Stopwatch]::StartNew()
    $buildTimer = [System.Diagnostics.Stopwatch]::StartNew()
    $suiteTimer = $null
    $exportTimer = $null
    $samplesTimer = $null
    $replayTimer = $null
    try {
        # The sample tiers below drive this binary directly, not through
        # `cargo run`, so the `--sidecar` value reaches it CRT-escaped.
        $TestDll = Join-Path $RepoRoot "target\test-dll\debug\flex_odbc.dll"
        $Harness = Join-Path $RepoRoot "target\debug\flex-odbc-test-harness.exe"
        $Sidecar = Join-Path $RepoRoot "target\debug\rust-sidecar.exe"
        if ($SkipBuild) {
            Write-Host "Skipping the build (-SkipBuild); using existing build artifacts..." -ForegroundColor Cyan
            if (-not (Test-Path $TestDll)) {
                throw "flex_odbc.dll was not produced in target\test-dll."
            }
            if (-not (Test-Path $Harness)) {
                throw "flex-odbc-test-harness.exe was not produced by the build."
            }
            if (-not (Test-Path $Sidecar)) {
                throw "rust-sidecar.exe was not produced by the build."
            }
        } else {
            Write-Host "Building the driver..." -ForegroundColor Cyan
            cargo build -q --release -p flex-odbc
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build --release -p flex-odbc failed with exit code $LASTEXITCODE"
            }

            # The ADR 0008 decision 11 test DLL carries the trust-root seam. It is
            # a distinct artifact: the release DLL and its ODBC export table stay
            # system-store-only.
            Write-Host "Building the test DLL..." -ForegroundColor Cyan
            cargo build -q -p flex-odbc --features test-trust-roots --target-dir target\test-dll
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll failed with exit code $LASTEXITCODE"
            }
            if (-not (Test-Path $TestDll)) {
                throw "flex_odbc.dll was not produced in target\test-dll."
            }

            Write-Host "Building the setup DLL..." -ForegroundColor Cyan
            cargo build -q --release -p flex-odbc-setup
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build --release -p flex-odbc-setup failed with exit code $LASTEXITCODE"
            }

            # Build the harness CLI and mock-sidecar binary, and the Rust sample
            # sidecar, in one invocation so they share one feature union and the
            # shared dependencies compile once. The ABI tests locate the mock in
            # the target directory rather than through Cargo.
            Write-Host "Building the harness, mock sidecar, and Rust sample sidecar..." -ForegroundColor Cyan
            cargo build -q -p flex-odbc-test-harness -p flex-odbc-rust-sample
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build -p flex-odbc-test-harness -p flex-odbc-rust-sample failed with exit code $LASTEXITCODE"
            }
            if (-not (Test-Path $Harness)) {
                throw "flex-odbc-test-harness.exe was not produced by the build."
            }
            if (-not (Test-Path $Sidecar)) {
                throw "rust-sidecar.exe was not produced by the build."
            }

            # Lock the sample-conformance `--sidecar` quoting against a workspace
            # path that contains spaces, independent of the host's native argument
            # passing mode. Uses the harness and mock just built.
            Write-Host "Checking the sample-conformance quoting self-test..." -ForegroundColor Cyan
            & (Join-Path $PSScriptRoot 'sample-conformance.ps1') -SelfTest
            if ($LASTEXITCODE -ne 0) {
                throw "sample-conformance quoting self-test failed with exit code $LASTEXITCODE"
            }

            # Lock the per-job timeout: a child that outlives a 2 s bound must be
            # killed, logged, and reported as 124.
            Write-Host "Checking the job-timeout self-test..." -ForegroundColor Cyan
            & (Join-Path $PSScriptRoot 'test.ps1') -SelfTestJobTimeout
            if ($LASTEXITCODE -ne 0) {
                throw "job-timeout self-test failed with exit code $LASTEXITCODE"
            }

            Write-Host "Checking the default transport..." -ForegroundColor Cyan
            $dependencyTree = cargo tree -p flex-odbc --edges normal
            if ($LASTEXITCODE -ne 0) {
                throw "cargo tree -p flex-odbc failed with exit code $LASTEXITCODE"
            }
            if (-not ($dependencyTree -match 'tonic v')) {
                throw "the default flex-odbc build must include tonic"
            }
            $featureManifests = @(
                "sdk\Cargo.toml",
                "crates\flex-odbc-proto\Cargo.toml",
                "crates\flex-odbc-server\Cargo.toml",
                "crates\flex-odbc-test-support\Cargo.toml",
                "test-harness\Cargo.toml",
                "sdk\abi-tests\Cargo.toml",
                "samples\rust-sample\Cargo.toml"
            )
            foreach ($Manifest in $featureManifests) {
                $path = Join-Path $RepoRoot $Manifest
                if (Select-String -Path $path -Pattern '^\s*grpc\s*=' -Quiet) {
                    throw "$Manifest must not define a grpc feature"
                }
            }
        }

        $Dll = Join-Path $RepoRoot "target\release\flex_odbc.dll"
        if (-not (Test-Path $Dll)) {
            $Dll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc") `
                -Recurse -Filter "flex_odbc.dll" -ErrorAction SilentlyContinue |
                Select-Object -First 1 -ExpandProperty FullName
        }
        if (-not $Dll) {
            throw "flex_odbc.dll was not produced by the build."
        }
        $buildTimer.Stop()
        Complete-Stage 'build' $buildTimer
        if ($BuildOnly) {
            Write-Host "Build-only phase complete." -ForegroundColor Green
            return
        }

        $suiteTimer = [System.Diagnostics.Stopwatch]::StartNew()
        Write-Host "Running tests..." -ForegroundColor Cyan
        # Pin the ABI suite to the feature-enabled test DLL. A TLS conformance
        # run must never load the system-store-only release DLL.
        $env:FLEX_ODBC_DLL = $TestDll
        if ($Parallel) {
            Invoke-TestTiers -RepoRoot $RepoRoot -Throttle $Throttle -JobTimeoutSeconds $JobTimeoutSeconds
        } else {
            # cargo -q already forwards --quiet to libtest. A second -q after --
            # fails with "Option 'quiet' given more than once" on this toolchain.
            cargo test -q --workspace --exclude flex-odbc-perf -- --test-threads=1
            if ($LASTEXITCODE -ne 0) {
                throw "cargo test failed with exit code $LASTEXITCODE"
            }
        }
        Complete-Stage 'suite' $suiteTimer

        $exportTimer = [System.Diagnostics.Stopwatch]::StartNew()
        Write-Host "Checking docs against the export surface..." -ForegroundColor Cyan
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "check-docs-export-surface.ps1")
        if ($LASTEXITCODE -ne 0) {
            throw "docs/export-surface check failed with exit code $LASTEXITCODE"
        }

        $Dumpbin = Find-Dumpbin
        if (-not $Dumpbin) {
            Write-Warning "dumpbin.exe not found; skipping the export-table check."
        } else {
            $expected = @(Read-ExportList (Join-Path $RepoRoot "sdk\abi-tests\exported-symbols.txt"))
            $allActual = @(Get-DumpbinExports $Dumpbin $Dll)
            $actual = @($allActual)
            $missing = @($expected | Where-Object { $actual -notcontains $_ })
            $unexpected = @($actual | Where-Object { $expected -notcontains $_ })
            if ($missing.Count -gt 0) {
                throw "Missing exports: $($missing -join ', ')"
            }
            if ($unexpected.Count -gt 0) {
                throw "Unexpected exports: $($unexpected -join ', ')"
            }
            Write-Host "All $($expected.Count) ODBC exports match $Dll." -ForegroundColor Green

            # The test seam is compiled out of the release DLL.
            $testOnly = @($allActual | Where-Object { $_ -like 'FlexOdbcTest*' })
            if ($testOnly.Count -gt 0) {
                throw "Release DLL exports test-only symbols: $($testOnly -join ', ')"
            }
            $testActual = @(Get-DumpbinExports $Dumpbin $TestDll)
            foreach ($Name in @('FlexOdbcTestSetTrustRoots', 'FlexOdbcTestClearTrustRoots')) {
                if ($testActual -notcontains $Name) {
                    throw "Test DLL is missing the $Name export."
                }
            }
            Write-Host "The release DLL exports no test seam; the test DLL exports both." -ForegroundColor Green

            $SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
            if (-not (Test-Path $SetupDll)) {
                $SetupDll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc-setup") `
                    -Recurse -Filter "flex_odbc_setup.dll" -ErrorAction SilentlyContinue |
                    Select-Object -First 1 -ExpandProperty FullName
            }
            if (-not $SetupDll) {
                throw "flex_odbc_setup.dll was not produced by the build."
            }
            $setupExpected = @('ConfigDSN', 'ConfigDSNW')
            $setupActual = @(Get-DumpbinExports $Dumpbin $SetupDll)
            $setupMissing = @($setupExpected | Where-Object { $setupActual -notcontains $_ })
            $setupUnexpected = @($setupActual | Where-Object { $setupExpected -notcontains $_ })
            if ($setupMissing.Count -gt 0) {
                throw "Missing setup exports: $($setupMissing -join ', ')"
            }
            if ($setupUnexpected.Count -gt 0) {
                throw "Unexpected setup exports: $($setupUnexpected -join ', ')"
            }
            Write-Host "ConfigDSN and ConfigDSNW match $SetupDll." -ForegroundColor Green
        }
        Complete-Stage 'export-check' $exportTimer

        # The Rust sample is driven as an external process: the sample crate
        # must not depend on the harness.
        $replayTimer = [System.Diagnostics.Stopwatch]::StartNew()
        if (-not $Parallel) {
            Write-Host "Running the harness against the Rust sample..." -ForegroundColor Cyan
            # The Rust starter runs the query tier only (ADR 0015), and a base
            # invocation with no tier flag is now the unified run.
            $starterCaseArgs = @()
            foreach ($name in $Case) { $starterCaseArgs += @('--case', $name) }
            if ($Case.Count -eq 0) { $starterCaseArgs = @('--case', 'customer_types', '--case', 'longvarchar_20kb') }
            $exitCode = Invoke-SampleHarness -Harness $Harness -Mode library `
                -SidecarCommand (New-SidecarCommandLine -Prefix '' -Path $Sidecar) `
                -ExtraArgs (@('--queries') + $starterCaseArgs)
            if ($exitCode -ne 0) {
                throw "Harness (library) failed with exit code $exitCode"
            }
        }
        $replayTimer.Stop()

        # Build the other two samples for the function replay and query tiers.
        $samplesTimer = [System.Diagnostics.Stopwatch]::StartNew()
        Write-Host "Building the C# sample sidecar..." -ForegroundColor Cyan
        dotnet build samples\csharp-sample\src\Sidecar.csproj -c Release --nologo
        if ($LASTEXITCODE -ne 0) {
            throw "dotnet build (C# sample) failed with exit code $LASTEXITCODE"
        }
        Write-Host "Building the Java sample sidecar..." -ForegroundColor Cyan
        mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
        if ($LASTEXITCODE -ne 0) {
            throw "mvn package (Java sample) failed with exit code $LASTEXITCODE"
        }
        Complete-Stage 'samples' $samplesTimer

        $CSharpSidecar = Join-Path $RepoRoot "samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll"
        $JavaJar = Join-Path $RepoRoot "samples\java-sample\target\java-sidecar.jar"
        $SampleCommands = @(
            (New-SidecarCommandLine -Prefix '' -Path $Sidecar),
            (New-SidecarCommandLine -Prefix 'dotnet' -Path $CSharpSidecar),
            (New-SidecarCommandLine -Prefix 'java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar' -Path $JavaJar)
        )
        foreach ($Sample in $SampleCommands) {
            if ($Sample -match '^"[^"]*"\s*\S') {
                throw "sidecar command must not be wrapped in outer quotes: $Sample"
            }
        }

        $replayTimer.Start()
        if ($Parallel) {
            Write-Host "Running the harness matrix..." -ForegroundColor Cyan
            Invoke-HarnessMatrix -RepoRoot $RepoRoot -Dll $TestDll -SampleCommands $SampleCommands -Throttle $Throttle `
                -Case $Case -JobTimeoutSeconds $JobTimeoutSeconds
        } else {
            # A base invocation with no tier flag is the unified run. The Rust
            # and C# starters run
            # the query tier only (ADR 0015), the Java sample runs the strict
            # unified acceptance bar with no -Case and the filtered alias form
            # with one, and --case rides every query-bearing invocation.
            $sequentialCaseArgs = @()
            foreach ($name in $Case) { $sequentialCaseArgs += @('--case', $name) }
            $rustCaseArgs = if ($Case.Count -gt 0) { $sequentialCaseArgs } else { @('--case', 'customer_types', '--case', 'longvarchar_20kb') }
            $csharpCaseArgs = if ($Case.Count -gt 0) { $sequentialCaseArgs } else { @('--case', 'customer_types', '--case', 'longvarchar_20kb') }
            # The Java sample's catalog covers the full extended query fixture;
            # with no case named it runs the strict unified acceptance bar.
            $javaExtra = if ($Case.Count -gt 0) {
                @('--replay', '--queries', '--parameters') + $sequentialCaseArgs
            } else {
                @('--strict-acceptance')
            }

            Write-Host "Running the cross-language host lifecycle and tiers through the DLL against all samples..." -ForegroundColor Cyan
            for ($index = 0; $index -lt $SampleCommands.Count; $index++) {
                $Sample = $SampleCommands[$index]
                if ($index -eq 0) {
                    $dllSampleExtra = @('--queries') + $rustCaseArgs
                } elseif ($index -eq 1) {
                    $dllSampleExtra = @('--queries') + $csharpCaseArgs
                } else {
                    $dllSampleExtra = $javaExtra
                }
                $exitCode = Invoke-SampleHarness -Harness $Harness -Mode dll -Dll $TestDll -SidecarCommand $Sample `
                    -ExtraArgs $dllSampleExtra
                if ($exitCode -ne 0) {
                    throw "Harness DLL tier failed for $Sample"
                }
            }

            Write-Host "Running the function replay, query, and parameter tiers against all samples..." -ForegroundColor Cyan
            for ($index = 0; $index -lt $SampleCommands.Count; $index++) {
                $Sample = $SampleCommands[$index]
                if ($index -eq 0) {
                    $sampleExtra = @('--queries') + $rustCaseArgs
                } elseif ($index -eq 1) {
                    $sampleExtra = @('--queries') + $csharpCaseArgs
                } else {
                    $sampleExtra = $javaExtra
                }
                $exitCode = Invoke-SampleHarness -Harness $Harness -Mode library -SidecarCommand $Sample `
                    -ExtraArgs $sampleExtra
                if ($exitCode -ne 0) {
                    throw "Harness replay/query tier failed for $Sample"
                }
            }

            Write-Host "Running the query tier through the DLL against the Rust sample..." -ForegroundColor Cyan
            $dllExtra = @('--queries') + $rustCaseArgs
            $exitCode = Invoke-SampleHarness -Harness $Harness -Mode dll -Dll $TestDll `
                -SidecarCommand (New-SidecarCommandLine -Prefix '' -Path $Sidecar) `
                -ExtraArgs $dllExtra
            if ($exitCode -ne 0) {
                throw "Harness (DLL) query tier failed with exit code $exitCode"
            }

            # The same ABI query tier CI runs, through the shared definition:
            # --dll with no --sidecar uses the harness's in-process server.
            Write-Host "Running the query tier through the DLL over the in-process server..." -ForegroundColor Cyan
            & pwsh -NoProfile -File (Join-Path $PSScriptRoot 'abi-query-tier.ps1') -Harness $Harness -Dll $TestDll
            if ($LASTEXITCODE -ne 0) {
                throw "Harness (DLL, in-process) query tier failed with exit code $LASTEXITCODE"
            }

            $inProcessExtra = @('--library', '--queries', '--case', 'customer_types', '--case', 'longvarchar_20kb')
            cargo run -q -p flex-odbc-test-harness -- @inProcessExtra
            if ($LASTEXITCODE -ne 0) {
                throw "In-process query tier failed with exit code $LASTEXITCODE"
            }
        }
        Complete-Stage 'replay-queries' $replayTimer

        if ($Parallel) {
            Write-Host ("Parallel gate finished in {0:N1} min." -f $gateTimer.Elapsed.TotalMinutes) -ForegroundColor Green
        }
    } finally {
        Complete-Stage 'build' $buildTimer
        Complete-Stage 'suite' $suiteTimer
        Complete-Stage 'export-check' $exportTimer
        Complete-Stage 'samples' $samplesTimer
        Complete-Stage 'replay-queries' $replayTimer
        if ($pushed) {
            Pop-Location
        }
    }
} finally {
    Restore-QuietEnv $savedEnv
}
