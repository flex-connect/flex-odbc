# Offline guard: agent-facing docs must agree with the repository.
#
# Scans CLAUDE.md, .claude/agents/*.md, .claude/rules/*.md,
# .claude/commands/**/*.md, .claude/skills/**/*.md,
# docs/developer/ai-assisted-development.md, and docs/developer/queue-*.md for:
#   1. scripts/*.ps1 paths that exist;
#   2. -FlagName parameters declared by that script (or common parameters);
#   3. backticked repo-relative paths that exist;
#   4. quoted CI job names that exist in .github/workflows/*.yml.
#
# Oversized rule files (over 15 KB) and CLAUDE.md (over 12 KB) are always
# findings.
#
# Findings print as `path:line: message` and exit 1; a clean run prints a
# one-line summary and exits 0. -SelfTest runs hermetic cases in a temp repo.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$script:ScriptParamCache = @{}
$script:Findings = New-Object System.Collections.Generic.List[object]
$script:GitIgnoredCache = @{}
$script:PendingBacktickedPaths = New-Object System.Collections.Generic.List[object]

function Reset-DocCheckCaches {
    $script:GitIgnoredCache = @{}
    $script:PendingBacktickedPaths = New-Object System.Collections.Generic.List[object]
}

function Add-Finding {
    param([string]$File, [int]$Line, [string]$Message)

    $script:Findings.Add([pscustomobject]@{ File = $File; Line = $Line; Message = $Message })
}

function Get-ScanFiles {
    param([string]$Root)

    $files = New-Object System.Collections.Generic.List[string]
    $claude = Join-Path $Root 'CLAUDE.md'
    if (Test-Path -LiteralPath $claude -PathType Leaf) {
        $files.Add('CLAUDE.md')
    }
    foreach ($directory in @('.claude/agents', '.claude/rules')) {
        $full = Join-Path $Root $directory
        if (-not (Test-Path -LiteralPath $full -PathType Container)) { continue }
        foreach ($item in Get-ChildItem -LiteralPath $full -File -Filter '*.md') {
            $files.Add(($directory + '/' + $item.Name))
        }
    }
    foreach ($directory in @('.claude/commands', '.claude/skills')) {
        $full = Join-Path $Root $directory
        if (-not (Test-Path -LiteralPath $full -PathType Container)) { continue }
        foreach ($item in Get-ChildItem -LiteralPath $full -Recurse -File -Filter '*.md') {
            $relative = [System.IO.Path]::GetRelativePath($Root, $item.FullName) -replace '\\', '/'
            $files.Add($relative)
        }
    }
    $ai = Join-Path $Root 'docs/developer/ai-assisted-development.md'
    if (Test-Path -LiteralPath $ai -PathType Leaf) {
        $files.Add('docs/developer/ai-assisted-development.md')
    }
    $docs = Join-Path $Root 'docs/developer'
    if (Test-Path -LiteralPath $docs -PathType Container) {
        foreach ($item in Get-ChildItem -LiteralPath $docs -File -Filter 'queue-*.md') {
            $files.Add(('docs/developer/' + $item.Name))
        }
    }
    return ,@($files | Sort-Object)
}

function Get-ScriptParameters {
    param([string]$ScriptPath)

    if ($script:ScriptParamCache.ContainsKey($ScriptPath)) {
        return $script:ScriptParamCache[$ScriptPath]
    }

    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile($ScriptPath, [ref]$tokens, [ref]$errors)
    $params = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    $cmdletBinding = $false
    $supportsShouldProcess = $false
    if ($null -ne $ast.ParamBlock) {
        foreach ($parameter in $ast.ParamBlock.Parameters) {
            $name = $parameter.Name.VariablePath.UserPath
            if ($name) {
                [void]$params.Add($name.TrimStart('$'))
            }
        }
        foreach ($attribute in $ast.ParamBlock.Attributes) {
            if ($attribute -isnot [System.Management.Automation.Language.AttributeAst]) { continue }
            if ($attribute.TypeName.Name -notmatch '(^|\.)CmdletBinding$') { continue }
            $cmdletBinding = $true
            $attributeText = $attribute.Extent.Text
            if ($attributeText -match '(?i)SupportsShouldProcess' -and
                $attributeText -notmatch '(?i)SupportsShouldProcess\s*=\s*\$?false') {
                $supportsShouldProcess = $true
            }
        }
    }
    if ($cmdletBinding) {
        foreach ($common in @(
                'Verbose', 'Debug', 'ErrorAction', 'WarningAction', 'InformationAction',
                'ProgressAction', 'ErrorVariable', 'WarningVariable', 'InformationVariable',
                'OutVariable', 'OutBuffer', 'PipelineVariable')) {
            [void]$params.Add($common)
        }
        if ($supportsShouldProcess) {
            [void]$params.Add('WhatIf')
            [void]$params.Add('Confirm')
        }
    }
    $info = [pscustomobject]@{
        Params               = $params
        CmdletBinding        = $cmdletBinding
        SupportsShouldProcess = $supportsShouldProcess
    }
    $script:ScriptParamCache[$ScriptPath] = $info
    return $info
}

