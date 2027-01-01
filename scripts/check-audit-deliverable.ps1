# Offline guard: an audit deliverable must keep every prior finding ID.
#
# The document, architecture, security, workflow, memory, performance,
# compliance, ffi, design-patterns, concurrency, test-quality, wire-protocol,
# and ci audits are cumulative. A repeated or scheduled run may update a
# finding's status and evidence, but it must not drop a finding the baseline
# already recorded. This script extracts the finding IDs (`DOC<n>`, `ARC<n>`,
# `SEC<n>`, `WFL<n>`, `MEM<n>`, `PRF<n>`, `CMP<n>`, `FFI<n>`, `DP<n>`, `CON<n>`,
# `TST<n>`, `WIR<n>`, or `CI<n>`) from a baseline ref or file and from the
# working-tree deliverable, and exits 1 listing every baseline ID the new file
# lost.
#
# It reads only git and the repository; no network and no build. Use
# `-BaselineRef` for a committed baseline (the gate passes the branch point) or
# `-BaselinePath` for a snapshot a runner wrote before the audit.
param(
    [string]$Deliverable = 'docs/audits/architecture/doc-code-audit.md',
    [ValidateSet('DOC', 'ARC', 'SEC', 'WFL', 'MEM', 'PRF', 'CMP', 'FFI', 'DP', 'CON', 'TST', 'WIR', 'CI')][string]$Prefix = 'DOC',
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
        [void]$ids.Add($match.Value)
    }
    return @($ids | Sort-Object { [int]($_.Substring($Prefix.Length)) })
}

function Get-LedgerRenameMap([string]$RepoRoot, [string]$RelativeDeliverable) {
    $map = @{}
    $path = Join-Path $RepoRoot 'docs/tracking/id-migration-2027-01.md'
    if (-not (Test-Path -LiteralPath $path)) { return $map }
    $ledger = switch -Regex ($RelativeDeliverable) {
        '^docs/audits/architecture/doc-code-audit\.md$' { 'documentation'; break }
        '^docs/audits/([^/]+)/agreed-findings\.md$' { $Matches[1]; break }
        default { '' }
    }
    if (-not $ledger) { return $map }
    foreach ($line in (Get-Content -LiteralPath $path)) {
        if ($line -match '^\|\s*([a-z-]+)\s*\|\s*`([^`]+)`\s*\|\s*`([^`]+)`\s*\|$') {
            if ($Matches[1] -eq $ledger) { $map[$Matches[2]] = $Matches[3] }
        }
    }
    return $map
}

function Compare-FindingIds([string]$BaselineText, [string]$NewText, [string]$Prefix, [hashtable]$RenameMap = @{}) {
    $prefixRx = '^' + [regex]::Escape($Prefix) + '\d+$'
    $baselineSet = New-Object System.Collections.Generic.HashSet[string]
    $crossSet = New-Object System.Collections.Generic.HashSet[string]
    foreach ($id in @(Get-FindingIds $BaselineText $Prefix)) {
        if ($RenameMap.ContainsKey($id)) {
            if ($RenameMap[$id] -match $prefixRx) { [void]$baselineSet.Add($RenameMap[$id]) } else { [void]$crossSet.Add($RenameMap[$id]) }
        } else {
            [void]$baselineSet.Add($id)
        }
    }
    foreach ($old in $RenameMap.Keys) {
        if (-not [regex]::IsMatch($BaselineText, '(?<![A-Za-z0-9-])' + [regex]::Escape($old) + '(?![A-Za-z0-9-])')) { continue }
        $mapped = $RenameMap[$old]
        if ($mapped -match $prefixRx) { [void]$baselineSet.Add($mapped) } else { [void]$crossSet.Add($mapped) }
    }
    $baseline = @($baselineSet | Sort-Object { [int]($_ -replace '^[A-Z]+', '') })
    $new = @(Get-FindingIds $NewText $Prefix)
    $missing = @($baseline | Where-Object { $new -notcontains $_ })
    foreach ($id in $crossSet) {
        if (-not [regex]::IsMatch($NewText, '(?<![A-Za-z0-9-])' + [regex]::Escape($id) + '(?![A-Za-z0-9-])')) { $missing += $id }
    }
    [pscustomobject]@{ Baseline = $baseline; New = $new; Missing = @($missing | Sort-Object) }
}

