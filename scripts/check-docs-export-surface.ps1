# Offline gate: the docs must agree with the exported-symbols list.
#
# `sdk/abi-tests/exported-symbols.txt` is the only source of truth for the
# export surface. This script needs no DLL and no dumpbin, so it runs on any
# machine that has the repository. It exits 1 and prints `path:line: message`
# for every finding, or exits 0 with a one-line summary. -SelfTest runs
# hermetic cases in a temp repo.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = "Stop"

$script:Root = $RepoRoot
$script:Findings = New-Object System.Collections.Generic.List[string]

function Get-DisplayPath {
    param([string]$Path)
    $full = [System.IO.Path]::GetFullPath($Path)
    $root = [System.IO.Path]::GetFullPath($script:Root)
    $separator = [System.IO.Path]::DirectorySeparatorChar
    if (-not $root.EndsWith([string]$separator)) {
        $root = $root + $separator
    }
    if ($full.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase)) {
        $relative = $full.Substring($root.Length)
        return $relative.Replace([string]$separator, '/')
    }
    return $full.Replace([string]$separator, '/')
}

function Add-Finding {
    param([string]$Path, [int]$Line, [string]$Message)
    $script:Findings.Add(("{0}:{1}: {2}" -f (Get-DisplayPath $Path), $Line, $Message))
}