function Get-WorkflowJobNames {
    param([string]$Root)

    $names = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    $workflowDir = Join-Path $Root '.github/workflows'
    if (-not (Test-Path -LiteralPath $workflowDir -PathType Container)) {
        return ,$names
    }
    foreach ($file in Get-ChildItem -LiteralPath $workflowDir -File -Filter '*.yml') {
        $inJobs = $false
        foreach ($line in Get-Content -LiteralPath $file.FullName) {
            if ($line -match '^jobs:\s*(?:#.*)?$') {
                $inJobs = $true
                continue
            }
            if ($inJobs -and $line -match '^\S') {
                $inJobs = $false
            }
            if (-not $inJobs) { continue }
            if ($line -match '^  ([A-Za-z0-9_-]+):\s*(?:#.*)?$') {
                [void]$names.Add($Matches[1])
            } elseif ($line -match '^    name:\s*(.+?)\s*$') {
                $value = $Matches[1].Trim()
                if ($value -match '^"(.*)"$') {
                    $value = $Matches[1]
                } elseif ($value -match "^'(.*)'$") {
                    $value = $Matches[1]
                }
                [void]$names.Add($value)
            }
        }
    }
    return ,$names
}

function Test-GitIgnored {
    param([string]$Root, [string]$Path)

    $key = "$Root`0$Path"
    if ($script:GitIgnoredCache.ContainsKey($key)) {
        return [bool]$script:GitIgnoredCache[$key]
    }
    $ignored = $false
    try {
        & git -C $Root check-ignore -q -- $Path 2>$null
        $ignored = ($LASTEXITCODE -eq 0)
    } catch {
        $ignored = $false
    }
    $script:GitIgnoredCache[$key] = $ignored
    return $ignored
}

# Resolve many missing candidates in one git process. Exit 0 means at least one
# path is ignored, 1 means none, and 128 or any spawn failure means none.
function Resolve-GitIgnoredBatch {
    param([string]$Root, [string[]]$Paths)

    $missing = @($Paths |
        Where-Object { -not $script:GitIgnoredCache.ContainsKey("$Root`0$_") } |
        Sort-Object -Unique)
    if ($missing.Count -eq 0) { return }

    $ignoredPaths = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    try {
        $psi = [System.Diagnostics.ProcessStartInfo]::new('git')
        $psi.ArgumentList.Add('-C')
        $psi.ArgumentList.Add($Root)
        $psi.ArgumentList.Add('check-ignore')
        $psi.ArgumentList.Add('--stdin')
        $psi.ArgumentList.Add('-z')
        $psi.RedirectStandardInput = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $proc = [System.Diagnostics.Process]::Start($psi)
        $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
        $stderrTask = $proc.StandardError.ReadToEndAsync()
        $bytes = [System.Text.Encoding]::UTF8.GetBytes((($missing -join "`0") + "`0"))
        $proc.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
        $proc.StandardInput.Close()
        $proc.WaitForExit()
        $stdout = $stdoutTask.GetAwaiter().GetResult()
        $null = $stderrTask.GetAwaiter().GetResult()
        if ($proc.ExitCode -eq 0 -and $stdout) {
            foreach ($entry in ($stdout -split "`0")) {
                if ($entry) {
                    [void]$ignoredPaths.Add(($entry -replace '\\', '/'))
                }
            }
        }
    } catch {
        $ignoredPaths.Clear()
    }
    foreach ($path in $missing) {
        $script:GitIgnoredCache["$Root`0$path"] = $ignoredPaths.Contains(($path -replace '\\', '/'))
    }
}

