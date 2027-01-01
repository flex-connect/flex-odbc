# Offline guard: an audit deliverable must keep every prior finding ID.
#
# The document, architecture, security, workflow, memory, performance,
# compliance, ffi, design-patterns, concurrency, test-quality, wire-protocol,
# and ci audits are cumulative. A repeated or scheduled run may update a
# finding's status and evidence, but it must not drop a finding the baseline
# already recorded. This script extracts the finding IDs (`D<n>`, `F<n>`,
# `S<n>`, `W<n>`, `M<n>`, `P<n>`, `C<n>`, `A<n>`, `DP<n>`, `T<n>`, `Q<n>`,
# `V<n>`, or `CI<n>`) from a baseline ref or file and from the working-tree deliverable,
# and exits 1 listing every baseline ID the new file lost.
#
# For the `P` prefix, the percentile tokens `P50`, `P95`, and `P99` are not
# finding IDs; the ledger writes percentiles lowercase, and the guard ignores
# these three uppercase spellings so a performance table cannot invent IDs.
#
# It reads only git and the repository; no network and no build. Use
# `-BaselineRef` for a committed baseline (the gate passes the branch point) or
# `-BaselinePath` for a snapshot a runner wrote before the audit.
param(
    [string]$Deliverable = 'docs/audits/architecture/doc-code-audit.md',
    [ValidateSet('D', 'F', 'S', 'W', 'M', 'P', 'C', 'A', 'DP', 'T', 'Q', 'V', 'CI')][string]$Prefix = 'D',
    [string]$BaselineRef = 'HEAD',
    [string]$BaselinePath = '',
    [switch]$SelfTest,
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = 'Stop'

function Get-FindingIds([string]$Text, [string]$Prefix) {
    if (-not $Text) { return @() }
    $pattern = '\b' + [regex]::Escape($Prefix) + '\d+\b'
    $ids = New-Object System.Collections.Generic.HashSet[string]
    foreach ($match in [regex]::Matches($Text, $pattern)) {
        if ($Prefix -eq 'P' -and $match.Value -in @('P50', 'P95', 'P99')) { continue }
        [void]$ids.Add($match.Value)
    }
    return @($ids | Sort-Object { [int]($_.Substring($Prefix.Length)) })
}

function Compare-FindingIds([string]$BaselineText, [string]$NewText, [string]$Prefix) {
    $baseline = @(Get-FindingIds $BaselineText $Prefix)
    $new = @(Get-FindingIds $NewText $Prefix)
    $missing = @($baseline | Where-Object { $new -notcontains $_ })
    [pscustomobject]@{ Baseline = $baseline; New = $new; Missing = $missing }
}

if ($SelfTest) {
    $cases = @(
        @{ Name = 'preserved'; Prefix = 'D'; Baseline = "| D1 | a |`n| D2 | b |`nD3 is fixed.`n"; New = "| D1 | a |`n| D2 | b |`nD3 is fixed.`n| D4 | c |`n"; Missing = @() },
        @{ Name = 'missing'; Prefix = 'D'; Baseline = "| D1 | a |`n| D2 | b |`n| D3 | c |`n"; New = "| D1 | a |`n| D3 | c |`n"; Missing = @('D2') },
        @{ Name = 'emptied'; Prefix = 'D'; Baseline = "| D1 | a |`n| D2 | b |`n"; New = ''; Missing = @('D1', 'D2') },
        @{ Name = 'prefix-scoped'; Prefix = 'F'; Baseline = "| F1 | a |`n| D1 | b |`n| F2 | c |`n"; New = "| F1 | a |`n| F2 | c |`n"; Missing = @() },
        @{ Name = 'security-preserved'; Prefix = 'S'; Baseline = "| S1 | a |`n| S2 | b |`nS3 is open.`n"; New = "| S1 | a |`n| S2 | b |`nS3 is open.`n| S4 | c |`n"; Missing = @() },
        @{ Name = 'security-missing'; Prefix = 'S'; Baseline = "| S1 | a |`n| S2 | b |`n"; New = "| S1 | a |`n"; Missing = @('S2') },
        @{ Name = 'security-scoped'; Prefix = 'S'; Baseline = "| S1 | a |`n| W1 | b |`n| F1 | c |`n"; New = "| S1 | a |`n"; Missing = @() },
        @{ Name = 'workflow-preserved'; Prefix = 'W'; Baseline = "| W1 | a |`n| W2 | b |`n"; New = "| W1 | a |`n| W2 | b |`n| W3 | c |`n"; Missing = @() },
        @{ Name = 'workflow-missing'; Prefix = 'W'; Baseline = "| W1 | a |`n| W2 | b |`n"; New = "| W1 | a |`n"; Missing = @('W2') },
        @{ Name = 'memory-preserved'; Prefix = 'M'; Baseline = "| M1 | a |`n| M2 | b |`nM3 is open.`n"; New = "| M1 | a |`n| M2 | b |`nM3 is open.`n| M4 | c |`n"; Missing = @() },
        @{ Name = 'memory-missing'; Prefix = 'M'; Baseline = "| M1 | a |`n| M2 | b |`n"; New = "| M1 | a |`n"; Missing = @('M2') },
        @{ Name = 'memory-scoped'; Prefix = 'M'; Baseline = "| M1 | a |`n| W1 | b |`n| F1 | c |`n"; New = "| M1 | a |`n"; Missing = @() },
        @{ Name = 'performance-preserved'; Prefix = 'P'; Baseline = "| P1 | a |`n| P2 | b |`n"; New = "| P1 | a |`n| P2 | b |`n| P3 | c |`n"; Missing = @() },
        @{ Name = 'performance-missing'; Prefix = 'P'; Baseline = "| P1 | a |`n| P2 | b |`n"; New = "| P1 | a |`n"; Missing = @('P2') },
        @{ Name = 'performance-percentiles-not-ids'; Prefix = 'P'; Baseline = "| P1 | a |`nP50 P95 P99 are percentiles.`n"; New = "| P1 | a |`np50 / p95 / p99`n"; Missing = @() },
        @{ Name = 'compliance-preserved'; Prefix = 'C'; Baseline = "| CMP001 | a |`n| C5 | b |`n"; New = "| CMP001 | a |`n| C5 | b |`n| C6 | c |`n"; Missing = @() },
        @{ Name = 'compliance-missing'; Prefix = 'C'; Baseline = "| CMP001 | a |`n| C5 | b |`n"; New = "| CMP001 | a |`n"; Missing = @('C5') },
        @{ Name = 'compliance-scoped'; Prefix = 'C'; Baseline = "| C5 | a |`n| F1 | b |`n| DP1 | c |`n"; New = "| C5 | a |`n"; Missing = @() },
        @{ Name = 'ffi-preserved'; Prefix = 'A'; Baseline = "| FFI018 | a |`n| A1 | b |`n"; New = "| FFI018 | a |`n| A1 | b |`n| A2 | c |`n"; Missing = @() },
        @{ Name = 'ffi-missing'; Prefix = 'A'; Baseline = "| A1 | a |`n| A2 | b |`n"; New = "| A1 | a |`n"; Missing = @('A2') },
        @{ Name = 'design-patterns-preserved'; Prefix = 'DP'; Baseline = "| DP1 | a |`n| DP2 | b |`n"; New = "| DP1 | a |`n| DP2 | b |`n| DP10 | c |`n"; Missing = @() },
        @{ Name = 'design-patterns-missing'; Prefix = 'DP'; Baseline = "| DP1 | a |`n| DP2 | b |`n"; New = "| DP1 | a |`n"; Missing = @('DP2') },
        @{ Name = 'design-patterns-scoped'; Prefix = 'DP'; Baseline = "| DP1 | a |`n| D1 | b |`n| P1 | c |`n"; New = "| DP1 | a |`n"; Missing = @() },
        @{ Name = 'concurrency-preserved'; Prefix = 'T'; Baseline = "| T1 | a |`n| T2 | b |`n"; New = "| T1 | a |`n| T2 | b |`n| T3 | c |`n"; Missing = @() },
        @{ Name = 'concurrency-missing'; Prefix = 'T'; Baseline = "| T1 | a |`n| T2 | b |`n"; New = "| T1 | a |`n"; Missing = @('T2') },
        @{ Name = 'test-quality-preserved'; Prefix = 'Q'; Baseline = "| Q1 | a |`n| Q2 | b |`n"; New = "| Q1 | a |`n| Q2 | b |`n| Q3 | c |`n"; Missing = @() },
        @{ Name = 'test-quality-missing'; Prefix = 'Q'; Baseline = "| Q1 | a |`n| Q2 | b |`n"; New = "| Q1 | a |`n"; Missing = @('Q2') },
        @{ Name = 'wire-protocol-preserved'; Prefix = 'V'; Baseline = "| V1 | a |`n| V2 | b |`n"; New = "| V1 | a |`n| V2 | b |`n| V3 | c |`n"; Missing = @() },
        @{ Name = 'wire-protocol-missing'; Prefix = 'V'; Baseline = "| V1 | a |`n| V2 | b |`n"; New = "| V1 | a |`n"; Missing = @('V2') },
        @{ Name = 'ci-preserved'; Prefix = 'CI'; Baseline = "| CI1 | a |`n| CI2 | b |`n"; New = "| CI1 | a |`n| CI2 | b |`n| CI3 | c |`n"; Missing = @() },
        @{ Name = 'ci-missing'; Prefix = 'CI'; Baseline = "| CI1 | a |`n| CI2 | b |`n"; New = "| CI1 | a |`n"; Missing = @('CI2') },
        @{ Name = 'ci-scoped'; Prefix = 'CI'; Baseline = "| CI1 | a |`n| C1 | b |`n| Q1 | c |`n"; New = "| CI1 | a |`n"; Missing = @() }
    )
    $failed = 0
    foreach ($case in $cases) {
        $result = Compare-FindingIds $case.Baseline $case.New $case.Prefix
        $actual = @($result.Missing)
        if ((@($actual) -join ',') -ne (@($case.Missing) -join ',')) {
            Write-Output ("self-test {0}: expected [{1}] got [{2}]" -f $case.Name, (@($case.Missing) -join ','), (@($actual) -join ','))
            $failed++
        }
    }
    if ($failed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $failed)
        exit 1
    }
    Write-Host ("self-test: {0} passed" -f $cases.Count) -ForegroundColor Green
    exit 0
}

