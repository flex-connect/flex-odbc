# Test the flex-odbc developer bundle zip. Unpacks the zip into a scratch
# directory under target\dev-bundle\, asserts the extracted layout, and runs
# the extracted harness against the bundled mock sidecar with the bundled
# flex_odbc_test.dll. -Zip selects a specific zip; when omitted, the newest
# target\dev-bundle\flex-odbc-*-dev-x64.zip is used. -RequireRun turns a
# missing zip into a failure (CI uses -RequireRun). -SelfTest runs the
# pure-output self-test and exits before resolving any zip or creating any
# scratch directory.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Path to the bundle zip under test.
    [string]$Zip = '',
    # Turn a missing zip into a failure instead of a skip.
    [switch]$RequireRun,
    # Run the pure-output self-test and exit before resolving any zip.
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'

# build-dev-bundle.ps1 has its own -SelfTest switch; dot-sourcing it binds its
# parameters into this scope and would overwrite $SelfTest with $false.
$selfTestRequested = [bool]$SelfTest

. (Join-Path $PSScriptRoot 'build-dev-bundle.ps1')
. (Join-Path $PSScriptRoot 'harness-invocation.ps1')

$RepoRoot = Split-Path -Parent $PSScriptRoot
$BundleDir = Join-Path $RepoRoot 'target\dev-bundle'

function Resolve-BundleZip {
    param([string]$Requested, [string]$Directory)
    if ($Requested) {
        if (-not (Test-Path -LiteralPath $Requested -PathType Leaf)) {
            return $null
        }
        return (Resolve-Path -LiteralPath $Requested).Path
    }
    if (-not (Test-Path -LiteralPath $Directory -PathType Container)) {
        return $null
    }
    $candidate = Get-ChildItem -LiteralPath $Directory -Filter 'flex-odbc-*-dev-x64.zip' -File |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if ($candidate) {
        return $candidate.FullName
    }
    return $null
}

function Assert-BundleSummary {
    param([string]$Output)
    $lines = @($Output -split "`r?`n")
    $patterns = @(
        @{ Name = 'lifecycle'; Pattern = '^SUMMARY tier=lifecycle passed=\d+ failed=0$' },
        @{ Name = 'replay'; Pattern = '^SUMMARY tier=replay passed=\d+ failed=0 pending=\d+ skipped=0$' },
        @{ Name = 'queries'; Pattern = '^SUMMARY tier=queries passed=\d+ failed=0$' },
        @{ Name = 'parameters'; Pattern = '^SUMMARY tier=parameters passed=\d+ failed=0$' }
    )
    foreach ($check in $patterns) {
        $matched = $false
        foreach ($line in $lines) {
            if ($line.Trim() -match $check.Pattern) {
                $matched = $true
                break
            }
        }
        if (-not $matched) {
            throw "missing SUMMARY line for tier $($check.Name) with failed=0."
        }
    }
}

function Invoke-BundleTestChild {
    param(
        [string]$ScriptPath,
        [string[]]$Arguments,
        [int]$TimeoutSeconds = 60
    )
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = (Get-Process -Id $PID).Path
    $psi.ArgumentList.Add('-NoProfile')
    $psi.ArgumentList.Add('-File')
    $psi.ArgumentList.Add($ScriptPath)
    foreach ($argument in $Arguments) { $psi.ArgumentList.Add($argument) }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($psi)
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()
    $timedOut = $false
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        $timedOut = $true
        try { $process.Kill($true) } catch { }
        if (-not $process.WaitForExit(5000)) {
            $process.Dispose()
            return [pscustomobject]@{
                TimedOut = $true
                ExitCode = -1
                Output   = ''
            }
        }
    }
    $stdout = $stdoutTask.GetAwaiter().GetResult()
    $stderr = $stderrTask.GetAwaiter().GetResult()
    $exitCode = if ($timedOut) { -1 } else { $process.ExitCode }
    $process.Dispose()
    return [pscustomobject]@{
        TimedOut = $timedOut
        ExitCode = $exitCode
        Output   = ($stdout + $stderr)
    }
}

function Add-TestDevBundleSelfTestResult {
    param($Results, [string]$Name, [bool]$Pass, [string]$Detail = '')
    $status = if ($Pass) { 'pass' } else { 'fail' }
    $Results.Add([pscustomobject]@{ Name = $Name; Status = $status; Detail = $Detail })
}

