# Offline guard: an ADR that requires a grill must carry its grill notes.
#
# Every ADR added since the baseline ref must declare a `Grill:` line in its
# header: either `Grill: required — [notes](grill-notes/NNNN-...-grill-notes.md)`
# or `Grill: not required — <reason>`. An ADR that requires a grill must have a
# matching `docs/adr/grill-notes/NNNN-...-grill-notes.md` (or a group file
# `NNNN-MMMM-grill-notes.md` covering its number) whose `## Method` section
# names at least two reviewer lenses (reference, code-impact, adversarial) and
# whose challenge table gives every challenge a resolution of `resolved`,
# `partial`, or `open`; an `open` challenge must state the owner question.
#
# ADRs that predate the rule (present at the baseline ref without a Grill
# line) are grandfathered. A new or modified grill-notes file is validated
# even when its ADR is grandfathered. A notes file moved from `docs/adr/` to
# `docs/adr/grill-notes/` stays grandfathered only when it existed at the old
# baseline path, its content equals the old baseline after normalizing `../`
# link prefixes, and every ADR in its range is present at the baseline.
#
# It reads only the repository and git; no network and no build. Use
# `-BaselineRef` for the branch point (the gate passes the merge base, CI
# passes origin/main). `-SelfTest` runs hermetic cases in a temp directory.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$BaselineRef = '',
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

function Get-GrillHeader {
    param([string]$Text)

    if (-not $Text) { return [pscustomobject]@{ Present = $false; Value = ''; Line = 0 } }
    $lines = @($Text -split "`r?`n")
    $limit = [Math]::Min($lines.Count, 80)
    for ($i = 0; $i -lt $limit; $i++) {
        if ($lines[$i] -match '^##\s') { break }
        if ($lines[$i] -match '^\s*[-*]?\s*\*\*Grill:\*\*\s*(.+?)\s*$') {
            return [pscustomobject]@{ Present = $true; Value = $Matches[1]; Line = $i + 1 }
        }
    }
    return [pscustomobject]@{ Present = $false; Value = ''; Line = 0 }
}

function Get-GrillNotesRange {
    param([string]$Name)

    if ($Name -notmatch '^(\d{4})(?:-(\d{4}))?(?:-.*)?-grill-notes\.md$') { return $null }
    $start = [int]$Matches[1]
    $end = if ($Matches[2]) { [int]$Matches[2] } else { $start }
    if ($end -lt $start) { return $null }
    return [pscustomobject]@{ Start = $start; End = $end }
}

function Test-AdrHeader {
    param(
        [string]$AdrText,
        [string]$NotesName,
        [string[]]$NotesNames = @()
    )

    $findings = New-Object System.Collections.Generic.List[string]
    $header = Get-GrillHeader $AdrText
    if (-not $header.Present) {
        $findings.Add('missing Grill line in the header (add "Grill: required — [notes](grill-notes/NNNN-...-grill-notes.md)" or "Grill: not required — <reason>")')
        return ,$findings
    }
    $value = $header.Value
    if ($value -match '^(?i)not required\b(.*)$') {
        $reason = $Matches[1].Trim(" `t-–—:")
        if (-not $reason) {
            $findings.Add(("line {0}: Grill: not required needs a reason after it" -f $header.Line))
        }
        return ,$findings
    }
    if ($value -notmatch '^(?i)required\b') {
        $findings.Add(("line {0}: Grill must start with required or not required" -f $header.Line))
        return ,$findings
    }
    if ($value -match '\]\(([^)]+)\)') {
        $target = $Matches[1].Trim()
        if ($target -notmatch '^grill-notes/[0-9]{4}.*-grill-notes\.md$') {
            $findings.Add(("line {0}: Grill link must name a grill-notes file" -f $header.Line))
        } else {
            $targetName = $target.Substring('grill-notes/'.Length)
            if ($NotesNames -notcontains $targetName) {
                $findings.Add(("line {0}: Grill link {1} does not exist in docs/adr/grill-notes/" -f $header.Line, $target))
            } elseif ($NotesName -and ($targetName -ne $NotesName)) {
                $findings.Add(("line {0}: Grill link {1} does not match the notes file {2}" -f $header.Line, $target, $NotesName))
            }
        }
    }
    if (-not $NotesName) {
        $findings.Add(("line {0}: Grill: required but no docs/adr/grill-notes/NNNN-...-grill-notes.md covers this ADR" -f $header.Line))
    }
    return ,$findings
}

