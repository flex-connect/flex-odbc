# Offline guard: every ADR header carries a valid Status and Implementation line.
#
# Rules:
#   - every docs/adr/NNNN-*.md (excluding docs/adr/grill-notes/NNNN-...-grill-notes.md) has header lines
#     (before the first `##`) `- **Status:**` and `- **Implementation:**`;
#   - Status starts with Proposed, Accepted, or Superseded (case-insensitive);
#   - Implementation starts with implemented, partial, not implemented, no code,
#     or superseded (case-insensitive);
#   - implemented/partial name at least one backticked repo-relative path that
#     exists; not implemented/no code carry a non-empty reason; superseded names
#     an existing ADR NNNN;
#   - Superseded status requires superseded or partial implementation;
#     superseded implementation requires Superseded status;
#   - Proposed + implemented prints a warning, not a finding.
#
# Findings print as `path:line: message` and exit 1; warnings print before
# findings and do not fail. A clean run prints a one-line summary and exits 0.
# -SelfTest runs hermetic cases in a temp repo.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$script:Findings = New-Object System.Collections.Generic.List[object]
$script:Warnings = New-Object System.Collections.Generic.List[string]

function Add-Finding {
    param([string]$File, [int]$Line, [string]$Message)

    $script:Findings.Add([pscustomobject]@{ File = $File; Line = $Line; Message = $Message })
}

function Get-AdrFiles {
    param([string]$Root)

    $dir = Join-Path $Root 'docs/adr'
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { return @() }
    return @(Get-ChildItem -LiteralPath $dir -File -Filter '*.md' |
            Where-Object { $_.Name -match '^\d{4}-' -and $_.Name -notlike '*-grill-notes.md' } |
            Sort-Object Name)
}

function Test-ExistingAdrNumber {
    param([string]$Root, [string]$Number)

    $dir = Join-Path $Root 'docs/adr'
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { return $false }
    $files = @(Get-ChildItem -LiteralPath $dir -File -Filter ($Number + '-*.md') |
            Where-Object { $_.Name -notlike '*-grill-notes.md' })
    return ($files.Count -gt 0)
}

function Test-FirstBacktickedPathExists {
    param([string]$Root, [string]$Detail)

    foreach ($match in [regex]::Matches($Detail, '`([^`]+)`')) {
        $token = $match.Groups[1].Value.Trim()
        $normalized = $token -replace '\\', '/'
        if ($normalized.StartsWith('./')) { $normalized = $normalized.Substring(2) }
        if (-not $normalized) { continue }
        if ($normalized -match '^[A-Za-z]:' -or $normalized.StartsWith('/')) { continue }
        if ($normalized -match '[\s<>*${}]') { continue }
        if (Test-Path -LiteralPath (Join-Path $Root $normalized)) { return $true }
    }
    return $false
}

function Get-HeaderField {
    param([string[]]$Lines, [string]$Name)

    for ($i = 0; $i -lt $Lines.Count; $i++) {
        if ($Lines[$i] -match '^##\s') { break }
        if ($Lines[$i] -match ('^\s*-\s*\*\*' + [regex]::Escape($Name) + ':\*\*\s*(.*)$')) {
            return [pscustomobject]@{ Present = $true; Value = $Matches[1].Trim(); Line = $i + 1 }
        }
    }
    return [pscustomobject]@{ Present = $false; Value = ''; Line = 0 }
}

function Clear-ReasonPrefix {
    param([string]$Detail)

    return ($Detail -replace '^[\s—–\-:]+', '').Trim()
}