function Get-RelativePath {
    param([string]$Root, [string]$Path)
    $rootFull = [System.IO.Path]::GetFullPath($Root)
    $full = [System.IO.Path]::GetFullPath($Path)
    $separator = [System.IO.Path]::DirectorySeparatorChar
    if (-not $rootFull.EndsWith([string]$separator)) {
        $rootFull = $rootFull + $separator
    }
    if ($full.StartsWith($rootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
        return $full.Substring($rootFull.Length).Replace([string]$separator, '/')
    }
    return $full.Replace([string]$separator, '/')
}

function Read-DocLines {
    param([string]$Path)
    try {
        return ,@(Get-Content -Path $Path -ErrorAction Stop)
    } catch {
        Add-Finding $Path 1 ("cannot read the scan file: {0}" -f $_.Exception.Message)
        return $null
    }
}

function Get-Cells {
    # Pipe-delimited table row to trimmed cell strings.
    param([string]$Line)
    $trimmed = $Line.Trim()
    if ($trimmed.StartsWith('|')) {
        $trimmed = $trimmed.Substring(1)
    }
    if ($trimmed.EndsWith('|')) {
        $trimmed = $trimmed.Substring(0, $trimmed.Length - 1)
    }
    return ,@($trimmed -split '\|' | ForEach-Object { $_.Trim() })
}

function Test-SeparatorRow {
    param([string[]]$Cells)
    foreach ($cell in $Cells) {
        if ($cell -notmatch '^:?-{2,}:?$') {
            return $false
        }
    }
    return $true
}

$BacktickPattern = '`([^`]+)`'
$FunctionShapePattern = '^SQL[A-Z][a-z]'
$NumberWord = '(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety)(?:-(?:one|two|three|four|five|six|seven|eight|nine))?'
$NumberToken = '(?:\d+|' + $NumberWord + ')'
$ExportCountPattern = '(?i)\b(' + $NumberToken + ')\s+(?:exported\s+)?(?:exports|entrypoints|exported\s+symbols)\b'
$WideCountPattern = '(?i)\b(' + $NumberToken + ')\s+wide\s'

$SmallNumbers = @{
    one = 1; two = 2; three = 3; four = 4; five = 5; six = 6; seven = 7
    eight = 8; nine = 9; ten = 10; eleven = 11; twelve = 12; thirteen = 13
    fourteen = 14; fifteen = 15; sixteen = 16; seventeen = 17; eighteen = 18
    nineteen = 19
}
$Tens = @{
    twenty = 20; thirty = 30; forty = 40; fifty = 50; sixty = 60
    seventy = 70; eighty = 80; ninety = 90
}

function ConvertFrom-NumberToken {
    param([string]$Token)
    if ($Token -match '^\d+$') {
        return [int]$Token
    }
    $lower = $Token.ToLowerInvariant()
    if ($lower -match '^([a-z]+)-([a-z]+)$') {
        $tensWord = $Matches[1]
        $onesWord = $Matches[2]
        if ($Tens.ContainsKey($tensWord) -and $SmallNumbers.ContainsKey($onesWord)) {
            return [int]$Tens[$tensWord] + [int]$SmallNumbers[$onesWord]
        }
        return $null
    }
    if ($SmallNumbers.ContainsKey($lower)) {
        return [int]$SmallNumbers[$lower]
    }
    if ($Tens.ContainsKey($lower)) {
        return [int]$Tens[$lower]
    }
    return $null
}

function Get-FunctionNames {
    # Function-shaped backticked names in a cell. A parenthesized suffix
    # (`SQLAllocHandle(SQL_HANDLE_DESC)`) names the same entrypoint.
    param([string]$Cell)
    $names = New-Object System.Collections.Generic.List[string]
    foreach ($match in [regex]::Matches($Cell, $BacktickPattern)) {
        $raw = $match.Groups[1].Value
        foreach ($part in ($raw -split '[/,]')) {
            $name = $part.Trim()
            $name = ($name -split '\(')[0].Trim()
            if ($name -cmatch $FunctionShapePattern) {
                $names.Add($name)
            }
        }
    }
    return @($names)
}

$Matrix1CTypes = @(
    'SQL_C_DEFAULT', 'CHAR / WCHAR', 'integer', 'FLOAT / DOUBLE', 'BIT',
    'BINARY', 'DATE', 'TIME', 'TIMESTAMP', 'NUMERIC', 'GUID',
    'interval 1-field', 'interval multi'
)
$Matrix2CTypes = @(
    'SQL_C_DEFAULT', 'character', 'exact numeric', 'approximate numeric',
    'bit', 'binary', 'date', 'time', 'timestamp', 'SQL_C_NUMERIC',
    'SQL_C_GUID', 'interval C YM single (101-102)',
    'interval C YM multi (107)', 'interval C DT single (103-106)',
    'interval C DT multi (108-113)'
)
$RequiredCTypes = New-Object System.Collections.Generic.List[object]
foreach ($ctype in $Matrix1CTypes) {
    $RequiredCTypes.Add([pscustomobject]@{ Function = 'SQLGetData'; CType = $ctype })
    $RequiredCTypes.Add([pscustomobject]@{ Function = 'SQLBindCol'; CType = $ctype })
}
foreach ($ctype in $Matrix2CTypes) {
    $RequiredCTypes.Add([pscustomobject]@{ Function = 'SQLBindParameter'; CType = $ctype })
}

function Get-FilesUnder {
    param([string]$Root, [string]$RelativeRoot, [string[]]$SkipDirs)
    $result = New-Object System.Collections.Generic.List[string]
    $start = Join-Path $Root $RelativeRoot
    if (-not (Test-Path -LiteralPath $start -PathType Container)) { return ,$result }
    $stack = New-Object System.Collections.Generic.Stack[string]
    $stack.Push($start)
    while ($stack.Count -gt 0) {
        $dir = $stack.Pop()
        foreach ($sub in Get-ChildItem -LiteralPath $dir -Directory) {
            if ($SkipDirs -contains $sub.Name) { continue }
            $stack.Push($sub.FullName)
        }
        foreach ($file in Get-ChildItem -LiteralPath $dir -File) {
            $result.Add($file.FullName)
        }
    }
    return ,$result
}

function Get-TestSearchText {
    param([string]$Root)
    $rootFull = [System.IO.Path]::GetFullPath($Root)
    $skip = @('.git', 'target', 'bin', 'obj', 'node_modules', '.local', '.worktrees')
    $files = New-Object System.Collections.Generic.List[string]
    foreach ($relativeRoot in @('sdk/src', 'sdk/abi-tests/tests', 'test-harness/tests', 'crates', 'samples')) {
        foreach ($full in (Get-FilesUnder -Root $rootFull -RelativeRoot $relativeRoot -SkipDirs $skip)) {
            $relative = Get-RelativePath -Root $rootFull -Path $full
            $include = $false
            if ($relative -like 'sdk/src/*.rs') { $include = $true }
            elseif ($relative -like 'sdk/abi-tests/tests/*.rs') { $include = $true }
            elseif ($relative -like 'test-harness/tests/*.rs') { $include = $true }
            elseif ($relative -like 'crates/*/tests/*.rs') { $include = $true }
            elseif ($relative -like 'crates/*/src/*.rs') { $include = $true }
            elseif ($relative -like 'samples/*.cs') { $include = $true }
            elseif ($relative -like 'samples/*.java') { $include = $true }
            elseif ($relative -like 'samples/*.rs') { $include = $true }
            if ($include) { $files.Add($full) }
        }
    }
    foreach ($relative in @('test-data/expected/function-baselines.json', 'test-data/expected/query-baselines.json')) {
        $full = Join-Path $rootFull $relative
        if (Test-Path -LiteralPath $full -PathType Leaf) { $files.Add($full) }
    }
    $builder = New-Object System.Text.StringBuilder
    foreach ($file in $files) {
        [void]$builder.AppendLine((Get-Content -Raw -LiteralPath $file))
    }
    return $builder.ToString()
}

function Test-CTypes {
    param([string]$Root, [string]$MatrixPath, [string[]]$MatrixLines, [string[]]$ExportNames)
    $headingIndex = -1
    for ($i = 0; $i -lt $MatrixLines.Count; $i++) {
        if ($MatrixLines[$i] -match '^##\s+C type coverage\s*$') {
            $headingIndex = $i
            break
        }
    }
    if ($headingIndex -lt 0) {
        Add-Finding $MatrixPath 1 "the ## C type coverage section was not found"
    }
    $headerIndex = -1
    if ($headingIndex -ge 0) {
        for ($i = $headingIndex + 1; $i -lt $MatrixLines.Count; $i++) {
            $line = $MatrixLines[$i]
            if ($line -match '^##\s+') { break }
            if (-not $line.Trim().StartsWith('|')) { continue }
            $cells = Get-Cells $line
            if ($cells.Count -ge 4 -and $cells[0] -eq 'Function' -and $cells[1] -eq 'C type' -and
                $cells[2] -eq 'Status' -and $cells[3] -eq 'Test of record / evidence') {
                $headerIndex = $i
                break
            }
        }
        if ($headerIndex -lt 0) {
            Add-Finding $MatrixPath 1 "the C type coverage table was not found"
        }
    }

    $searchText = Get-TestSearchText -Root $Root
    $seen = @{}
    $rowCount = 0
    if ($headerIndex -ge 0) {
        $i = $headerIndex + 1
        if ($i -lt $MatrixLines.Count) {
            $cells = Get-Cells $MatrixLines[$i]
            if (Test-SeparatorRow $cells) { $i++ }
        }
        for (; $i -lt $MatrixLines.Count; $i++) {
            $line = $MatrixLines[$i]
            if (-not $line.Trim().StartsWith('|')) { break }
            $cells = Get-Cells $line
            if ($cells.Count -lt 4) { continue }
            if (Test-SeparatorRow $cells) { continue }
            $lineNumber = $i + 1
            $rowCount++
            $functionCell = $cells[0]
            $ctype = ($cells[1] -replace '`', '').Trim()
            $status = $cells[2].Trim().ToLowerInvariant()
            $evidence = $cells[3]

            $names = @(Get-FunctionNames $functionCell)
            $functionName = if ($names.Count -ge 1) { $names[0] } else { $functionCell.Trim() }
            $badNames = @($names | Where-Object { -not ($ExportNames -ccontains $_) })
            if ($names.Count -eq 0) {
                Add-Finding $MatrixPath $lineNumber ("{0} is not an export" -f $functionCell.Trim())
            } elseif ($names.Count -ne 1 -or $badNames.Count -gt 0) {
                if ($badNames.Count -gt 0) {
                    foreach ($bad in $badNames) {
                        Add-Finding $MatrixPath $lineNumber ("{0} is not an export" -f $bad)
                    }
                } else {
                    Add-Finding $MatrixPath $lineNumber ("{0} is not an export" -f $names[0])
                }
            }

            if ($status -ne 'supported' -and $status -ne 'unsupported') {
                Add-Finding $MatrixPath $lineNumber "status must be supported or unsupported"
            } elseif ($status -eq 'supported') {
                $candidates = New-Object System.Collections.Generic.List[string]
                foreach ($match in [regex]::Matches($evidence, $BacktickPattern)) {
                    $token = $match.Groups[1].Value.Trim()
                    if ($token -match '::') {
                        $token = $token.Substring($token.LastIndexOf('::') + 2)
                    }
                    $token = $token -replace '\(\)$', ''
                    if (-not $token) { continue }
                    if ($token.Contains('/')) { continue }
                    if ($token -match '(?i)\.(rs|md|json|cs|java|toml|ps1)$') { continue }
                    if ($token.Contains('*')) { continue }
                    if ($token -match '^[0-9A-Z]{5}$') { continue }
                    $candidates.Add($token)
                }
                $matched = $false
                foreach ($candidate in $candidates) {
                    $pattern = '(?<![A-Za-z0-9_])' + [regex]::Escape($candidate) + '(?![A-Za-z0-9_])'
                    if ([regex]::IsMatch($searchText, $pattern)) { $matched = $true; break }
                }
                if (-not $matched) {
                    Add-Finding $MatrixPath $lineNumber ("supported cell {0}/{1} has no existing test ID" -f $functionName, $ctype)
                }
            } else {
                $hasEvidence = $false
                if ($evidence -match '\b(?:HYC00|07006|HY000|22018|22007|22008|22001|22003|22015|01S07|01004)\b') {
                    $hasEvidence = $true
                }
                if (-not $hasEvidence) {
                    foreach ($match in [regex]::Matches($evidence, $BacktickPattern)) {
                        $token = $match.Groups[1].Value.Trim().Replace('\', '/')
                        if ($token.StartsWith('./')) { $token = $token.Substring(2) }
                        if (-not ($token.Contains('/') -or $token -match '(?i)\.md$')) { continue }
                        if (Test-Path -LiteralPath (Join-Path $Root $token) -PathType Leaf) {
                            $hasEvidence = $true
                            break
                        }
                    }
                }
                if (-not $hasEvidence) {
                    Add-Finding $MatrixPath $lineNumber ("unsupported cell {0}/{1} has no evidence" -f $functionName, $ctype)
                }
            }

            $key = ($functionName.ToLowerInvariant() + '/' + $ctype.ToLowerInvariant())
            if ($seen.ContainsKey($key)) {
                Add-Finding $MatrixPath $lineNumber ("duplicate C type coverage row for {0}/{1}" -f $functionName, $ctype)
            } else {
                $seen[$key] = $true
            }
        }
    }

    foreach ($required in $RequiredCTypes) {
        $key = ($required.Function.ToLowerInvariant() + '/' + $required.CType.ToLowerInvariant())
        if (-not $seen.ContainsKey($key)) {
            Add-Finding $MatrixPath 1 ("missing C type coverage row for {0}/{1}" -f $required.Function, $required.CType)
        }
    }
    return $rowCount
}

function Invoke-Scan {
    param([string]$Root)
    $script:Root = $Root
    $script:Findings = New-Object System.Collections.Generic.List[string]

    # The export list is the source of truth.
    $ExportListPath = Join-Path $Root "sdk\abi-tests\exported-symbols.txt"
    $ExportNames = @()
    $ExportReadable = $true
    try {
        $ExportLines = @(Get-Content -Path $ExportListPath -ErrorAction Stop)
    } catch {
        Add-Finding $ExportListPath 1 ("cannot read the export list: {0}" -f $_.Exception.Message)
        $ExportReadable = $false
        $ExportLines = @()
    }
    foreach ($line in $ExportLines) {
        $trimmed = $line.Trim()
        if ($trimmed -eq '' -or $trimmed.StartsWith('#')) {
            continue
        }
        $ExportNames += ($trimmed -split '\s+')[0]
    }
    $ExportCount = $ExportNames.Count
    $WideCount = @($ExportNames | Where-Object { $_.EndsWith('W') }).Count
    if ($ExportReadable -and $ExportCount -eq 0) {
        Add-Finding $ExportListPath 1 "the export list is empty"
        $ExportReadable = $false
    }

    $CTypesRows = 0
    if ($ExportReadable) {
        # (a) Conformance matrix: first-column names are exports, and every export
        # has a row.
        $MatrixPath = Join-Path $Root "docs\developer\conformance-matrix.md"
        $MatrixLines = Read-DocLines $MatrixPath
        if ($null -ne $MatrixLines) {
            $MatrixNames = New-Object System.Collections.Generic.List[string]
            $MatrixHeaderFound = $false
            $lineNumber = 0
            foreach ($line in $MatrixLines) {
                $lineNumber++
                if (-not $line.Trim().StartsWith('|')) {
                    continue
                }
                $cells = Get-Cells $line
                if ($cells.Count -lt 2 -or (Test-SeparatorRow $cells)) {
                    continue
                }
                if ($cells[0] -eq 'Export') {
                    $MatrixHeaderFound = $true
                    continue
                }
                foreach ($name in (Get-FunctionNames $cells[0])) {
                    $MatrixNames.Add($name)
                    if (-not ($ExportNames -ccontains $name)) {
                        Add-Finding $MatrixPath $lineNumber ("{0} is documented in the conformance matrix but is not an export" -f $name)
                    }
                }
            }
            if (-not $MatrixHeaderFound) {
                Add-Finding $MatrixPath 1 "the conformance matrix Export table was not found"
            }
            foreach ($name in $ExportNames) {
                if (-not ($MatrixNames -ccontains $name)) {
                    Add-Finding $MatrixPath 1 ("export {0} has no row in the conformance matrix" -f $name)
                }
            }

            # (d) C type coverage table.
            $CTypesRows = Test-CTypes -Root $Root -MatrixPath $MatrixPath -MatrixLines $MatrixLines -ExportNames $ExportNames
        }

        # (b) ODBC support matrix: documented entrypoints are exports; the Not
        # supported table lists only non-exports.
        $SupportPath = Join-Path $Root "docs\developer\odbc-support.md"
        $SupportLines = Read-DocLines $SupportPath
        if ($null -ne $SupportLines) {
            $InNotSupported = $false
            $NotSupportedHeadingFound = $false
            $NotSupportedRows = 0
            $SupportedRows = 0
            $lineNumber = 0
            foreach ($line in $SupportLines) {
                $lineNumber++
                if ($line -match '^##\s+') {
                    if ($line -match '^##\s+Not supported\b') {
                        $InNotSupported = $true
                        $NotSupportedHeadingFound = $true
                    } else {
                        $InNotSupported = $false
                    }
                    continue
                }
                if (-not $line.Trim().StartsWith('|')) {
                    continue
                }
                $cells = Get-Cells $line
                if ($cells.Count -eq 0 -or (Test-SeparatorRow $cells)) {
                    continue
                }
                if ($InNotSupported) {
                    $NotSupportedRows++
                    foreach ($name in (Get-FunctionNames $cells[0])) {
                        if ($ExportNames -ccontains $name) {
                            Add-Finding $SupportPath $lineNumber ("{0} is listed as not supported but is an export" -f $name)
                        }
                    }
                } else {
                    $SupportedRows++
                    if ($cells.Count -lt 2) {
                        continue
                    }
                    for ($index = 0; $index -lt ($cells.Count - 1); $index++) {
                        foreach ($name in (Get-FunctionNames $cells[$index])) {
                            if (-not ($ExportNames -ccontains $name)) {
                                Add-Finding $SupportPath $lineNumber ("{0} is documented as supported but is not an export" -f $name)
                            }
                        }
                    }
                }
            }
            if (-not $NotSupportedHeadingFound) {
                Add-Finding $SupportPath 1 "the ## Not supported section was not found"
            } elseif ($NotSupportedRows -eq 0) {
                Add-Finding $SupportPath 1 "the ## Not supported table has no rows"
            }
            if ($SupportedRows -eq 0) {
                Add-Finding $SupportPath 1 "the support matrix has no table rows"
            }
        }

        # (c) Stated counts in the narrative must match the export list.
        $CountFiles = @(
            "docs\developer\conformance-matrix.md",
            "docs\developer\odbc-support.md",
            "docs\roadmap.md",
            "README.md",
            "DEVELOPMENT.md"
        )
        $rulesDir = Join-Path $Root ".claude\rules"
        if (Test-Path -LiteralPath $rulesDir -PathType Container) {
            $CountFiles += @(
                Get-ChildItem -LiteralPath $rulesDir -Filter "*.md" -File |
                    Sort-Object Name |
                    ForEach-Object { Join-Path ".claude\rules" $_.Name }
            )
        }
        foreach ($relative in $CountFiles) {
            $path = Join-Path $Root $relative
            $lines = Read-DocLines $path
            if ($null -eq $lines) {
                continue
            }
            $lineNumber = 0
            foreach ($line in $lines) {
                $lineNumber++
                foreach ($match in [regex]::Matches($line, $ExportCountPattern)) {
                    $token = $match.Groups[1].Value
                    $stated = ConvertFrom-NumberToken $token
                    if ($null -ne $stated -and $stated -ne $ExportCount) {
                        Add-Finding $path $lineNumber ("stated export count '{0}' does not match the export list ({1})" -f $token, $ExportCount)
                    }
                }
                foreach ($match in [regex]::Matches($line, $WideCountPattern)) {
                    $token = $match.Groups[1].Value
                    $stated = ConvertFrom-NumberToken $token
                    if ($null -ne $stated -and $stated -ne $WideCount) {
                        Add-Finding $path $lineNumber ("stated wide count '{0}' does not match the export list ({1})" -f $token, $WideCount)
                    }
                }
            }
        }
    }

    return [pscustomobject]@{
        Findings    = $script:Findings
        ExportCount = $ExportCount
        WideCount   = $WideCount
        CTypesRows  = $CTypesRows
    }
}

function Invoke-SelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-export-surface-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $script:SelfTestFailed = 0

    $matrix1 = @(
        'SQL_C_DEFAULT', 'CHAR / WCHAR', 'integer', 'FLOAT / DOUBLE', 'BIT',
        'BINARY', 'DATE', 'TIME', 'TIMESTAMP', 'NUMERIC', 'GUID',
        'interval 1-field', 'interval multi'
    )
    $matrix2 = @(
        'SQL_C_DEFAULT', 'character', 'exact numeric', 'approximate numeric',
        'bit', 'binary', 'date', 'time', 'timestamp', 'SQL_C_NUMERIC',
        'SQL_C_GUID', 'interval C YM single (101-102)',
        'interval C YM multi (107)', 'interval C DT single (103-106)',
        'interval C DT multi (108-113)'
    )

    function Get-BaseCTypesRows {
        $rows = New-Object System.Collections.Generic.List[string]
        foreach ($ctype in $matrix1) {
            $rows.Add(("| ``SQLGetData`` | ``{0}`` | supported | ``existing_test`` |" -f $ctype))
        }
        foreach ($ctype in $matrix1) {
            $rows.Add(("| ``SQLBindCol`` | ``{0}`` | supported | ``existing_test`` |" -f $ctype))
        }
        foreach ($ctype in $matrix2) {
            if ($ctype -eq 'SQL_C_DEFAULT') {
                $rows.Add(("| ``SQLBindParameter`` | ``{0}`` | unsupported | ``HYC00`` |" -f $ctype))
            } else {
                $rows.Add(("| ``SQLBindParameter`` | ``{0}`` | supported | ``existing_test`` |" -f $ctype))
            }
        }
        return ,$rows
    }

    function Get-MatrixText {
        param([string[]]$CTypesRows, [string[]]$ExportRows = @())
        if ($ExportRows.Count -eq 0) {
            $ExportRows = @(
                '| `SQLGetData` | behavior | `existing_test` |',
                '| `SQLBindCol` | behavior | `existing_test` |',
                '| `SQLBindParameter` | behavior | `existing_test` |'
            )
        }
        $lines = New-Object System.Collections.Generic.List[string]
        $lines.Add('# Conformance matrix')
        $lines.Add('')
        $lines.Add('| Export | Host-verified behavior | Test of record |')
        $lines.Add('|---|---|---|')
        foreach ($row in $ExportRows) { $lines.Add($row) }
        $lines.Add('')
        $lines.Add('## C type coverage')
        $lines.Add('')
        $lines.Add('| Function | C type | Status | Test of record / evidence |')
        $lines.Add('|---|---|---|---|')
        foreach ($row in $CTypesRows) { $lines.Add($row) }
        return ($lines -join "`n")
    }

    function New-CaseRepo {
        param([hashtable]$Files)
        $dir = Join-Path $tempRoot ('case-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        foreach ($rel in $Files.Keys) {
            $full = Join-Path $dir $rel
            $parent = Split-Path -Parent $full
            if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            [System.IO.File]::WriteAllText($full, $Files[$rel], [System.Text.UTF8Encoding]::new($false))
        }
        return $dir
    }

    function New-BaseRepo {
        param([string]$MatrixText)
        return New-CaseRepo @{
            'sdk/abi-tests/exported-symbols.txt' = "SQLGetData`nSQLBindCol`nSQLBindParameter`n"
            'sdk/src/lib.rs'                     = 'fn existing_test() {}'
            'test-data/expected/function-baselines.json' = '{"name": "existing_replay"}'
            'docs/developer/odbc-support.md' = "# ODBC support`n`n| Function | Status |`n|---|---|`n| ``SQLGetData`` | supported |`n`n## Not supported`n`n| Function | Reason |`n|---|---|`n| ``SQLBogus`` | not implemented |`n"
            'docs/roadmap.md'                    = '# Roadmap'
            'README.md'                          = '# Readme'
            'DEVELOPMENT.md'                     = '# Development'
            'docs/test-specs/phase-11/repo-hygiene-checks.md' = '# Spec'
            'docs/developer/conformance-matrix.md' = $MatrixText
        }
    }

    function Invoke-Check {
        param([string]$Dir)
        $output = & $pwshPath -NoProfile -NonInteractive -File $PSCommandPath -RepoRoot $Dir 2>&1 | Out-String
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
        $baseRows = Get-BaseCTypesRows
        $baseMatrix = Get-MatrixText -CTypesRows $baseRows

        # clean table
        $dir = New-BaseRepo $baseMatrix
        $result = Invoke-Check $dir
        Assert-Case 'clean-table' ($result.Code -eq 0 -and $result.Output -match '41 C type coverage rows') $result.Output

        # supported row with a missing test ID
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | supported | `no_such_test` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'supported-missing-test' ($result.Code -eq 1 -and $result.Output -match 'supported cell SQLGetData/SQL_C_DEFAULT has no existing test ID') $result.Output

        # supported row with an empty test cell
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | supported |  |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'supported-empty-test' ($result.Code -eq 1 -and $result.Output -match 'supported cell SQLGetData/SQL_C_DEFAULT has no existing test ID') $result.Output

        # supported row with a wildcard test cell
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | supported | `existing_*` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'supported-wildcard-test' ($result.Code -eq 1 -and $result.Output -match 'supported cell SQLGetData/SQL_C_DEFAULT has no existing test ID') $result.Output

        # supported row with a file-path-only test cell
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | supported | `sdk/src/lib.rs` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'supported-file-path-test' ($result.Code -eq 1 -and $result.Output -match 'supported cell SQLGetData/SQL_C_DEFAULT has no existing test ID') $result.Output

        # unsupported row with HYC00
        $dir = New-BaseRepo $baseMatrix
        $result = Invoke-Check $dir
        Assert-Case 'unsupported-hyc00' ($result.Code -eq 0) $result.Output

        # supported row with a SQLSTATE-only token is skipped, not a test ID
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | supported | `HYC00` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'supported-sqlstate-only' ($result.Code -eq 1 -and $result.Output -match 'supported cell SQLGetData/SQL_C_DEFAULT has no existing test ID') $result.Output

        # supported row with a ::-qualified test ID (and trailing ()) resolves
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | supported | `sdk/src/lib.rs::existing_test()` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'supported-qualified-test-id' ($result.Code -eq 0) $result.Output

        # unsupported row with a backticked existing spec path is evidence
        $rows = @($baseRows | ForEach-Object { $_ })
        $index = 0
        for ($i = 0; $i -lt $rows.Count; $i++) {
            if ($rows[$i] -match 'SQLBindParameter.*SQL_C_DEFAULT') { $index = $i; break }
        }
        $rows[$index] = '| `SQLBindParameter` | `SQL_C_DEFAULT` | unsupported | `docs/test-specs/phase-11/repo-hygiene-checks.md` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'unsupported-spec-path' ($result.Code -eq 0) $result.Output

        # missing ## C type coverage heading
        $noHeading = $baseMatrix.Replace('## C type coverage', '## Other section')
        $dir = New-BaseRepo $noHeading
        $result = Invoke-Check $dir
        Assert-Case 'missing-ctype-heading' ($result.Code -eq 1 -and $result.Output -match 'the ## C type coverage section was not found') $result.Output

        # missing C type coverage table header
        $noHeader = $baseMatrix.Replace('| Function | C type | Status | Test of record / evidence |', '| Function | C type | Status | Evidence |')
        $dir = New-BaseRepo $noHeader
        $result = Invoke-Check $dir
        Assert-Case 'missing-ctype-header' ($result.Code -eq 1 -and $result.Output -match 'the C type coverage table was not found') $result.Output

        # unsupported row with no evidence
        $rows = @($baseRows | ForEach-Object { $_ })
        $index = 0
        for ($i = 0; $i -lt $rows.Count; $i++) {
            if ($rows[$i] -match 'SQLBindParameter.*SQL_C_DEFAULT') { $index = $i; break }
        }
        $rows[$index] = '| `SQLBindParameter` | `SQL_C_DEFAULT` | unsupported | none |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'unsupported-no-evidence' ($result.Code -eq 1 -and $result.Output -match 'unsupported cell SQLBindParameter/SQL_C_DEFAULT has no evidence') $result.Output

        # missing required row
        $rows = @($baseRows | Where-Object { $_ -notmatch 'SQLGetData.*GUID' })
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'missing-required-row' ($result.Code -eq 1 -and $result.Output -match 'docs/developer/conformance-matrix\.md:1: missing C type coverage row for SQLGetData/GUID') $result.Output

        # duplicate row
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows += '| `SQLGetData` | `SQL_C_DEFAULT` | supported | `existing_test` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'duplicate-row' ($result.Code -eq 1 -and $result.Output -match 'duplicate C type coverage row for SQLGetData/SQL_C_DEFAULT') $result.Output

        # unknown function
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLBogus` | `SQL_C_DEFAULT` | supported | `existing_test` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'unknown-function' ($result.Code -eq 1 -and $result.Output -match 'SQLBogus is not an export') $result.Output

        # invalid status
        $rows = @($baseRows | ForEach-Object { $_ })
        $rows[0] = '| `SQLGetData` | `SQL_C_DEFAULT` | maybe | `existing_test` |'
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows)
        $result = Invoke-Check $dir
        Assert-Case 'invalid-status' ($result.Code -eq 1 -and $result.Output -match 'status must be supported or unsupported') $result.Output

        # existing check (a): missing export row
        $rows = @($baseRows | Where-Object { $_ -notmatch '`SQLGetData`' })
        $exportRows = @(
            '| `SQLBindCol` | behavior | `existing_test` |',
            '| `SQLBindParameter` | behavior | `existing_test` |'
        )
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $rows -ExportRows $exportRows)
        $result = Invoke-Check $dir
        Assert-Case 'missing-export-row' ($result.Code -eq 1 -and $result.Output -match 'export SQLGetData has no row in the conformance matrix') $result.Output

        # existing check (a): unknown export in the matrix
        $exportRows = @(
            '| `SQLGetData` | behavior | `existing_test` |',
            '| `SQLBindCol` | behavior | `existing_test` |',
            '| `SQLBindParameter` | behavior | `existing_test` |',
            '| `SQLBogus` | behavior | `existing_test` |'
        )
        $dir = New-BaseRepo (Get-MatrixText -CTypesRows $baseRows -ExportRows $exportRows)
        $result = Invoke-Check $dir
        Assert-Case 'unknown-export-in-matrix' ($result.Code -eq 1 -and $result.Output -match 'SQLBogus is documented in the conformance matrix but is not an export') $result.Output

        # existing check (c): stated count mismatch
        $dir = New-BaseRepo $baseMatrix
        [System.IO.File]::WriteAllText((Join-Path $dir 'docs/roadmap.md'), 'four exports', [System.Text.UTF8Encoding]::new($false))
        $result = Invoke-Check $dir
        Assert-Case 'stated-count-mismatch' ($result.Code -eq 1 -and $result.Output -match "stated export count 'four' does not match the export list \(3\)") $result.Output

        # F27: "N exported symbols" phrasing is matched
        $export96 = ((@('SQLGetData', 'SQLBindCol', 'SQLBindParameter') + (1..93 | ForEach-Object { 'SQLGetData' })) -join "`n") + "`n"
        $dir = New-BaseRepo $baseMatrix
        [System.IO.File]::WriteAllText((Join-Path $dir 'sdk/abi-tests/exported-symbols.txt'), $export96, [System.Text.UTF8Encoding]::new($false))
        [System.IO.File]::WriteAllText((Join-Path $dir 'README.md'), '95 exported symbols', [System.Text.UTF8Encoding]::new($false))
        $result = Invoke-Check $dir
        Assert-Case 'exported-symbols-phrasing-mismatch' ($result.Code -eq 1 -and $result.Output -match "stated export count '95' does not match the export list \(96\)") $result.Output

        $dir = New-BaseRepo $baseMatrix
        [System.IO.File]::WriteAllText((Join-Path $dir 'sdk/abi-tests/exported-symbols.txt'), $export96, [System.Text.UTF8Encoding]::new($false))
        [System.IO.File]::WriteAllText((Join-Path $dir 'README.md'), '96 exported symbols', [System.Text.UTF8Encoding]::new($false))
        $result = Invoke-Check $dir
        Assert-Case 'exported-symbols-phrasing-match' ($result.Code -eq 0) $result.Output

        # F27: stale count in .claude/rules/*.md is scanned
        $dir = New-BaseRepo $baseMatrix
        $rulesDir = Join-Path $dir '.claude/rules'
        New-Item -ItemType Directory -Force -Path $rulesDir | Out-Null
        [System.IO.File]::WriteAllText((Join-Path $rulesDir 'odbc-info.md'), 'four exported symbols', [System.Text.UTF8Encoding]::new($false))
        $result = Invoke-Check $dir
        Assert-Case 'rules-stated-count-mismatch' ($result.Code -eq 1 -and $result.Output -match "\.claude/rules/odbc-info\.md:1: stated export count 'four' does not match the export list \(3\)") $result.Output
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
$result = Invoke-Scan -Root $RepoRoot
$unique = @($result.Findings | Sort-Object -Unique)
if ($unique.Count -gt 0) {
    foreach ($finding in $unique) {
        Write-Output $finding
    }
    exit 1
}

Write-Host ("Docs match the export surface ({0} exports, {1} wide, {2} C type coverage rows)." -f $result.ExportCount, $result.WideCount, $result.CTypesRows) -ForegroundColor Green
exit 0