function Test-GrillNotes {
    param([string]$Text)

    $findings = New-Object System.Collections.Generic.List[string]
    if (-not $Text) {
        $findings.Add('grill notes are empty')
        return ,$findings
    }
    $lines = @($Text -split "`r?`n")

    $methodStart = -1
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^##\s+Method\b') { $methodStart = $i; break }
    }
    if ($methodStart -lt 0) {
        $findings.Add('missing "## Method" section')
    } else {
        $method = New-Object System.Collections.Generic.List[string]
        for ($i = $methodStart + 1; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -match '^##\s') { break }
            $method.Add($lines[$i])
        }
        $methodText = ($method -join "`n")
        $lenses = 0
        foreach ($lens in @('reference', 'code-impact', 'adversarial')) {
            if ($methodText -match ('(?i)\b' + [regex]::Escape($lens) + '\b')) { $lenses++ }
        }
        if ($lenses -lt 2) {
            $findings.Add('the Method section must name at least two reviewer lenses (reference, code-impact, adversarial)')
        }
    }

    $ids = New-Object System.Collections.Generic.HashSet[string]
    $rows = 0
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        if ($line -notmatch '^\|\s*(G\d+)\s*\|') { continue }
        $id = $Matches[1]
        $rows++
        if (-not $ids.Add($id)) {
            $findings.Add(("line {0}: duplicate challenge id {1}" -f ($i + 1), $id))
        }
        $cells = @($line.Trim().Trim('|') -split '\|' | ForEach-Object { $_.Trim() })
        if ($cells.Count -lt 5) {
            $findings.Add(("line {0}: {1} needs five cells: ID | Lens | Challenge | Resolution | Amendment" -f ($i + 1), $id))
            continue
        }
        $resolution = $cells[3]
        if ($resolution -match '^(?i)(resolved|partial|open)\b') {
            $kind = $Matches[1].ToLowerInvariant()
            if ($kind -eq 'open' -and $line -notmatch '\?') {
                $findings.Add(("line {0}: {1} is open and must state the owner question (a sentence ending in ?)" -f ($i + 1), $id))
            }
        } else {
            $findings.Add(("line {0}: {1} resolution must start with resolved, partial, or open" -f ($i + 1), $id))
        }
    }
    if ($rows -eq 0) {
        $findings.Add('no challenge rows (expected a table with rows like "| G1 | ... |")')
    }
    return ,$findings
}

function Get-BaselineText {
    param([string]$Root, [string]$Ref, [string]$RelativePath)

    if (-not $Ref) { return $null }
    # Decode git's stdout as UTF-8 explicitly. A hidden or redirected child
    # process has an OEM console code page, and PowerShell would otherwise
    # decode the UTF-8 blob with it, so a notes file with non-ASCII text would
    # never compare equal to its baseline and would be validated as modified.
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = 'git'
    foreach ($argument in @('-C', $Root, 'show', ("{0}:{1}" -f $Ref, $RelativePath))) {
        $psi.ArgumentList.Add($argument)
    }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false)
    $psi.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($psi)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    $process.WaitForExit()
    [void]$stderr.GetAwaiter().GetResult()
    if ($process.ExitCode -ne 0) { return $null }
    return $stdout.GetAwaiter().GetResult()
}

function Get-BaselineAdrNumbers {
    param([string]$Root, [string]$Ref)

    if (-not $Ref) { return @() }
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = 'git'
    foreach ($argument in @('-C', $Root, 'ls-tree', '--name-only', $Ref, 'docs/adr/')) {
        $psi.ArgumentList.Add($argument)
    }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false)
    $psi.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($psi)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    $process.WaitForExit()
    [void]$stderr.GetAwaiter().GetResult()
    if ($process.ExitCode -ne 0) { return @() }
    $numbers = New-Object System.Collections.Generic.HashSet[int]
    foreach ($line in @($stdout.GetAwaiter().GetResult() -split "`r?`n")) {
        $name = [System.IO.Path]::GetFileName($line.Trim())
        if ($name -match '^(\d{4})-.*\.md$' -and $name -notlike '*-grill-notes.md') {
            [void]$numbers.Add([int]$Matches[1])
        }
    }
    return @($numbers)
}

