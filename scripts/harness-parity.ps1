# Guard against the unified harness run and the deprecated --replay alias
# drifting apart. Both forms run against the strict mock sidecar; the replay
# `SUMMARY tier=replay` counts must match, and the unified run must also print
# the lifecycle, query, and parameter summaries. A failure prints a bounded
# excerpt of the failing run's output so the CI log records the detail.
#
# Needs target\debug\flex-odbc-test-harness.exe and
# target\debug\flex-odbc-mock-sidecar.exe from
# `cargo build -p flex-odbc-test-harness`. `-SelfTest` checks the excerpt
# helpers without running the harness.
#Requires -Version 7
[CmdletBinding()]
param(
    [string]$Harness = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\debug\flex-odbc-test-harness.exe'),
    [string]$Mock = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\debug\flex-odbc-mock-sidecar.exe'),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'harness-invocation.ps1')

# The last few lines that look like a failure, then the tail of the output,
# deduplicated and in original order. Bounded so a CI log stays readable. The
# harness prints a scenario's detail on its own line ("scenario '<name>': ...")
# and on stderr, so that prefix counts as a failure line too.
function Get-FailureExcerpt {
    param(
        [string[]]$Lines,
        [int]$MaxFailureLines = 60,
        [int]$MaxTailLines = 20
    )
    $failurePattern = "(?i)\b(FAIL|failed|failure|error|panicked|assert|mismatch|unexpected|missing|timeout|timed out)\b|scenario '"
    $picked = [System.Collections.Generic.List[string]]::new()
    $seen = [System.Collections.Generic.HashSet[string]]::new()

    $failureLines = @($Lines | Where-Object { $_ -match $failurePattern })
    if ($failureLines.Count -gt $MaxFailureLines) {
        $failureLines = $failureLines[($failureLines.Count - $MaxFailureLines)..($failureLines.Count - 1)]
    }
    $tailLines = if ($Lines.Count -gt $MaxTailLines) {
        $Lines[($Lines.Count - $MaxTailLines)..($Lines.Count - 1)]
    }
    else {
        $Lines
    }

    foreach ($line in @($failureLines) + @($tailLines)) {
        if ([string]::IsNullOrWhiteSpace($line)) { continue }
        if ($seen.Add($line)) { $picked.Add($line) }
    }
    return $picked.ToArray()
}

function Write-FailureExcerpt {
    param([string]$Label, [string[]]$Lines)
    $excerpt = @(Get-FailureExcerpt -Lines $Lines)
    Write-Output ("  --- {0} output (excerpt, {1} lines) ---" -f $Label, $excerpt.Count)
    foreach ($line in $excerpt) { Write-Output "  | $line" }
}

if ($SelfTest) {
    $problems = [System.Collections.Generic.List[string]]::new()

    # A buried failure line is picked, the summary in the tail is kept, and the
    # PASS flood is limited to the tail.
    $sample = @(for ($i = 0; $i -lt 100; $i++) { "PASS  case-$i" })
    $sample[42] = 'FAIL  case-42: expected 1, got 2'
    $sample += "scenario 'case-42': fetch: return -2 (expected 0 / SQL_SUCCESS)"
    $sample += 'SUMMARY tier=replay passed=1 failed=1 pending=0 skipped=0'
    $excerpt = @(Get-FailureExcerpt -Lines $sample)
    if (-not ($excerpt -contains 'FAIL  case-42: expected 1, got 2')) {
        $problems.Add('a buried FAIL line was dropped')
    }
    if (-not ($excerpt -contains "scenario 'case-42': fetch: return -2 (expected 0 / SQL_SUCCESS)")) {
        $problems.Add('the scenario detail line was dropped')
    }
    if (-not ($excerpt -contains 'SUMMARY tier=replay passed=1 failed=1 pending=0 skipped=0')) {
        $problems.Add('the tail summary was dropped')
    }
    $passLines = @($excerpt | Where-Object { $_ -like 'PASS  case-*' })
    if ($passLines.Count -gt 20) {
        $problems.Add("the excerpt carries $($passLines.Count) PASS lines, more than the 20-line tail")
    }
    if ($excerpt.Count -gt 80) {
        $problems.Add("the excerpt is $($excerpt.Count) lines, over the 80-line bound")
    }

    # With no failure line the tail is still reported.
    $plain = @(for ($i = 1; $i -le 50; $i++) { "line $i" })
    $excerpt = @(Get-FailureExcerpt -Lines $plain)
    if ($excerpt.Count -ne 20) {
        $problems.Add("the no-match excerpt has $($excerpt.Count) lines instead of 20")
    }
    if (($excerpt.Count -gt 0) -and ($excerpt[-1] -ne 'line 50')) {
        $problems.Add('the no-match excerpt does not end at the last line')
    }

    # A failure line that also appears in the tail is printed once.
    $excerpt = @(Get-FailureExcerpt -Lines @('a', 'FAIL  x', 'b', 'c'))
    if ($excerpt.Count -ne 4) {
        $problems.Add("the deduplicated excerpt has $($excerpt.Count) lines instead of 4")
    }

    # The failure-line selection keeps the last 60 matches.
    $flood = @(for ($i = 0; $i -lt 100; $i++) { "FAIL  case-$i" }) + @(for ($i = 1; $i -le 5; $i++) { "tail $i" })
    $excerpt = @(Get-FailureExcerpt -Lines $flood)
    if ($excerpt.Count -ne 65) {
        $problems.Add("the capped excerpt has $($excerpt.Count) lines instead of 65")
    }
    if (($excerpt.Count -gt 0) -and ($excerpt[0] -ne 'FAIL  case-40')) {
        $problems.Add('the capped excerpt does not start at the 60th-from-last failure')
    }
    if (($excerpt.Count -gt 0) -and ($excerpt[-1] -ne 'tail 5')) {
        $problems.Add('the capped excerpt does not end at the last line')
    }

    if ($problems.Count -gt 0) {
        Write-Output 'harness parity self-test: FAILED'
        foreach ($problem in $problems) { Write-Output "  $problem" }
        exit 1
    }
    Write-Output 'harness parity self-test: PASS'
    exit 0
}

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
    $unifiedFailed = $false
    $aliasFailed = $false
    if ($unifiedExit -ne 0) {
        $failures += "the unified run exited $unifiedExit"
        $unifiedFailed = $true
    }
    if ($aliasExit -ne 0) {
        $failures += "the --replay run exited $aliasExit"
        $aliasFailed = $true
    }
    foreach ($tier in @('SUMMARY tier=lifecycle', 'SUMMARY tier=queries', 'SUMMARY tier=parameters')) {
        if (-not $unifiedText.Contains($tier)) {
            $failures += "the unified run is missing '$tier'"
            $unifiedFailed = $true
        }
    }
    $unifiedSummary = Get-ReplaySummary -Lines $unified
    $aliasSummary = Get-ReplaySummary -Lines $alias
    if ($null -eq $unifiedSummary) {
        $failures += 'the unified run printed no SUMMARY tier=replay line'
        $unifiedFailed = $true
    }
    if ($null -eq $aliasSummary) {
        $failures += 'the --replay run printed no SUMMARY tier=replay line'
        $aliasFailed = $true
    }
    if (($null -ne $unifiedSummary) -and ($null -ne $aliasSummary)) {
        $names = @('passed', 'failed', 'pending', 'skipped')
        for ($index = 0; $index -lt $names.Count; $index++) {
            if ($unifiedSummary[$index] -ne $aliasSummary[$index]) {
                $failures += ("replay {0} differs: unified {1}, --replay {2}" -f `
                    $names[$index], $unifiedSummary[$index], $aliasSummary[$index])
                $unifiedFailed = $true
                $aliasFailed = $true
            }
        }
    }

    if ($failures.Count -gt 0) {
        Write-Output 'harness parity: FAILED'
        foreach ($failure in $failures) { Write-Output "  $failure" }
        if ($unifiedFailed) { Write-FailureExcerpt -Label 'unified run' -Lines $unified }
        if ($aliasFailed) { Write-FailureExcerpt -Label '--replay run' -Lines $alias }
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