function Test-Flag {
    param([string]$File, [int]$Line, [string]$Script, [string]$Flag)

    $info = Get-ScriptParameters -ScriptPath (Join-Path $RepoRoot $Script)
    $name = $Flag.Substring(1)
    if ($info.Params.Contains($name)) { return }
    Add-Finding -File $File -Line $Line -Message ("unknown parameter {0} for {1}" -f $Flag, $Script)
}

function Test-BacktickedPath {
    param([string]$File, [int]$Line, [string]$Token)

    $normalized = $Token -replace '\\', '/'
    if ($normalized.StartsWith('./')) {
        $normalized = $normalized.Substring(2)
    }
    $normalized = $normalized -replace ':\d+(?:-\d+)?$', ''

    $prefixes = @(
        'sdk/', 'crates/', 'setup/', 'test-harness/', 'samples/', 'tools/',
        'docs/', 'scripts/', 'proto/', 'config/', 'test-data/', '.github/',
        '.claude/', 'fuzz/'
    )
    $exact = @(
        'CLAUDE.md', 'DEVELOPMENT.md', 'BUILD.md', 'README.md', 'Cargo.toml',
        'deny.toml', 'rust-toolchain.toml'
    )
    $isCandidate = $false
    foreach ($prefix in $prefixes) {
        if ($normalized.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            $isCandidate = $true
            break
        }
    }
    if (-not $isCandidate -and ($exact -contains $normalized)) {
        $isCandidate = $true
    }
    if (-not $isCandidate) { return }
    # Most candidates exist; checking the filesystem first avoids spawning git
    # for every backticked path.
    if (Test-Path -LiteralPath (Join-Path $RepoRoot $normalized)) { return }
    if ($normalized -match '[<>*${}]' -or $normalized.Contains('..')) { return }
    if ($normalized -like '.local/*' -or $normalized -like 'target/*' -or $normalized -like '.worktrees/*') { return }

    $segments = @($normalized -split '/')
    foreach ($segment in $segments) {
        if ($segment -match '(YYYY|NNNN|MMMM)') { return }
    }
    $last = $segments[$segments.Count - 1]
    $hasShape = ($last.Contains('.') -or $normalized.EndsWith('/') -or $segments.Count -le 2)
    if (-not $hasShape) { return }

    $script:PendingBacktickedPaths.Add([pscustomobject]@{
            File = $File
            Line = $Line
            Path = $normalized
        })
}

