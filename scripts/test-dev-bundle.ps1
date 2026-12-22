# Test the flex-odbc developer bundle zip. Unpacks the zip into a scratch
# directory under target\dev-bundle\, asserts the extracted layout, and runs
# the extracted harness against the bundled mock sidecar with the bundled
# flex_odbc_test.dll. -Zip selects a specific zip; when omitted, the newest
# target\dev-bundle\flex-odbc-*-dev-x64.zip is used. -RequireRun turns a
# missing zip into a failure (CI uses -RequireRun).
[CmdletBinding(PositionalBinding = $false)]
param(
    # Path to the bundle zip under test.
    [string]$Zip = '',
    # Turn a missing zip into a failure instead of a skip.
    [switch]$RequireRun
)
$ErrorActionPreference = 'Stop'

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
