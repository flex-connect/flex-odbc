# Guard against the unified harness run and the deprecated --replay alias
# drifting apart. Both forms run against the strict mock sidecar; the replay
# `SUMMARY tier=replay` counts must match, and the unified run must also print
# the lifecycle, query, and parameter summaries.
#
# Needs target\debug\flex-odbc-test-harness.exe and
# target\debug\flex-odbc-mock-sidecar.exe from
# `cargo build -p flex-odbc-test-harness`.
#Requires -Version 7
[CmdletBinding()]
param(
    [string]$Harness = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\debug\flex-odbc-test-harness.exe'),
    [string]$Mock = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\debug\flex-odbc-mock-sidecar.exe')
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'harness-invocation.ps1')

foreach ($candidate in @($Harness, $Mock)) {
    if (-not (Test-Path -LiteralPath $candidate)) {
        throw "harness parity needs $candidate; run 'cargo build -p flex-odbc-test-harness' first"
    }
}

# One replay summary as a four-element count vector, or $null when absent.
function Get-ReplaySummary {
    param([string[]]$Lines)
    $pattern = '^SUMMARY tier=replay passed=(\d+) failed=(\d+) pending=(\d+) skipped=(\d+)$'
    foreach ($line in $Lines) {
        if ($line -match $pattern) {
            return @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3], [int]$Matches[4])
        }
    }
    return $null
}

$sidecar = New-SidecarCommandLine -Prefix '' -Path $Mock
$probe = Join-Path ([System.IO.Path]::GetTempPath()) ('flex odbc parity ' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $probe -Force | Out-Null
$unifiedOut = Join-Path $probe 'unified stdout.txt'
$unifiedErr = Join-Path $probe 'unified stderr.txt'
$aliasOut = Join-Path $probe 'alias stdout.txt'
$aliasErr = Join-Path $probe 'alias stderr.txt'
$savedStrict = [Environment]::GetEnvironmentVariable('MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS')
try {
    # Keep the mock strict so neither form can silently skip a scenario.
    [Environment]::SetEnvironmentVariable('MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS', $null)
    New-Item -ItemType File -Path $unifiedOut, $unifiedErr, $aliasOut, $aliasErr -Force | Out-Null

    $unifiedExit = Invoke-SampleHarness -Harness $Harness -Mode library -SidecarCommand $sidecar `
        -ExtraArgs @('--strict-acceptance') `
        -RedirectStandardOutput $unifiedOut -RedirectStandardError $unifiedErr
    $aliasExit = Invoke-SampleHarness -Harness $Harness -Mode library -SidecarCommand $sidecar `
        -ExtraArgs @('--replay') `
        -RedirectStandardOutput $aliasOut -RedirectStandardError $aliasErr

    $unified = @(Get-Content -LiteralPath $unifiedOut) + @(Get-Content -LiteralPath $unifiedErr)
    $alias = @(Get-Content -LiteralPath $aliasOut) + @(Get-Content -LiteralPath $aliasErr)
    $unifiedText = $unified -join "`n"

    $failures = @()
    if ($unifiedExit -ne 0) {
        $failures += "the unified run exited $unifiedExit"
    }
    if ($aliasExit -ne 0) {
        $failures += "the --replay run exited $aliasExit"
    }
    foreach ($tier in @('SUMMARY tier=lifecycle', 'SUMMARY tier=queries', 'SUMMARY tier=parameters')) {
        if (-not $unifiedText.Contains($tier)) {
            $failures += "the unified run is missing '$tier'"
        }
    }
    $unifiedSummary = Get-ReplaySummary -Lines $unified
    $aliasSummary = Get-ReplaySummary -Lines $alias
    if ($null -eq $unifiedSummary) {
        $failures += 'the unified run printed no SUMMARY tier=replay line'
    }
    if ($null -eq $aliasSummary) {
        $failures += 'the --replay run printed no SUMMARY tier=replay line'
    }
    if (($null -ne $unifiedSummary) -and ($null -ne $aliasSummary)) {
        $names = @('passed', 'failed', 'pending', 'skipped')
        for ($index = 0; $index -lt $names.Count; $index++) {
            if ($unifiedSummary[$index] -ne $aliasSummary[$index]) {
                $failures += ("replay {0} differs: unified {1}, --replay {2}" -f `
                    $names[$index], $unifiedSummary[$index], $aliasSummary[$index])
            }
        }
    }

    if ($failures.Count -gt 0) {
        Write-Output 'harness parity: FAILED'
        foreach ($failure in $failures) { Write-Output "  $failure" }
        exit 1
    }
    Write-Output ("harness parity: PASS (replay passed={0} failed={1} pending={2} skipped={3})" -f `
        $unifiedSummary[0], $unifiedSummary[1], $unifiedSummary[2], $unifiedSummary[3])
    exit 0
}
finally {
    [Environment]::SetEnvironmentVariable('MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS', $savedStrict)
    Remove-Item -LiteralPath $probe -Recurse -Force -ErrorAction SilentlyContinue
}
