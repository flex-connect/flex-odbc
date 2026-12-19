# Offline guard: no secret or raw capture is committed to the public repository.
#
# Scans only two categories: every file under test-data/expected/** and any
# tracked or untracked non-ignored raw-capture file (SQL.LOG, *.dsn, .env, ...).
# Prints `path:line: <pattern-name>` and never the matched value. -SelfTest runs
# hermetic cases in a temp git repository.
param(
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$SecretPatterns = @(
    @{ Name = 'password-assignment'; Pattern = '(?i)\b(?:password|passwd|pwd)\s*=\s*[^;\s"'']+' },
    @{ Name = 'connection-string-keyword'; Pattern = '(?i)\b(?:driver|dsn|server|data\s+source|initial\s+catalog|database|uid|user\s+id|trusted_connection)\s*=' },
    @{ Name = 'bearer-token'; Pattern = '(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}' },
    @{ Name = 'api-key'; Pattern = '(?i)\b(?:api[_-]?key|access[_-]?token|refresh[_-]?token|id[_-]?token|auth[_-]?token|secret[_-]?key|client[_-]?secret)\s*[:=]\s*["'']?[A-Za-z0-9._~+/=-]{8,}' },
    @{ Name = 'private-key'; Pattern = '-----BEGIN (?:RSA |EC |OPENSSH |DSA |PGP )?PRIVATE KEY-----' },
    @{ Name = 'aws-access-key'; Pattern = '\bAKIA[0-9A-Z]{16}\b' },
    @{ Name = 'github-token'; Pattern = '\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b' },
    @{ Name = 'jwt'; Pattern = '\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b' }
)

$RawCapturePatterns = @(
    '(?i)^SQL\.LOG$',
    '(?i)\.SQL\.LOG$',
    '(?i)\.(?:dsn|udl|conn|connstr|connection|connectionstring|connection-string)$',
    '(?i)^\.env$',
    '(?i)^\.env\..+$'
)

$ExcludedRawCapturePrefixes = @('tools/sqlserver-baseline/', 'fuzz/corpus/')

$SourceDocExtensions = @(
    '.rs', '.cs', '.java', '.ps1', '.psm1', '.md', '.json', '.toml', '.yml',
    '.yaml', '.xml', '.csproj', '.sln', '.proto', '.lock', '.sh', '.bat',
    '.cmd', '.py', '.js', '.ts', '.mjs', '.cjs', '.html', '.css', '.sql',
    '.gitignore', '.gitattributes', '.editorconfig'
)

$EnvTemplateNames = @('.env.example', '.env.sample', '.env.template')

function Test-RawCaptureName {
    param([string]$Relative, [string]$Name)
    foreach ($prefix in $ExcludedRawCapturePrefixes) {
        if ($Relative.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { return $false }
    }
    foreach ($template in $EnvTemplateNames) {
        if ($Name -ieq $template) { return $false }
    }
    foreach ($pattern in $RawCapturePatterns) {
        if ([regex]::IsMatch($Name, $pattern)) { return $true }
    }
    $extMatch = [regex]::Match($Name, '(?i)^(?:dsn|connection-string|connectionstring)\.(.+)$')
    if ($extMatch.Success) {
        $extension = '.' + $extMatch.Groups[1].Value
        foreach ($excluded in $SourceDocExtensions) {
            if ($extension -ieq $excluded) { return $false }
        }
        return $true
    }
    return $false
}

function Get-RepoFiles {
    param([string]$Root)
    $inside = $false
    try {
        $probe = & git -C $Root rev-parse --is-inside-work-tree 2>$null
        if ($LASTEXITCODE -eq 0 -and (($probe -join '') -replace '\s', '') -eq 'true') {
            $inside = $true
        }
    } catch {
        $inside = $false
    }
    if ($inside) {
        $tracked = @(& git -C $Root ls-files 2>$null)
        $untracked = @(& git -C $Root ls-files --others --exclude-standard 2>$null)
        $all = @($tracked + $untracked | Where-Object { $_ } | ForEach-Object { $_.Replace('\', '/') } | Sort-Object -Unique)
        return ,$all
    }
    $skip = @('.git', 'target', '.local', '.worktrees', 'node_modules', 'bin', 'obj')
    $files = New-Object System.Collections.Generic.List[string]
    $rootFull = [System.IO.Path]::GetFullPath($Root)
    foreach ($item in Get-ChildItem -LiteralPath $rootFull -Recurse -File -Force) {
        $relative = [System.IO.Path]::GetRelativePath($rootFull, $item.FullName).Replace('\', '/')
        $segments = @($relative -split '/')
        $skipIt = $false
        for ($i = 0; $i -lt ($segments.Count - 1); $i++) {
            if ($skip -contains $segments[$i]) { $skipIt = $true; break }
        }
        if ($skipIt) { continue }
        $files.Add($relative)
    }
    return ,@($files | Sort-Object)
}

function Invoke-Scan {
    param([string]$Root)
    $rootFull = [System.IO.Path]::GetFullPath($Root)
    $files = Get-RepoFiles -Root $rootFull
    $findings = New-Object System.Collections.Generic.List[object]
    $scanned = 0
    foreach ($relative in $files) {
        $normalized = $relative.Replace('\', '/')
        $isExpected = $normalized.StartsWith('test-data/expected/', [System.StringComparison]::OrdinalIgnoreCase)
        $name = ($normalized -split '/')[-1]
        $isRaw = Test-RawCaptureName -Relative $normalized -Name $name
        if (-not $isExpected -and -not $isRaw) { continue }
        $full = Join-Path $rootFull $normalized
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { continue }
        $scanned++
        if ($isRaw) {
            $findings.Add([pscustomobject]@{ Path = $normalized; Line = 1; Name = 'raw-capture-file' })
        }
        $lines = @(Get-Content -LiteralPath $full -ErrorAction Stop)
        for ($i = 0; $i -lt $lines.Count; $i++) {
            $line = $lines[$i]
            foreach ($pattern in $SecretPatterns) {
                if ([regex]::IsMatch($line, $pattern.Pattern)) {
                    $findings.Add([pscustomobject]@{ Path = $normalized; Line = ($i + 1); Name = $pattern.Name })
                }
            }
        }
    }
    return [pscustomobject]@{ Findings = $findings; Scanned = $scanned }
}

function Invoke-SelfTest {
    $tempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-secrets-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null
    $pwshPath = (Get-Process -Id $PID).Path
    $script:SelfTestFailed = 0

    function New-CaseRepo {
        param([hashtable]$Files)
        $dir = Join-Path $tempRoot ('case-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        & git -C $dir init -q 2>$null | Out-Null
        foreach ($rel in $Files.Keys) {
            $full = Join-Path $dir $rel
            $parent = Split-Path -Parent $full
            if ($parent) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
            [System.IO.File]::WriteAllText($full, $Files[$rel], [System.Text.UTF8Encoding]::new($false))
        }
        & git -C $dir add -A 2>$null | Out-Null
        return $dir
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
        $dir = New-CaseRepo @{ 'test-data/expected/clean.json' = '{"token": 1, "message": "Data source name not found"}' }
        $result = Invoke-Check $dir
        Assert-Case 'clean-expected' ($result.Code -eq 0 -and $result.Output -match 'secret scan passed \(1 files\)') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = 'Password=hunter2' }
        $result = Invoke-Check $dir
        Assert-Case 'password-assignment' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: password-assignment' -and $result.Output -notmatch 'hunter2') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = 'Data Source=foo;UID=sa;PWD=bar' }
        $result = Invoke-Check $dir
        Assert-Case 'connection-string' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: connection-string-keyword' -and $result.Output -match 'test-data/expected/leak\.json:1: password-assignment' -and $result.Output -notmatch 'foo' -and $result.Output -notmatch 'bar') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = 'Authorization: Bearer abcdefghijklmnop' }
        $result = Invoke-Check $dir
        Assert-Case 'bearer-token' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: bearer-token' -and $result.Output -notmatch 'abcdefghijklmnop') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = '-----BEGIN PRIVATE KEY-----' }
        $result = Invoke-Check $dir
        Assert-Case 'private-key' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: private-key') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = ('ghp_' + ('a' * 20)) }
        $result = Invoke-Check $dir
        Assert-Case 'github-token' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: github-token' -and $result.Output -notmatch 'ghp_') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = 'api_key=abcdefgh1234' }
        $result = Invoke-Check $dir
        Assert-Case 'api-key' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: api-key' -and $result.Output -notmatch 'abcdefgh1234') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = 'AKIAABCDEFGHIJKLMNOP' }
        $result = Invoke-Check $dir
        Assert-Case 'aws-access-key' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: aws-access-key' -and $result.Output -notmatch 'AKIAABCDEFGHIJKLMNOP') $result.Output

        $dir = New-CaseRepo @{ 'test-data/expected/leak.json' = 'eyJabcdefghij.abcdefghij.abcdefghij' }
        $result = Invoke-Check $dir
        Assert-Case 'jwt' ($result.Code -eq 1 -and $result.Output -match 'test-data/expected/leak\.json:1: jwt' -and $result.Output -notmatch 'eyJabcdefghij') $result.Output

        $dir = New-CaseRepo @{ 'SQL.LOG' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-sql-log' ($result.Code -eq 1 -and $result.Output -match 'SQL\.LOG:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.dsn' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-dsn' ($result.Code -eq 1 -and $result.Output -match 'foo\.dsn:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ '.env' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-env' ($result.Code -eq 1 -and $result.Output -match '\.env:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'connection-string.txt' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-connection-string' ($result.Code -eq 1 -and $result.Output -match 'connection-string\.txt:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ '.env.local' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-env-local' ($result.Code -eq 1 -and $result.Output -match '\.env\.local:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.SQL.LOG' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-sql-log-suffix' ($result.Code -eq 1 -and $result.Output -match 'foo\.SQL\.LOG:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.udl' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-udl' ($result.Code -eq 1 -and $result.Output -match 'foo\.udl:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.conn' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-conn' ($result.Code -eq 1 -and $result.Output -match 'foo\.conn:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.connstr' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-connstr' ($result.Code -eq 1 -and $result.Output -match 'foo\.connstr:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.connection' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-connection' ($result.Code -eq 1 -and $result.Output -match 'foo\.connection:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.connectionstring' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-connectionstring' ($result.Code -eq 1 -and $result.Output -match 'foo\.connectionstring:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'foo.connection-string' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-connection-string-suffix' ($result.Code -eq 1 -and $result.Output -match 'foo\.connection-string:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'connectionstring.txt' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-connectionstring-ext' ($result.Code -eq 1 -and $result.Output -match 'connectionstring\.txt:1: raw-capture-file') $result.Output

        $dir = New-CaseRepo @{ 'dsn.ini' = 'DSN=foo' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-dsn-ini' ($result.Code -eq 1 -and $result.Output -match 'dsn\.ini:1: raw-capture-file' -and $result.Output -match 'dsn\.ini:1: connection-string-keyword') $result.Output

        $dir = New-CaseRepo @{ 'sdk/src/setup_engine/dsn.rs' = 'Password=secret' }
        $result = Invoke-Check $dir
        Assert-Case 'source-dsn-rs' ($result.Code -eq 0) $result.Output

        $dir = New-CaseRepo @{ '.gitignore' = "SQL.LOG`n"; 'SQL.LOG' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'ignored-sql-log' ($result.Code -eq 0) $result.Output

        $dir = New-CaseRepo @{ '.env.example' = 'hello' }
        $result = Invoke-Check $dir
        Assert-Case 'env-template' ($result.Code -eq 0) $result.Output

        $dir = New-CaseRepo @{ 'fuzz/corpus/config/connection-string' = 'DSN=flex-odbc Test;UID=user;PWD={pa}}ss}' }
        $result = Invoke-Check $dir
        Assert-Case 'fuzz-corpus' ($result.Code -eq 0) $result.Output

        $dir = New-CaseRepo @{ 'tools/sqlserver-baseline/Scenarios/Foo.cs' = "Password=secret`nPwd=secret" }
        $result = Invoke-Check $dir
        Assert-Case 'tools-baseline' ($result.Code -eq 0) $result.Output

        $dir = New-CaseRepo @{ 'docs/notes.md' = 'Password=secret' }
        $result = Invoke-Check $dir
        Assert-Case 'docs-notes' ($result.Code -eq 0) $result.Output

        $dir = New-CaseRepo @{ 'SQL.LOG' = 'PWD=secret' }
        $result = Invoke-Check $dir
        Assert-Case 'raw-sql-log-secret' ($result.Code -eq 1 -and $result.Output -match 'SQL\.LOG:1: raw-capture-file' -and $result.Output -match 'SQL\.LOG:1: password-assignment' -and $result.Output -notmatch 'secret') $result.Output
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
$unique = @($result.Findings | Sort-Object Path, Line, Name -Unique)
if ($unique.Count -gt 0) {
    foreach ($finding in $unique) {
        Write-Output ("{0}:{1}: {2}" -f $finding.Path, $finding.Line, $finding.Name)
    }
    exit 1
}
Write-Host ("secret scan passed ({0} files)" -f $result.Scanned) -ForegroundColor Green
exit 0
