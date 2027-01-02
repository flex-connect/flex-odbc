# Offline guard: documentation consistency checks moved out of the Rust tier.
#
# Scans the developer docs, ADRs, tracking items, agent docs, and design-pattern
# findings for the assertions that previously read docs from Rust tests, and
# scans Rust sources for direct doc-read patterns. Findings print as
# `path:line: message` and exit 1; a clean run prints a one-line summary and
# exits 0. -SelfTest runs hermetic cases in a temp repo.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$script:Findings = New-Object System.Collections.Generic.List[object]

function Add-Finding {
    param([string]$File, [int]$Line, [string]$Message)

    $script:Findings.Add([pscustomobject]@{ File = $File; Line = $Line; Message = $Message })
}

function Get-TextLines {
    param([string]$Text)

    if (-not $Text) { return @() }
    $value = $Text -replace "`r`n", "`n"
    if ($value.EndsWith("`n")) {
        $value = $value.Substring(0, $value.Length - 1)
    }
    if (-not $value) { return @() }
    return @($value -split "`n")
}

function Read-RepoText {
    param([string]$Root, [string]$Relative)

    $full = Join-Path $Root $Relative
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
        Add-Finding -File $Relative -Line 1 -Message 'file not found'
        return $null
    }
    $text = [System.IO.File]::ReadAllText($full)
    return ($text -replace "`r`n", "`n")
}

function Get-StartSection {
    param([string]$Text, [string]$StartPrefix, [string]$StopPrefix)

    $builder = New-Object System.Text.StringBuilder
    $inside = $false
    foreach ($line in (Get-TextLines $Text)) {
        $trimmed = $line.TrimStart()
        if (-not $inside) {
            if ($trimmed.StartsWith($StartPrefix, [System.StringComparison]::Ordinal)) {
                $inside = $true
                [void]$builder.Append($line).Append("`n")
            }
            continue
        }
        if ($trimmed.StartsWith($StopPrefix, [System.StringComparison]::Ordinal)) {
            break
        }
        [void]$builder.Append($line).Append("`n")
    }
    if ($inside) { return $builder.ToString() }
    return $null
}

function Get-FindSection {
    param([string]$Text, [string]$Heading)

    $start = $Text.IndexOf($Heading, [System.StringComparison]::Ordinal)
    if ($start -lt 0) { return $null }
    $afterStart = $Text.Substring($start)
    $newline = $afterStart.IndexOf("`n", [System.StringComparison]::Ordinal)
    $bodyStart = if ($newline -lt 0) { $Text.Length } else { $start + $newline + 1 }
    $tail = $Text.Substring($bodyStart)
    $endOffset = $tail.IndexOf("`n### ", [System.StringComparison]::Ordinal)
    $end = if ($endOffset -lt 0) { $Text.Length } else { $bodyStart + $endOffset }
    return $Text.Substring($start, $end - $start)
}

function Get-Tokens {
    param([string]$Text)

    $tokens = New-Object System.Collections.Generic.List[string]
    $index = 0
    while ($index -lt $Text.Length) {
        $ch = $Text[$index]
        $isStart = ($ch -ge 'a' -and $ch -le 'z') -or ($ch -ge 'A' -and $ch -le 'Z') -or $ch -eq '_'
        if ($isStart) {
            $start = $index
            $index++
            while ($index -lt $Text.Length) {
                $next = $Text[$index]
                $isChar = ($next -ge 'a' -and $next -le 'z') -or
                    ($next -ge 'A' -and $next -le 'Z') -or
                    ($next -ge '0' -and $next -le '9') -or $next -eq '_'
                if (-not $isChar) { break }
                $index++
            }
            $tokens.Add($Text.Substring($start, $index - $start))
        } else {
            if (-not [char]::IsWhiteSpace($ch)) {
                $tokens.Add([string]$ch)
            }
            $index++
        }
    }
    return ,$tokens
}

function Get-NormalizedWords {
    param([string]$Text)

    $builder = New-Object System.Text.StringBuilder
    $lastSpace = $true
    foreach ($ch in $Text.ToCharArray()) {
        $isAlnum = ($ch -ge 'a' -and $ch -le 'z') -or ($ch -ge 'A' -and $ch -le 'Z') -or
            ($ch -ge '0' -and $ch -le '9')
        if ($isAlnum) {
            [void]$builder.Append([char]::ToLowerInvariant($ch))
            $lastSpace = $false
        } elseif (-not $lastSpace) {
            [void]$builder.Append(' ')
            $lastSpace = $true
        }
    }
    return $builder.ToString().Trim()
}

function Test-ContainsToken {
    param([string[]]$Tokens, [string]$Name)

    foreach ($token in $Tokens) {
        if ($token -ceq $Name) { return $true }
    }
    return $false
}

function Get-HeadingSection {
    param([string]$Text, [string]$Prefix)

    $lines = Get-TextLines $Text
    $result = New-Object System.Collections.Generic.List[string]
    $inside = $false
    foreach ($line in $lines) {
        if (-not $inside) {
            $trimmed = $line.TrimStart()
            if ($trimmed.StartsWith($Prefix, [System.StringComparison]::Ordinal)) {
                $rest = $trimmed.Substring($Prefix.Length)
                if ($rest -eq '' -or -not [char]::IsLetterOrDigit($rest[0])) {
                    $inside = $true
                }
            }
            continue
        }
        if ($line.StartsWith('### ', [System.StringComparison]::Ordinal) -or
            $line.StartsWith('## ', [System.StringComparison]::Ordinal)) {
            break
        }
        $result.Add($line)
    }
    return ,$result
}