function Test-LegacyNotesGrandfathered {
    param([string]$Root, [string]$Ref, [object]$Range)

    if ($null -eq $Range) { return $false }
    $baselineNumbers = @(Get-BaselineAdrNumbers -Root $Root -Ref $Ref)
    for ($number = $Range.Start; $number -le $Range.End; $number++) {
        if ($baselineNumbers -notcontains $number) { return $false }
    }
    return $true
}

function Invoke-AdrGrillCheck {
    param([string]$Root, [string]$Baseline)

    $adrDir = Join-Path $Root 'docs/adr'
    $notesDir = Join-Path $adrDir 'grill-notes'
    $findings = New-Object System.Collections.Generic.List[object]
    $checked = 0
    $notesValidated = 0
    if (-not (Test-Path -LiteralPath $adrDir -PathType Container)) {
        return [pscustomobject]@{ Findings = $findings; Checked = 0; NotesValidated = 0 }
    }
    $files = @(Get-ChildItem -LiteralPath $adrDir -File -Filter '*.md' | Sort-Object Name)
    $notesFiles = @(Get-ChildItem -LiteralPath $notesDir -File -Filter '*.md' -ErrorAction SilentlyContinue | Sort-Object Name)
    $notesRanges = @{}
    foreach ($file in $notesFiles) {
        $range = Get-GrillNotesRange $file.Name
        if ($null -ne $range) { $notesRanges[$file.Name] = $range }
    }
    $notesNames = @($notesRanges.Keys | Sort-Object)
    $validatedNotes = New-Object System.Collections.Generic.HashSet[string]

    # With a baseline, a new or modified grill-notes file is validated even
    # when its ADR is grandfathered.
    if ($Baseline) {
        foreach ($name in $notesNames) {
            $notesRelative = "docs/adr/grill-notes/$name"
            $notesText = Get-Content -Raw -LiteralPath (Join-Path $notesDir $name)
            $notesBaseline = Get-BaselineText -Root $Root -Ref $Baseline -RelativePath $notesRelative
            $oldBaseline = $null
            if ($null -eq $notesBaseline) {
                $oldBaseline = Get-BaselineText -Root $Root -Ref $Baseline -RelativePath "docs/adr/$name"
                $notesBaseline = $oldBaseline
            }
            # Compare with normalized line endings: git show returns the stored
            # LF bytes while a Windows checkout may hold CRLF.
            if ($null -ne $notesBaseline -and
                (($notesBaseline -replace "`r`n", "`n").Trim() -eq ($notesText -replace "`r`n", "`n").Trim())) {
                [void]$validatedNotes.Add($name)
                continue
            }
            # A notes file moved from docs/adr/ to docs/adr/grill-notes/ stays
            # grandfathered only when it existed at the old baseline path, its
            # content equals the old baseline after normalizing `../` link
            # prefixes, and every ADR in its range is present at the baseline.
            if ($null -ne $oldBaseline) {
                $normalizedNotes = (($notesText -replace "`r`n", "`n") -replace '\]\(\.\./', '](').Trim()
                $normalizedOld = (($oldBaseline -replace "`r`n", "`n") -replace '\]\(\.\./', '](').Trim()
                if ($normalizedNotes -eq $normalizedOld -and
                    (Test-LegacyNotesGrandfathered -Root $Root -Ref $Baseline -Range $notesRanges[$name])) {
                    [void]$validatedNotes.Add($name)
                    continue
                }
            }
            [void]$validatedNotes.Add($name)
            $notesValidated++
            foreach ($message in (Test-GrillNotes $notesText)) {
                $findings.Add([pscustomobject]@{ File = $notesRelative; Line = 1; Message = $message })
            }
        }
    }

    foreach ($file in $files) {
        if ($notesRanges.ContainsKey($file.Name)) { continue }
        if ($file.Name -notmatch '^(\d{4})-') { continue }
        $number = [int]$Matches[1]
        $relative = "docs/adr/$($file.Name)"
        $text = Get-Content -Raw -LiteralPath $file.FullName
        $header = Get-GrillHeader $text
        $baselineText = Get-BaselineText -Root $Root -Ref $Baseline -RelativePath $relative
        if (-not $header.Present) {
            # Grandfathered: an ADR present at the baseline, or any ADR when no
            # baseline is given.
            if ($null -ne $baselineText -or -not $Baseline) { continue }
        }
        $checked++

        $notesName = $null
        if ($header.Present -and $header.Value -match '^(?i)required\b') {
            if ($header.Value -match '\]\(([^)]+)\)') {
                $target = $Matches[1].Trim()
                if ($target -match '^grill-notes/(.+)$') {
                    $targetName = $Matches[1]
                    if ($notesRanges.ContainsKey($targetName)) { $notesName = $targetName }
                }
            }
            if (-not $notesName) {
                foreach ($name in $notesNames) {
                    $range = $notesRanges[$name]
                    if ($number -ge $range.Start -and $number -le $range.End) { $notesName = $name; break }
                }
            }
        }
        foreach ($message in (Test-AdrHeader -AdrText $text -NotesName $notesName -NotesNames $notesNames)) {
            $findings.Add([pscustomobject]@{ File = $relative; Line = 1; Message = $message })
        }
        if ($notesName -and -not $validatedNotes.Contains($notesName)) {
            [void]$validatedNotes.Add($notesName)
            $notesRelative = "docs/adr/grill-notes/$notesName"
            $notesText = Get-Content -Raw -LiteralPath (Join-Path $notesDir $notesName)
            $notesValidated++
            foreach ($message in (Test-GrillNotes $notesText)) {
                $findings.Add([pscustomobject]@{ File = $notesRelative; Line = 1; Message = $message })
            }
        }
    }
    return [pscustomobject]@{ Findings = $findings; Checked = $checked; NotesValidated = $notesValidated }
}