function Get-ScratchDirectoryNames {
    param([string]$BundleDir)
    if (-not (Test-Path -LiteralPath $BundleDir -PathType Container)) {
        return @()
    }
    return @(Get-ChildItem -LiteralPath $BundleDir -Directory -Filter 'test-scratch-*' -Force |
            ForEach-Object { $_.Name })
}

function Invoke-TestDevBundleSelfTest {
    param([string]$RepoRoot, [string]$ScriptPath)
    $results = [System.Collections.Generic.List[object]]::new()
    $bundleDir = Join-Path $RepoRoot 'target\dev-bundle'
    $bundleBefore = Get-BundleDirectorySignature -Path $bundleDir

    try {
        $detail = $null
        $validLines = @(
            'noise line before',
            'SUMMARY tier=lifecycle passed=10 failed=0',
            'SUMMARY tier=replay passed=20 failed=0 pending=3 skipped=0',
            'SUMMARY tier=queries passed=30 failed=0',
            'SUMMARY tier=parameters passed=40 failed=0',
            'noise line after'
        )
        foreach ($separator in @("`r`n", "`n")) {
            if ($detail) { break }
            $output = $validLines -join $separator
            try { Assert-BundleSummary -Output $output }
            catch { $detail = "valid output rejected: $($_.Exception.Message)" }
        }
        if (-not $detail) {
            $padded = @(
                '  noise  ',
                '  SUMMARY tier=lifecycle passed=1 failed=0  ',
                "`tSUMMARY tier=replay passed=2 failed=0 pending=1 skipped=0`t",
                ' SUMMARY tier=queries passed=3 failed=0',
                'SUMMARY tier=parameters passed=4 failed=0 '
            ) -join "`r`n"
            try { Assert-BundleSummary -Output $padded }
            catch { $detail = "whitespace-padded output rejected: $($_.Exception.Message)" }
        }
        if (-not $detail) {
            foreach ($tier in @('lifecycle', 'replay', 'queries', 'parameters')) {
                if ($detail) { break }
                $without = @($validLines | Where-Object { $_ -notmatch "SUMMARY tier=$tier " }) -join "`n"
                $accepted = $true
                try { Assert-BundleSummary -Output $without } catch { $accepted = $false }
                if ($accepted) { $detail = "output missing tier $tier was accepted" }
            }
        }
        if (-not $detail) {
            $badFailed = @($validLines | ForEach-Object {
                    if ($_ -match '^SUMMARY tier=lifecycle ') { 'SUMMARY tier=lifecycle passed=10 failed=1' } else { $_ }
                }) -join "`n"
            $accepted = $true
            try { Assert-BundleSummary -Output $badFailed } catch { $accepted = $false }
            if ($accepted) { $detail = 'non-zero failed= was accepted' }
        }
        if (-not $detail) {
            $badSkipped = @($validLines | ForEach-Object {
                    if ($_ -match '^SUMMARY tier=replay ') { 'SUMMARY tier=replay passed=20 failed=0 pending=3 skipped=1' } else { $_ }
                }) -join "`n"
            $accepted = $true
            try { Assert-BundleSummary -Output $badSkipped } catch { $accepted = $false }
            if ($accepted) { $detail = 'wrong skipped= was accepted' }
        }
        if ($detail) {
            Add-TestDevBundleSelfTestResult -Results $results -Name 'summary-assert' -Pass $false -Detail $detail
        }
        else {
            Add-TestDevBundleSelfTestResult -Results $results -Name 'summary-assert' -Pass $true
        }
    }
    catch {
        Add-TestDevBundleSelfTestResult -Results $results -Name 'summary-assert' -Pass $false -Detail $_.Exception.Message
    }

    try {
        $detail = $null
        $missingZip = Join-Path ([IO.Path]::GetTempPath()) `
            ("flex-odbc-missing-" + [guid]::NewGuid().ToString('N') + ".zip")
        $childBefore = Get-BundleDirectorySignature -Path $bundleDir
        $scratchBefore = @(Get-ScratchDirectoryNames -BundleDir $bundleDir)
        $requireResult = Invoke-BundleTestChild -ScriptPath $ScriptPath `
            -Arguments @('-Zip', $missingZip, '-RequireRun')
        if ($requireResult.TimedOut) {
            $detail = 'the -RequireRun child process timed out'
        }
        elseif ($requireResult.ExitCode -ne 1) {
            $detail = "-RequireRun exited $($requireResult.ExitCode), expected 1"
        }
        elseif ($requireResult.Output -notmatch 'FAIL:') {
            $detail = "-RequireRun output lacked FAIL: '$($requireResult.Output.Trim())'"
        }
        if (-not $detail) {
            $skipResult = Invoke-BundleTestChild -ScriptPath $ScriptPath `
                -Arguments @('-Zip', $missingZip)
            if ($skipResult.TimedOut) {
                $detail = 'the plain child process timed out'
            }
            elseif ($skipResult.ExitCode -ne 0) {
                $detail = "plain invocation exited $($skipResult.ExitCode), expected 0"
            }
            elseif ($skipResult.Output -notmatch 'SKIP:') {
                $detail = "plain invocation output lacked SKIP: '$($skipResult.Output.Trim())'"
            }
        }
        $childAfter = Get-BundleDirectorySignature -Path $bundleDir
        if (-not $detail -and $childAfter -ne $childBefore) {
            $detail = 'the missing-zip child changed target\dev-bundle'
        }
        if (-not $detail) {
            $scratchAfter = @(Get-ScratchDirectoryNames -BundleDir $bundleDir)
            foreach ($name in $scratchAfter) {
                if ($detail) { break }
                if ($scratchBefore -notcontains $name) {
                    $detail = "the missing-zip child created scratch directory $name"
                }
            }
        }
        if ($detail) {
            Add-TestDevBundleSelfTestResult -Results $results -Name 'missing-zip' -Pass $false -Detail $detail
        }
        else {
            Add-TestDevBundleSelfTestResult -Results $results -Name 'missing-zip' -Pass $true
        }
    }
    catch {
        Add-TestDevBundleSelfTestResult -Results $results -Name 'missing-zip' -Pass $false -Detail $_.Exception.Message
    }

    $bundleAfter = Get-BundleDirectorySignature -Path $bundleDir
    if ($bundleAfter -ne $bundleBefore) {
        Add-TestDevBundleSelfTestResult -Results $results -Name 'no-collateral' -Pass $false `
            -Detail 'target\dev-bundle changed during the self-test'
    }
    else {
        Add-TestDevBundleSelfTestResult -Results $results -Name 'no-collateral' -Pass $true
    }

    return @($results)
}

if ($selfTestRequested) {
    $selfTestResults = @(Invoke-TestDevBundleSelfTest -RepoRoot $RepoRoot `
            -ScriptPath (Join-Path $PSScriptRoot 'test-dev-bundle.ps1'))
    $selfTestFailed = 0
    foreach ($result in $selfTestResults) {
        if ($result.Status -eq 'pass') {
            Write-Output ("self-test {0}: pass" -f $result.Name)
        }
        else {
            Write-Output ("self-test {0}: fail - {1}" -f $result.Name, $result.Detail)
            $selfTestFailed++
        }
    }
    if ($selfTestFailed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $selfTestFailed)
        exit 1
    }
    Write-Output ("self-test: {0} passed" -f $selfTestResults.Count)
    exit 0
}

$zipPath = Resolve-BundleZip -Requested $Zip -Directory $BundleDir
if (-not $zipPath) {
    $message = if ($Zip) {
        "the bundle zip was not found: $Zip"
    }
    else {
        "no bundle zip was found under $BundleDir; run .\scripts\build-dev-bundle.ps1 first."
    }
    if ($RequireRun) {
        Write-Host "FAIL: $message" -ForegroundColor Red
        exit 1
    }
    Write-Host "SKIP: $message" -ForegroundColor Yellow
    exit 0
}

$scratch = Join-Path $BundleDir ("test-scratch-" + [guid]::NewGuid().ToString('N'))
$exitCode = 0
$savedTestData = $env:FLEX_ODBC_TEST_DATA
$savedSidecars = $env:FLEX_ODBC_CONFORMANCE_SIDECARS
$savedCurrentDirectory = [Environment]::CurrentDirectory
try {
    New-Item -ItemType Directory -Force -Path $scratch | Out-Null
    Expand-Archive -LiteralPath $zipPath -DestinationPath $scratch -Force

    $problems = @(Test-BundleManifest -Root $scratch)
    if ($problems.Count -gt 0) {
        throw "the extracted bundle layout is invalid: $($problems -join '; ')"
    }
    $registerScript = Join-Path $scratch 'register.ps1'
    $unregisterScript = Join-Path $scratch 'unregister.ps1'
    if (-not (Test-Path -LiteralPath $registerScript -PathType Leaf)) {
        throw "the extracted register script was not found at $registerScript."
    }
    if (-not (Test-Path -LiteralPath $unregisterScript -PathType Leaf)) {
        throw "the extracted unregister script was not found at $unregisterScript."
    }
    $registerOutput = (& $registerScript -WhatIf *>&1 | Out-String)
    if ($registerOutput -notmatch 'HKLM:\\SOFTWARE\\ODBC\\ODBCINST\.INI\\flex-odbc') {
        throw 'register.ps1 -WhatIf did not name the flex-odbc driver key.'
    }
    if ($registerOutput -notmatch 'HKCU:\\SOFTWARE\\ODBC\\ODBC\.INI\\flex-odbc-dev') {
        throw 'register.ps1 -WhatIf did not name the flex-odbc-dev sample DSN.'
    }
    if ($registerOutput -notmatch 'SidecarLaunchExecutable') {
        throw 'register.ps1 -WhatIf did not select launch mode by default.'
    }
    $unregisterOutput = (& $unregisterScript -WhatIf *>&1 | Out-String)
    if ($unregisterOutput -notmatch 'Would remove HKLM:\\SOFTWARE\\ODBC\\ODBCINST\.INI\\flex-odbc') {
        throw 'unregister.ps1 -WhatIf did not name the flex-odbc driver key.'
    }
    $harness = Join-Path $scratch 'flex-odbc-test-harness.exe'
    $dll = Join-Path $scratch 'flex_odbc_test.dll'
    $sidecarPath = Join-Path $scratch 'flex-odbc-mock-sidecar.exe'
    if (-not (Test-Path -LiteralPath $harness -PathType Leaf)) {
        throw "the extracted harness was not found at $harness."
    }
    if (-not (Test-Path -LiteralPath $dll -PathType Leaf)) {
        throw "the extracted test DLL was not found at $dll."
    }
    if (-not (Test-Path -LiteralPath $sidecarPath -PathType Leaf)) {
        throw "the extracted mock sidecar was not found at $sidecarPath."
    }

    $stdoutLog = Join-Path $scratch 'harness.stdout.log'
    $stderrLog = Join-Path $scratch 'harness.stderr.log'
    $sidecarCommand = New-SidecarCommandLine -Prefix '' -Path $sidecarPath

    Remove-Item Env:FLEX_ODBC_TEST_DATA -ErrorAction SilentlyContinue
    Remove-Item Env:FLEX_ODBC_CONFORMANCE_SIDECARS -ErrorAction SilentlyContinue
    [Environment]::CurrentDirectory = $scratch
    $harnessExit = Invoke-SampleHarness -Harness $harness -Mode dll -Dll $dll `
        -SidecarCommand $sidecarCommand `
        -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog

    $stdout = if (Test-Path -LiteralPath $stdoutLog) { Get-Content -LiteralPath $stdoutLog -Raw } else { '' }
    $stderr = if (Test-Path -LiteralPath $stderrLog) { Get-Content -LiteralPath $stderrLog -Raw } else { '' }
    if ($stdout) { Write-Host $stdout }
    if ($stderr) { Write-Host $stderr }
    if ($harnessExit -ne 0) {
        throw "the extracted harness failed with exit code $harnessExit."
    }
    if (-not $stdout) {
        throw 'the extracted harness produced no output.'
    }
    Assert-BundleSummary -Output $stdout
    Write-Host "PASS: developer bundle ($(Split-Path -Leaf $zipPath))"
}
catch {
    Write-Host "FAIL: $($_.Exception.Message)" -ForegroundColor Red
    $exitCode = 1
}
finally {
    [Environment]::CurrentDirectory = $savedCurrentDirectory
    if ($null -ne $savedTestData) {
        $env:FLEX_ODBC_TEST_DATA = $savedTestData
    }
    else {
        Remove-Item Env:FLEX_ODBC_TEST_DATA -ErrorAction SilentlyContinue
    }
    if ($null -ne $savedSidecars) {
        $env:FLEX_ODBC_CONFORMANCE_SIDECARS = $savedSidecars
    }
    else {
        Remove-Item Env:FLEX_ODBC_CONFORMANCE_SIDECARS -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $scratch) {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }
}
exit $exitCode