function Get-GrokOnlyRows {
    param([string]$Text)

    $rows = New-Object System.Collections.Generic.List[object]
    $inside = $false
    foreach ($line in (Get-TextLines $Text)) {
        $trimmed = $line.TrimStart()
        if (-not $inside) {
            if ($trimmed.StartsWith('### Grok-only findings', [System.StringComparison]::Ordinal)) {
                $inside = $true
            }
            continue
        }
        if ($trimmed.StartsWith('### ', [System.StringComparison]::Ordinal) -or
            $trimmed.StartsWith('## ', [System.StringComparison]::Ordinal)) {
            break
        }
        if (-not $trimmed.StartsWith('|', [System.StringComparison]::Ordinal)) { continue }
        $cellText = $trimmed.Trim('|')
        $cells = @($cellText.Split('|') | ForEach-Object { $_.Trim() })
        $rows.Add($cells)
    }
    return ,$rows
}

function Test-NegatedPhrase {
    param([string]$Normalized, [string]$Phrase)

    $position = 0
    while ($true) {
        $found = $Normalized.IndexOf($Phrase, $position, [System.StringComparison]::Ordinal)
        if ($found -lt 0) { return $false }
        $beforeStart = [Math]::Max(0, $found - 80)
        $before = $Normalized.Substring($beforeStart, $found - $beforeStart)
        foreach ($negation in @('no ', 'not ', 'never ', 'rather than', 'instead of', 'without')) {
            if ($before.Contains($negation)) { return $true }
        }
        $afterStart = $found + $Phrase.Length
        $afterEnd = [Math]::Min($Normalized.Length, $afterStart + 80)
        $after = $Normalized.Substring($afterStart, $afterEnd - $afterStart)
        foreach ($negation in @('not allowed', 'is not', 'forbidden', 'disallowed')) {
            if ($after.Contains($negation)) { return $true }
        }
        $position = $found + 1
    }
}

function Test-Identifier {
    param([string]$Text, [string]$Name)

    $pattern = '(?<![A-Za-z0-9_])' + [regex]::Escape($Name) + '(?![A-Za-z0-9_])'
    return [regex]::IsMatch($Text, $pattern)
}

function Test-DeferredEntry {
    param([string]$Root, [string]$Id, [string]$BodyMustContain)

    $itemRel = $null
    $itemsRoot = Join-Path $Root 'docs/tracking/items'
    if (Test-Path -LiteralPath $itemsRoot) {
        foreach ($bucket in (Get-ChildItem -LiteralPath $itemsRoot -Directory | Sort-Object Name)) {
            $candidate = "docs/tracking/items/$($bucket.Name)/$Id.md"
            if (Test-Path -LiteralPath (Join-Path $Root $candidate)) { $itemRel = $candidate; break }
        }
    }
    if (-not $itemRel) { return }
    $item = Read-RepoText -Root $Root -Relative $itemRel
    if ($null -eq $item) { return }
    $lines = Get-TextLines $item
    if ($lines.Count -lt 3 -or $lines[0].Trim() -ne '---') {
        Add-Finding -File $itemRel -Line 1 -Message ("entry {0} has no frontmatter" -f $Id)
        return
    }
    $end = -1
    for ($i = 1; $i -lt $lines.Count; $i++) {
        if ($lines[$i].Trim() -eq '---') { $end = $i; break }
    }
    if ($end -lt 0) {
        Add-Finding -File $itemRel -Line 1 -Message ("entry {0} has no closing frontmatter delimiter" -f $Id)
        return
    }
    $state = ''
    $statusText = ''
    for ($i = 1; $i -lt $end; $i++) {
        if ($lines[$i] -match '^state:\s*(.*)$') { $state = $Matches[1].Trim() }
        if ($lines[$i] -match '^status_text:\s*(.*)$') { $statusText = $Matches[1].Trim() }
    }
    if ($state -ne 'resolved') {
        Add-Finding -File $itemRel -Line 1 -Message ('entry {0} state must be resolved' -f $Id)
    }
    if (-not $statusText.StartsWith('resolved', [System.StringComparison]::OrdinalIgnoreCase)) {
        Add-Finding -File $itemRel -Line 1 -Message ('entry {0} status_text must start with resolved' -f $Id)
    }
    if ($BodyMustContain) {
        $body = ''
        if ($end + 1 -lt $lines.Count) { $body = ($lines[($end + 1)..($lines.Count - 1)] -join "`n") }
        if (-not $body.Contains($BodyMustContain)) {
            Add-Finding -File $itemRel -Line 1 -Message ('entry {0} must contain `{1}`' -f $Id, $BodyMustContain)
        }
    }
}