function Invoke-SelfTest {
    $script:SelfTestTotal = 0
    $script:SelfTestFailed = 0

    function Assert-Findings {
        param([string]$Name, [string[]]$Actual, [string]$Expect)

        $script:SelfTestTotal++
        $actualList = @($Actual)
        if ($Expect -eq '') {
            if ($actualList.Count -ne 0) {
                Write-Output ("self-test {0}: expected no findings, got [{1}]" -f $Name, ($actualList -join '; '))
                $script:SelfTestFailed++
            }
        } elseif (-not ($actualList | Where-Object { $_ -like ('*' + $Expect + '*') })) {
            Write-Output ("self-test {0}: expected a finding containing '{1}', got [{2}]" -f $Name, $Expect, ($actualList -join '; '))
            $script:SelfTestFailed++
        }
    }

    $validNotes = (@(
            '# ADR 0022 grill notes',
            '',
            '## Method',
            '',
            'Three independent read-only reviewers, one per lens:',
            '- reference — checked the ODBC pages.',
            '- adversarial — attacked the migration.',
            '',
            '## Challenges',
            '',
            '| ID | Lens | Challenge | Resolution | Amendment |',
            '|---|---|---|---|---|',
            '| G1 | adversarial | the default is unproven | resolved — added a dual-path test | decision 4 |',
            '| G2 | reference | the page is silent | partial — owner decides timing | decision 5 |'
        ) -join "`n")
    $requiredAdr = (@(
            '# 0022 — Example',
            '',
            '- **Status:** Proposed',
            '- **Grill:** required — [notes](grill-notes/0022-example-grill-notes.md)',
            '',
            '## Context',
            '',
            'Body.'
        ) -join "`n")
    $notesName = '0022-example-grill-notes.md'

    Assert-Findings 'header-required-valid' (Test-AdrHeader $requiredAdr $notesName @($notesName)) ''
    Assert-Findings 'header-missing' (Test-AdrHeader "# 0022 — Example`n`n## Context" '' @()) 'missing Grill line'
    Assert-Findings 'header-not-required-reason' (Test-AdrHeader "# 0022 — Example`n`n- **Grill:** not required — typo fix" '' @()) ''
    Assert-Findings 'header-not-required-no-reason' (Test-AdrHeader "# 0022 — Example`n`n- **Grill:** not required" '' @()) 'needs a reason'
    Assert-Findings 'header-required-no-notes' (Test-AdrHeader $requiredAdr '' @()) 'no docs/adr'
    Assert-Findings 'header-link-missing' (Test-AdrHeader $requiredAdr $notesName @('0022-other-grill-notes.md')) 'does not exist'
    Assert-Findings 'header-link-mismatch' (Test-AdrHeader $requiredAdr '0022-other-grill-notes.md' @($notesName, '0022-other-grill-notes.md')) 'does not match'
    Assert-Findings 'header-link-unprefixed' (Test-AdrHeader ($requiredAdr -replace 'grill-notes/', '') $notesName @($notesName)) 'must name a grill-notes file'

    Assert-Findings 'notes-valid' (Test-GrillNotes $validNotes) ''
    Assert-Findings 'notes-no-method' (Test-GrillNotes ($validNotes -replace '## Method', '## Approach')) 'missing "## Method"'
    Assert-Findings 'notes-one-lens' (Test-GrillNotes ($validNotes -replace '- adversarial — attacked the migration\.', '')) 'at least two reviewer lenses'
    Assert-Findings 'notes-no-rows' (Test-GrillNotes (($validNotes -split "`n" | Where-Object { $_ -notmatch '^\| G\d+ \|' }) -join "`n")) 'no challenge rows'
    Assert-Findings 'notes-bad-resolution' (Test-GrillNotes ($validNotes -replace 'resolved — added', 'maybe — added')) 'resolution must start with'
    Assert-Findings 'notes-open-no-question' (Test-GrillNotes ($validNotes + "`n| G3 | adversarial | x | open — owner decides | y |")) 'must state the owner question'
    Assert-Findings 'notes-open-question' (Test-GrillNotes ($validNotes + "`n| G3 | adversarial | x | open — which default? | y |")) ''
    Assert-Findings 'notes-duplicate-id' (Test-GrillNotes ($validNotes + "`n| G1 | reference | again | resolved — no | none |")) 'duplicate challenge id'

    $script:SelfTestTotal++
    $group = Get-GrillNotesRange '0015-0017-grill-notes.md'
    $single = Get-GrillNotesRange '0022-example-grill-notes.md'
    $plain = Get-GrillNotesRange '0022-example.md'
    if ($null -eq $group -or $group.Start -ne 15 -or $group.End -ne 17 -or
        $null -eq $single -or $single.Start -ne 22 -or $single.End -ne 22 -or
        $null -ne $plain) {
        Write-Output 'self-test range-parse: expected 0015-0017 -> 15..17, 0022-example-grill-notes.md -> 22..22, 0022-example.md -> null'
        $script:SelfTestFailed++
    }

    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-adr-grill-' + [guid]::NewGuid().ToString('N'))
    try {
        $adrDir = Join-Path $tempRoot 'docs/adr'
        $notesDir = Join-Path $adrDir 'grill-notes'
        New-Item -ItemType Directory -Force -Path $notesDir | Out-Null
        Set-Content -LiteralPath (Join-Path $notesDir $notesName) -Value $validNotes -NoNewline
        Set-Content -LiteralPath (Join-Path $adrDir '0022-example.md') -Value $requiredAdr -NoNewline
        Set-Content -LiteralPath (Join-Path $adrDir '0001-old.md') -Value "# 0001 — Old`n`n## Context" -NoNewline
        & git -C $tempRoot init -q 2>$null | Out-Null
        & git -C $tempRoot add -A 2>$null | Out-Null
        & git -C $tempRoot -c user.name=test -c user.email=test@example.com commit -q -m base 2>$null | Out-Null
        $clean = Invoke-AdrGrillCheck -Root $tempRoot -Baseline 'HEAD'
        $cleanMessages = @($clean.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-clean-with-baseline' $cleanMessages ''
        # A working tree checked out with CRLF must still match an LF baseline.
        Set-Content -LiteralPath (Join-Path $notesDir $notesName) -Value ($validNotes -replace "`n", "`r`n") -NoNewline
        $crlf = Invoke-AdrGrillCheck -Root $tempRoot -Baseline 'HEAD'
        $crlfMessages = @($crlf.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-unchanged-notes-crlf-skipped' $crlfMessages ''
        # A notes file with non-ASCII text must still match its baseline when
        # the console output encoding is not UTF-8 (a hidden gate child uses
        # the OEM code page). The legacy row would fail validation if the
        # unchanged file were treated as modified.
        $legacyNotes = (@(
                '# ADR 0015-0017 grill notes',
                '',
                'Grill for [0015](0015-old.md).',
                '',
                '## Method',
                '',
                '- reference — checked the ODBC pages.',
                '- adversarial — attacked the migration.',
                '',
                '## Final status',
                '',
                '| ID | Status | Note |',
                '|---|---|---|',
                '| G11 | resolved | legacy status row |'
            ) -join "`n")
        Set-Content -LiteralPath (Join-Path $adrDir '0015-old.md') -Value "# 0015 — Old`n`n## Context" -NoNewline
        Set-Content -LiteralPath (Join-Path $notesDir '0015-0017-grill-notes.md') -Value $legacyNotes -NoNewline
        & git -C $tempRoot add -A 2>$null | Out-Null
        & git -C $tempRoot -c user.name=test -c user.email=test@example.com commit -q -m unicode 2>$null | Out-Null
        $savedEncoding = [Console]::OutputEncoding
        try {
            [Console]::OutputEncoding = [System.Text.Encoding]::ASCII
            $unicode = Invoke-AdrGrillCheck -Root $tempRoot -Baseline 'HEAD'
            $unicodeMessages = @($unicode.Findings | ForEach-Object { $_.Message })
            Assert-Findings 'scan-unchanged-notes-non-utf8-console' $unicodeMessages ''
        } finally {
            [Console]::OutputEncoding = $savedEncoding
        }
        Set-Content -LiteralPath (Join-Path $adrDir '0023-new.md') -Value "# 0023 — New`n`n## Context" -NoNewline
        $dirty = Invoke-AdrGrillCheck -Root $tempRoot -Baseline 'HEAD'
        $dirtyMessages = @($dirty.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-new-adr-missing-grill' $dirtyMessages 'missing Grill line'
        $noBaseline = Invoke-AdrGrillCheck -Root $tempRoot -Baseline ''
        $noBaselineMessages = @($noBaseline.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-no-baseline-grandfathers' $noBaselineMessages ''
        # A new invalid notes file is validated even when its ADR is new.
        Set-Content -LiteralPath (Join-Path $notesDir '0025-bad-grill-notes.md') -Value "# Notes`n`nNo method." -NoNewline
        Set-Content -LiteralPath (Join-Path $adrDir '0025-bad.md') -Value "# 0025 — Bad`n`n- **Grill:** required — [notes](grill-notes/0025-bad-grill-notes.md)`n`n## Context" -NoNewline
        $badNotes = Invoke-AdrGrillCheck -Root $tempRoot -Baseline 'HEAD'
        $badNotesMessages = @($badNotes.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-new-invalid-notes-validated' $badNotesMessages 'missing "## Method"'
        # A new ADR with an unprefixed Grill link fails.
        Set-Content -LiteralPath (Join-Path $notesDir '0026-unprefixed-grill-notes.md') -Value $validNotes -NoNewline
        Set-Content -LiteralPath (Join-Path $adrDir '0026-unprefixed.md') -Value "# 0026 — Unprefixed`n`n- **Grill:** required — [notes](0026-unprefixed-grill-notes.md)`n`n## Context" -NoNewline
        $unprefixed = Invoke-AdrGrillCheck -Root $tempRoot -Baseline 'HEAD'
        $unprefixedMessages = @($unprefixed.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-new-adr-unprefixed-link' $unprefixedMessages 'must name a grill-notes file'
    } finally {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }

    $legacyRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-adr-grill-legacy-' + [guid]::NewGuid().ToString('N'))
    try {
        $legacyAdrDir = Join-Path $legacyRoot 'docs/adr'
        $legacyNotesDir = Join-Path $legacyAdrDir 'grill-notes'
        New-Item -ItemType Directory -Force -Path $legacyAdrDir | Out-Null
        Set-Content -LiteralPath (Join-Path $legacyAdrDir '0015-old.md') -Value "# 0015 — Old`n`n## Context" -NoNewline
        Set-Content -LiteralPath (Join-Path $legacyAdrDir '0016-old.md') -Value "# 0016 — Old`n`n## Context" -NoNewline
        Set-Content -LiteralPath (Join-Path $legacyAdrDir '0017-old.md') -Value "# 0017 — Old`n`n## Context" -NoNewline
        Set-Content -LiteralPath (Join-Path $legacyAdrDir '0015-0017-grill-notes.md') -Value $legacyNotes -NoNewline
        & git -C $legacyRoot init -q 2>$null | Out-Null
        & git -C $legacyRoot add -A 2>$null | Out-Null
        & git -C $legacyRoot -c user.name=test -c user.email=test@example.com commit -q -m base 2>$null | Out-Null
        # Moved unchanged: the old-path baseline fallback keeps it grandfathered.
        New-Item -ItemType Directory -Force -Path $legacyNotesDir | Out-Null
        Move-Item -LiteralPath (Join-Path $legacyAdrDir '0015-0017-grill-notes.md') -Destination (Join-Path $legacyNotesDir '0015-0017-grill-notes.md')
        $moved = Invoke-AdrGrillCheck -Root $legacyRoot -Baseline 'HEAD'
        $movedMessages = @($moved.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-moved-notes-old-baseline-path' $movedMessages ''
        # Moved with its relative links updated: the legacy exemption skips
        # Test-GrillNotes when the normalized content equals the old baseline
        # and every ADR in its range is present at baseline.
        Set-Content -LiteralPath (Join-Path $legacyNotesDir '0015-0017-grill-notes.md') -Value ($legacyNotes -replace '\]\(0015-old\.md\)', '](../0015-old.md)') -NoNewline
        $exempt = Invoke-AdrGrillCheck -Root $legacyRoot -Baseline 'HEAD'
        $exemptMessages = @($exempt.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-moved-legacy-notes-exempt' $exemptMessages ''
        # A substantive modification to a legacy note is validated and fails
        # the 3-cell legacy format.
        Set-Content -LiteralPath (Join-Path $legacyNotesDir '0015-0017-grill-notes.md') -Value (($legacyNotes -replace '\]\(0015-old\.md\)', '](../0015-old.md)') -replace 'legacy status row', 'legacy status row updated') -NoNewline
        $modified = Invoke-AdrGrillCheck -Root $legacyRoot -Baseline 'HEAD'
        $modifiedMessages = @($modified.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-moved-legacy-notes-modified-validated' $modifiedMessages 'needs five cells'
    } finally {
        Remove-Item -LiteralPath $legacyRoot -Recurse -Force -ErrorAction SilentlyContinue
    }

    $absentRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-adr-grill-absent-' + [guid]::NewGuid().ToString('N'))
    try {
        $absentAdrDir = Join-Path $absentRoot 'docs/adr'
        $absentNotesDir = Join-Path $absentAdrDir 'grill-notes'
        New-Item -ItemType Directory -Force -Path $absentAdrDir | Out-Null
        Set-Content -LiteralPath (Join-Path $absentAdrDir '0015-old.md') -Value "# 0015 — Old`n`n## Context" -NoNewline
        Set-Content -LiteralPath (Join-Path $absentAdrDir '0016-old.md') -Value "# 0016 — Old`n`n## Context" -NoNewline
        Set-Content -LiteralPath (Join-Path $absentAdrDir '0015-0017-grill-notes.md') -Value $legacyNotes -NoNewline
        & git -C $absentRoot init -q 2>$null | Out-Null
        & git -C $absentRoot add -A 2>$null | Out-Null
        & git -C $absentRoot -c user.name=test -c user.email=test@example.com commit -q -m base 2>$null | Out-Null
        # Moved with only its relative links updated, but ADR 0017 is absent at
        # baseline: the legacy exemption does not apply and the note is validated.
        New-Item -ItemType Directory -Force -Path $absentNotesDir | Out-Null
        Move-Item -LiteralPath (Join-Path $absentAdrDir '0015-0017-grill-notes.md') -Destination (Join-Path $absentNotesDir '0015-0017-grill-notes.md')
        Set-Content -LiteralPath (Join-Path $absentNotesDir '0015-0017-grill-notes.md') -Value ($legacyNotes -replace '\]\(0015-old\.md\)', '](../0015-old.md)') -NoNewline
        $absent = Invoke-AdrGrillCheck -Root $absentRoot -Baseline 'HEAD'
        $absentMessages = @($absent.Findings | ForEach-Object { $_.Message })
        Assert-Findings 'scan-moved-legacy-notes-absent-adr-validated' $absentMessages 'needs five cells'
    } finally {
        Remove-Item -LiteralPath $absentRoot -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($script:SelfTestFailed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $script:SelfTestFailed)
        exit 1
    }
    Write-Host ("self-test: {0} passed" -f $script:SelfTestTotal) -ForegroundColor Green
    exit 0
}

if ($SelfTest) {
    Invoke-SelfTest
}

$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path
$result = Invoke-AdrGrillCheck -Root $RepoRoot -Baseline $BaselineRef
if ($result.Findings.Count -gt 0) {
    foreach ($finding in $result.Findings) {
        Write-Output ("{0}:{1}: {2}" -f $finding.File, $finding.Line, $finding.Message)
    }
    exit 1
}
Write-Host ("{0} ADR(s) checked; {1} grill notes validated." -f $result.Checked, $result.NotesValidated) -ForegroundColor Green
exit 0
