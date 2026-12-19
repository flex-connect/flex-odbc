# Offline guard: no Rust source file under sdk/src may grow past the 3,000-line
# budget once it is already above it.
#
# Files above 3,000 lines at the baseline are grandfathered: they warn while
# unchanged or shrinking, and fail only when they grow. A file that crosses the
# threshold or is new warns. -SelfTest runs hermetic cases in a temp git repo.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$BaselineRef = 'HEAD',
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$Budget = 3000

function Get-LineCount {
    param([string]$Text)
    if ($null -eq $Text) { return 0 }
    if ($Text -is [array]) { return $Text.Count }
    if ($Text -eq '') { return 0 }
    return 1
}

function Get-BaselineLineCount {
    param([string]$Root, [string]$Ref, [string]$Relative)
    $output = & git -C $Root show ("{0}:{1}" -f $Ref, $Relative) 2>$null
    if ($LASTEXITCODE -ne 0) { return 0 }
    return (Get-LineCount $output)
}

function Invoke-Scan {
    param([string]$Root, [string]$Ref)
    $rootFull = [System.IO.Path]::GetFullPath($Root)
    $resolved = & git -C $rootFull rev-parse --verify --quiet $Ref 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $resolved) {
        return [pscustomobject]@{
            Findings   = @()
            Files      = 0
            Warnings   = 0
            Failures   = 0
            InvalidRef = $true
            Message    = ("cannot resolve baseline ref '{0}'" -f $Ref)
        }
    }

    $sourceRoot = Join-Path $rootFull 'sdk/src'
    $files = New-Object System.Collections.Generic.List[string]
    if (Test-Path -LiteralPath $sourceRoot -PathType Container) {
        foreach ($item in Get-ChildItem -LiteralPath $sourceRoot -Recurse -File -Filter '*.rs') {
            $relative = [System.IO.Path]::GetRelativePath($rootFull, $item.FullName).Replace('\', '/')
            $files.Add($relative)
        }
    }
    $files = @($files | Sort-Object)

    $findings = New-Object System.Collections.Generic.List[object]
    $warnings = 0
    $failures = 0
    foreach ($relative in $files) {
        $full = Join-Path $rootFull $relative
        $current = @(Get-Content -LiteralPath $full).Count
        if ($current -le $Budget) { continue }
        $baseline = Get-BaselineLineCount -Root $rootFull -Ref $Ref -Relative $relative
        if ($baseline -gt $Budget -and $current -gt $baseline) {
            $failures++
            $findings.Add([pscustomobject]@{
                    Path    = $relative
                    Message = ("{0} lines grew from {1} at {2} (above the 3,000-line budget)" -f $current, $baseline, $Ref)
                    Warning = $false
                })
        } else {
            $warnings++
            $findings.Add([pscustomobject]@{
                    Path    = $relative
                    Message = ("warning: {0} lines exceeds the 3,000-line budget" -f $current)
                    Warning = $true
                })
        }
    }
    return [pscustomobject]@{
        Findings   = @($findings | Sort-Object Path)
        Files      = $files.Count
        Warnings   = $warnings
        Failures   = $failures
        InvalidRef = $false
        Message    = ''
    }
}

