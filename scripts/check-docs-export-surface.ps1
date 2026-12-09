# Offline gate: the docs must agree with the exported-symbols list.
#
# `sdk/abi-tests/exported-symbols.txt` is the only source of truth for the
# export surface. This script needs no DLL and no dumpbin, so it runs on any
# machine that has the repository. It exits 1 and prints `path:line: message`
# for every finding, or exits 0 with a one-line summary.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = "Stop"

$Findings = New-Object System.Collections.Generic.List[string]

function Get-DisplayPath {
    param([string]$Path)
    $full = [System.IO.Path]::GetFullPath($Path)
    $root = [System.IO.Path]::GetFullPath($RepoRoot)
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
    $Findings.Add(("{0}:{1}: {2}" -f (Get-DisplayPath $Path), $Line, $Message))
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
$ExportCountPattern = '(?i)\b(' + $NumberToken + ')\s+(?:exported\s+)?(?:exports|entrypoints)\b'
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

# The export list is the source of truth.
$ExportListPath = Join-Path $RepoRoot "sdk\abi-tests\exported-symbols.txt"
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

if ($ExportReadable) {
    # (a) Conformance matrix: first-column names are exports, and every export
    # has a row.
    $MatrixPath = Join-Path $RepoRoot "docs\conformance-matrix.md"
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
    }

    # (b) ODBC support matrix: documented entrypoints are exports; the Not
    # supported table lists only non-exports.
    $SupportPath = Join-Path $RepoRoot "docs\odbc-support.md"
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
        "docs\conformance-matrix.md",
        "docs\odbc-support.md",
        "docs\roadmap.md",
        "README.md",
        "DEVELOPMENT.md"
    )
    foreach ($relative in $CountFiles) {
        $path = Join-Path $RepoRoot $relative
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

$unique = @($Findings | Sort-Object -Unique)
if ($unique.Count -gt 0) {
    foreach ($finding in $unique) {
        Write-Output $finding
    }
    exit 1
}

Write-Host ("Docs match the export surface ({0} exports, {1} wide)." -f $ExportCount, $WideCount) -ForegroundColor Green
exit 0