$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$deliverablePath = if ([System.IO.Path]::IsPathRooted($Deliverable)) {
    $Deliverable
} else {
    Join-Path $RepoRoot $Deliverable
}
$fullDeliverable = [System.IO.Path]::GetFullPath($deliverablePath)
$relative = [System.IO.Path]::GetRelativePath($RepoRoot, $fullDeliverable).Replace('\', '/')

$baselineText = ''
if ($BaselinePath) {
    if (-not (Test-Path -LiteralPath $BaselinePath)) {
        throw "baseline file not found: $BaselinePath"
    }
    $baselineText = Get-Content -Raw -LiteralPath $BaselinePath
} else {
    $baselineLines = & git -C $RepoRoot show ("{0}:{1}" -f $BaselineRef, $relative) 2>$null
    if ($LASTEXITCODE -eq 0) {
        $baselineText = ($baselineLines -join "`n")
    }
}

$newText = ''
if (Test-Path -LiteralPath $fullDeliverable) {
    $newText = Get-Content -Raw -LiteralPath $fullDeliverable
}

$result = Compare-FindingIds $baselineText $newText $Prefix
if (@($result.Missing).Count -gt 0) {
    Write-Output ("{0}: missing prior finding(s): {1}" -f $relative, (@($result.Missing) -join ', '))
    exit 1
}
if (@($result.Baseline).Count -eq 0) {
    $source = if ($BaselinePath) { $BaselinePath } else { $BaselineRef }
    Write-Host ("{0}: no prior {1} finding IDs at {2}; nothing to preserve." -f $relative, $Prefix, $source) -ForegroundColor Green
    exit 0
}
Write-Host ("{0}: preserved {1} prior finding(s); {2} total now." -f $relative, @($result.Baseline).Count, @($result.New).Count) -ForegroundColor Green
exit 0