function Invoke-SelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-rs-budget-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $script:SelfTestFailed = 0

    function Write-Lines {
        param([string]$Path, [int]$Count)
        $parent = Split-Path -Parent $Path
        if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        $content = ''
        if ($Count -gt 0) { $content = ("x`n" * $Count) }
        [System.IO.File]::WriteAllText($Path, $content, [System.Text.UTF8Encoding]::new($false))
    }

    function New-CaseRepo {
        param([hashtable]$Baseline, [hashtable]$Working)
        $dir = Join-Path $tempRoot ('case-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        & git -C $dir init -q 2>$null | Out-Null
        foreach ($rel in $Baseline.Keys) {
            Write-Lines -Path (Join-Path $dir $rel) -Count $Baseline[$rel]
        }
        & git -C $dir add -A 2>$null | Out-Null
        & git -C $dir -c user.name=test -c user.email=test@example.com commit --allow-empty -q -m baseline 2>$null | Out-Null
        foreach ($rel in $Working.Keys) {
            Write-Lines -Path (Join-Path $dir $rel) -Count $Working[$rel]
        }
        return $dir
    }

    function Invoke-Check {
        param([string]$Dir, [string]$Ref = 'HEAD')
        $output = & $pwshPath -NoProfile -NonInteractive -File $PSCommandPath -RepoRoot $Dir -BaselineRef $Ref 2>&1 | Out-String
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
        $dir = New-CaseRepo @{ 'sdk/src/small.rs' = 10 } @{ 'sdk/src/small.rs' = 10 }
        $result = Invoke-Check $dir
        Assert-Case 'clean-small' ($result.Code -eq 0 -and $result.Output -match 'rs line budget passed \(1 files, 0 warnings\)') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/exact.rs' = 3000 } @{ 'sdk/src/exact.rs' = 3000 }
        $result = Invoke-Check $dir
        Assert-Case 'exactly-3000' ($result.Code -eq 0 -and $result.Output -match 'rs line budget passed \(1 files, 0 warnings\)') $result.Output

        $dir = New-CaseRepo @{} @{ 'sdk/src/new.rs' = 3001 }
        $result = Invoke-Check $dir
        Assert-Case 'new-3001' ($result.Code -eq 0 -and $result.Output -match 'sdk/src/new\.rs:1: warning: 3001 lines exceeds the 3,000-line budget' -and $result.Output -match 'rs line budget passed \(1 files, 1 warnings\)') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/cross.rs' = 2999 } @{ 'sdk/src/cross.rs' = 3001 }
        $result = Invoke-Check $dir
        Assert-Case 'crossing-2999-3001' ($result.Code -eq 0 -and $result.Output -match 'sdk/src/cross\.rs:1: warning: 3001 lines exceeds the 3,000-line budget') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/grow.rs' = 3001 } @{ 'sdk/src/grow.rs' = 3002 }
        $result = Invoke-Check $dir
        Assert-Case 'growing-3001-3002' ($result.Code -eq 1 -and $result.Output -match 'sdk/src/grow\.rs:1: 3002 lines grew from 3001 at HEAD \(above the 3,000-line budget\)' -and $result.Output -match 'rs line budget failed \(1 files, 0 warnings, 1 failures\)') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/shrink.rs' = 3500 } @{ 'sdk/src/shrink.rs' = 3400 }
        $result = Invoke-Check $dir
        Assert-Case 'shrinking-3500-3400' ($result.Code -eq 0 -and $result.Output -match 'sdk/src/shrink\.rs:1: warning: 3400 lines exceeds the 3,000-line budget') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/same.rs' = 3001 } @{ 'sdk/src/same.rs' = 3001 }
        $result = Invoke-Check $dir
        Assert-Case 'unchanged-3001' ($result.Code -eq 0 -and $result.Output -match 'sdk/src/same\.rs:1: warning: 3001 lines exceeds the 3,000-line budget') $result.Output

        $dir = New-CaseRepo @{} @{ 'sdk/src/notes.txt' = 3001 }
        $result = Invoke-Check $dir
        Assert-Case 'non-rs-ignored' ($result.Code -eq 0 -and $result.Output -match 'rs line budget passed \(0 files, 0 warnings\)') $result.Output

        $dir = New-CaseRepo @{} @{ 'other/big.rs' = 3001 }
        $result = Invoke-Check $dir
        Assert-Case 'outside-sdk-src-ignored' ($result.Code -eq 0 -and $result.Output -match 'rs line budget passed \(0 files, 0 warnings\)') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/small.rs' = 10 } @{ 'sdk/src/small.rs' = 10 }
        $result = Invoke-Check $dir -Ref 'no-such-ref'
        Assert-Case 'invalid-baseline-ref' ($result.Code -eq 1 -and $result.Output -match "cannot resolve baseline ref 'no-such-ref'") $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/odbc/ffi/statement.rs' = 3001 } @{ 'sdk/src/odbc/ffi/statement.rs' = 3002 }
        $result = Invoke-Check $dir
        Assert-Case 'statement-growing' ($result.Code -eq 1 -and $result.Output -match 'sdk/src/odbc/ffi/statement\.rs:1: 3002 lines grew from 3001 at HEAD') $result.Output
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
$result = Invoke-Scan -Root $RepoRoot -Ref $BaselineRef
if ($result.InvalidRef) {
    Write-Output $result.Message
    exit 1
}
foreach ($finding in $result.Findings) {
    Write-Output ("{0}:1: {1}" -f $finding.Path, $finding.Message)
}
if ($result.Failures -gt 0) {
    Write-Host ("rs line budget failed ({0} files, {1} warnings, {2} failures)" -f $result.Files, $result.Warnings, $result.Failures)
    exit 1
}
Write-Host ("rs line budget passed ({0} files, {1} warnings)" -f $result.Files, $result.Warnings) -ForegroundColor Green
exit 0