function Invoke-Scan {
    param([string]$Root)

    Reset-DocCheckCaches
    $scanFiles = Get-ScanFiles -Root $Root
    $workflowJobs = Get-WorkflowJobNames -Root $Root

    foreach ($relative in $scanFiles) {
        $fullPath = Join-Path $Root $relative
        $lines = @(Get-Content -LiteralPath $fullPath)
        $inFence = $false
        $fenceMarker = ''
        for ($index = 0; $index -lt $lines.Count; $index++) {
            $line = $lines[$index]
            $lineNumber = $index + 1
            $trimmed = $line.TrimStart()
            if ($trimmed -match '^(```|~~~)') {
                if (-not $inFence) {
                    $inFence = $true
                    $fenceMarker = $trimmed.Substring(0, 3)
                } elseif ($trimmed.StartsWith($fenceMarker)) {
                    $inFence = $false
                    $fenceMarker = ''
                }
                continue
            }

            # Rule 1 and Rule 2: script paths anywhere in the line.
            $scriptMatches = [regex]::Matches($line, '(?:\.\\)?scripts[\\/][A-Za-z0-9_.-]+\.ps1')
            $inlineSpans = [regex]::Matches($line, '`([^`]+)`')
            foreach ($match in $scriptMatches) {
                $rawToken = $match.Value
                if ($rawToken.Contains('...')) { continue }
                $normalized = $rawToken -replace '\\', '/'
                if ($normalized.StartsWith('./')) {
                    $normalized = $normalized.Substring(2)
                }
                if (-not (Test-Path -LiteralPath (Join-Path $Root $normalized) -PathType Leaf)) {
                    Add-Finding -File $relative -Line $lineNumber -Message ("script not found: {0}" -f $normalized)
                    continue
                }

                if (-not $line.TrimStart().StartsWith('#')) {
                    $afterStart = $match.Index + $match.Length
                    $afterEnd = $line.Length
                    foreach ($spanMatch in $inlineSpans) {
                        if ($match.Index -ge $spanMatch.Index -and
                            $match.Index -lt ($spanMatch.Index + $spanMatch.Length)) {
                            # Stop at the closing backtick of the span holding the script path:
                            # flags in a later backtick span on the same line (for example
                            # `claude -p`) are not parameters of this script.
                            $afterEnd = $spanMatch.Index + $spanMatch.Length - 1
                            break
                        }
                    }
                    foreach ($other in $scriptMatches) {
                        if ($other.Index -gt $match.Index) {
                            $afterEnd = [Math]::Min($afterEnd, $other.Index)
                            break
                        }
                    }
                    if ($afterEnd -gt $afterStart) {
                        $after = $line.Substring($afterStart, $afterEnd - $afterStart)
                        foreach ($flagMatch in [regex]::Matches($after, '(?<![\w-])-[A-Za-z][A-Za-z0-9]*')) {
                            Test-Flag -File $relative -Line $lineNumber -Script $normalized -Flag $flagMatch.Value
                        }
                    }
                }

                if ($inFence) {
                    $previous = $line
                    $nextIndex = $index + 1
                    while ($nextIndex -lt $lines.Count -and $previous.TrimEnd().EndsWith('`')) {
                        $continuation = $lines[$nextIndex]
                        if ($continuation.TrimStart() -match '^(```|~~~)') { break }
                        if (-not $continuation.TrimStart().StartsWith('#')) {
                            foreach ($flagMatch in [regex]::Matches($continuation, '(?<![\w-])-[A-Za-z][A-Za-z0-9]*')) {
                                Test-Flag -File $relative -Line ($nextIndex + 1) -Script $normalized -Flag $flagMatch.Value
                            }
                        }
                        $previous = $continuation
                        $nextIndex++
                    }
                }
            }

            if ($inFence) { continue }

            # Rule 3: inline single-backtick spans.
            foreach ($spanMatch in [regex]::Matches($line, '`([^`]+)`')) {
                $span = $spanMatch.Groups[1].Value
                foreach ($token in ($span -split '\s+')) {
                    if (-not $token) { continue }
                    Test-BacktickedPath -File $relative -Line $lineNumber -Token $token
                }
            }

            # Rule 4: quoted CI job names.
            foreach ($jobMatch in [regex]::Matches($line, '`([^`]+)`\s+jobs?\b')) {
                $name = $jobMatch.Groups[1].Value
                if (-not $workflowJobs.Contains($name)) {
                    Add-Finding -File $relative -Line $lineNumber -Message ("unknown CI job: {0}" -f $name)
                }
            }
        }
    }
    if ($script:PendingBacktickedPaths.Count -gt 0) {
        $pendingPaths = @($script:PendingBacktickedPaths | ForEach-Object { $_.Path } | Sort-Object -Unique)
        Resolve-GitIgnoredBatch -Root $Root -Paths $pendingPaths
        foreach ($pending in $script:PendingBacktickedPaths) {
            if (Test-GitIgnored -Root $Root -Path $pending.Path) { continue }
            Add-Finding -File $pending.File -Line $pending.Line -Message ("path not found: {0}" -f $pending.Path)
        }
    }
    # Size budget: CLAUDE.md must stay within 12 KB; rule files within 15 KB.
    # An oversized rule file is always a finding.
    $claudePath = Join-Path $Root 'CLAUDE.md'
    if (Test-Path -LiteralPath $claudePath -PathType Leaf) {
        $claudeBytes = (Get-Item -LiteralPath $claudePath).Length
        if ($claudeBytes -gt 12288) {
            Add-Finding -File 'CLAUDE.md' -Line 1 -Message ("{0} bytes exceeds the 12 KB budget (12288 bytes)" -f $claudeBytes)
        }
    }
    $rulesDir = Join-Path $Root '.claude/rules'
    if (Test-Path -LiteralPath $rulesDir -PathType Container) {
        foreach ($item in Get-ChildItem -LiteralPath $rulesDir -File -Filter '*.md') {
            $ruleBytes = (Get-Item -LiteralPath $item.FullName).Length
            if ($ruleBytes -le 15360) { continue }
            $relative = '.claude/rules/' + $item.Name
            Add-Finding -File $relative -Line 1 -Message ("{0} bytes exceeds the 15 KB rule-file budget (15360 bytes)" -f $ruleBytes)
        }
    }
    return $scanFiles.Count
}