function Test-AdrStatus {
    param([string]$Root)

    foreach ($file in (Get-AdrFiles -Root $Root)) {
        $relative = 'docs/adr/' + $file.Name
        $raw = [System.IO.File]::ReadAllText($file.FullName)
        $text = $raw -replace "`r`n", "`n"
        $lines = @($text -split "`n")

        $status = Get-HeaderField -Lines $lines -Name 'Status'
        if (-not $status.Present) {
            Add-Finding -File $relative -Line 1 -Message 'missing - **Status:** header line'
        }
        $implementation = Get-HeaderField -Lines $lines -Name 'Implementation'
        if (-not $implementation.Present) {
            Add-Finding -File $relative -Line 1 -Message 'missing - **Implementation:** header line'
            continue
        }

        $statusKind = ''
        if ($status.Present) {
            if ($status.Value -match '^(?i)(Proposed|Accepted|Superseded)\b') {
                $statusKind = $Matches[1].ToLowerInvariant()
            } else {
                Add-Finding -File $relative -Line $status.Line -Message ("Status must start with Proposed, Accepted, or Superseded: {0}" -f $status.Value)
            }
        }

        $implValue = $implementation.Value
        $state = ''
        $detail = ''
        if ($implValue -match '^(?i)(superseded|not implemented|no code|implemented|partial)\b(.*)$') {
            $state = $Matches[1].ToLowerInvariant()
            $detail = Clear-ReasonPrefix $Matches[2]
        } else {
            Add-Finding -File $relative -Line $implementation.Line -Message ("Implementation must start with implemented, partial, not implemented, no code, or superseded: {0}" -f $implValue)
            continue
        }

        switch ($state) {
            'implemented' {
                if (-not (Test-FirstBacktickedPathExists -Root $Root -Detail $detail)) {
                    Add-Finding -File $relative -Line $implementation.Line -Message 'implemented must name at least one backticked repo-relative path that exists'
                }
            }
            'partial' {
                if (-not (Test-FirstBacktickedPathExists -Root $Root -Detail $detail)) {
                    Add-Finding -File $relative -Line $implementation.Line -Message 'partial must name at least one backticked repo-relative path that exists'
                }
            }
            'not implemented' {
                if (-not $detail) {
                    Add-Finding -File $relative -Line $implementation.Line -Message 'not implemented must state a non-empty reason'
                }
            }
            'no code' {
                if (-not $detail) {
                    Add-Finding -File $relative -Line $implementation.Line -Message 'no code must state a non-empty reason'
                }
            }
            'superseded' {
                $adrMatch = [regex]::Match($detail, 'ADR\s+(\d{4})')
                if (-not $adrMatch.Success -or -not (Test-ExistingAdrNumber -Root $Root -Number $adrMatch.Groups[1].Value)) {
                    Add-Finding -File $relative -Line $implementation.Line -Message 'superseded must name an existing ADR NNNN'
                }
            }
        }

        if ($statusKind -eq 'superseded' -and $state -ne 'superseded' -and $state -ne 'partial') {
            Add-Finding -File $relative -Line $status.Line -Message 'Superseded status requires a superseded or partial Implementation'
        }
        if ($state -eq 'superseded' -and $statusKind -ne 'superseded') {
            Add-Finding -File $relative -Line $implementation.Line -Message 'superseded Implementation requires Superseded status'
        }
        if ($statusKind -eq 'proposed' -and $state -eq 'implemented') {
            $script:Warnings.Add(("{0}:{1}: warning: Proposed ADR records an implemented implementation" -f $relative, $implementation.Line))
        }
    }
}

