# Run the handoff gate: formatting, lint, and the full test script.
#
# A documentation-only change (only docs/ and *.md outside the tooling
# directories, minus docs files that Rust tests read at runtime) skips all
# three: it cannot change the Rust build or the test surface.
#
# After a green full gate, a later run whose only change since that green
# tree is documentation reuses the earlier Rust result. The cache keys the
# last green commit and tree; any non-doc path, including a Rust-read doc,
# forces the full gate.
#
# When a queue task id is known (-TaskId, $env:FLEX_ODBC_QUEUE_TASK, or the
# claimed task whose branch is checked out), the tracking check covers only
# that task's items. CI on main keeps the full docs check.
#
# test.ps1 runs with -Parallel by default because the handoff gate is the
# longest local step. Pass -Sequential for the canonical sequential run, for
# example to confirm a parallel failure.
#
# -Security adds the offline-by-default dependency scan (`cargo deny check`).
# It runs even for a docs-only change; the default gate stays offline.
#
# -SelfTest runs the hermetic docs-only, reuse, and task-id cases.
param(
    [string]$Base = 'main',
    [switch]$Sequential,
    [switch]$Security,
    [int]$Throttle = 4,
    [string]$TaskId = '',
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot

function Write-StageTiming([string]$Stage, $Timer) {
    if ($null -eq $Timer) { return }
    $Timer.Stop()
    $total = [int][Math]::Round($Timer.Elapsed.TotalSeconds)
    $minutes = [int][Math]::Floor($total / 60)
    $seconds = $total % 60
    Write-Host ('[timing] {0} {1:00}:{2:00} ({3}s)' -f $Stage, $minutes, $seconds, $total)
}

function Get-MergeBase {
    param([string]$RepoRoot, [string]$Base)

    $mergeBase = [string](git -C $RepoRoot merge-base $Base HEAD)
    if ($LASTEXITCODE -ne 0 -or -not $mergeBase) {
        throw "git merge-base $Base HEAD failed; pass -Base with the branch point."
    }
    return ($mergeBase -split "`n")[0].Trim()
}

function Get-ChangedPaths {
    param([string]$RepoRoot, [string]$MergeBase)

    $paths = @()
    $paths += git -C $RepoRoot diff --name-only --no-renames $MergeBase HEAD
    $paths += git -C $RepoRoot diff --name-only --no-renames
    $paths += git -C $RepoRoot diff --name-only --no-renames --cached
    $paths += git -C $RepoRoot ls-files --others --exclude-standard
    return @($paths | Where-Object { $_ } | Sort-Object -Unique)
}

function Get-ChangedPathsSince {
    param([string]$RepoRoot, [string]$SinceCommit)

    $paths = @()
    $paths += git -C $RepoRoot diff --name-only --no-renames $SinceCommit HEAD
    $paths += git -C $RepoRoot diff --name-only --no-renames
    $paths += git -C $RepoRoot diff --name-only --no-renames --cached
    $paths += git -C $RepoRoot ls-files --others --exclude-standard
    return @($paths | Where-Object { $_ } | Sort-Object -Unique)
}

# Paths that differ between a tested tree and the current working tree,
# including staged, unstaged, and untracked non-ignored files.
function Get-ChangedPathsSinceTree {
    param([string]$RepoRoot, [string]$SinceTree)

    $paths = @()
    $paths += git -C $RepoRoot diff --name-only --no-renames $SinceTree
    $paths += git -C $RepoRoot ls-files --others --exclude-standard
    return @($paths | Where-Object { $_ } | Sort-Object -Unique)
}

function Test-RustSurfaceDoc([string]$Normalized) {
    # Rust tests read these files at runtime. A change is a test-surface
    # change, not a docs-only skip. Keep in sync with Get-TriageGatePlan.
    $exact = @(
        'docs/developer/sidecar-guide.md',
        'docs/developer/grpc-deployment.md',
        'docs/adr/0003-odbc-object-model.md',
        'docs/adr/0005-dsn-setup-dialog.md',
        'docs/adr/0007-grpc-transport.md',
        'docs/adr/0007-grpc-transport-grill-notes.md',
        'docs/adr/0023-server-sdk-router.md',
        'docs/agent-changes/gitattributes-agent-dir-normalize.md',
        'docs/deferred.md',
        'docs/deferred/open.md',
        'AGENTS.md',
        'CONTRIBUTING.md'
    )
    if ($exact -contains $Normalized) { return $true }
    return [bool]($Normalized -like 'docs/deferred/archive/*')
}

function Test-DocsOnly {
    param([string[]]$Paths)

    if ($Paths.Count -eq 0) { return $false }
    foreach ($path in $Paths) {
        $normalized = $path -replace '\\', '/'
        if ($normalized -like 'docs/*') {
            if (Test-RustSurfaceDoc $normalized) { return $false }
            continue
        }
        # Tooling and configuration are code even when they hold markdown.
        if ($normalized -like '.claude/*' -or
            $normalized -eq 'CLAUDE.md' -or
            $normalized -like 'config/*' -or
            $normalized -like 'scripts/*' -or
            $normalized -like '.github/*') {
            return $false
        }
        if ($normalized -like '*.md') {
            if (Test-RustSurfaceDoc $normalized) { return $false }
            continue
        }
        return $false
    }
    return $true
}

function Test-WriteDocsOnlyGateCache($Reuse, $Cache) {
    if ([bool]$Reuse.Reuse) { return $true }
    if ($null -ne $Cache -and [bool]$Cache.rust) { return $false }
    return $true
}

function Get-GateCachePath([string]$RepoRoot) {
    return (Join-Path $RepoRoot '.local\gate-last-green.json')
}

function Read-GateCache([string]$RepoRoot) {
    $path = Get-GateCachePath $RepoRoot
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    try {
        return (Get-Content -LiteralPath $path -Raw | ConvertFrom-Json)
    } catch {
        return $null
    }
}

function Write-GateCache {
    param(
        [string]$RepoRoot,
        [string]$Commit,
        [string]$Tree,
        [bool]$RustRan,
        [bool]$Sequential
    )

    $dir = Join-Path $RepoRoot '.local'
    if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }
    $payload = [ordered]@{
        commit     = $Commit
        tree       = $Tree
        rust       = $RustRan
        sequential = $Sequential
        at         = [DateTime]::UtcNow.ToString('o')
    }
    $json = $payload | ConvertTo-Json -Compress
    [System.IO.File]::WriteAllText((Get-GateCachePath $RepoRoot), $json, [System.Text.UTF8Encoding]::new($false))
}