function Invoke-SelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-agent-docs-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path

    function New-CaseRepo {
        param([hashtable]$Files)
        $dir = Join-Path $tempRoot ('case-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        & git -C $dir init -q 2>$null | Out-Null
        foreach ($rel in $Files.Keys) {
            $full = Join-Path $dir $rel
            $parent = Split-Path -Parent $full
            if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            Set-Content -LiteralPath $full -Value $Files[$rel] -Encoding utf8
        }
        return $dir
    }

    function Invoke-Check {
        param([string]$Dir)
        Reset-DocCheckCaches
        $invokeArgs = @('-NoProfile', '-NonInteractive', '-File', $PSCommandPath, '-RepoRoot', $Dir)
        $output = & $pwshPath @invokeArgs 2>&1 | Out-String
        return [pscustomobject]@{ Code = $LASTEXITCODE; Output = $output }
    }

    function Write-ExactFile {
        param([string]$Dir, [string]$Relative, [int]$Bytes)
        $full = Join-Path $Dir $Relative
        $parent = Split-Path -Parent $full
        if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
        $content = ''
        if ($Bytes -gt 0) { $content = ('a' * $Bytes) }
        [System.IO.File]::WriteAllText($full, $content, [System.Text.UTF8Encoding]::new($false))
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

    $script:SelfTestFailed = 0
    $withParams = @'
[CmdletBinding()]
param(
    [switch]$Declared,
    [string]$Name = ''
)
'@
    $withShouldProcess = @'
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [switch]$Flag
)
'@

    try {
        # missing script
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'Run `.\scripts\missing.ps1`.' }
        $result = Invoke-Check $dir
        Assert-Case 'missing-script' ($result.Code -eq 1 -and $result.Output -match 'CLAUDE\.md:1: script not found: scripts/missing\.ps1') $result.Output

        # invalid flag
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1 -Bogus`.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'invalid-flag' ($result.Code -eq 1 -and $result.Output -match 'unknown parameter -Bogus for scripts/with-params\.ps1') $result.Output

        # declared flag
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1 -Declared`.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'declared-flag' ($result.Code -eq 0) $result.Output

        # common parameter on [CmdletBinding()]
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1 -Verbose`.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'common-parameter' ($result.Code -eq 0) $result.Output

        # -WhatIf on SupportsShouldProcess
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-shouldprocess.ps1 -WhatIf`.'
            'scripts/with-shouldprocess.ps1' = $withShouldProcess
        }
        $result = Invoke-Check $dir
        Assert-Case 'whatif-shouldprocess' ($result.Code -eq 0) $result.Output

        # -WhatIf on a script without SupportsShouldProcess
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1 -WhatIf`.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'whatif-no-shouldprocess' ($result.Code -eq 1 -and $result.Output -match 'unknown parameter -WhatIf for scripts/with-params\.ps1') $result.Output

        # case-insensitive flag
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1 -declared`.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'case-insensitive-flag' ($result.Code -eq 0) $result.Output

        # missing backticked path
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'See `docs/missing.md`.' }
        $result = Invoke-Check $dir
        Assert-Case 'missing-backticked-path' ($result.Code -eq 1 -and $result.Output -match 'path not found: docs/missing\.md') $result.Output

        # existing path
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'See `docs/existing.md`.'
            'docs/existing.md' = 'ok'
        }
        $result = Invoke-Check $dir
        Assert-Case 'existing-path' ($result.Code -eq 0) $result.Output

        # ignored path (exists, so the filesystem check short-circuits it)
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'See `docs/ignored.md`.'
            '.gitignore' = "docs/ignored.md`n"
            'docs/ignored.md' = 'ignored'
        }
        $result = Invoke-Check $dir
        Assert-Case 'ignored-path' ($result.Code -eq 0) $result.Output

        # missing ignored path (absent file, resolved by the batched check-ignore)
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'See `docs/ignored-missing.md`.'
            '.gitignore' = "docs/ignored-missing.md`n"
        }
        $result = Invoke-Check $dir
        Assert-Case 'missing-ignored-path' ($result.Code -eq 0) $result.Output

        # batched missing candidates: duplicates, a second missing path, and an
        # ignored missing path are resolved in one check-ignore invocation.
        $dir = New-CaseRepo @{
            'CLAUDE.md' = "See ``docs/missing-a.md``.`nAlso ``docs/missing-a.md``, ``docs/missing-b.md``, and ``docs/ignored-missing.md``."
            '.gitignore' = "docs/ignored-missing.md`n"
        }
        $result = Invoke-Check $dir
        Assert-Case 'missing-multi-path' (
            $result.Code -eq 1 -and
            $result.Output -match 'CLAUDE\.md:1: path not found: docs/missing-a\.md' -and
            $result.Output -match 'CLAUDE\.md:2: path not found: docs/missing-a\.md' -and
            $result.Output -match 'CLAUDE\.md:2: path not found: docs/missing-b\.md' -and
            $result.Output -notmatch 'ignored-missing'
        ) $result.Output

        # placeholder path
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'See `docs/<name>.md`.' }
        $result = Invoke-Check $dir
        Assert-Case 'placeholder-path' ($result.Code -eq 0) $result.Output

        # missing job name
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'The `No Such Job` job runs.' }
        $result = Invoke-Check $dir
        Assert-Case 'missing-job' ($result.Code -eq 1 -and $result.Output -match 'unknown CI job: No Such Job') $result.Output

        # ci.yml job name and id
        $ciDoc = @'
