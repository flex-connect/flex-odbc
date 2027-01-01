# Mechanical risky-path trigger for the second-family reviewer.
#
# Classifies the changed paths of a commit range (-Base..-Head) or an explicit
# path list (-Paths) against the risky-path prefixes below. Prints each
# matching risky path, then `spawn second-family-reviewer` or `do not spawn
# second-family-reviewer`. Exits 1 when risky, 0 when non-risky.
#
# The prefix list is the single source of truth for the trigger; the two docs
# (docs/developer/ai-assisted-development.md and docs/archive/agent-changes/second-family-reviewer.md)
# keep the human-readable table.
#
# -SelfTest runs hermetic matrix cases and doc-consistency cases (read via
# -RepoRoot).
param(
    [string]$Base = '',
    [string]$Head = 'HEAD',
    [string[]]$Paths = @(),
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

# A caller (for example an agent harness) may export GIT_DIR or GIT_WORK_TREE;
# git -C would then ignore -C and operate on the caller's repository.
foreach ($gitEnvName in @('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_COMMON_DIR', 'GIT_PREFIX')) {
    Remove-Item -Path "Env:$gitEnvName" -ErrorAction SilentlyContinue
}

# Single source of truth for the risky-path prefixes (46 entries). The two
# docs keep the human-readable table; docs-prefix-parity enforces parity.
$script:RiskyPrefixes = @(
    'sdk/src/odbc/ffi/', 'sdk/src/odbc/handles/', 'sdk/src/odbc/auth.rs',
    'sdk/src/odbc/connect.rs', 'sdk/src/odbc/diag.rs', 'sdk/src/odbc/convert/',
    'sdk/src/odbc/result_set.rs', 'sdk/src/ipc/', 'sdk/src/sidecar.rs',
    'sdk/src/transport.rs', 'sdk/src/config.rs', 'sdk/src/launcher.rs',
    'sdk/src/setup_engine/', 'sdk/src/platform.rs', 'sdk/src/platform/',
    'proto/', 'crates/', 'scripts/queue-', 'scripts/gate.ps1', 'scripts/test',
    '.claude/', 'CLAUDE.md', 'docs/archive/agent-changes/', 'docs/developer/security-review.md',
    '.github/workflows/', '.github/CODEOWNERS', 'test-data/expected/',
    'tools/sqlserver-baseline/', 'deny.toml', 'Cargo.toml', 'Cargo.lock',
    'sdk/Cargo.toml', 'setup/Cargo.toml', 'test-harness/Cargo.toml',
    'sdk/src/oauth/', 'sdk/src/secret.rs', 'sdk/src/session.rs',
    'sdk/src/connstr.rs', 'sdk/src/odbc/descriptor/',
    'sdk/src/odbc/sql_normalize/', 'sdk/src/odbc/parameters.rs', 'setup/',
    'sdk/abi-tests/', 'scripts/check-fixture-freeze.ps1',
    'scripts/check-secrets.ps1', 'scripts/check-risky-diff.ps1'
)

function Test-RiskyPath {
    param([string]$Path)
    $normalized = ([string]$Path).Trim() -replace '\\', '/'
    foreach ($prefix in $script:RiskyPrefixes) {
        if ($normalized.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            return $true
        }
    }
    return $false
}

function Get-ChangedPaths {
    param(
        [string]$BaseRef,
        [string]$HeadRef,
        [string[]]$ExplicitPaths,
        [string]$Root
    )

    $explicit = @($ExplicitPaths | Where-Object { $null -ne $_ } | ForEach-Object { ([string]$_).Trim() -replace '\\', '/' } | Where-Object { $_ })
    if ($explicit.Count -gt 0) {
        return $explicit
    }
    if (-not $BaseRef) {
        throw 'check-risky-diff: -Base is required when -Paths is not given'
    }
    $lines = @(& git -C $Root diff --name-only --no-renames "$BaseRef..$HeadRef" 2>$null)
    if ($LASTEXITCODE -ne 0) {
        throw ("check-risky-diff: cannot diff {0}..{1}" -f $BaseRef, $HeadRef)
    }
    $normalized = @($lines | ForEach-Object { ([string]$_).Trim() -replace '\\', '/' } | Where-Object { $_ })
    return $normalized
}

function Invoke-RiskyDiff {
    param(
        [string]$BaseRef,
        [string]$HeadRef,
        [string[]]$ExplicitPaths,
        [string]$Root
    )

    $changed = @(Get-ChangedPaths -BaseRef $BaseRef -HeadRef $HeadRef -ExplicitPaths $ExplicitPaths -Root $Root)
    $matched = @($changed | Where-Object { Test-RiskyPath $_ })
    foreach ($path in $matched) {
        Write-Output $path
    }
    if ($matched.Count -gt 0) {
        Write-Output 'spawn second-family-reviewer'
        $script:RiskyDiffExitCode = 1
        return
    }
    Write-Output 'do not spawn second-family-reviewer'
    $script:RiskyDiffExitCode = 0
}

function Add-ProseSegment {
    param(
        [string]$Segment,
        [System.Collections.Generic.List[string]]$Units
    )

    if ([string]::IsNullOrWhiteSpace($Segment)) { return }
    foreach ($sentence in @($Segment -split '(?<=[.!?])\s+')) {
        $trimmed = $sentence.Trim()
        if ($trimmed) { [void]$Units.Add($trimmed) }
    }
}

# Split markdown into testable units: fenced code blocks are dropped, table
# rows and bullets are their own units, and wrapped prose is joined and split
# into sentences.
function Get-ProseUnits {
    param([string]$Text)

    $units = New-Object System.Collections.Generic.List[string]
    $lines = @($Text -split "\r?\n")
    $inFence = $false
    $fenceMarker = ''
    $current = ''
    foreach ($line in $lines) {
        $trimmedLine = $line.Trim()
        if ($trimmedLine -match '^(```|~~~)') {
            if (-not $inFence) {
                $inFence = $true
                $fenceMarker = $trimmedLine.Substring(0, 3)
            } elseif ($trimmedLine.StartsWith($fenceMarker)) {
                $inFence = $false
                $fenceMarker = ''
            }
            continue
        }
        if ($inFence) { continue }
        if ($trimmedLine -eq '') {
            Add-ProseSegment $current $units
            $current = ''
            continue
        }
        $isRow = $trimmedLine.StartsWith('|')
        $isBoundary = $isRow -or ($trimmedLine -match '^(?:[-*]\s|\d+\.\s|#{1,6}\s)')
        if ($isBoundary) {
            Add-ProseSegment $current $units
            $current = ''
            if ($isRow) {
                Add-ProseSegment $trimmedLine $units
            } else {
                $current = $trimmedLine
            }
            continue
        }
        if ($current) { $current = $current + ' ' + $trimmedLine } else { $current = $trimmedLine }
    }
    Add-ProseSegment $current $units
    return $units.ToArray()
}

function Get-RiskySection {
    param([string]$Text)

    $heading = [regex]::Match($Text, '(?im)^#{2,3}[^\r\n]*\brisky\b[^\r\n]*\r?\n')
    if (-not $heading.Success) { return $null }
    $remainder = $Text.Substring($heading.Index + $heading.Length)
    $next = [regex]::Match($remainder, '(?im)^#{2,3}\s')
    if ($next.Success) { return $remainder.Substring(0, $next.Index) }
    return $remainder
}

# Table rows and bullet entries of the risky-path list, with fenced code
# blocks dropped so an inline snippet is not mistaken for the list.
function Get-RiskyListText {
    param([string]$Text)

    $section = Get-RiskySection $Text
    if ($null -eq $section) { return $null }
    $noFence = [regex]::Replace($section, '(?ms)^\s*(```|~~~).*?^\s*\1\s*$', '')
    $entries = @($noFence -split "\r?\n" | Where-Object {
            $trimmed = $_.Trim()
            $trimmed.StartsWith('|') -or $trimmed -match '^[-*]\s'
        })
    return ($entries -join "`n")
}

function Test-PrefixToken {
    param([string]$Text, [string]$Prefix)
    $pattern = [regex]::Escape($Prefix) + '(?![A-Za-z0-9_./-])'
    return [regex]::IsMatch($Text, $pattern)
}

function Invoke-SelfTest {
    $script:SelfTestFailed = 0

    $nonRiskySamples = @(
        'docs/developer/ai-assisted-development.md',
        'docs/tracking/README.md',
        'docs/test-specs/phase-11/second-family-reviewer.md',
        'samples/csharp-sample/Program.cs',
        'test-harness/src/function_baseline_replay.rs',
        'DEVELOPMENT.md',
        'README.md'
    )
    $requiredPrefixes = @(
        'sdk/src/odbc/ffi/', 'sdk/src/odbc/handles/', 'sdk/src/odbc/auth.rs',
        'sdk/src/odbc/connect.rs', 'sdk/src/odbc/diag.rs', 'sdk/src/odbc/convert/',
        'sdk/src/odbc/result_set.rs', 'sdk/src/ipc/', 'sdk/src/sidecar.rs',
        'sdk/src/transport.rs', 'sdk/src/config.rs', 'sdk/src/launcher.rs',
        'sdk/src/setup_engine/', 'sdk/src/platform.rs', 'sdk/src/platform/',
        'proto/', 'crates/', 'scripts/queue-', 'scripts/gate.ps1', 'scripts/test',
        '.claude/', 'CLAUDE.md', 'docs/archive/agent-changes/', 'docs/developer/security-review.md',
        '.github/workflows/', '.github/CODEOWNERS', 'test-data/expected/',
        'tools/sqlserver-baseline/', 'deny.toml', 'Cargo.toml', 'Cargo.lock',
        'sdk/Cargo.toml', 'setup/Cargo.toml', 'test-harness/Cargo.toml',
        'sdk/src/oauth/', 'sdk/src/secret.rs', 'sdk/src/session.rs',
        'sdk/src/connstr.rs', 'sdk/src/odbc/descriptor/',
        'sdk/src/odbc/sql_normalize/', 'sdk/src/odbc/parameters.rs', 'setup/',
        'sdk/abi-tests/', 'scripts/check-fixture-freeze.ps1',
        'scripts/check-secrets.ps1', 'scripts/check-risky-diff.ps1'
    )
    $riskySamples = @(
        'sdk/src/odbc/ffi/statement.rs',
        'sdk/src/odbc/handles/mod.rs',
        'sdk/src/odbc/auth.rs',
        'sdk/src/odbc/connect.rs',
        'sdk/src/odbc/diag.rs',
        'sdk/src/odbc/convert/parameter/mod.rs',
        'sdk/src/odbc/result_set.rs',
        'sdk/src/ipc/mod.rs',
        'sdk/src/sidecar.rs',
        'sdk/src/transport.rs',
        'sdk/src/config.rs',
        'sdk/src/launcher.rs',
        'sdk/src/setup_engine/dialog.rs',
        'sdk/src/platform.rs',
        'sdk/src/platform/windows.rs',
        'proto/statement.proto',
        'crates/flex-odbc-proto/src/lib.rs',
        'crates/flex-odbc-server/src/lib.rs',
        'scripts/queue-runner.ps1',
        'scripts/queue-control.ps1',
        'scripts/gate.ps1',
        'scripts/test.ps1',
        '.claude/agents/task-architect.md',
        'CLAUDE.md',
        'docs/archive/agent-changes/second-family-reviewer.md',
        'docs/developer/security-review.md',
        '.github/workflows/ci.yml',
        '.github/CODEOWNERS',
        'test-data/expected/function-baselines.json',
        'tools/sqlserver-baseline/Scenarios/StatementScenarios.cs',
        'deny.toml',
        'Cargo.toml',
        'Cargo.lock',
        'sdk/Cargo.toml',
        'setup/Cargo.toml',
        'test-harness/Cargo.toml',
        'sdk/src/oauth/device.rs',
        'sdk/src/secret.rs',
        'sdk/src/session.rs',
        'sdk/src/connstr.rs',
        'sdk/src/odbc/descriptor/field.rs',
        'sdk/src/odbc/sql_normalize/engine.rs',
        'sdk/src/odbc/parameters.rs',
        'setup/src/installer.rs',
        'sdk/abi-tests/tests/connect.rs',
        'sdk/abi-tests/tests/statement.rs',
        'scripts/check-fixture-freeze.ps1',
        'scripts/check-secrets.ps1',
        'scripts/check-risky-diff.ps1'
    )

    function Assert-Case {
        param([string]$Name, [bool]$Condition, [string]$Detail = '')
        if ($Condition) {
            Write-Host ("PASS {0}" -f $Name)
        } else {
            Write-Host ("FAIL {0}{1}" -f $Name, $(if ($Detail) { ": $Detail" } else { '' }))
            $script:SelfTestFailed++
        }
    }

    $pwshPath = (Get-Process -Id $PID).Path
    function Invoke-RiskyDiffScript {
        param([string[]]$Arguments)
        $output = & $pwshPath -NoProfile -NonInteractive -File $PSCommandPath @Arguments 2>&1 | Out-String
        return [pscustomobject]@{ Code = $LASTEXITCODE; Output = $output }
    }

    # --- risky-prefix-matrix (hermetic) ------------------------------------
    $configuredPrefixes = @($script:RiskyPrefixes | ForEach-Object { ([string]$_).Trim() -replace '\\', '/' } | Where-Object { $_ })
    $missingPrefixes = @($requiredPrefixes | Where-Object { $configuredPrefixes -notcontains $_ })
    $missed = @($riskySamples | Where-Object { -not (Test-RiskyPath $_) })
    $bad = @($nonRiskySamples | Where-Object { Test-RiskyPath $_ })
    $matrixDetail = @()
    if ($missingPrefixes.Count -gt 0) {
        $matrixDetail += ("missing prefixes ({0}): {1}" -f $missingPrefixes.Count, (($missingPrefixes | Select-Object -First 8) -join ', '))
    }
    if ($missed.Count -gt 0) {
        $shown = ($missed | Select-Object -First 8) -join ', '
        $matrixDetail += ("unmatched risky ({0}): {1}" -f $missed.Count, $shown)
    }
    if ($bad.Count -gt 0) {
        $matrixDetail += ("matched non-risky: {0}" -f (($bad | Select-Object -First 8) -join ', '))
    }
    Assert-Case 'risky-prefix-matrix' ($missingPrefixes.Count -eq 0 -and $missed.Count -eq 0 -and $bad.Count -eq 0) ($matrixDetail -join '; ')

    # CLI classification through -Paths (hermetic).
    $riskyCli = Invoke-RiskyDiffScript @('-Paths', 'sdk/src/oauth/device.rs')
    $nonRiskyCli = Invoke-RiskyDiffScript @('-Paths', 'docs/developer/ai-assisted-development.md')
    $cliIssues = @()
    if (-not ($riskyCli.Code -eq 1 -and
            $riskyCli.Output -match '(?m)^spawn second-family-reviewer\s*$' -and
            $riskyCli.Output -match 'sdk/src/oauth/device\.rs')) {
        $cliIssues += ("risky -Paths exit {0} output {1}" -f $riskyCli.Code, ($riskyCli.Output.Trim() -replace '\s+', ' '))
    }
    if (-not ($nonRiskyCli.Code -eq 0 -and
            $nonRiskyCli.Output -match '(?m)^do not spawn second-family-reviewer\s*$')) {
        $cliIssues += ("non-risky -Paths exit {0} output {1}" -f $nonRiskyCli.Code, ($nonRiskyCli.Output.Trim() -replace '\s+', ' '))
    }
    Assert-Case 'risky-prefix-matrix-cli-paths' ($cliIssues.Count -eq 0) ($cliIssues -join '; ')

    # CLI classification through -Base/-Head in a throwaway git repo.
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-risky-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $diffIssues = @()
    try {
        function Initialize-TestRepo {
            param([string]$Dir)
            New-Item -ItemType Directory -Force -Path $Dir | Out-Null
            & git -C $Dir init -q -b main 2>$null | Out-Null
            & git -C $Dir config user.name 'selftest'
            & git -C $Dir config user.email 'selftest@example.invalid'
            & git -C $Dir config core.autocrlf false
        }

        function Add-TestCommit {
            param([string]$Dir, [string]$Relative, [string]$Message)
            $full = Join-Path $Dir $Relative
            $parent = Split-Path -Parent $full
            if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            [System.IO.File]::WriteAllText($full, $Message, [System.Text.UTF8Encoding]::new($false))
            & git -C $Dir add -- $Relative 2>$null | Out-Null
            & git -C $Dir commit -q -m $Message 2>$null | Out-Null
            return ((& git -C $Dir rev-parse HEAD) | Select-Object -First 1).Trim()
        }

        $riskyRepo = Join-Path $tempRoot 'risky'
        Initialize-TestRepo $riskyRepo
        $baseSha = Add-TestCommit $riskyRepo 'docs/base.md' 'base'
        $riskyHead = Add-TestCommit $riskyRepo 'sdk/src/oauth/device.rs' 'risky change'
        $riskResult = Invoke-RiskyDiffScript @('-Base', $baseSha, '-Head', $riskyHead, '-RepoRoot', $riskyRepo)
        if (-not ($riskResult.Code -eq 1 -and
                $riskResult.Output -match '(?m)^spawn second-family-reviewer\s*$' -and
                $riskResult.Output -match 'sdk/src/oauth/device\.rs')) {
            $diffIssues += ("risky range exit {0} output {1}" -f $riskResult.Code, ($riskResult.Output.Trim() -replace '\s+', ' '))
        }

        $calmRepo = Join-Path $tempRoot 'calm'
        Initialize-TestRepo $calmRepo
        $calmBase = Add-TestCommit $calmRepo 'docs/base.md' 'base'
        $calmHead = Add-TestCommit $calmRepo 'docs/notes.md' 'docs change'
        $calmResult = Invoke-RiskyDiffScript @('-Base', $calmBase, '-Head', $calmHead, '-RepoRoot', $calmRepo)
        if (-not ($calmResult.Code -eq 0 -and
                $calmResult.Output -match '(?m)^do not spawn second-family-reviewer\s*$')) {
            $diffIssues += ("non-risky range exit {0} output {1}" -f $calmResult.Code, ($calmResult.Output.Trim() -replace '\s+', ' '))
        }
    } finally {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
    Assert-Case 'risky-prefix-matrix-cli-diff' ($diffIssues.Count -eq 0) ($diffIssues -join '; ')

    # CLI error paths: missing -Base with no -Paths, and an unresolvable ref.
    $errorIssues = @()
    $noBase = Invoke-RiskyDiffScript @()
    if (-not ($noBase.Code -eq 1 -and $noBase.Output -match '-Base is required')) {
        $errorIssues += ("no -Base exit {0} output {1}" -f $noBase.Code, ($noBase.Output.Trim() -replace '\s+', ' '))
    }
    $badRef = Invoke-RiskyDiffScript @('-Base', 'no-such-ref-xyz', '-Head', 'HEAD', '-RepoRoot', $RepoRoot)
    if (-not ($badRef.Code -eq 1 -and $badRef.Output -match 'cannot diff')) {
        $errorIssues += ("bad ref exit {0} output {1}" -f $badRef.Code, ($badRef.Output.Trim() -replace '\s+', ' '))
    }
    Assert-Case 'risky-prefix-matrix-cli-errors' ($errorIssues.Count -eq 0) ($errorIssues -join '; ')

    # --- docs-prefix-parity ------------------------------------------------
    $guidePath = Join-Path $RepoRoot 'docs/developer/ai-assisted-development.md'
    $draftPath = Join-Path $RepoRoot 'docs/archive/agent-changes/second-family-reviewer.md'
    $guide = if (Test-Path -LiteralPath $guidePath -PathType Leaf) { Get-Content -LiteralPath $guidePath -Raw } else { '' }
    $draft = if (Test-Path -LiteralPath $draftPath -PathType Leaf) { Get-Content -LiteralPath $draftPath -Raw } else { '' }
    $parityIssues = @()
    if (-not $guide) { $parityIssues += 'docs/developer/ai-assisted-development.md missing' }
    if (-not $draft) { $parityIssues += 'docs/archive/agent-changes/second-family-reviewer.md missing' }
    $prefixes = @($script:RiskyPrefixes | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ } | Sort-Object -Unique)
    if ($prefixes.Count -eq 0) {
        $parityIssues += 'script prefix list is empty'
    } else {
        $guideList = Get-RiskyListText $guide
        $draftList = Get-RiskyListText $draft
        if ($null -eq $guideList) {
            $parityIssues += 'guide has no risky-path section'
        } else {
            $missingGuide = @($prefixes | Where-Object { -not (Test-PrefixToken $guideList $_) })
            if ($missingGuide.Count -gt 0) {
                $parityIssues += ("guide risky list missing ({0}): {1}" -f $missingGuide.Count, (($missingGuide | Select-Object -First 10) -join ', '))
            }
        }
        if ($null -eq $draftList) {
            $parityIssues += 'draft has no risky-path section'
        } else {
            $missingDraft = @($prefixes | Where-Object { -not (Test-PrefixToken $draftList $_) })
            if ($missingDraft.Count -gt 0) {
                $parityIssues += ("draft risky list missing ({0}): {1}" -f $missingDraft.Count, (($missingDraft | Select-Object -First 10) -join ', '))
            }
        }
    }
    Assert-Case 'docs-prefix-parity' ($parityIssues.Count -eq 0) ($parityIssues -join '; ')

    # --- w11-pending-drafts ------------------------------------------------
    $w11Issues = @()
    $pendingPattern = '(?i)(?:\bpending\b|\bnot yet\b|\bawaiting\b|\buntil\b|\bonce\b|\bwhen applied\b|\bafter the operator\b|\bnot applied\b|\bnot wired\b)'
    if (-not $guide) {
        $w11Issues += 'guide missing'
    } else {
        $units = @(Get-ProseUnits $guide)
        if ($guide -notmatch 'docs/archive/agent-changes/second-family-reviewer\.md') {
            $w11Issues += 'guide does not reference docs/archive/agent-changes/second-family-reviewer.md'
        }
        if ($guide -notmatch 'docs/archive/agent-changes/reviewer-readonly-hooks\.md') {
            $w11Issues += 'guide does not reference docs/archive/agent-changes/reviewer-readonly-hooks.md'
        }
        $hookPath = Join-Path $RepoRoot '.claude/hooks/block-reviewer-writes.mjs'
        if (-not (Test-Path -LiteralPath $hookPath -PathType Leaf)) {
            $w11Issues += 'block-reviewer-writes.mjs hook is missing'
        }
        $hookPending = @($units | Where-Object { $_ -match 'block-reviewer-writes\.mjs' -and $_ -match $pendingPattern })
        if ($hookPending.Count -gt 0) {
            $w11Issues += 'guide still describes the block-reviewer-writes.mjs hook as pending the operator-applied draft'
        }
        $rolePending = @($units | Where-Object { $_ -match 'second-family-reviewer' -and $_ -match $pendingPattern })
        if ($rolePending.Count -eq 0) {
            $w11Issues += 'guide does not describe second-family-reviewer as pending the operator-applied drafts'
        }
        $wiredClaim = @($units | Where-Object { $_ -match 'second-family-reviewer' -and $_ -match '(?i)\bis wired\b' -and $_ -notmatch $pendingPattern })
        if ($wiredClaim.Count -gt 0) {
            $w11Issues += 'guide still says second-family-reviewer is wired'
        }
        $deniedClaim = @($units | Where-Object { $_ -match 'block-reviewer-writes\.mjs' -and $_ -match '(?i)writes\s+(?:are\s+|is\s+)?denied by' -and $_ -notmatch $pendingPattern })
        if ($deniedClaim.Count -gt 0) {
            $w11Issues += 'guide still says writes are denied by the block-reviewer-writes.mjs hook'
        }
        if ($guide -match '`\.claude/agents/second-family-reviewer\.md`') {
            $w11Issues += 'guide backticks nonexistent path .claude/agents/second-family-reviewer.md'
        }
    }
    Assert-Case 'w11-pending-drafts' ($w11Issues.Count -eq 0) ($w11Issues -join '; ')

    # --- w25-script-reference ----------------------------------------------
    $w25Issues = @()
    $guideNorm = $guide -replace '\\', '/'
    $draftNorm = $draft -replace '\\', '/'
    if ($guideNorm -notmatch 'scripts/check-risky-diff\.ps1') {
        $w25Issues += 'guide does not reference scripts/check-risky-diff.ps1'
    } elseif ($guideNorm -notmatch '(?is)scripts/check-risky-diff\.ps1.{0,400}-(?:Base|Head|Paths|SelfTest)') {
        $w25Issues += 'guide does not invoke scripts/check-risky-diff.ps1 with a flag'
    }
    if ($draftNorm -notmatch 'scripts/check-risky-diff\.ps1') {
        $w25Issues += 'draft does not reference scripts/check-risky-diff.ps1'
    } elseif ($draftNorm -notmatch '(?is)scripts/check-risky-diff\.ps1.{0,600}-(?:Base|Head|Paths|SelfTest)') {
        $w25Issues += 'draft check/verification does not invoke scripts/check-risky-diff.ps1 with a flag'
    }
    if ($guideNorm -match '\$riskyPrefixes\s*=\s*@\(') {
        $w25Issues += 'guide still contains the inline $riskyPrefixes list'
    }
    if ($draftNorm -match '\$riskyPrefixes\s*=\s*@\(') {
        $w25Issues += 'draft still contains the inline $riskyPrefixes list'
    }
    Assert-Case 'w25-script-reference' ($w25Issues.Count -eq 0) ($w25Issues -join '; ')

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
if (-not $Base -and $Paths.Count -eq 0) {
    Write-Output 'check-risky-diff: -Base is required when -Paths is not given'
    exit 1
}
Invoke-RiskyDiff -BaseRef $Base -HeadRef $Head -ExplicitPaths $Paths -Root $RepoRoot
exit $script:RiskyDiffExitCode