function Test-DocConsistency {
    param([string]$Root)

    # sidecar-guide §5b normalizer documentation.
    $guideRel = 'docs/developer/sidecar-guide.md'
    $guide = Read-RepoText -Root $Root -Relative $guideRel
    if ($null -ne $guide) {
        foreach ($needle in @(
                'dialect-neutral', '| `tsql`', '| `postgres`', '| `ansi`',
                '`{d', '`{t', '`{ts', '`{interval', '`{oj', '`{fn',
                'UCASE', 'CONVERT', 'SQL_INTEGER',
                '`{call', '`{escape', '`{guid',
                '`TOP`', '`COUNT_BIG`', '`[identifier]`',
                'SQLNumParams', 'select [?] from t', 'MAX_ESCAPE_DEPTH',
                'supports_raw_sql', 'raw')) {
            if (-not $guide.Contains($needle)) {
                Add-Finding -File $guideRel -Line 1 -Message ("missing needle: {0}" -f $needle)
            }
        }

        # sidecar-guide §12 describes the server SDK router and traits.
        $section = Get-StartSection -Text $guide -StartPrefix '# 12.' -StopPrefix '# 13.'
        if ($null -eq $section) {
            $section = Get-StartSection -Text $guide -StartPrefix '## 12.' -StopPrefix '## 13.'
        }
        if ($null -eq $section) {
            Add-Finding -File $guideRel -Line 1 -Message 'section 12 not found'
        } else {
            $tokens = Get-Tokens $section
            foreach ($name in @(
                    'Router', 'RouterBuilder', 'Capabilities', 'Shared',
                    'RouterSessionFactory', 'RouterError', 'EnvironmentBackend',
                    'ConnectionBackend', 'StatementBackend', 'CatalogBackend',
                    'AttributeBackend', 'InfoBackend', 'SetPosBackend',
                    'AuthRefreshBackend', 'EnumerationBackend', 'AuthConfigBackend',
                    'TypeInfoBackend', 'EndTranBackend', 'SessionHandler',
                    'SessionFactory')) {
                if (-not (Test-ContainsToken -Tokens $tokens -Name $name)) {
                    Add-Finding -File $guideRel -Line 1 -Message ("section 12 missing token {0}" -f $name)
                }
            }
        }
    }

    # grpc-deployment Server side section.
    $deployRel = 'docs/developer/grpc-deployment.md'
    $deploy = Read-RepoText -Root $Root -Relative $deployRel
    if ($null -ne $deploy) {
        $deploySection = Get-StartSection -Text $deploy -StartPrefix '## Server side' -StopPrefix '## '
        if ($null -eq $deploySection) {
            Add-Finding -File $deployRel -Line 1 -Message '`## Server side` section not found'
        } else {
            $deployTokens = Get-Tokens $deploySection
            foreach ($name in @(
                    'Router', 'RouterBuilder', 'Capabilities', 'Shared',
                    'RouterSessionFactory', 'EnvironmentBackend', 'ConnectionBackend',
                    'StatementBackend', 'SessionHandler', 'SessionFactory')) {
                if (-not (Test-ContainsToken -Tokens $deployTokens -Name $name)) {
                    Add-Finding -File $deployRel -Line 1 -Message ("Server side section missing token {0}" -f $name)
                }
            }
        }
    }

    # ADR 0023 status.
    $adr23Rel = 'docs/adr/0023-server-sdk-router.md'
    $adr23 = Read-RepoText -Root $Root -Relative $adr23Rel
    if ($null -ne $adr23) {
        $proposed = $false
        foreach ($line in @(Get-TextLines $adr23 | Select-Object -First 12)) {
            if ($line.Contains('- **Status:** Proposed')) { $proposed = $true }
        }
        if (-not $proposed) {
            Add-Finding -File $adr23Rel -Line 1 -Message 'Status must stay `Proposed`'
        }
    }

    # Resolved tracking items.
    Test-DeferredEntry -Root $Root -Id 'ARC041-server-sdk-router-adr' -BodyMustContain 'Resolved:'
    Test-DeferredEntry -Root $Root -Id 'WFL098-gitattributes-normalize' -BodyMustContain 'docs/archive/agent-changes/gitattributes-agent-dir-normalize.md'

    # AGENTS.md and CONTRIBUTING.md.
    $agentsRel = 'AGENTS.md'
    $agents = Read-RepoText -Root $Root -Relative $agentsRel
    if ($null -ne $agents) {
        if (-not $agents.Contains('CLAUDE.md')) {
            Add-Finding -File $agentsRel -Line 1 -Message 'AGENTS.md must point to CLAUDE.md'
        }
        $agentLines = @(Get-TextLines $agents).Count
        if ($agentLines -gt 20) {
            Add-Finding -File $agentsRel -Line 1 -Message ("AGENTS.md must be a short pointer (found {0} lines, expected at most 20)" -f $agentLines)
        }
    }
    $contribRel = 'CONTRIBUTING.md'
    $contrib = Read-RepoText -Root $Root -Relative $contribRel
    if ($null -ne $contrib) {
        $lower = $contrib.ToLowerInvariant()
        if (-not $lower.Contains('pwsh')) {
            Add-Finding -File $contribRel -Line 1 -Message 'CONTRIBUTING.md must mention PowerShell 7 (`pwsh`)'
        }
        if (-not $lower.Contains('gate.ps1')) {
            Add-Finding -File $contribRel -Line 1 -Message 'CONTRIBUTING.md must mention `gate.ps1`'
        }
        if (-not $lower.Contains('worktree') -or -not $lower.Contains('.worktrees')) {
            Add-Finding -File $contribRel -Line 1 -Message 'CONTRIBUTING.md must describe the worktree rule (`.worktrees/lane<N>`)'
        }
        if ($lower.Contains('cargo test --workspace')) {
            Add-Finding -File $contribRel -Line 1 -Message 'CONTRIBUTING.md must not use the bash-style `cargo test --workspace` flow'
        }
    }

    # ADR 0003 §4 sub-domain FFI modules.
    $adr03Rel = 'docs/adr/0003-odbc-object-model.md'
    $adr03 = Read-RepoText -Root $Root -Relative $adr03Rel
    if ($null -ne $adr03) {
        $section = $null
        $sectionLines = New-Object System.Collections.Generic.List[string]
        $inside = $false
        foreach ($line in (Get-TextLines $adr03)) {
            if (-not $inside) {
                if ($line.StartsWith('### 4.', [System.StringComparison]::Ordinal) -or
                    $line.StartsWith('### 4 ', [System.StringComparison]::Ordinal)) {
                    $inside = $true
                    $sectionLines.Add($line)
                }
                continue
            }
            if ($line.StartsWith('### ', [System.StringComparison]::Ordinal) -or
                $line.StartsWith('## ', [System.StringComparison]::Ordinal)) { break }
            $sectionLines.Add($line)
        }
        if ($inside) { $section = ($sectionLines -join "`n") }
        if ($null -eq $section) {
            Add-Finding -File $adr03Rel -Line 1 -Message 'section 4 heading not found'
        } else {
            $normalized = Get-NormalizedWords $section
            if (-not ($normalized.Contains('sub domain') -or $normalized.Contains('subdomain'))) {
                Add-Finding -File $adr03Rel -Line 1 -Message 'section 4 must state that sub-domain FFI modules are allowed (missing "sub-domain")'
            }
            if (-not $normalized.Contains('module')) {
                Add-Finding -File $adr03Rel -Line 1 -Message 'section 4 must mention modules'
            }
            $allows = $normalized.Contains('allowed') -or $normalized.Contains('permitted') -or
                $normalized.Contains('may be') -or $normalized.Contains('can be')
            if (-not $allows) {
                Add-Finding -File $adr03Rel -Line 1 -Message 'section 4 must state that sub-domain FFI modules are allowed'
            }
            $negated = (Test-NegatedPhrase -Normalized $normalized -Phrase 'module per function') -or
                (Test-NegatedPhrase -Normalized $normalized -Phrase 'per function module')
            if (-not $negated) {
                Add-Finding -File $adr03Rel -Line 1 -Message 'section 4 must keep the no-module-per-function rule'
            }
        }
    }

    # gitattributes operator draft.
    $draftRel = 'docs/archive/agent-changes/gitattributes-agent-dir-normalize.md'
    $draft = Read-RepoText -Root $Root -Relative $draftRel
    if ($null -ne $draft) {
        foreach ($needle in @('git add --renormalize .claude', 'git checkout -- .claude', '.claude/', '18')) {
            if (-not $draft.Contains($needle)) {
                Add-Finding -File $draftRel -Line 1 -Message ('operator draft missing `{0}`' -f $needle)
            }
        }
    }

    # Platform split docs.
    foreach ($docRel in @('CLAUDE.md', 'docs/adr/0005-dsn-setup-dialog.md')) {
        $docText = Read-RepoText -Root $Root -Relative $docRel
        if ($null -ne $docText -and -not $docText.Contains('sdk/src/platform.rs')) {
            Add-Finding -File $docRel -Line 1 -Message 'must contain `sdk/src/platform.rs`'
        }
    }

    # ADR 0007 §4a operation enum.
    $adr07Rel = 'docs/adr/0007-grpc-transport.md'
    $adr07 = Read-RepoText -Root $Root -Relative $adr07Rel
    if ($null -ne $adr07) {
        $section = Get-FindSection -Text $adr07 -Heading '### 4a.'
        if ($null -eq $section) {
            Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a not found'
        } else {
            if (-not (Test-Identifier -Text $section -Name 'Operation')) {
                Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a must mention the generated `Operation` enum'
            }
            $lower = $section.ToLowerInvariant()
            if (-not $lower.Contains('generated')) {
                Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a must record that the classification is generated from the proto oneof'
            }
            if (-not $lower.Contains('exhaustive')) {
                Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a must record the exhaustive classification'
            }
            if ($section.Contains('operation name (the frozen')) {
                Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a must no longer describe the request context as carrying a string operation name'
            }
            if (-not $section.Contains('C#') -or -not $section.Contains('Java')) {
                Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a must record that the C# and Java dispatchers are exhaustive'
            }
            if (-not $section.Contains('Amendment')) {
                Add-Finding -File $adr07Rel -Line 1 -Message 'section 4a must record the amendment inline'
            }
        }
    }
    foreach ($grillRel in @('docs/adr/grill-notes/0007-grpc-transport-grill-notes.md', 'docs/adr/0007-grpc-transport-grill-notes.md')) {
        if (Test-Path -LiteralPath (Join-Path $Root $grillRel)) {
            Add-Finding -File $grillRel -Line 1 -Message 'must not be created; ADR 0007 is grandfathered'
        }
    }

    # Design-pattern findings DP008/DP009.
    $findingsRel = 'docs/audits/design-patterns/agreed-findings.md'
    $findings = Read-RepoText -Root $Root -Relative $findingsRel
    if ($null -ne $findings) {
        foreach ($id in @('DP008', 'DP009')) {
            $section = Get-HeadingSection -Text $findings -Prefix ("### " + $id)
            if ($section.Count -eq 0) {
                Add-Finding -File $findingsRel -Line 1 -Message ("no `### {0}` section found" -f $id)
            } else {
                $statuses = New-Object System.Collections.Generic.List[string]
                foreach ($line in $section) {
                    $trimmed = $line.TrimStart()
                    if ($trimmed.StartsWith('- **Status.**', [System.StringComparison]::Ordinal)) {
                        $statuses.Add($trimmed.Substring('- **Status.**'.Length).Trim())
                    }
                }
                if ($statuses.Count -eq 0) {
                    Add-Finding -File $findingsRel -Line 1 -Message ("the `### {0}` section has no `- **Status.**` line" -f $id)
                }
                foreach ($status in $statuses) {
                    $lower = $status.ToLowerInvariant()
                    if ($lower.StartsWith('open', [System.StringComparison]::Ordinal)) {
                        Add-Finding -File $findingsRel -Line 1 -Message ('{0} status still starts with `open`: {1}' -f $id, $status)
                    }
                    if (-not $lower.Contains('fixed')) {
                        Add-Finding -File $findingsRel -Line 1 -Message ("{0} status must mention fixed/partly fixed: {1}" -f $id, $status)
                    }
                }
            }
            $rows = Get-GrokOnlyRows -Text $findings
            $matched = @($rows | Where-Object { $_ -contains $id })
            if ($matched.Count -eq 0) {
                Add-Finding -File $findingsRel -Line 1 -Message ("no Grok-only findings table row for {0} found" -f $id)
            }
            foreach ($row in $matched) {
                $last = if ($row.Count -gt 0) { [string]$row[$row.Count - 1] } else { '' }
                $lower = $last.ToLowerInvariant()
                if ($lower -eq 'open' -or $lower.StartsWith('open', [System.StringComparison]::Ordinal)) {
                    Add-Finding -File $findingsRel -Line 1 -Message ('Grok-only findings {0} row still says `open`' -f $id)
                }
            }
        }
    }

    # ADR 0016 names --dll and --local separately.
    $adr16Rel = 'docs/adr/0016-performance-benchmarking.md'
    $adr16 = Read-RepoText -Root $Root -Relative $adr16Rel
    if ($null -ne $adr16) {
        $collapsed = (@($adr16 -split '\s+' | Where-Object { $_ }) -join ' ')
        $plain = $collapsed.Replace('`', '')
        if (-not $plain.Contains('The gate runs --local and --target mock --dll <path> separately.')) {
            Add-Finding -File $adr16Rel -Line 1 -Message '§5 names --local and --target mock --dll separately'
        }
        if ($adr16.Contains('--dll --local')) {
            Add-Finding -File $adr16Rel -Line 1 -Message 'ADR 0016 has no --dll --local'
        }
        if ($adr16.Contains('--local --dll')) {
            Add-Finding -File $adr16Rel -Line 1 -Message 'ADR 0016 has no --local --dll'
        }
    }

    # Structural guard: Rust sources must not read docs directly.
    $patterns = @(
        'join("docs/', 'join("../docs/', 'join("docs")',
        'join("AGENTS.md"', 'join("CONTRIBUTING.md"', 'join("CLAUDE.md"'
    )
    foreach ($dir in @('sdk', 'crates', 'test-harness', 'tools', 'samples')) {
        $base = Join-Path $Root $dir
        if (-not (Test-Path -LiteralPath $base -PathType Container)) { continue }
        foreach ($file in @(Get-ChildItem -LiteralPath $base -Recurse -File -Filter '*.rs' -ErrorAction SilentlyContinue)) {
            $relative = [System.IO.Path]::GetRelativePath($Root, $file.FullName) -replace '\\', '/'
            $lines = @([System.IO.File]::ReadAllLines($file.FullName))
            for ($lineIndex = 0; $lineIndex -lt $lines.Count; $lineIndex++) {
                $lineText = $lines[$lineIndex]
                foreach ($pattern in $patterns) {
                    if ($lineText.Contains($pattern)) {
                        Add-Finding -File $relative -Line ($lineIndex + 1) -Message ("Rust source reads docs directly: {0}" -f $pattern)
                    }
                }
            }
        }
    }
}