The `Unit tests` job runs.
The `unit_tests` job runs.
'@
        $dir = New-CaseRepo @{
            'CLAUDE.md' = $ciDoc
            '.github/workflows/ci.yml' = "name: CI`njobs:`n  unit_tests:`n    name: Unit tests`n    runs-on: windows-latest`n"
        }
        $result = Invoke-Check $dir
        Assert-Case 'ci-job' ($result.Code -eq 0) $result.Output

        # codeql.yml job name
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'The `Analyze Rust` job runs.'
            '.github/workflows/codeql.yml' = "name: CodeQL`njobs:`n  analyze:`n    name: Analyze Rust`n    runs-on: windows-latest`n"
        }
        $result = Invoke-Check $dir
        Assert-Case 'codeql-job' ($result.Code -eq 0) $result.Output

        # non-candidate relative fragment
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'See `convert/parameter.rs`.' }
        $result = Invoke-Check $dir
        Assert-Case 'non-candidate-fragment' ($result.Code -eq 0) $result.Output

        # slash-separated stage list
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'The `setup/fixture/coder/review/delivery` stages.' }
        $result = Invoke-Check $dir
        Assert-Case 'slash-stage-list' ($result.Code -eq 0) $result.Output

        # flag in prose with no script path
        $dir = New-CaseRepo @{ 'CLAUDE.md' = 'Use -Bogus in prose.' }
        $result = Invoke-Check $dir
        Assert-Case 'flag-in-prose' ($result.Code -eq 0) $result.Output

        # flag on a fenced continuation line
        $fenced = @'
```powershell
.\scripts\with-params.ps1 `
    -Bogus