# The tree id of the working tree (HEAD plus tracked and untracked non-ignored
# changes), computed through a temporary index so the real index is untouched.
# Empty string means the tree could not be computed; callers fail closed.
function Get-WorkingTreeId([string]$RepoRoot) {
    if (-not $RepoRoot) { return '' }
    $tempIndex = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-gate-index-' + [guid]::NewGuid().ToString('N'))
    $savedIndex = $env:GIT_INDEX_FILE
    try {
        $env:GIT_INDEX_FILE = $tempIndex
        & git -C $RepoRoot read-tree HEAD 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { return '' }
        & git -C $RepoRoot add -A 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { return '' }
        $tree = ([string](@(& git -C $RepoRoot write-tree 2>$null) | Select-Object -First 1) ?? '').Trim()
        return $tree
    } catch {
        return ''
    } finally {
        if ($null -eq $savedIndex) {
            Remove-Item Env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
        } else {
            $env:GIT_INDEX_FILE = $savedIndex
        }
        Remove-Item -LiteralPath $tempIndex -Force -ErrorAction SilentlyContinue
    }
}

function Get-GateReuseDecision {
    param(
        $Cache,
        [string]$CurrentCommit,
        [string]$CurrentTree,
        [string[]]$SincePaths,
        [bool]$Sequential,
        [bool]$BranchDocsOnly
    )

    if ($BranchDocsOnly) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $true; Reason = 'docs-only branch diff' }
    }
    if ($null -eq $Cache) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'no green gate cache' }
    }
    if (-not [bool]$Cache.rust) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'last green gate did not run Rust' }
    }
    if ([bool]$Cache.sequential -ne $Sequential) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'sequential mode changed' }
    }
    $cachedCommit = [string]$Cache.commit
    $cachedTree = [string]$Cache.tree
    if (-not $cachedCommit -or -not $cachedTree) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'cache is missing commit or tree' }
    }
    $paths = @($SincePaths | Where-Object { $_ })
    if ($CurrentTree -and $CurrentTree -eq $cachedTree) {
        return [pscustomobject]@{ Reuse = $true; SkipRust = $true; Reason = 'tree matches the last green gate' }
    }
    if ($paths.Count -eq 0) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'no paths since the last green gate' }
    }
    if (Test-DocsOnly -Paths $paths) {
        return [pscustomobject]@{ Reuse = $true; SkipRust = $true; Reason = 'only documentation changed since the last green gate' }
    }
    return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'a non-doc path changed since the last green gate' }
}