if ($SelfTest) {
    $cases = @(
        @{ Name = 'preserved'; Prefix = 'DOC'; Baseline = "| DOC001 | a |`n| DOC002 | b |`nDOC003 is fixed.`n"; New = "| DOC001 | a |`n| DOC002 | b |`nDOC003 is fixed.`n| DOC004 | c |`n"; Missing = @() },
        @{ Name = 'missing'; Prefix = 'DOC'; Baseline = "| DOC001 | a |`n| DOC002 | b |`n| DOC003 | c |`n"; New = "| DOC001 | a |`n| DOC003 | c |`n"; Missing = @('DOC002') },
        @{ Name = 'emptied'; Prefix = 'DOC'; Baseline = "| DOC001 | a |`n| DOC002 | b |`n"; New = ''; Missing = @('DOC001', 'DOC002') },
        @{ Name = 'prefix-scoped'; Prefix = 'ARC'; Baseline = "| ARC001 | a |`n| DOC001 | b |`n| ARC002 | c |`n"; New = "| ARC001 | a |`n| ARC002 | c |`n"; Missing = @() },
        @{ Name = 'security-preserved'; Prefix = 'SEC'; Baseline = "| SEC001 | a |`n| SEC002 | b |`nSEC003 is open.`n"; New = "| SEC001 | a |`n| SEC002 | b |`nSEC003 is open.`n| SEC004 | c |`n"; Missing = @() },
        @{ Name = 'security-missing'; Prefix = 'SEC'; Baseline = "| SEC001 | a |`n| SEC002 | b |`n"; New = "| SEC001 | a |`n"; Missing = @('SEC002') },
        @{ Name = 'security-scoped'; Prefix = 'SEC'; Baseline = "| SEC001 | a |`n| WFL001 | b |`n| ARC001 | c |`n"; New = "| SEC001 | a |`n"; Missing = @() },
        @{ Name = 'workflow-preserved'; Prefix = 'WFL'; Baseline = "| WFL001 | a |`n| WFL002 | b |`n"; New = "| WFL001 | a |`n| WFL002 | b |`n| WFL003 | c |`n"; Missing = @() },
        @{ Name = 'workflow-missing'; Prefix = 'WFL'; Baseline = "| WFL001 | a |`n| WFL002 | b |`n"; New = "| WFL001 | a |`n"; Missing = @('WFL002') },
        @{ Name = 'memory-preserved'; Prefix = 'MEM'; Baseline = "| MEM001 | a |`n| MEM002 | b |`nMEM003 is open.`n"; New = "| MEM001 | a |`n| MEM002 | b |`nMEM003 is open.`n| MEM004 | c |`n"; Missing = @() },
        @{ Name = 'memory-missing'; Prefix = 'MEM'; Baseline = "| MEM001 | a |`n| MEM002 | b |`n"; New = "| MEM001 | a |`n"; Missing = @('MEM002') },
        @{ Name = 'memory-scoped'; Prefix = 'MEM'; Baseline = "| MEM001 | a |`n| WFL001 | b |`n| ARC001 | c |`n"; New = "| MEM001 | a |`n"; Missing = @() },
        @{ Name = 'performance-preserved'; Prefix = 'PRF'; Baseline = "| PRF001 | a |`n| PRF002 | b |`n"; New = "| PRF001 | a |`n| PRF002 | b |`n| PRF003 | c |`n"; Missing = @() },
        @{ Name = 'performance-missing'; Prefix = 'PRF'; Baseline = "| PRF001 | a |`n| PRF002 | b |`n"; New = "| PRF001 | a |`n"; Missing = @('PRF002') },
        @{ Name = 'performance-percentiles-not-ids'; Prefix = 'PRF'; Baseline = "| PRF001 | a |`nP50 P95 P99 are percentiles.`n"; New = "| PRF001 | a |`np50 / p95 / p99`n"; Missing = @() },
        @{ Name = 'compliance-preserved'; Prefix = 'CMP'; Baseline = "| CMP001 | a |`n| CMP025 | b |`n"; New = "| CMP001 | a |`n| CMP025 | b |`n| CMP026 | c |`n"; Missing = @() },
        @{ Name = 'compliance-missing'; Prefix = 'CMP'; Baseline = "| CMP001 | a |`n| CMP025 | b |`n"; New = "| CMP001 | a |`n"; Missing = @('CMP025') },
        @{ Name = 'compliance-scoped'; Prefix = 'CMP'; Baseline = "| CMP025 | a |`n| ARC001 | b |`n| DP001 | c |`n"; New = "| CMP025 | a |`n"; Missing = @() },
        @{ Name = 'ffi-preserved'; Prefix = 'FFI'; Baseline = "| FFI008 | a |`n| FFI001 | b |`n"; New = "| FFI008 | a |`n| FFI001 | b |`n| FFI002 | c |`n"; Missing = @() },
        @{ Name = 'ffi-missing'; Prefix = 'FFI'; Baseline = "| FFI001 | a |`n| FFI002 | b |`n"; New = "| FFI001 | a |`n"; Missing = @('FFI002') },
        @{ Name = 'design-patterns-preserved'; Prefix = 'DP'; Baseline = "| DP1 | a |`n| DP2 | b |`n"; New = "| DP001 | a |`n| DP002 | b |`n| DP010 | c |`n"; Missing = @(); RenameMap = @{ 'DP1' = 'DP001'; 'DP2' = 'DP002' } },
        @{ Name = 'design-patterns-missing'; Prefix = 'DP'; Baseline = "| DP1 | a |`n| DP2 | b |`n"; New = "| DP001 | a |`n"; Missing = @('DP002'); RenameMap = @{ 'DP1' = 'DP001'; 'DP2' = 'DP002' } },
        @{ Name = 'design-patterns-scoped'; Prefix = 'DP'; Baseline = "| DP1 | a |`n| DOC001 | b |`n| PRF001 | c |`n"; New = "| DP001 | a |`n"; Missing = @(); RenameMap = @{ 'DP1' = 'DP001' } },
        @{ Name = 'concurrency-preserved'; Prefix = 'CON'; Baseline = "| CON001 | a |`n| CON002 | b |`n"; New = "| CON001 | a |`n| CON002 | b |`n| CON003 | c |`n"; Missing = @() },
        @{ Name = 'concurrency-missing'; Prefix = 'CON'; Baseline = "| CON001 | a |`n| CON002 | b |`n"; New = "| CON001 | a |`n"; Missing = @('CON002') },
        @{ Name = 'test-quality-preserved'; Prefix = 'TST'; Baseline = "| TST001 | a |`n| TST002 | b |`n"; New = "| TST001 | a |`n| TST002 | b |`n| TST003 | c |`n"; Missing = @() },
        @{ Name = 'test-quality-missing'; Prefix = 'TST'; Baseline = "| TST001 | a |`n| TST002 | b |`n"; New = "| TST001 | a |`n"; Missing = @('TST002') },
        @{ Name = 'wire-protocol-preserved'; Prefix = 'WIR'; Baseline = "| WIR001 | a |`n| WIR002 | b |`n"; New = "| WIR001 | a |`n| WIR002 | b |`n| WIR003 | c |`n"; Missing = @() },
        @{ Name = 'wire-protocol-missing'; Prefix = 'WIR'; Baseline = "| WIR001 | a |`n| WIR002 | b |`n"; New = "| WIR001 | a |`n"; Missing = @('WIR002') },
        @{ Name = 'ci-preserved'; Prefix = 'CI'; Baseline = "| CI1 | a |`n| CI2 | b |`n"; New = "| CI001 | a |`n| CI002 | b |`n| CI003 | c |`n"; Missing = @(); RenameMap = @{ 'CI1' = 'CI001'; 'CI2' = 'CI002' } },
        @{ Name = 'ci-missing'; Prefix = 'CI'; Baseline = "| CI1 | a |`n| CI2 | b |`n"; New = "| CI001 | a |`n"; Missing = @('CI002'); RenameMap = @{ 'CI1' = 'CI001'; 'CI2' = 'CI002' } },
        @{ Name = 'ci-scoped'; Prefix = 'CI'; Baseline = "| CI1 | a |`n| CMP001 | b |`n| TST001 | c |`n"; New = "| CI001 | a |`n"; Missing = @(); RenameMap = @{ 'CI1' = 'CI001' } },
        @{ Name = 'renamed-baseline'; Prefix = 'ARC'; Baseline = "| F1 | a |`n| F2 | b |`n"; New = "| ARC001 | a |`n| ARC002 | b |`n"; Missing = @(); RenameMap = @{ 'F1' = 'ARC001'; 'F2' = 'ARC002' } },
        @{ Name = 'renamed-baseline-missing'; Prefix = 'ARC'; Baseline = "| F1 | a |`n| F2 | b |`n"; New = "| ARC001 | a |`n"; Missing = @('ARC002'); RenameMap = @{ 'F1' = 'ARC001'; 'F2' = 'ARC002' } },
        @{ Name = 'recategorized-baseline'; Prefix = 'ARC'; Baseline = "| F1 | a |`n| G8-7 | b |`n"; New = "| ARC001 | a |`n| DP021 | b |`n"; Missing = @(); RenameMap = @{ 'F1' = 'ARC001'; 'G8-7' = 'DP021' } },
        @{ Name = 'recategorized-baseline-missing'; Prefix = 'ARC'; Baseline = "| F1 | a |`n| G8-7 | b |`n"; New = "| ARC001 | a |`n"; Missing = @('DP021'); RenameMap = @{ 'F1' = 'ARC001'; 'G8-7' = 'DP021' } }
    )
    $failed = 0
    foreach ($case in $cases) {
        $renameMap = if ($case.ContainsKey('RenameMap')) { $case.RenameMap } else { @{} }
        $result = Compare-FindingIds $case.Baseline $case.New $case.Prefix $renameMap
        $actual = @($result.Missing)
        if ((@($actual) -join ',') -ne (@($case.Missing) -join ',')) {
            Write-Output ("self-test {0}: expected [{1}] got [{2}]" -f $case.Name, (@($case.Missing) -join ','), (@($actual) -join ','))
            $failed++
        }
    }
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ('audit-rename-map-' + [guid]::NewGuid().ToString('N'))
    [void](New-Item -ItemType Directory -Path (Join-Path $tmp 'docs/tracking') -Force)
    [System.IO.File]::WriteAllText((Join-Path $tmp 'docs/tracking/id-migration-2027-01.md'), "| architecture | ``F1`` | ``ARC001`` |`n| workflow | ``W1`` | ``WFL001`` |`n")
    $map = Get-LedgerRenameMap -RepoRoot $tmp -RelativeDeliverable 'docs/audits/architecture/agreed-findings.md'
    if ($map.Count -ne 1 -or $map['F1'] -ne 'ARC001') {
        Write-Output ("self-test rename-map: expected F1=ARC001 got [{0}]" -f (($map.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ','))
        $failed++
    }
    [System.IO.Directory]::Delete($tmp, $true)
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

$renameMap = Get-LedgerRenameMap -RepoRoot $RepoRoot -RelativeDeliverable $relative
$result = Compare-FindingIds $baselineText $newText $Prefix $renameMap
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