```
'@
        $dir = New-CaseRepo @{
            'CLAUDE.md' = $fenced
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'fenced-continuation' ($result.Code -eq 1 -and $result.Output -match 'CLAUDE\.md:3: unknown parameter -Bogus for scripts/with-params\.ps1') $result.Output

        # flag in a backticked span with the script path
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1 -Bogus` now.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'flag-in-backticked-span' ($result.Code -eq 1 -and $result.Output -match 'unknown parameter -Bogus for scripts/with-params\.ps1') $result.Output

        # flag in a later backtick span on the same line is not a parameter of the script
        $dir = New-CaseRepo @{
            'CLAUDE.md' = 'Run `.\scripts\with-params.ps1` and `claude -p` now.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'flag-in-later-span' ($result.Code -eq 0) $result.Output

        # .claude/commands/**/*.md is scanned
        $dir = New-CaseRepo @{ '.claude/commands/foo.md' = 'Run `.\scripts\missing.ps1`.' }
        $result = Invoke-Check $dir
        Assert-Case 'scan-commands' ($result.Code -eq 1 -and $result.Output -match '\.claude/commands/foo\.md:1: script not found: scripts/missing\.ps1') $result.Output

        # .claude/skills/**/*.md is scanned recursively and flags are validated
        $dir = New-CaseRepo @{
            '.claude/skills/bar/SKILL.md' = 'Run `.\scripts\with-params.ps1 -Bogus`.'
            'scripts/with-params.ps1' = $withParams
        }
        $result = Invoke-Check $dir
        Assert-Case 'scan-skills' ($result.Code -eq 1 -and $result.Output -match '\.claude/skills/bar/SKILL\.md:1: unknown parameter -Bogus for scripts/with-params\.ps1') $result.Output

        # placeholder tokens are skipped by the backticked-path rule
        $dir = New-CaseRepo @{
            '.claude/skills/bar/SKILL.md' = 'See `docs/tracking/items/YYYY-MM/<id>.md` and `docs/adr/grill-notes/NNNN-MMMM-grill-notes.md`.'
        }
        $result = Invoke-Check $dir
        Assert-Case 'placeholder-tokens' ($result.Code -eq 0) $result.Output

        # size budget: CLAUDE.md at exactly 12,288 bytes passes
        $dir = New-CaseRepo @{}
        Write-ExactFile $dir 'CLAUDE.md' 12288
        $result = Invoke-Check $dir
        Assert-Case 'claude-12288' ($result.Code -eq 0) $result.Output

        # size budget: CLAUDE.md at 12,289 bytes fails
        $dir = New-CaseRepo @{}
        Write-ExactFile $dir 'CLAUDE.md' 12289
        $result = Invoke-Check $dir
        Assert-Case 'claude-12289' ($result.Code -eq 1 -and $result.Output -match 'CLAUDE\.md:1: 12289 bytes exceeds the 12 KB budget \(12288 bytes\)') $result.Output

        # size budget: rule file at exactly 15,360 bytes passes with no warning
        $dir = New-CaseRepo @{}
        Write-ExactFile $dir '.claude/rules/big.md' 15360
        $result = Invoke-Check $dir
        Assert-Case 'rule-15360' ($result.Code -eq 0) $result.Output

        # size budget: an oversized rule file fails even while odbc-behavior.md exists
        $dir = New-CaseRepo @{}
        Write-ExactFile $dir '.claude/rules/odbc-behavior.md' 100
        Write-ExactFile $dir '.claude/rules/big.md' 15361
        $result = Invoke-Check $dir
        Assert-Case 'rule-15361-with-old-file' ($result.Code -eq 1 -and $result.Output -match '\.claude/rules/big\.md:1: 15361 bytes exceeds the 15 KB rule-file budget \(15360 bytes\)') $result.Output

        # size budget: rule file at 15,361 bytes fails once the split is applied
        $dir = New-CaseRepo @{}
        Write-ExactFile $dir '.claude/rules/big.md' 15361
        $result = Invoke-Check $dir
        Assert-Case 'rule-15361-split' ($result.Code -eq 1 -and $result.Output -match '\.claude/rules/big\.md:1: 15361 bytes exceeds the 15 KB rule-file budget \(15360 bytes\)') $result.Output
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
$fileCount = Invoke-Scan -Root $RepoRoot
$unique = @($script:Findings | Sort-Object File, Line, Message -Unique)
if ($unique.Count -gt 0) {
    foreach ($finding in $unique) {
        Write-Output ("{0}:{1}: {2}" -f $finding.File, $finding.Line, $finding.Message)
    }
    exit 1
}
Write-Host ("agent docs check passed ({0} files)" -f $fileCount) -ForegroundColor Green
exit 0