function Resolve-GateTaskId {
    param([string]$Explicit, [string]$RepoRoot)

    if ($Explicit) { return $Explicit.Trim() }
    if ($env:FLEX_ODBC_QUEUE_TASK) { return ([string]$env:FLEX_ODBC_QUEUE_TASK).Trim() }
    $branch = ([string](& git -C $RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    if (-not $branch -or $branch -eq 'HEAD' -or $branch -eq 'main') { return '' }
    $queueCandidates = @(
        (Join-Path $RepoRoot '.local\queue\tasks.json')
    )
    try {
        $common = & git -C $RepoRoot rev-parse --git-common-dir 2>$null
        if ($LASTEXITCODE -eq 0 -and $common) {
            $commonPath = [string]$common
            if (-not [System.IO.Path]::IsPathRooted($commonPath)) {
                $commonPath = Join-Path $RepoRoot $commonPath
            }
            $primary = Split-Path -Parent ([System.IO.Path]::GetFullPath($commonPath))
            $queueCandidates += (Join-Path $primary '.local\queue\tasks.json')
        }
    } catch { }
    foreach ($queuePath in $queueCandidates) {
        if (-not (Test-Path -LiteralPath $queuePath)) { continue }
        try {
            $queue = Get-Content -LiteralPath $queuePath -Raw | ConvertFrom-Json
        } catch { continue }
        foreach ($task in @($queue.tasks)) {
            if ($null -eq $task -or -not $task.PSObject.Properties['branch']) { continue }
            if ([string]$task.branch -ne $branch) { continue }
            $status = [string]$task.status
            if ($status -in @('claimed', 'blocked', 'pending')) {
                return [string]$task.id
            }
        }
    }
    return ''
}

function Invoke-GateSelfTests {
    $failures = 0
    function Assert-Gate([string]$Name, [bool]$Condition, [string]$Detail) {
        if ($Condition) {
            Write-Output "PASS $Name"
        } else {
            Write-Output "FAIL ${Name}: $Detail"
            $script:GateSelfTestFailures++
        }
    }
    $script:GateSelfTestFailures = 0

    Assert-Gate 'docs-only-docs' (Test-DocsOnly -Paths @('docs/queue-lanes.md', 'README.md')) 'docs and markdown must be docs-only'
    Assert-Gate 'docs-only-code' (-not (Test-DocsOnly -Paths @('sdk/src/lib.rs'))) 'a Rust path is not docs-only'
    Assert-Gate 'docs-only-scripts' (-not (Test-DocsOnly -Paths @('scripts/gate.ps1'))) 'scripts are code even when they are not Rust'
    Assert-Gate 'docs-only-claude' (-not (Test-DocsOnly -Paths @('CLAUDE.md'))) 'CLAUDE.md is tooling, not a docs-only skip'
    Assert-Gate 'docs-only-empty' (-not (Test-DocsOnly -Paths @())) 'an empty path list is not docs-only'
    Assert-Gate 'docs-only-rust-read' (-not (Test-DocsOnly -Paths @('docs/deferred/open.md'))) 'a doc that Rust tests read is not docs-only'
    Assert-Gate 'docs-only-rust-read-archive' (-not (Test-DocsOnly -Paths @('docs/deferred/archive/2026-12.md'))) 'a deferred archive that Rust tests read is not docs-only'
    Assert-Gate 'docs-only-gitattributes-draft' (-not (Test-DocsOnly -Paths @('docs/agent-changes/gitattributes-agent-dir-normalize.md'))) 'a doc that Rust tests read is not docs-only'
    Assert-Gate 'docs-only-agents' (-not (Test-DocsOnly -Paths @('AGENTS.md'))) 'AGENTS.md is read by Rust tests, not docs-only'
    Assert-Gate 'docs-only-contributing' (-not (Test-DocsOnly -Paths @('CONTRIBUTING.md'))) 'CONTRIBUTING.md is read by Rust tests, not docs-only'

    $cache = [pscustomobject]@{ commit = 'aaa'; tree = 'ttt'; rust = $true; sequential = $false }
    $reuse = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-docs-since-green' ($reuse.Reuse -and $reuse.SkipRust) ("expected reuse; got Reuse=$($reuse.Reuse) SkipRust=$($reuse.SkipRust) Reason=$($reuse.Reason)")
    $rustDoc = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/deferred/open.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-rust-read-docs-forces-full' ((-not $rustDoc.Reuse) -and (-not $rustDoc.SkipRust)) 'a Rust-read doc since the green gate must run the full gate'
    $writeReuse = Test-WriteDocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $true }) -Cache $cache
    Assert-Gate 'docs-only-cache-updates-on-reuse' $writeReuse 'a reused green gate still records the new tree'
    $writePreserve = Test-WriteDocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false }) -Cache $cache
    Assert-Gate 'docs-only-cache-preserves-green' (-not $writePreserve) 'a docs-only branch skip must not overwrite a green cache'
    $writeFresh = Test-WriteDocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false }) -Cache $null
    Assert-Gate 'docs-only-cache-when-no-green' $writeFresh 'a docs-only skip with no green cache may write rust=false'
    $code = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('sdk/src/lib.rs') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-code-forces-full' ((-not $code.Reuse) -and (-not $code.SkipRust)) ("a code change must run the full gate; got Reuse=$($code.Reuse) Reason=$($code.Reason)")
    $mixed = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md', 'scripts/gate.ps1') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-docs-scripts-since-green' ($mixed.Reuse -and $mixed.SkipRust) 'docs and scripts since the green gate reuse the Rust result'
    $mixedCode = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md', 'sdk/src/lib.rs') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-mixed-code-forces-full' ((-not $mixedCode.SkipRust)) 'a mixed docs and code change since the green gate must run the full gate'
    $noRust = [pscustomobject]@{ commit = 'aaa'; tree = 'ttt'; rust = $false; sequential = $false }
    $skipped = Get-GateReuseDecision -Cache $noRust -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-requires-prior-rust' (-not $skipped.Reuse) 'a docs-only skip cannot stand in for a later code gate'
    $branchDocs = Get-GateReuseDecision -Cache $null -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @() -Sequential $false -BranchDocsOnly $true
    Assert-Gate 'branch-docs-only-skips-rust' ($branchDocs.SkipRust -and -not $branchDocs.Reuse) 'the existing branch docs-only skip stays'
    $treeMatch = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'ttt' -SincePaths $null -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tree-match-null-since' ($treeMatch.Reuse -and $treeMatch.SkipRust) ("same tree must reuse even with null since paths; got Reuse=$($treeMatch.Reuse) Reason=$($treeMatch.Reason)")
    $nullSince = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths $null -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-null-since-is-empty' (-not $nullSince.Reuse) ("null since paths must not count as one path; got Reuse=$($nullSince.Reuse) Reason=$($nullSince.Reason)")

    # --- path classification: scripts-only, Rust surface, scripts changed ---
    Assert-Gate 'scripts-only-single' (Test-ScriptsOnly -Paths @('scripts/foo.ps1')) 'a scripts path alone is scripts-only'
    Assert-Gate 'scripts-only-with-docs' (Test-ScriptsOnly -Paths @('scripts/foo.ps1', 'docs/queue-lanes.md')) 'scripts plus a non-Rust doc is scripts-only'
    Assert-Gate 'scripts-only-root-markdown' (-not (Test-ScriptsOnly -Paths @('README.md'))) 'root markdown is not scripts-only'
    Assert-Gate 'scripts-only-claude' (-not (Test-ScriptsOnly -Paths @('CLAUDE.md'))) 'CLAUDE.md is not scripts-only'
    Assert-Gate 'scripts-only-sdk' (-not (Test-ScriptsOnly -Paths @('sdk/src/lib.rs'))) 'a Rust path is not scripts-only'
    Assert-Gate 'scripts-only-scripts-root-markdown' (-not (Test-ScriptsOnly -Paths @('scripts/foo.ps1', 'README.md'))) 'scripts with root markdown is not scripts-only'
    Assert-Gate 'scripts-only-rust-read-doc' (-not (Test-ScriptsOnly -Paths @('scripts/foo.ps1', 'docs/deferred/open.md'))) 'scripts with a Rust-read doc is not scripts-only'
    Assert-Gate 'scripts-only-docs-only' (-not (Test-ScriptsOnly -Paths @('docs/queue-lanes.md'))) 'docs alone is not scripts-only'
    Assert-Gate 'scripts-only-empty' (-not (Test-ScriptsOnly -Paths @())) 'an empty path list is not scripts-only'

    foreach ($surface in @(
            'sdk/src/lib.rs',
            'crates/flex-odbc-proto/src/lib.rs',
            'proto/driver.proto',
            'test-harness/src/lib.rs',
            'samples/rust-sample/src/main.rs',
            'test-data/expected/query-baselines.json',
            'config/default.toml',
            'Cargo.toml',
            'Cargo.lock',
            'rust-toolchain.toml',
            'docs/deferred/open.md',
            'docs/deferred/archive/2026-12.md',
            'docs/developer/sidecar-guide.md')) {
        Assert-Gate ("rust-surface-yes-" + $surface) (Test-RustSurfacePath -Path $surface) "$surface must be a Rust-surface path"
    }
    foreach ($nonSurface in @(
            'docs/queue-lanes.md',
            'scripts/gate.ps1',
            'README.md',
            'CLAUDE.md',
            'samples/csharp-sample/Program.cs',
            'samples/java-sample/pom.xml',
            '.github/workflows/ci.yml',
            'tools/sqlserver-baseline/Program.cs',
            'fuzz/fuzz_targets/parse.rs')) {
        Assert-Gate ("rust-surface-no-" + $nonSurface) (-not (Test-RustSurfacePath -Path $nonSurface)) "$nonSurface must not be a Rust-surface path"
    }

    Assert-Gate 'scripts-changed-single' (Test-ScriptsChanged -Paths @('scripts/gate.ps1')) 'a scripts path means scripts changed'
    Assert-Gate 'scripts-changed-mixed' (Test-ScriptsChanged -Paths @('docs/a.md', 'scripts/queue-runner/delivery.ps1')) 'a scripts path in a mixed list means scripts changed'
    Assert-Gate 'scripts-changed-docs' (-not (Test-ScriptsChanged -Paths @('docs/queue-lanes.md'))) 'docs alone is not a scripts change'
    Assert-Gate 'scripts-changed-sdk' (-not (Test-ScriptsChanged -Paths @('sdk/src/lib.rs'))) 'a Rust path is not a scripts change'
    Assert-Gate 'scripts-changed-empty' (-not (Test-ScriptsChanged -Paths @())) 'an empty path list is not a scripts change'

    # --- extended reuse decision: scripts-only and -Full ---
    $scriptsPlanReuse = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('scripts/gate.ps1') -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $true -Full $false
    Assert-Gate 'reuse-branch-scripts-only-reuses' ($scriptsPlanReuse.Reuse -and $scriptsPlanReuse.SkipRust) ("scripts-only branch with a green cache must reuse; got Reuse=$($scriptsPlanReuse.Reuse) SkipRust=$($scriptsPlanReuse.SkipRust) Reason=$($scriptsPlanReuse.Reason)")
    $scriptsDocsReuse = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $true -Full $false
    Assert-Gate 'reuse-branch-scripts-only-docs-since' ($scriptsDocsReuse.Reuse -and $scriptsDocsReuse.SkipRust) 'scripts-only branch with docs since the green gate reuses'
    $scriptsNoCache = Get-GateReuseDecision -Cache $null -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @() -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $true -Full $false
    Assert-Gate 'scripts-only-no-cache-skips-without-reuse' ($scriptsNoCache.SkipRust -and (-not $scriptsNoCache.Reuse)) 'scripts-only without a cache skips Rust without reuse'
    $scriptsRustSince = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('sdk/src/lib.rs') -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $true -Full $false
    Assert-Gate 'scripts-only-rust-since-no-reuse' ($scriptsRustSince.SkipRust -and (-not $scriptsRustSince.Reuse)) 'scripts-only branch with a Rust change since the green gate skips Rust but does not reuse'
    $scriptsSequential = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('scripts/gate.ps1') -Sequential $true -BranchDocsOnly $false -BranchScriptsOnly $true -Full $false
    Assert-Gate 'scripts-only-sequential-changed' ($scriptsSequential.SkipRust -and (-not $scriptsSequential.Reuse)) 'scripts-only branch with a changed sequential mode does not reuse'
    $scriptsNotGreen = Get-GateReuseDecision -Cache $noRust -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('scripts/gate.ps1') -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $true -Full $false
    Assert-Gate 'scripts-only-not-green-cache' ($scriptsNotGreen.SkipRust -and (-not $scriptsNotGreen.Reuse)) 'scripts-only branch with a non-green cache does not reuse'

    $fullCacheMatch = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'ttt' -SincePaths $null -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $false -Full $true
    Assert-Gate 'full-forces-rust-on-cache-match' ((-not $fullCacheMatch.Reuse) -and (-not $fullCacheMatch.SkipRust)) '-Full must run Rust even when the tree matches'
    $fullDocsBranch = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @() -Sequential $false -BranchDocsOnly $true -BranchScriptsOnly $false -Full $true
    Assert-Gate 'full-forces-rust-on-docs-only' ((-not $fullDocsBranch.Reuse) -and (-not $fullDocsBranch.SkipRust)) '-Full must run Rust even for a docs-only branch'
    $fullScriptsBranch = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('scripts/gate.ps1') -Sequential $false -BranchDocsOnly $false -BranchScriptsOnly $true -Full $true
    Assert-Gate 'full-forces-rust-on-scripts-only' ((-not $fullScriptsBranch.Reuse) -and (-not $fullScriptsBranch.SkipRust)) '-Full must run Rust even for a scripts-only branch'

    # --- per-tier cache ---
    $tierCache = [pscustomobject]@{ tiers = [pscustomobject]@{ rust = [pscustomobject]@{ commit = 'aaa'; tree = 'ttt'; sequential = $false } } }
    $tierTree = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'ttt' -SincePaths $null -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-tree-match' ($tierTree.Reuse -and $tierTree.SkipRust) ("a matching rust tier tree must reuse; got Reuse=$($tierTree.Reuse) Reason=$($tierTree.Reason)")
    $tierDocs = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-docs-since' ($tierDocs.Reuse -and $tierDocs.SkipRust) 'a rust tier reuses when only docs changed since it'
    $tierScripts = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('scripts/gate.ps1') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-scripts-since' ($tierScripts.Reuse -and $tierScripts.SkipRust) 'a rust tier reuses when only scripts changed since it'
    $tierRust = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('sdk/src/lib.rs') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-rust-surface-invalidates' ((-not $tierRust.Reuse) -and (-not $tierRust.SkipRust)) 'a Rust-surface path since the tier invalidates it'
    $tierRustDoc = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/deferred/open.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-rust-read-doc-invalidates' ((-not $tierRustDoc.Reuse) -and (-not $tierRustDoc.SkipRust)) 'a Rust-read doc since the tier invalidates it'
    foreach ($nonReusable in @(
            'CLAUDE.md',
            '.github/workflows/ci.yml',
            'samples/csharp-sample/Program.cs',
            'samples/java-sample/pom.xml',
            'tools/sqlserver-baseline/Program.cs',
            'fuzz/fuzz_targets/parse.rs')) {
        $nonReusableDecision = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @($nonReusable) -Sequential $false -BranchDocsOnly $false
        Assert-Gate ("reuse-tier-invalidates-" + $nonReusable) ((-not $nonReusableDecision.Reuse) -and (-not $nonReusableDecision.SkipRust)) "$nonReusable changed since the tier must force the full gate"
    }
    $tierSequential = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $true -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-sequential-changed' ((-not $tierSequential.Reuse) -and (-not $tierSequential.SkipRust)) 'a changed sequential mode invalidates the tier'
    $tierFallbackCache = [pscustomobject]@{
        tiers      = [pscustomobject]@{ rust = $null }
        commit     = 'aaa'
        tree       = 'ttt'
        rust       = $true
        sequential = $false
    }
    $tierFallback = Get-GateReuseDecision -Cache $tierFallbackCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-falls-back-to-top-level' ($tierFallback.Reuse -and $tierFallback.SkipRust) 'a cache without a rust tier falls back to the top-level fields'
    $tierFlatNoRust = [pscustomobject]@{
        tiers      = [pscustomobject]@{ rust = $null }
        commit     = 'aaa'
        tree       = 'ttt'
        rust       = $false
        sequential = $false
    }
    $tierFlatNoRustDecision = Get-GateReuseDecision -Cache $tierFlatNoRust -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-not-green-falls-back-full' ((-not $tierFlatNoRustDecision.Reuse) -and (-not $tierFlatNoRustDecision.SkipRust)) 'a non-green cache without a rust tier forces the full gate'

    $writeTierPreserve = Test-WriteDocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false; SkipRust = $true }) -Cache $tierCache
    Assert-Gate 'scripts-only-cache-preserves-green' (-not $writeTierPreserve) 'a scripts-only skip with a green cache preserves it'
    $writeTierFresh = Test-WriteDocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false; SkipRust = $true }) -Cache $null
    Assert-Gate 'scripts-only-cache-when-no-green' $writeTierFresh 'a scripts-only skip with no green cache may write rust=false'

    # --- cache round-trip with tiers.rust ---
    $cacheTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-gate-cache-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $cacheTemp -Force | Out-Null
    try {
        Write-GateCache -RepoRoot $cacheTemp -Commit 'ccc' -Tree 'ggg' -RustRan $true -Sequential $false
        $loaded = Read-GateCache $cacheTemp
        $loadedTier = $null
        if ($loaded -and $loaded.PSObject.Properties['tiers'] -and $loaded.tiers -and $loaded.tiers.PSObject.Properties['rust']) {
            $loadedTier = $loaded.tiers.rust
        }
        Assert-Gate 'cache-round-trip-rust-tier' ($null -ne $loadedTier -and [string]$loadedTier.commit -eq 'ccc' -and [string]$loadedTier.tree -eq 'ggg' -and $loadedTier.sequential -eq $false -and [string]$loadedTier.at) 'Write-GateCache must round-trip tiers.rust through Read-GateCache'
        Write-GateCache -RepoRoot $cacheTemp -Commit 'ddd' -Tree 'hhh' -RustRan $false -Sequential $false
        $loadedNoRust = Read-GateCache $cacheTemp
        $loadedNoRustTier = $null
        if ($loadedNoRust -and $loadedNoRust.PSObject.Properties['tiers'] -and $loadedNoRust.tiers -and $loadedNoRust.tiers.PSObject.Properties['rust']) {
            $loadedNoRustTier = $loadedNoRust.tiers.rust
        }
        Assert-Gate 'cache-rust-not-ran-tier-absent' ($null -eq $loadedNoRustTier) 'a gate that did not run Rust must not record a green rust tier'
    } finally {
        Remove-Item -LiteralPath $cacheTemp -Recurse -Force -ErrorAction SilentlyContinue
    }

    # --- script self-test plan ---
    Assert-Gate 'script-plan-docs-null' ($null -eq (Get-ScriptSelfTestPlan -Paths @('docs/queue-lanes.md'))) 'docs-only changes need no script self-tests'
    Assert-Gate 'script-plan-sdk-null' ($null -eq (Get-ScriptSelfTestPlan -Paths @('sdk/src/lib.rs'))) 'Rust-only changes need no script self-tests'
    Assert-Gate 'script-plan-empty-null' ($null -eq (Get-ScriptSelfTestPlan -Paths @())) 'an empty path list needs no script self-tests'
    $scriptPlan = Get-ScriptSelfTestPlan -Paths @('scripts/gate.ps1')
    Assert-Gate 'script-plan-scripts' ($null -ne $scriptPlan -and [bool]$scriptPlan.Run) 'a scripts change must run the script self-tests'
    $scriptPlanMixed = Get-ScriptSelfTestPlan -Paths @('scripts/gate.ps1', 'sdk/src/lib.rs')
    Assert-Gate 'script-plan-scripts-mixed' ($null -ne $scriptPlanMixed -and [bool]$scriptPlanMixed.Run) 'a mixed scripts and Rust change must run the script self-tests'
    $requiredSwitches = @(
        '-SelfTestCheckWait', '-SelfTestRebalance', '-SelfTestLaneWorktree',
        '-SelfTestRepair', '-SelfTestTooling', '-SelfTestTriage',
        '-SelfTestGracefulStop', '-SelfTestProcessReap', '-SelfTestFixtureFreeze'
    )
    if ($null -ne $scriptPlan) {
        $planSwitches = @($scriptPlan.RequiredQueueRunnerSwitches)
        $missingSwitches = @($requiredSwitches | Where-Object { $planSwitches -notcontains $_ })
        Assert-Gate 'script-plan-queue-switches' ($missingSwitches.Count -eq 0) ("missing runner switches: " + ($missingSwitches -join ', '))
        $expectedCommands = @(
            @{ Script = 'scripts/test.ps1'; Switch = '-SelfTestJobTimeout' },
            @{ Script = 'scripts/queue-proposer.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-control.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-fixture-freeze.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/pr-state.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-usage.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-monitor.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/build-dev-bundle.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/test-dev-bundle.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-backlog.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-tracking.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/gate.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/cleanup-local.ps1'; Switch = '-SelfTest' },
            @{ Script = 'tools/backlog-dashboard/backlog_scan.py'; Switch = '--self-test' },
            @{ Script = 'tools/backlog-dashboard/server.py'; Switch = '--self-test' }
        )
        $planCommands = @($scriptPlan.Commands)
        $missingCommands = @($expectedCommands | Where-Object {
                $want = $_
                -not ([bool]($planCommands | Where-Object {
                        ([string]$_.Script -replace '\\', '/') -eq $want.Script -and [string]$_.Switch -eq $want.Switch
                    }))
            })
        Assert-Gate 'script-plan-commands' ($missingCommands.Count -eq 0) ("missing commands: " + (($missingCommands | ForEach-Object { "$($_.Script) $($_.Switch)" }) -join ', '))
        Assert-Gate 'script-plan-command-count' ($planCommands.Count -eq 15) ("expected 15 script self-test commands; got $($planCommands.Count)")
        Assert-Gate 'script-plan-psscriptanalyzer' ([bool]$scriptPlan.RunPSScriptAnalyzer) 'the script self-test plan must run PSScriptAnalyzer'
    }

    # --- docs pre-check plan ---
    $docsCheckNames = @(Get-DocsCheckPlan | ForEach-Object { [string]$_.Name })
    foreach ($checkName in @(
            'audit-ledger', 'adr-grill', 'agent-docs', 'backlog',
            'tracking', 'docs-export-surface', 'secrets', 'rs-line-budget')) {
        Assert-Gate ("docs-check-plan-" + $checkName) ($docsCheckNames -contains $checkName) "missing docs check $checkName"
    }
    Assert-Gate 'docs-check-plan-count' ($docsCheckNames.Count -eq 8) ("expected 8 docs checks; got $($docsCheckNames.Count)")

    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-gate-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp -Force | Out-Null
    try {
        $repo = Join-Path $temp 'repo'
        New-Item -ItemType Directory -Path $repo -Force | Out-Null
        & git -C $repo init -q -b main 2>$null
        & git -C $repo config user.name 'selftest'
        & git -C $repo config user.email 'selftest@example.invalid'
        Set-Content -LiteralPath (Join-Path $repo 'README.md') -Value 'base' -Encoding utf8
        & git -C $repo add README.md
        & git -C $repo commit -q -m 'base'
        $headTree = ([string](& git -C $repo rev-parse 'HEAD^{tree}' 2>$null)).Trim()
        $cleanTree = Get-WorkingTreeId $repo
        Assert-Gate 'working-tree-clean-matches-head' ($cleanTree -and $cleanTree -eq $headTree) ("clean working tree must equal HEAD tree; got '$cleanTree' vs '$headTree'")
        Set-Content -LiteralPath (Join-Path $repo 'README.md') -Value 'dirty' -Encoding utf8
        $dirtyTree = Get-WorkingTreeId $repo
        Assert-Gate 'working-tree-dirty-differs' ($dirtyTree -and $dirtyTree -ne $headTree) 'a tracked edit must change the working tree id'
        $sinceTree = @(Get-ChangedPathsSinceTree -RepoRoot $repo -SinceTree $headTree)
        Assert-Gate 'changed-paths-since-tree-dirty' ($sinceTree -contains 'README.md') ("a tracked edit must appear in the tree diff; got: " + ($sinceTree -join ', '))
        Set-Content -LiteralPath (Join-Path $repo 'README.md') -Value 'base' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $repo 'untracked.txt') -Value 'new' -Encoding utf8
        $untrackedTree = Get-WorkingTreeId $repo
        Assert-Gate 'working-tree-untracked-differs' ($untrackedTree -and $untrackedTree -ne $headTree) 'an untracked non-ignored file must change the working tree id'
        $sinceUntracked = @(Get-ChangedPathsSinceTree -RepoRoot $repo -SinceTree $headTree)
        Assert-Gate 'changed-paths-since-tree-untracked' ($sinceUntracked -contains 'untracked.txt') ("an untracked file must appear in the tree diff; got: " + ($sinceUntracked -join ', '))
        Remove-Item -LiteralPath (Join-Path $repo 'untracked.txt') -Force
        $queueDir = Join-Path $repo '.local\queue'
        New-Item -ItemType Directory -Path $queueDir -Force | Out-Null
        & git -C $repo checkout -q -b feat/g3-3
        $queue = @{
            version = 1
            tasks = @(
                @{ id = 'G3-3'; branch = 'feat/g3-3'; status = 'claimed' },
                @{ id = 'DP7'; branch = 'feat/dp7'; status = 'done' }
            )
        } | ConvertTo-Json -Depth 5
        Set-Content -LiteralPath (Join-Path $queueDir 'tasks.json') -Value $queue -Encoding utf8
        $savedTask = $env:FLEX_ODBC_QUEUE_TASK
        try {
            Remove-Item Env:FLEX_ODBC_QUEUE_TASK -ErrorAction SilentlyContinue
            $resolved = Resolve-GateTaskId -Explicit '' -RepoRoot $repo
            Assert-Gate 'resolve-task-from-branch' ($resolved -eq 'G3-3') ("expected G3-3 from the claimed branch; got '$resolved'")
            $env:FLEX_ODBC_QUEUE_TASK = 'OTHER'
            $fromEnv = Resolve-GateTaskId -Explicit '' -RepoRoot $repo
            Assert-Gate 'resolve-task-from-env' ($fromEnv -eq 'OTHER') ("env wins over branch; got '$fromEnv'")
            $explicit = Resolve-GateTaskId -Explicit 'DP7' -RepoRoot $repo
            Assert-Gate 'resolve-task-explicit' ($explicit -eq 'DP7') ("explicit -TaskId wins; got '$explicit'")
        } finally {
            if ($null -eq $savedTask) {
                Remove-Item Env:FLEX_ODBC_QUEUE_TASK -ErrorAction SilentlyContinue
            } else {
                $env:FLEX_ODBC_QUEUE_TASK = $savedTask
            }
        }
    } finally {
        Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($script:GateSelfTestFailures -gt 0) { exit 1 }
    Write-Output 'all gate self-tests passed'
    exit 0
}