function Invoke-SelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-doc-consistency-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $script:SelfTestFailed = 0

    function New-CleanFiles {
        $files = @{
            'docs/developer/sidecar-guide.md' = @(
                '# Sidecar guide',
                '',
                'Dialect-neutral normalizer: dialect-neutral `tsql` | `postgres` | `ansi`.',
                'Code: | `tsql` |, | `postgres` |, | `ansi` |.',
                'Escapes `{d `, `{t `, `{ts `, `{interval `, `{oj `, `{fn `, `{call `, `{escape `, `{guid `.',
                'UCASE CONVERT SQL_INTEGER `TOP` `COUNT_BIG` `[identifier]` SQLNumParams.',
                'Example select [?] from t; MAX_ESCAPE_DEPTH; supports_raw_sql; raw.',
                '',
                '## 12. Server SDK router',
                '',
                'Router RouterBuilder Capabilities Shared RouterSessionFactory RouterError',
                'EnvironmentBackend ConnectionBackend StatementBackend CatalogBackend',
                'AttributeBackend InfoBackend SetPosBackend AuthRefreshBackend EnumerationBackend',
                'AuthConfigBackend TypeInfoBackend EndTranBackend SessionHandler SessionFactory',
                '',
                '## 13. Next'
            ) -join "`n"
            'docs/developer/grpc-deployment.md' = @(
                '# Deployment',
                '',
                '## Server side',
                '',
                'Router RouterBuilder Capabilities Shared RouterSessionFactory',
                'EnvironmentBackend ConnectionBackend StatementBackend SessionHandler SessionFactory',
                '',
                '## Next'
            ) -join "`n"
            'docs/adr/0023-server-sdk-router.md' = @(
                '# ADR 0023',
                '',
                '- **Status:** Proposed',
                '- **Date:** 2026-12-18'
            ) -join "`n"
            'docs/adr/0003-odbc-object-model.md' = @(
                '# ADR 0003',
                '',
                '## Decisions',
                '',
                '### 4. Modules',
                '',
                'Sub-domain FFI modules are allowed; no module per function.'
            ) -join "`n"
            'docs/adr/0005-dsn-setup-dialog.md' = "# ADR 0005`n`nUses `sdk/src/platform.rs`."
            'docs/adr/0007-grpc-transport.md' = @(
                '# ADR 0007',
                '',
                '### 4a. Operation enum (Amendment)',
                '',
                'The generated Operation enum is exhaustive; the C# and Java dispatchers cover it.'
            ) -join "`n"
            'docs/adr/0016-performance-benchmarking.md' = @(
                '# ADR 0016',
                '',
                'The gate runs `--local` and `--target mock --dll <path>` separately.'
            ) -join "`n"
            'docs/tracking/items/2026-12/ARC041-server-sdk-router-adr.md' = @(
                '---',
                'id: ARC041-server-sdk-router-adr',
                'kind: def',
                'state: resolved',
                'status_text: resolved (2026-12-18)',
                'title: Server SDK router',
                'date: 2026-12-18',
                'track: architecture',
                '---',
                '',
                '- Resolved: router landed.'
            ) -join "`n"
            'docs/tracking/items/2026-12/WFL098-gitattributes-normalize.md' = @(
                '---',
                'id: WFL098-gitattributes-normalize',
                'kind: def',
                'state: resolved',
                'status_text: resolved (2026-12-18)',
                'title: Gitattributes normalize',
                'date: 2026-12-18',
                'track: workflow',
                '---',
                '',
                '- Resolved: see `docs/archive/agent-changes/gitattributes-agent-dir-normalize.md`.'
            ) -join "`n"
            'docs/archive/agent-changes/gitattributes-agent-dir-normalize.md' = @(
                '# Gitattributes normalize draft',
                '',
                'Run `git add --renormalize .claude` then `git checkout -- .claude` for the 18 files under `.claude/`.'
            ) -join "`n"
            'docs/audits/design-patterns/agreed-findings.md' = @(
                '# Agreed findings',
                '',
                '### DP008 - Statement fetch domain',
                '',
                '- **Status.** fixed (2026-12-20).',
                '',
                '### DP009 - Connect ODBC error',
                '',
                '- **Status.** fixed (2026-12-20).',
                '',
                '### Grok-only findings',
                '',
                '| Finding | Detail | Status |',
                '| --- | --- | --- |',
                '| DP008 | fetch | fixed |',
                '| DP009 | connect | fixed |'
            ) -join "`n"
            'AGENTS.md' = "# Agents`n`nSee CLAUDE.md."
            'CONTRIBUTING.md' = "Use pwsh 7, run gate.ps1, work in a worktree under .worktrees/."
            'CLAUDE.md' = "Platform code lives in `sdk/src/platform.rs`."
        }
        return $files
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
        # Hidden or redirected launches get an OEM console code page; force
        # UTF-8 so the child's non-ASCII diagnostics round-trip intact.
        $savedEncoding = [Console]::OutputEncoding
        try {
            [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
            $output = & $pwshPath @invokeArgs 2>&1 | Out-String
        } finally {
            [Console]::OutputEncoding = $savedEncoding
        }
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
        $dir = New-CaseRepo (New-CleanFiles)
        $result = Invoke-Check $dir
        Assert-Case 'clean-repo' ($result.Code -eq 0 -and $result.Output -match 'passed') $result.Output

        $files = New-CleanFiles
        $files['docs/developer/sidecar-guide.md'] = $files['docs/developer/sidecar-guide.md'].Replace('select [?] from t', '')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'sidecar-guide-needle' ($result.Code -eq 1 -and $result.Output -match 'sidecar-guide\.md:1: missing needle') $result.Output

        $files = New-CleanFiles
        $files['docs/developer/sidecar-guide.md'] = $files['docs/developer/sidecar-guide.md'].Replace('RouterSessionFactory', '')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'sidecar-guide-section12' ($result.Code -eq 1 -and $result.Output -match 'section 12 missing token RouterSessionFactory') $result.Output

        $files = New-CleanFiles
        $files['docs/developer/grpc-deployment.md'] = $files['docs/developer/grpc-deployment.md'].Replace('SessionFactory', '')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'grpc-deployment-section' ($result.Code -eq 1 -and $result.Output -match 'Server side section missing token SessionFactory') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0023-server-sdk-router.md'] = "# ADR 0023`n`n- **Status:** Accepted"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr23-status' ($result.Code -eq 1 -and $result.Output -match '0023-server-sdk-router\.md:1: Status must stay') $result.Output

        $files = New-CleanFiles
        $files['docs/tracking/items/2026-12/ARC041-server-sdk-router-adr.md'] = @(
            '---',
            'id: ARC041-server-sdk-router-adr',
            'kind: def',
            'state: open',
            'status_text: open (2026-12-18)',
            'title: Server SDK router',
            'date: 2026-12-18',
            'track: architecture',
            '---',
            '',
            '- Resolved: x'
        ) -join "`n"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'deferred-item-state' ($result.Code -eq 1 -and
            $result.Output -match 'entry ARC041-server-sdk-router-adr state must be resolved' -and
            $result.Output -match 'entry ARC041-server-sdk-router-adr status_text must start with resolved') $result.Output

        $files = New-CleanFiles
        $files['docs/tracking/items/2026-12/ARC041-server-sdk-router-adr.md'] = @(
            '---',
            'id: ARC041-server-sdk-router-adr',
            'kind: def',
            'state: resolved',
            'status_text: resolved (2026-12-18)',
            'title: Server SDK router',
            'date: 2026-12-18',
            'track: architecture',
            '---',
            '',
            'No bullet.'
        ) -join "`n"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'deferred-item-resolved' ($result.Code -eq 1 -and $result.Output -match 'must contain `Resolved:`') $result.Output

        $files = New-CleanFiles
        $files['docs/tracking/items/2026-12/ARC041-server-sdk-router-adr.md'] = "No frontmatter."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'deferred-item-no-frontmatter' ($result.Code -eq 1 -and $result.Output -match 'entry ARC041-server-sdk-router-adr has no frontmatter') $result.Output

        $files = New-CleanFiles
        $files['docs/tracking/items/2026-12/ARC041-server-sdk-router-adr.md'] = @(
            '---',
            'id: ARC041-server-sdk-router-adr',
            'state: resolved'
        ) -join "`n"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'deferred-item-no-closing-delimiter' ($result.Code -eq 1 -and $result.Output -match 'entry ARC041-server-sdk-router-adr has no closing frontmatter delimiter') $result.Output

        $files = New-CleanFiles
        $files['AGENTS.md'] = "No pointer."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'agents-pointer' ($result.Code -eq 1 -and $result.Output -match 'AGENTS\.md:1: AGENTS\.md must point to CLAUDE\.md') $result.Output

        $files = New-CleanFiles
        $files['AGENTS.md'] = ((1..21 | ForEach-Object { "line $_ CLAUDE.md" }) -join "`n")
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'agents-length' ($result.Code -eq 1 -and $result.Output -match 'expected at most 20') $result.Output

        $files = New-CleanFiles
        $files['CONTRIBUTING.md'] = "Use pwsh 7 in a worktree with gate.ps1; run cargo test --workspace."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'contributing-cargo' ($result.Code -eq 1 -and $result.Output -match 'must not use the bash-style') $result.Output

        $files = New-CleanFiles
        $files['CONTRIBUTING.md'] = "Use PowerShell 7 and open a pull request."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'contributing-missing' ($result.Code -eq 1 -and
            $result.Output -match 'CONTRIBUTING\.md:1: CONTRIBUTING\.md must mention PowerShell 7' -and
            $result.Output -match 'CONTRIBUTING\.md:1: CONTRIBUTING\.md must mention `gate\.ps1`' -and
            $result.Output -match 'CONTRIBUTING\.md:1: CONTRIBUTING\.md must describe the worktree rule') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0003-odbc-object-model.md'] = "# ADR 0003`n`n### 4. Modules`n`nSub-domain FFI module per function is allowed."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0003-negation' ($result.Code -eq 1 -and $result.Output -match 'no-module-per-function') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0003-odbc-object-model.md'] = "# ADR 0003`n`n### 4. Layout`n`nFFI code is organized by domain."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0003-missing' ($result.Code -eq 1 -and
            $result.Output -match '0003-odbc-object-model\.md:1: section 4 must state that sub-domain FFI modules are allowed \(missing "sub-domain"\)' -and
            $result.Output -match '0003-odbc-object-model\.md:1: section 4 must mention modules' -and
            $result.Output -match '0003-odbc-object-model\.md:1: section 4 must state that sub-domain FFI modules are allowed\r?\n') $result.Output

        $files = New-CleanFiles
        $files['docs/archive/agent-changes/gitattributes-agent-dir-normalize.md'] = "# Draft`n`n.gitattributes only."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'gitattributes-draft' ($result.Code -eq 1 -and $result.Output -match 'operator draft missing') $result.Output

        $files = New-CleanFiles
        $files['CLAUDE.md'] = "Platform split moved."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'platform-doc' ($result.Code -eq 1 -and $result.Output -match 'CLAUDE\.md:1: must contain `sdk/src/platform\.rs`') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0007-grpc-transport.md'] = "# ADR 0007`n`n### 4a. Old`n`nA string operation name (the frozen context)."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0007-section' ($result.Code -eq 1 -and $result.Output -match '0007-grpc-transport\.md:1:') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0007-grpc-transport.md'] = "# ADR 0007`n`n### 4a. Old`n`nThe dispatchers cover every variant."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0007-missing' ($result.Code -eq 1 -and
            $result.Output -match 'must mention the generated `Operation` enum' -and
            $result.Output -match 'must record that the classification is generated' -and
            $result.Output -match 'must record the exhaustive classification' -and
            $result.Output -match 'must record that the C# and Java dispatchers are exhaustive' -and
            $result.Output -match 'must record the amendment inline') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0007-grpc-transport.md'] = "# ADR 0007`n`nNo 4a heading here."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0007-no-section' ($result.Code -eq 1 -and $result.Output -match '0007-grpc-transport\.md:1: section 4a not found') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/grill-notes/0007-grpc-transport-grill-notes.md'] = "# Notes"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0007-grill-absent' ($result.Code -eq 1 -and $result.Output -match 'must not be created') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0007-grpc-transport-grill-notes.md'] = "# Notes"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0007-grill-absent-old-path' ($result.Code -eq 1 -and $result.Output -match '0007-grpc-transport-grill-notes\.md:1: must not be created') $result.Output

        $files = New-CleanFiles
        $files['docs/audits/design-patterns/agreed-findings.md'] = $files['docs/audits/design-patterns/agreed-findings.md'].Replace('fixed (2026-12-20).', 'open (2026-12-20).')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'dp-status' ($result.Code -eq 1 -and $result.Output -match 'status still starts with `open`') $result.Output

        $files = New-CleanFiles
        $files['docs/audits/design-patterns/agreed-findings.md'] = $files['docs/audits/design-patterns/agreed-findings.md'].Replace('| DP009 | connect | fixed |', '| DP009 | connect | open |')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'dp-grok-row' ($result.Code -eq 1 -and $result.Output -match 'Grok-only findings DP009 row still says `open`') $result.Output

        $files = New-CleanFiles
        $files['docs/audits/design-patterns/agreed-findings.md'] = @(
            '# Agreed findings',
            '',
            '### DP008 - Statement fetch domain',
            '',
            'No status yet.',
            '',
            '### DP009 - Connect ODBC error',
            '',
            'No status yet.',
            '',
            '### Grok-only findings',
            '',
            '| Finding | Detail | Status |',
            '| --- | --- | --- |',
            '| TST016-launch-echoed-material-timeout | other | fixed |'
        ) -join "`n"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'dp-missing' ($result.Code -eq 1 -and
            $result.Output -match 'the ### DP008 section has no - \*\*Status\.\*\* line' -and
            $result.Output -match 'the ### DP009 section has no - \*\*Status\.\*\* line' -and
            $result.Output -match 'no Grok-only findings table row for DP008 found' -and
            $result.Output -match 'no Grok-only findings table row for DP009 found') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0016-performance-benchmarking.md'] = "# ADR 0016`n`nThe gate runs --dll --local together."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0016' ($result.Code -eq 1 -and $result.Output -match 'ADR 0016 has no --dll --local') $result.Output

        $files = New-CleanFiles
        $files['docs/adr/0016-performance-benchmarking.md'] = "# ADR 0016`n`nThe gate runs --local only."
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'adr0016-missing' ($result.Code -eq 1 -and $result.Output -match '0016-performance-benchmarking\.md:1: §5 names --local and --target mock --dll separately') $result.Output

        $files = New-CleanFiles
        $files['docs/developer/sidecar-guide.md'] = $files['docs/developer/sidecar-guide.md'].Replace('## 12. Server SDK router', '## Appendix')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'sidecar-guide-no-section12' ($result.Code -eq 1 -and $result.Output -match 'sidecar-guide\.md:1: section 12 not found') $result.Output

        $files = New-CleanFiles
        $files['docs/developer/grpc-deployment.md'] = $files['docs/developer/grpc-deployment.md'].Replace('## Server side', '## Client side')
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'grpc-deployment-no-section' ($result.Code -eq 1 -and $result.Output -match 'grpc-deployment\.md:1: `## Server side` section not found') $result.Output

        $files = New-CleanFiles
        $files['docs/tracking/items/2026-12/WFL098-gitattributes-normalize.md'] = @(
            '---',
            'id: WFL098-gitattributes-normalize',
            'kind: def',
            'state: resolved',
            'status_text: resolved (2026-12-18)',
            'title: Gitattributes normalize',
            'date: 2026-12-18',
            'track: workflow',
            '---',
            '',
            '- Resolved: normalization done.'
        ) -join "`n"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'deferred-item-gitattributes-doc' ($result.Code -eq 1 -and $result.Output -match 'entry WFL098-gitattributes-normalize must contain `docs/archive/agent-changes/gitattributes-agent-dir-normalize\.md`') $result.Output

        $files = New-CleanFiles
        $files['sdk/src/lib.rs'] = "fn docs() { let _ = path.join(`"docs/developer/sidecar-guide.md`"); }"
        $result = Invoke-Check (New-CaseRepo $files)
        Assert-Case 'rust-doc-read-guard' ($result.Code -eq 1 -and $result.Output -match 'sdk/src/lib\.rs:1: Rust source reads docs directly') $result.Output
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
Test-DocConsistency -Root $RepoRoot
$unique = @($script:Findings | Sort-Object File, Line, Message -Unique)
if ($unique.Count -gt 0) {
    foreach ($finding in $unique) {
        Write-Output ("{0}:{1}: {2}" -f $finding.File, $finding.Line, $finding.Message)
    }
    exit 1
}
Write-Output 'doc consistency check passed'
exit 0