function Invoke-SelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-adr-status-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $script:SelfTestFailed = 0

    function New-AdrText {
        param([string[]]$Lines)
        return ($Lines -join "`n")
    }

    function New-CleanFiles {
        return @{
            'sdk/src/lib.rs'       = 'pub fn x() {}'
            'docs/adr/0001-one.md' = New-AdrText @('# ADR 0001', '', '- **Status:** Accepted', '- **Implementation:** implemented — `sdk/src/lib.rs`', '', '## Context')
            'docs/adr/0002-two.md' = New-AdrText @('# ADR 0002', '', '- **Status:** Accepted', '- **Implementation:** partial — `sdk/src/lib.rs`', '', '## Context')
            'docs/adr/0003-three.md' = New-AdrText @('# ADR 0003', '', '- **Status:** Proposed', '- **Implementation:** not implemented — deferred to a later task', '', '## Context')
            'docs/adr/0004-four.md' = New-AdrText @('# ADR 0004', '', '- **Status:** Accepted', '- **Implementation:** no code — declined by the owner', '', '## Context')
            'docs/adr/0005-old.md' = New-AdrText @('# ADR 0005', '', '- **Status:** Superseded by ADR 0001', '- **Implementation:** superseded — ADR 0001', '', '## Context')
            'docs/adr/0005-old-grill-notes.md' = New-AdrText @('# Notes', '', 'No header here.')
            'docs/adr/grill-notes/0005-old-grill-notes.md' = New-AdrText @('# Notes', '', 'No header here.')
        }
    }

    function New-CaseRepo {
        param([hashtable]$Files)
        $dir = Join-Path $tempRoot ('case-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        foreach ($relative in $Files.Keys) {
            $full = Join-Path $dir $relative
            $parent = Split-Path -Parent $full
            if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            Set-Content -LiteralPath $full -Value $Files[$relative] -Encoding utf8
        }
        return $dir
    }

    function Invoke-Check {
        param([string]$Dir)
        $invokeArgs = @('-NoProfile', '-NonInteractive', '-File', $PSCommandPath, '-RepoRoot', $Dir)
        $output = & $pwshPath @invokeArgs 2>&1 | Out-String
        return [pscustomobject]@{ Code = $LASTEXITCODE; Output = $output }
    }

    function Assert-Case {
        param([string]$Name, [bool]$Condition, [string]$Detail = '')
        if ($Condition) {
            Write-Host ("PASS {0}" -f $Name)
        } else {
            Write-Host ("FAIL {0}{1}" -f $Name, $(if ($Detail) { ": $Detail" } else { '' }))
            $script:SelfTestFailed++
        }
    }

    try {
        $result = Invoke-Check (New-CaseRepo (New-CleanFiles))
        Assert-Case 'clean-repo' ($result.Code -eq 0 -and $result.Output -match 'passed') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'missing-implementation' ($result.Code -eq 1 -and $result.Output -match '0006-bad\.md:1: missing - \*\*Implementation:\*\*') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Implementation:** no code — x', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'missing-status' ($result.Code -eq 1 -and $result.Output -match '0006-bad\.md:1: missing - \*\*Status:\*\*') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Draft', '- **Implementation:** no code — x', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'bad-status' ($result.Code -eq 1 -and $result.Output -match 'Status must start with Proposed, Accepted, or Superseded') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '- **Implementation:** done — x', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'bad-implementation-state' ($result.Code -eq 1 -and $result.Output -match 'Implementation must start with') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '- **Implementation:** implemented — `sdk/src/missing.rs`', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'implemented-missing-path' ($result.Code -eq 1 -and $result.Output -match 'implemented must name at least one backticked repo-relative path') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '- **Implementation:** partial — no paths here', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'partial-missing-path' ($result.Code -eq 1 -and $result.Output -match 'partial must name at least one backticked repo-relative path') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '- **Implementation:** not implemented —', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'not-implemented-no-reason' ($result.Code -eq 1 -and $result.Output -match 'not implemented must state a non-empty reason') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '- **Implementation:** no code —', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'no-code-no-reason' ($result.Code -eq 1 -and $result.Output -match 'no code must state a non-empty reason') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Superseded', '- **Implementation:** superseded — ADR 0099', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'superseded-missing-target' ($result.Code -eq 1 -and $result.Output -match 'superseded must name an existing ADR NNNN') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Superseded', '- **Implementation:** implemented — `sdk/src/lib.rs`', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'superseded-status-needs-partial' ($result.Code -eq 1 -and $result.Output -match 'Superseded status requires a superseded or partial Implementation') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Accepted', '- **Implementation:** superseded — ADR 0001', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'superseded-impl-needs-status' ($result.Code -eq 1 -and $result.Output -match 'superseded Implementation requires Superseded status') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0006-bad.md'] = New-AdrText @('# ADR 0006', '', '- **Status:** Proposed', '- **Implementation:** implemented — `sdk/src/lib.rs`', '', '## Context')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'proposed-implemented-warns' ($result.Code -eq 0 -and $result.Output -match '0006-bad\.md:4: warning: Proposed ADR records an implemented implementation') $result.Output
    } finally {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($script:SelfTestFailed -gt 0) {
        Write-Host ("self-test: {0} failed" -f $script:SelfTestFailed)
        return $false
    }
    Write-Host 'self-test: all cases passed'
    return $true
}

if ($SelfTest) {
    if (Invoke-SelfTest) { exit 0 } else { exit 1 }
}

$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
Test-AdrStatus -Root $RepoRoot
$warnings = @($script:Warnings | Sort-Object -Unique)
foreach ($warning in $warnings) {
    Write-Output $warning
}
$unique = @($script:Findings | Sort-Object File, Line, Message -Unique)
if ($unique.Count -gt 0) {
    foreach ($finding in $unique) {
        Write-Output ("{0}:{1}: {2}" -f $finding.File, $finding.Line, $finding.Message)
    }
    exit 1
}
$adrCount = @(Get-AdrFiles -Root $RepoRoot).Count
if ($warnings.Count -gt 0) {
    Write-Output ("adr status check passed ({0} ADRs, {1} warnings)" -f $adrCount, $warnings.Count)
} else {
    Write-Output ("adr status check passed ({0} ADRs)" -f $adrCount)
}
exit 0