if ($SelfTest) {
    Invoke-GateSelfTests
}

Push-Location $RepoRoot
try {
    if ($Security) {
        $securityTimer = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            if (-not (Get-Command cargo-deny -ErrorAction SilentlyContinue)) {
                throw "cargo-deny is not installed. Install it with: cargo install cargo-deny --locked --version 0.22.3"
            }
            Write-Host "Running cargo deny..." -ForegroundColor Cyan
            cargo deny check
            if ($LASTEXITCODE -ne 0) {
                throw "cargo deny failed with exit code $LASTEXITCODE"
            }
        } finally {
            Write-StageTiming 'security' $securityTimer
        }
    }

    $mergeBase = Get-MergeBase -RepoRoot $RepoRoot -Base $Base
    # The proto schema compatibility guard compares against the branch point.
    $env:PROTO_COMPAT_BASE = $mergeBase
    $changed = Get-ChangedPaths -RepoRoot $RepoRoot -MergeBase $mergeBase
    $resolvedTaskId = Resolve-GateTaskId -Explicit $TaskId -RepoRoot $RepoRoot

    # The audit deliverables are cumulative. A docs-only change still runs this
    # check, because dropping a prior finding is a documentation defect.
    $auditTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        foreach ($check in @(
                @{ Deliverable = 'docs/architecture/doc-code-audit.md'; Prefix = 'D' },
                @{ Deliverable = 'docs/architecture/agreed-findings.md'; Prefix = 'F' },
                @{ Deliverable = 'docs/security/agreed-findings.md'; Prefix = 'S' },
                @{ Deliverable = 'docs/workflow/agreed-findings.md'; Prefix = 'W' },
                @{ Deliverable = 'docs/memory/agreed-findings.md'; Prefix = 'M' },
                @{ Deliverable = 'docs/performance/agreed-findings.md'; Prefix = 'P' },
                @{ Deliverable = 'docs/compliance/agreed-findings.md'; Prefix = 'C' },
                @{ Deliverable = 'docs/ffi/agreed-findings.md'; Prefix = 'A' },
                @{ Deliverable = 'docs/design-patterns/agreed-findings.md'; Prefix = 'DP' },
                @{ Deliverable = 'docs/concurrency/agreed-findings.md'; Prefix = 'T' },
                @{ Deliverable = 'docs/testing/agreed-findings.md'; Prefix = 'Q' },
                @{ Deliverable = 'docs/wire/agreed-findings.md'; Prefix = 'V' })) {
            & (Join-Path $PSScriptRoot 'check-audit-deliverable.ps1') `
                -Deliverable $check.Deliverable -Prefix $check.Prefix -BaselineRef $mergeBase
            if ($LASTEXITCODE -ne 0) {
                throw "the $($check.Deliverable) audit deliverable dropped a prior finding"
            }
        }
    } finally {
        Write-StageTiming 'audit-ledger' $auditTimer
    }

    # A new ADR must declare whether it needs a grill, and a required grill
    # must carry valid notes. This runs for docs-only changes too.
    $adrGrillTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        & (Join-Path $PSScriptRoot 'check-adr-grill.ps1') -BaselineRef $mergeBase
        if ($LASTEXITCODE -ne 0) {
            throw "an ADR is missing its grill line or grill notes"
        }
    } finally {
        Write-StageTiming 'adr-grill' $adrGrillTimer
    }

    # Agent-facing docs must agree with the scripts, paths, and CI jobs. This
    # runs for docs-only changes too, because the docs are the change.
    $agentDocsTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Checking agent docs..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot 'check-agent-docs.ps1')
        if ($LASTEXITCODE -ne 0) {
            throw "agent docs check failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'agent-docs' $agentDocsTimer
    }

    # The deferred log, its index, and the local queue must agree. This runs
    # for docs-only changes too, because the deferred log is the change.
    $backlogTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Checking backlog consistency..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot 'check-backlog.ps1')
        if ($LASTEXITCODE -ne 0) {
            throw "backlog consistency check failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'backlog' $backlogTimer
    }

    # The tracking item store must keep every prior id, carry a verdict on
    # every non-terminal item, and match its generated views. This runs for
    # docs-only changes too. A known task id scopes the live-queue checks.
    $trackingTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Checking tracking store..." -ForegroundColor Cyan
        $trackingArgs = @{ BaselineRef = $mergeBase }
        if ($resolvedTaskId) {
            $trackingArgs['TaskId'] = $resolvedTaskId
            Write-Host ("Tracking queue checks scoped to task {0}." -f $resolvedTaskId) -ForegroundColor Cyan
        }
        & (Join-Path $PSScriptRoot 'check-tracking.ps1') @trackingArgs
        if ($LASTEXITCODE -ne 0) {
            throw "tracking store check failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'tracking' $trackingTimer
    }

    # The docs export surface, secret scan, and Rust line budget run for
    # docs-only changes too, because the docs and scripts are the change.
    $docsExportTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Checking docs export surface..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot 'check-docs-export-surface.ps1')
        if ($LASTEXITCODE -ne 0) {
            throw "docs export surface check failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'docs-export-surface' $docsExportTimer
    }

    $secretsTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Scanning for secrets..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot 'check-secrets.ps1')
        if ($LASTEXITCODE -ne 0) {
            throw "secret scan failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'secrets' $secretsTimer
    }

    $rsLineBudgetTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Checking Rust line budget..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot 'check-rs-line-budget.ps1') -BaselineRef $mergeBase
        if ($LASTEXITCODE -ne 0) {
            throw "Rust line budget check failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'rs-line-budget' $rsLineBudgetTimer
    }

    $headCommit = ([string](& git -C $RepoRoot rev-parse HEAD 2>$null)).Trim()
    $workTree = Get-WorkingTreeId $RepoRoot
    $dirty = @(& git -C $RepoRoot status --porcelain 2>$null | Where-Object { $_ })
    $branchDocsOnly = Test-DocsOnly -Paths $changed
    $cache = Read-GateCache $RepoRoot
    $sincePaths = @()
    if ($cache -and $cache.tree) {
        $resolvedCacheTree = ([string](& git -C $RepoRoot rev-parse --verify --quiet ("{0}^{{tree}}" -f [string]$cache.tree) 2>$null)).Trim()
        if ($resolvedCacheTree) {
            $sincePaths = @(Get-ChangedPathsSinceTree -RepoRoot $RepoRoot -SinceTree $resolvedCacheTree | Where-Object { $_ })
        }
    }
    $reuse = Get-GateReuseDecision -Cache $cache -CurrentCommit $headCommit -CurrentTree $workTree -SincePaths $sincePaths -Sequential ([bool]$Sequential) -BranchDocsOnly $branchDocsOnly
    if ($dirty.Count -gt 0 -and $reuse.Reuse -and $workTree -ne [string]$cache.tree) {
        $dirtyPaths = @($dirty | ForEach-Object {
            $line = ([string]$_).Trim()
            if ($line.Length -ge 4) { $line.Substring(3).Trim() } else { $line }
        })
        if (-not (Test-DocsOnly -Paths $dirtyPaths)) {
            $reuse = [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'uncommitted non-doc paths' }
        }
    }

    if ($reuse.SkipRust) {
        if ($reuse.Reuse) {
            Write-Host ("Reusing green gate from {0} ({1}); skipping fmt, clippy, and test.ps1." -f ([string]$cache.commit).Substring(0, [Math]::Min(12, ([string]$cache.commit).Length)), $reuse.Reason) -ForegroundColor Green
        } else {
            Write-Host "Docs-only change ($($changed.Count) path(s)); skipping fmt, clippy, and test.ps1." -ForegroundColor Green
        }
        if (Test-WriteDocsOnlyGateCache -Reuse $reuse -Cache $cache) {
            Write-GateCache -RepoRoot $RepoRoot -Commit $headCommit -Tree $workTree -RustRan ([bool]($cache -and $cache.rust -and $reuse.Reuse)) -Sequential ([bool]$Sequential)
        }
        return
    }

    $testedTree = Get-WorkingTreeId $RepoRoot
    $testedCommit = $headCommit

    $fmtTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Running cargo fmt..." -ForegroundColor Cyan
        cargo fmt --all -- --check
        if ($LASTEXITCODE -ne 0) {
            throw "cargo fmt failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'fmt' $fmtTimer
    }

    $clippyTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Running cargo clippy..." -ForegroundColor Cyan
        # The benchmark crate is a workspace member so `cargo run -p
        # flex-odbc-perf` works from the root; clippy lints it with the
        # workspace (ADR 0016 decision 6) and CI runs its tests.
        cargo clippy --workspace --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) {
            throw "cargo clippy failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'clippy' $clippyTimer
    }

    $testArgs = @{}
    if (-not $Sequential) {
        $testArgs = @{ Parallel = $true; Throttle = $Throttle }
    }
    $testsTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        & (Join-Path $PSScriptRoot 'test.ps1') @testArgs
    } finally {
        Write-StageTiming 'tests' $testsTimer
    }

    $afterTree = Get-WorkingTreeId $RepoRoot
    if (-not $testedTree -or $afterTree -ne $testedTree) {
        Write-Host "Working tree changed during the gate; not recording a reusable green cache." -ForegroundColor Yellow
    } else {
        Write-GateCache -RepoRoot $RepoRoot -Commit $testedCommit -Tree $testedTree -RustRan $true -Sequential ([bool]$Sequential)
    }
} finally {
    Pop-Location
}
