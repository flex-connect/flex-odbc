# Run the handoff gate: formatting, lint, and the full test script.
#
# A documentation-only change (only docs/ and *.md outside the tooling
# directories) skips all three: it cannot change the Rust build or the test
# surface. The Rust-read doc list is empty; no Rust test reads docs.
# A scripts-only change (only scripts/ and docs/, with at least
# one scripts/ path) also skips the Rust build; it runs the docs checks and the
# same script self-tests as the CI Script self-tests job. -Full forces the
# complete gate.
#
# The docs pre-checks run concurrently with the Rust build on a full gate
# (`test.ps1 -BuildOnly`), and immediately on a skipped one. The test suite runs
# after the docs checks finish.
#
# After a green full gate, a later run whose only change since that green
# tree is documentation or scripts reuses the earlier Rust result. The cache
# records per-tier results under tiers.rust (with the older top-level fields
# as a fallback); any Rust-surface path forces the full gate. The Rust-read doc
# list is empty; no Rust test reads docs.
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
    [int]$Throttle = 3,
    [string]$TaskId = '',
    [switch]$Full,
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

# The Rust-read doc list is empty: no Rust test reads docs at runtime. A change
# to a listed file would be a test-surface change, not a docs-only skip. Keep in
# sync with the ci.yml changes job rust_read_docs array and Get-TriageGatePlan in
# scripts/queue-runner/triage.ps1.
function Get-RustSurfaceDocs {
    return @()
}

function Test-RustSurfaceDoc([string]$Normalized) {
    return [bool](@(Get-RustSurfaceDocs) -contains $Normalized)
}

function Test-DocsOnly {
    param([string[]]$Paths)

    if ($Paths.Count -eq 0) { return $false }
    foreach ($path in $Paths) {
        $normalized = $path -replace '\\', '/'
        # Any Rust-surface path, including markdown under a Rust directory,
        # forces the full gate.
        if (Test-RustSurfacePath -Path $normalized) { return $false }
        if ($normalized -like 'docs/*') {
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
            continue
        }
        return $false
    }
    return $true
}

# A scripts-only change has at least one scripts/ path and every other path
# under docs/. Root markdown and tooling paths other than scripts/ are not
# scripts-only.
function Test-ScriptsOnly {
    param([string[]]$Paths)

    if ($Paths.Count -eq 0) { return $false }
    $hasScripts = $false
    foreach ($path in $Paths) {
        $normalized = $path -replace '\\', '/'
        if (Test-RustSurfacePath -Path $normalized) { return $false }
        if ($normalized -like 'scripts/*') {
            $hasScripts = $true
            continue
        }
        if ($normalized -like 'docs/*') {
            continue
        }
        return $false
    }
    return $hasScripts
}

# Paths the Rust build and test tiers read. A change to one of these cannot
# reuse a green Rust result. Keep conservative: when unsure, return true.
function Test-RustSurfacePath {
    param([string]$Path)

    $normalized = ([string]$Path).Trim() -replace '\\', '/'
    if (-not $normalized) { return $false }
    foreach ($prefix in @(
            'sdk/', 'crates/', 'proto/', 'test-harness/',
            'samples/rust-sample/', 'test-data/', 'config/')) {
        if ($normalized.StartsWith($prefix, [System.StringComparison]::Ordinal)) { return $true }
    }
    if ($normalized -in @('Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml')) { return $true }
    if (Test-RustSurfaceDoc $normalized) { return $true }
    return $false
}

function Test-ScriptsChanged {
    param([string[]]$Paths)

    foreach ($path in @($Paths)) {
        if (-not $path) { continue }
        $normalized = $path -replace '\\', '/'
        if ($normalized -like 'scripts/*') { return $true }
    }
    return $false
}

function Get-GateCacheRustGreen($Cache) {
    if ($null -eq $Cache) { return $false }
    if ($Cache.PSObject.Properties['tiers'] -and $null -ne $Cache.tiers -and
        $Cache.tiers.PSObject.Properties['rust'] -and $null -ne $Cache.tiers.rust) {
        $tier = $Cache.tiers.rust
        return [bool]([string]$tier.commit -and [string]$tier.tree)
    }
    return [bool]$Cache.rust
}

function Test-WriteDocsOnlyGateCache($Reuse, $Cache) {
    if ([bool]$Reuse.Reuse) { return $true }
    if (Get-GateCacheRustGreen $Cache) { return $false }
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
    $at = [DateTime]::UtcNow.ToString('o')
    $rustTier = $null
    if ($RustRan) {
        $rustTier = [ordered]@{
            commit     = $Commit
            tree       = $Tree
            sequential = $Sequential
            at         = $at
        }
    }
    $payload = [ordered]@{
        commit     = $Commit
        tree       = $Tree
        rust       = $RustRan
        sequential = $Sequential
        at         = $at
        tiers      = [ordered]@{
            rust = $rustTier
        }
    }
    $json = $payload | ConvertTo-Json -Depth 5 -Compress
    [System.IO.File]::WriteAllText((Get-GateCachePath $RepoRoot), $json, [System.Text.UTF8Encoding]::new($false))
}

# Skip-path cache update. Returns 'written', 'skipped' (the cache-write
# decision says preserve), or 'no-tree' (a write was intended but the working
# tree id is empty; callers warn and fail closed).
function Update-DocsOnlyGateCache {
    param(
        $Reuse,
        $Cache,
        [string]$RepoRoot,
        [string]$Commit,
        [string]$Tree,
        [bool]$Sequential
    )

    if (-not (Test-WriteDocsOnlyGateCache -Reuse $Reuse -Cache $Cache)) { return 'skipped' }
    if (-not $Tree) { return 'no-tree' }
    $rustRan = [bool]($Reuse.Reuse -and (Get-GateCacheRustGreen $Cache))
    Write-GateCache -RepoRoot $RepoRoot -Commit $Commit -Tree $Tree -RustRan $rustRan -Sequential $Sequential
    return 'written'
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
        [bool]$BranchDocsOnly,
        [bool]$BranchScriptsOnly = $false,
        [bool]$Full = $false
    )

    if ($Full) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $false; Reason = 'full gate requested' }
    }
    if ($BranchDocsOnly) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $true; Reason = 'docs-only branch diff' }
    }
    $skipRust = [bool]$BranchScriptsOnly
    if ($null -eq $Cache) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $skipRust; Reason = 'no green gate cache' }
    }
    # Per-tier cache preferred; fall back to the top-level fields.
    $cachedCommit = ''
    $cachedTree = ''
    $cachedSequential = $false
    $green = $false
    if ($Cache.PSObject.Properties['tiers'] -and $null -ne $Cache.tiers -and
        $Cache.tiers.PSObject.Properties['rust'] -and $null -ne $Cache.tiers.rust) {
        $tier = $Cache.tiers.rust
        $cachedCommit = [string]$tier.commit
        $cachedTree = [string]$tier.tree
        $cachedSequential = [bool]$tier.sequential
        $green = [bool]($cachedCommit -and $cachedTree)
    } else {
        $cachedCommit = [string]$Cache.commit
        $cachedTree = [string]$Cache.tree
        $cachedSequential = [bool]$Cache.sequential
        $green = [bool]$Cache.rust
    }
    if (-not $green) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $skipRust; Reason = 'last green gate did not run Rust' }
    }
    if ($cachedSequential -ne $Sequential) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $skipRust; Reason = 'sequential mode changed' }
    }
    if (-not $cachedCommit -or -not $cachedTree) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $skipRust; Reason = 'cache is missing commit or tree' }
    }
    $paths = @($SincePaths | Where-Object { $_ })
    if ($CurrentTree -and $CurrentTree -eq $cachedTree) {
        return [pscustomobject]@{ Reuse = $true; SkipRust = $true; Reason = 'tree matches the last green gate' }
    }
    if ($paths.Count -eq 0) {
        return [pscustomobject]@{ Reuse = $false; SkipRust = $skipRust; Reason = 'no paths since the last green gate' }
    }
    if ((Test-DocsOnly -Paths $paths) -or (Test-ScriptsOnly -Paths $paths)) {
        return [pscustomobject]@{ Reuse = $true; SkipRust = $true; Reason = 'only documentation or scripts changed since the last green gate' }
    }
    return [pscustomobject]@{ Reuse = $false; SkipRust = $skipRust; Reason = 'a Rust-surface path changed since the last green gate' }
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

# Ask the shared runner for its plan (command list, queue-runner switches,
# required switches) so the gate cannot drift from CI. The runner is the single
# source of truth; it validates the queue-runner -SelfTest* param block.
function Get-SelfTestRunnerPlan {
    param(
        [string]$QueueRunnerPath = '',
        [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)
    )

    if (-not $script:SelfTestRunnerPlanCache) {
        $script:SelfTestRunnerPlanCache = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    }
    $rootKey = try { [System.IO.Path]::GetFullPath($RepoRoot) } catch { $RepoRoot }
    $runnerKey = try {
        if ($QueueRunnerPath) {
            if ([System.IO.Path]::IsPathRooted($QueueRunnerPath)) {
                [System.IO.Path]::GetFullPath($QueueRunnerPath)
            } else {
                [System.IO.Path]::GetFullPath((Join-Path $rootKey $QueueRunnerPath))
            }
        } else { '' }
    } catch { $QueueRunnerPath }
    $cacheKey = "$rootKey|$runnerKey"
    if ($script:SelfTestRunnerPlanCache.ContainsKey($cacheKey)) {
        return $script:SelfTestRunnerPlanCache[$cacheKey]
    }
    $runnerPath = Join-Path $PSScriptRoot 'run-script-selftests.ps1'
    $pwsh = (Get-Process -Id $PID).Path
    $arguments = @('-NoProfile', '-NonInteractive', '-File', $runnerPath, '-Plan', '-RepoRoot', $rootKey)
    if ($QueueRunnerPath) { $arguments += @('-QueueRunnerPath', $QueueRunnerPath) }
    $started = Start-GateChildProcess -FilePath $pwsh -ArgumentList $arguments -WorkingDirectory $rootKey
    try {
        if (-not $started.Process.WaitForExit(30000)) {
            try { $started.Process.Kill($true) } catch { }
            throw 'script self-test plan generation timed out after 30000 ms'
        }
        $stdout = [string]$started.Stdout.GetAwaiter().GetResult()
        $stderr = [string]$started.Stderr.GetAwaiter().GetResult()
        if ($started.Process.ExitCode -ne 0) {
            throw (($stdout + "`n" + $stderr).Trim())
        }
        $plan = ($stdout | ConvertFrom-Json)
    } finally {
        try { $started.Process.Dispose() } catch { }
    }
    $script:SelfTestRunnerPlanCache[$cacheKey] = $plan
    return $plan
}

# Parse the queue-runner -SelfTest* switches through the shared runner and
# throw when a required switch is missing. Takes the script path so the
# missing-switch guard can be self-tested against a temporary file.
function Get-QueueRunnerSelfTestSwitches {
    param(
        [string]$QueueRunnerPath,
        [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot)
    )

    $plan = Get-SelfTestRunnerPlan -QueueRunnerPath $QueueRunnerPath -RepoRoot $RepoRoot
    return [pscustomobject]@{
        Switches = @($plan.QueueRunnerSwitches)
        Required = @($plan.RequiredQueueRunnerSwitches)
    }
}

# When any scripts/ path changed, mirror the CI Queue runner self-tests and
# Script self-tests jobs: the shared runner's queue-runner switches, script
# self-test commands, and PSScriptAnalyzer flag.
function Get-ScriptSelfTestPlan {
    param([string[]]$Paths)

    if (-not (Test-ScriptsChanged -Paths $Paths)) { return $null }
    $plan = Get-SelfTestRunnerPlan -RepoRoot (Split-Path -Parent $PSScriptRoot)
    $commands = @($plan.Commands | ForEach-Object {
            [pscustomobject]@{ Script = [string]$_.Script; Switch = [string]$_.Switch }
        })
    return [pscustomobject]@{
        Run                          = $true
        QueueRunnerSwitches          = @($plan.QueueRunnerSwitches)
        RequiredQueueRunnerSwitches  = @($plan.RequiredQueueRunnerSwitches)
        Commands                     = $commands
        RunPSScriptAnalyzer          = [bool]$plan.RunPSScriptAnalyzer
    }
}

# The docs pre-checks run for every gate, including a docs-only or scripts-only
# skip. Each entry carries its child invocations so the gate can run them
# concurrently, preserving each script's arguments, failure message, and exit
# code.
function Get-DocsCheckPlan {
    param(
        [string]$MergeBase = 'HEAD',
        [string]$TaskId = ''
    )

    if (-not $MergeBase) { $MergeBase = 'HEAD' }
    $auditInvocations = @(
        foreach ($check in @(
                @{ Deliverable = 'docs/audits/architecture/doc-code-audit.md'; Prefix = 'DOC' },
                @{ Deliverable = 'docs/audits/architecture/agreed-findings.md'; Prefix = 'ARC' },
                @{ Deliverable = 'docs/audits/security/agreed-findings.md'; Prefix = 'SEC' },
                @{ Deliverable = 'docs/audits/workflow/agreed-findings.md'; Prefix = 'WFL' },
                @{ Deliverable = 'docs/audits/memory/agreed-findings.md'; Prefix = 'MEM' },
                @{ Deliverable = 'docs/audits/performance/agreed-findings.md'; Prefix = 'PRF' },
                @{ Deliverable = 'docs/audits/compliance/agreed-findings.md'; Prefix = 'CMP' },
                @{ Deliverable = 'docs/audits/ffi/agreed-findings.md'; Prefix = 'FFI' },
                @{ Deliverable = 'docs/audits/design-patterns/agreed-findings.md'; Prefix = 'DP' },
                @{ Deliverable = 'docs/audits/concurrency/agreed-findings.md'; Prefix = 'CON' },
                @{ Deliverable = 'docs/audits/testing/agreed-findings.md'; Prefix = 'TST' },
                @{ Deliverable = 'docs/audits/wire/agreed-findings.md'; Prefix = 'WIR' },
                @{ Deliverable = 'docs/audits/ci/agreed-findings.md'; Prefix = 'CI' })) {
            [pscustomobject]@{
                Script         = 'scripts/check-audit-deliverable.ps1'
                Args           = @('-Deliverable', $check.Deliverable, '-Prefix', $check.Prefix, '-BaselineRef', $MergeBase)
                FailureMessage = "the $($check.Deliverable) audit deliverable dropped a prior finding"
            }
        }
    )
    $trackingArgs = @('-BaselineRef', $MergeBase)
    $trackingExtra = ''
    if ($TaskId) {
        $trackingArgs += @('-TaskId', $TaskId)
        $trackingExtra = "Tracking queue checks scoped to task $TaskId."
    }
    return @(
        [pscustomobject]@{
            Name        = 'audit-ledger'
            Label       = ''
            Extra       = ''
            Invocations = $auditInvocations
        }
        [pscustomobject]@{
            Name        = 'adr-grill'
            Label       = ''
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-adr-grill.ps1'
                    Args           = @('-BaselineRef', $MergeBase)
                    FailureMessage = 'an ADR is missing its grill line or grill notes'
                })
        }
        [pscustomobject]@{
            Name        = 'agent-docs'
            Label       = 'Checking agent docs...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-agent-docs.ps1'
                    Args           = @()
                    FailureMessage = 'agent docs check failed with exit code {0}'
                })
        }
        [pscustomobject]@{
            Name        = 'tracking'
            Label       = 'Checking tracking store...'
            Extra       = $trackingExtra
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-tracking.ps1'
                    Args           = $trackingArgs
                    FailureMessage = 'tracking store check failed with exit code {0}'
                })
        }
        [pscustomobject]@{
            Name        = 'docs-export-surface'
            Label       = 'Checking docs export surface...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-docs-export-surface.ps1'
                    Args           = @()
                    FailureMessage = 'docs export surface check failed with exit code {0}'
                })
        }
        [pscustomobject]@{
            Name        = 'secrets'
            Label       = 'Scanning for secrets...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-secrets.ps1'
                    Args           = @()
                    FailureMessage = 'secret scan failed with exit code {0}'
                })
        }
        [pscustomobject]@{
            Name        = 'rs-line-budget'
            Label       = 'Checking Rust line budget...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-rs-line-budget.ps1'
                    Args           = @('-BaselineRef', $MergeBase)
                    FailureMessage = 'Rust line budget check failed with exit code {0}'
                })
        }
        [pscustomobject]@{
            Name        = 'fixture-freeze'
            Label       = 'Checking fixture freeze...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-fixture-freeze.ps1'
                    Args           = @('-PrBase', $MergeBase)
                    FailureMessage = 'a frozen fixture path was edited without a Fixture-Revision trailer'
                })
        }
        [pscustomobject]@{
            Name        = 'doc-consistency'
            Label       = 'Checking doc consistency...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-doc-consistency.ps1'
                    Args           = @()
                    FailureMessage = 'documentation assertions drifted from the code'
                })
        }
        [pscustomobject]@{
            Name        = 'adr-status'
            Label       = 'Checking ADR status headers...'
            Extra       = ''
            Invocations = @([pscustomobject]@{
                    Script         = 'scripts/check-adr-status.ps1'
                    Args           = @()
                    FailureMessage = 'an ADR Status or Implementation header is invalid'
                })
        }
    )
}

function Start-GateChildProcess {
    param(
        [string]$FilePath,
        [string[]]$ArgumentList,
        [string]$WorkingDirectory
    )

    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $FilePath
    foreach ($arg in @($ArgumentList)) {
        $psi.ArgumentList.Add([string]$arg)
    }
    $psi.WorkingDirectory = $WorkingDirectory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($psi)
    return [pscustomobject]@{
        Process = $process
        Stdout  = $process.StandardOutput.ReadToEndAsync()
        Stderr  = $process.StandardError.ReadToEndAsync()
    }
}

function Start-DocsChecks {
    param(
        [object[]]$Plan,
        [string]$RepoRoot
    )

    $pwsh = (Get-Process -Id $PID).Path
    $states = @()
    foreach ($check in @($Plan)) {
        if ($check.Label) { Write-Host $check.Label -ForegroundColor Cyan }
        if ($check.Extra) { Write-Host $check.Extra -ForegroundColor Cyan }
        $timer = [System.Diagnostics.Stopwatch]::StartNew()
        $runs = @()
        foreach ($invocation in @($check.Invocations)) {
            $scriptPath = Join-Path $RepoRoot $invocation.Script
            $arguments = @('-NoProfile', '-File', $scriptPath) + @($invocation.Args | ForEach-Object { [string]$_ })
            $started = Start-GateChildProcess -FilePath $pwsh -ArgumentList $arguments -WorkingDirectory $RepoRoot
            $runs += [pscustomobject]@{ Run = $started; Invocation = $invocation }
        }
        $states += [pscustomobject]@{
            Check   = $check
            Runs    = $runs
            Timer   = $timer
            Failure = ''
        }
    }
    return $states
}

# Print each check's output and timing as it finishes, then return the first
# failure message seen by completion order (empty when every check passed).
function Wait-DocsChecks {
    param([object[]]$States)

    $pending = New-Object System.Collections.Generic.List[object]
    foreach ($state in @($States)) { [void]$pending.Add($state) }
    $firstFailure = ''
    while ($pending.Count -gt 0) {
        for ($i = $pending.Count - 1; $i -ge 0; $i--) {
            $state = $pending[$i]
            $allExited = $true
            foreach ($run in @($state.Runs)) {
                if (-not $run.Run.Process.HasExited) { $allExited = $false; break }
            }
            if (-not $allExited) { continue }
            foreach ($run in @($state.Runs)) {
                $run.Run.Process.WaitForExit()
                $stdout = $run.Run.Stdout.GetAwaiter().GetResult()
                $stderr = $run.Run.Stderr.GetAwaiter().GetResult()
                if ($stdout) { Write-Host $stdout.TrimEnd() }
                if ($stderr) { Write-Host $stderr.TrimEnd() }
                if (-not $state.Failure -and $run.Run.Process.ExitCode -ne 0) {
                    $message = [string]$run.Invocation.FailureMessage
                    if ($message -like '*{0}*') {
                        $message = $message.Replace('{0}', [string]$run.Run.Process.ExitCode)
                    }
                    $state.Failure = $message
                }
            }
            Write-StageTiming $state.Check.Name $state.Timer
            if ($state.Failure -and -not $firstFailure) { $firstFailure = $state.Failure }
            $pending.RemoveAt($i)
        }
        if ($pending.Count -gt 0) { Start-Sleep -Milliseconds 50 }
    }
    return $firstFailure
}

function Invoke-ScriptSelfTests {
    param(
        $Plan,
        [string]$RepoRoot,
        [string]$ScriptDir,
        [int]$Throttle = 3,
        [switch]$Sequential
    )

    $runnerPath = Join-Path $ScriptDir 'run-script-selftests.ps1'
    $pwsh = (Get-Process -Id $PID).Path
    $arguments = @('-NoProfile', '-NonInteractive', '-File', $runnerPath,
        '-RepoRoot', $RepoRoot, '-Throttle', [string]$Throttle)
    if ($Sequential) { $arguments += '-Sequential' }
    if (-not [bool]$Plan.RunPSScriptAnalyzer) { $arguments += '-SkipPSScriptAnalyzer' }
    & $pwsh @arguments
    if ($LASTEXITCODE -ne 0) {
        $code = $LASTEXITCODE
        Write-Host "script self-tests failed with exit code $code" -ForegroundColor Red
        exit $code
    }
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

    # --- CI workflow inspection helpers (self-test local) ---
    function Get-CiYamlJobNames([string]$Text) {
        $names = @()
        $inJobs = $false
        foreach ($line in ($Text -split "`r?`n")) {
            if ($line -match '^jobs:\s*$') { $inJobs = $true; continue }
            if (-not $inJobs) { continue }
            if ($line -match '^\S') { break }
            if ($line -match '^  ([A-Za-z0-9_-]+):\s*$') { $names += $Matches[1] }
        }
        return $names
    }

    function Get-CiYamlJobBlock([string]$Text, [string]$Job) {
        $lines = @($Text -split "`r?`n")
        $start = -1
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -match '^  ([A-Za-z0-9_-]+):\s*$' -and $Matches[1] -eq $Job) {
                $start = $i
                break
            }
        }
        if ($start -lt 0) { return $null }
        $end = $lines.Count
        for ($j = $start + 1; $j -lt $lines.Count; $j++) {
            if ($lines[$j] -match '^  [A-Za-z0-9_-]+:\s*$' -or $lines[$j] -match '^\S') {
                $end = $j
                break
            }
        }
        return (($lines[$start..($end - 1)]) -join "`n")
    }

    function Get-QuotedArrayEntries([string]$Body) {
        $entries = @()
        foreach ($line in ($Body -split "`r?`n")) {
            $trim = $line.Trim()
            if (-not $trim -or $trim.StartsWith('#')) { continue }
            $trim = $trim.TrimEnd(',')
            if (($trim.StartsWith("'") -and $trim.EndsWith("'")) -or
                ($trim.StartsWith('"') -and $trim.EndsWith('"'))) {
                $trim = $trim.Substring(1, $trim.Length - 2)
            }
            if ($trim) { $entries += $trim }
        }
        return ,$entries
    }

    function Get-CiRustReadDocs([string]$ChangesBlock) {
        if (-not $ChangesBlock) { return $null }
        $lines = @($ChangesBlock -split "`r?`n")
        $start = -1
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -match '^\s*rust_read_docs=\(') { $start = $i; break }
        }
        if ($start -lt 0) { return $null }
        $body = @()
        for ($j = $start + 1; $j -lt $lines.Count; $j++) {
            if ($lines[$j] -match '^\s*\)\s*$') { break }
            $body += $lines[$j]
        }
        $docs = Get-QuotedArrayEntries ($body -join "`n")
        return ,$docs
    }

    function Get-TriageRustDocs([string]$TriageText) {
        $m = [regex]::Match($TriageText, '(?ms)\$rustDocs\s*=\s*@\((.*?)\)')
        if (-not $m.Success) { return $null }
        $docs = Get-QuotedArrayEntries $m.Groups[1].Value
        return ,$docs
    }

    function Test-DocsCheckInvocation([string]$CheckName, [string]$Script) {
        $plan = @(Get-DocsCheckPlan -MergeBase 'abc' | Where-Object { [string]$_.Name -eq $CheckName })
        if ($plan.Count -ne 1) { return $false }
        foreach ($invocation in @($plan[0].Invocations)) {
            $scriptOk = ([string]$invocation.Script -replace '\\', '/') -eq $Script
            $failureOk = [bool][string]$invocation.FailureMessage
            if ($scriptOk -and $failureOk) { return $true }
        }
        return $false
    }

    function Get-RustDocReadHits {
        $patterns = @(
            'join\("docs/',
            'join\("\.\./docs/',
            'join\("docs"\)',
            'join\("AGENTS\.md"',
            'join\("CONTRIBUTING\.md"',
            'join\("CLAUDE\.md"'
        )
        $hits = @()
        foreach ($dir in @('sdk', 'crates', 'test-harness', 'tools', 'samples')) {
            $base = Join-Path $RepoRoot $dir
            if (-not (Test-Path -LiteralPath $base)) { continue }
            foreach ($file in @(Get-ChildItem -LiteralPath $base -Recurse -File -Filter '*.rs' -ErrorAction SilentlyContinue)) {
                $text = Get-Content -Raw -LiteralPath $file.FullName -ErrorAction SilentlyContinue
                if ($null -eq $text) { continue }
                foreach ($pattern in $patterns) {
                    if ($text -match $pattern) {
                        $relative = ($file.FullName.Substring($RepoRoot.Length).TrimStart('\', '/') -replace '\\', '/')
                        $hits += $relative
                        break
                    }
                }
            }
        }
        return @($hits)
    }

    function Test-StringArrayEqual([string[]]$Left, [string[]]$Right) {
        if ($null -eq $Left -or $null -eq $Right) { return $false }
        if ($Left.Count -ne $Right.Count) { return $false }
        for ($i = 0; $i -lt $Left.Count; $i++) {
            if ([string]$Left[$i] -ne [string]$Right[$i]) { return $false }
        }
        return $true
    }

    function Get-CiActionUseBlock([string]$Block, [string]$Action) {
        if (-not $Block) { return $null }
        $lines = @($Block -split "`r?`n")
        for ($i = 0; $i -lt $lines.Count; $i++) {
            if ($lines[$i] -notmatch ('(?:^|\s)uses:\s*' + [regex]::Escape($Action) + '\s*(?:#.*)?$')) { continue }
            $baseIndent = ($lines[$i] -replace '^(\s*).*$', '$1').Length
            $out = @($lines[$i])
            for ($j = $i + 1; $j -lt $lines.Count; $j++) {
                $line = $lines[$j]
                if ($line.Trim()) {
                    $indent = ($line -replace '^(\s*).*$', '$1').Length
                    if ($indent -lt $baseIndent) { break }
                    if ($indent -eq $baseIndent -and $line -match '^\s*-\s') { break }
                }
                $out += $line
            }
            return ($out -join "`n")
        }
        return $null
    }

    function Get-CiActionWithValue([string]$UseBlock, [string]$Name) {
        if (-not $UseBlock) { return $null }
        $match = [regex]::Match($UseBlock, '(?m)^\s+' + [regex]::Escape($Name) + ':\s*(.+?)\s*$')
        if (-not $match.Success) { return $null }
        return $match.Groups[1].Value.Trim().Trim("'").Trim('"')
    }

    function Get-CiActionInputBlock([string]$Text, [string]$InputName) {
        if (-not $Text) { return $null }
        $match = [regex]::Match($Text, '(?ms)^  ' + [regex]::Escape($InputName) + ':\s*\r?\n(.*?)(?=^[A-Za-z0-9_-]+:\s*$|^  [A-Za-z0-9_-]+:\s*$|\z)')
        if (-not $match.Success) { return $null }
        return $match.Groups[1].Value
    }

    function Get-CiActionInputDefault([string]$Text, [string]$InputName) {
        $block = Get-CiActionInputBlock $Text $InputName
        if (-not $block) { return $null }
        $match = [regex]::Match($block, '(?m)^\s+default:\s*(.+?)\s*$')
        if (-not $match.Success) { return $null }
        return $match.Groups[1].Value.Trim().Trim("'").Trim('"')
    }

    function Get-CiActionStepBlocks([string]$Text) {
        if (-not $Text) { return @() }
        $steps = @()
        $current = $null
        foreach ($line in ($Text -split "`r?`n")) {
            if ($line -match '^\s{4}-\s') {
                if ($null -ne $current) { $steps += ($current -join "`n") }
                $current = @($line)
                continue
            }
            if ($null -eq $current) { continue }
            if (-not $line.Trim()) { $current += $line; continue }
            $indent = ($line -replace '^(\s*).*$', '$1').Length
            if ($indent -gt 4) {
                $current += $line
            } else {
                $steps += ($current -join "`n")
                $current = $null
            }
        }
        if ($null -ne $current) { $steps += ($current -join "`n") }
        return $steps
    }

    function Get-CiJobStepBlocks([string]$Text) {
        if (-not $Text) { return @() }
        $steps = @()
        $current = $null
        foreach ($line in ($Text -split "`r?`n")) {
            if ($line -match '^ {6}- ') {
                if ($null -ne $current) { $steps += ($current -join "`n") }
                $current = @($line)
                continue
            }
            if ($null -eq $current) { continue }
            $current += $line
        }
        if ($null -ne $current) { $steps += ($current -join "`n") }
        return $steps
    }

    function Find-CiStepIndex([object[]]$Steps, [string]$Needle) {
        for ($i = 0; $i -lt $Steps.Count; $i++) {
            if (([string]$Steps[$i]).Contains($Needle)) { return $i }
        }
        return -1
    }

    Assert-Gate 'docs-only-docs' (Test-DocsOnly -Paths @('docs/developer/queue-lanes.md', 'README.md')) 'docs and markdown must be docs-only'
    Assert-Gate 'docs-only-code' (-not (Test-DocsOnly -Paths @('sdk/src/lib.rs'))) 'a Rust path is not docs-only'
    Assert-Gate 'docs-only-scripts' (-not (Test-DocsOnly -Paths @('scripts/gate.ps1'))) 'scripts are code even when they are not Rust'
    Assert-Gate 'docs-only-claude' (-not (Test-DocsOnly -Paths @('CLAUDE.md'))) 'CLAUDE.md is tooling, not a docs-only skip'
    Assert-Gate 'docs-only-empty' (-not (Test-DocsOnly -Paths @())) 'an empty path list is not docs-only'
    Assert-Gate 'docs-only-tracking-csv' (Test-DocsOnly -Paths @('docs/tracking/items.csv')) 'the tracking view is not Rust-read and is docs-only'
    Assert-Gate 'docs-only-tracking-readme' (Test-DocsOnly -Paths @('docs/tracking/README.md')) 'the tracking README is not Rust-read and is docs-only'
    Assert-Gate 'docs-only-gitattributes-draft' (Test-DocsOnly -Paths @('docs/archive/agent-changes/gitattributes-agent-dir-normalize.md')) 'the gitattributes draft is no longer Rust-read and is docs-only'
    Assert-Gate 'docs-only-agents' (Test-DocsOnly -Paths @('AGENTS.md')) 'AGENTS.md is no longer read by Rust tests and is docs-only'
    Assert-Gate 'docs-only-contributing' (Test-DocsOnly -Paths @('CONTRIBUTING.md')) 'CONTRIBUTING.md is no longer read by Rust tests and is docs-only'

    $cache = [pscustomobject]@{ commit = 'aaa'; tree = 'ttt'; rust = $true; sequential = $false }
    $reuse = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/foo.md') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-docs-since-green' ($reuse.Reuse -and $reuse.SkipRust) ("expected reuse; got Reuse=$($reuse.Reuse) SkipRust=$($reuse.SkipRust) Reason=$($reuse.Reason)")
    $rustDoc = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/tracking/items.csv') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-rust-read-docs-forces-full' ($rustDoc.Reuse -and $rustDoc.SkipRust) 'a formerly Rust-read doc is docs-only and reuses the green Rust tier'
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
    Assert-Gate 'scripts-only-with-docs' (Test-ScriptsOnly -Paths @('scripts/foo.ps1', 'docs/developer/queue-lanes.md')) 'scripts plus a non-Rust doc is scripts-only'
    Assert-Gate 'scripts-only-root-markdown' (-not (Test-ScriptsOnly -Paths @('README.md'))) 'root markdown is not scripts-only'
    Assert-Gate 'scripts-only-claude' (-not (Test-ScriptsOnly -Paths @('CLAUDE.md'))) 'CLAUDE.md is not scripts-only'
    Assert-Gate 'scripts-only-sdk' (-not (Test-ScriptsOnly -Paths @('sdk/src/lib.rs'))) 'a Rust path is not scripts-only'
    Assert-Gate 'scripts-only-scripts-root-markdown' (-not (Test-ScriptsOnly -Paths @('scripts/foo.ps1', 'README.md'))) 'scripts with root markdown is not scripts-only'
    Assert-Gate 'scripts-only-rust-read-doc' (Test-ScriptsOnly -Paths @('scripts/foo.ps1', 'docs/tracking/items.csv')) 'scripts with a non-Rust-read doc is scripts-only'
    Assert-Gate 'scripts-only-docs-only' (-not (Test-ScriptsOnly -Paths @('docs/developer/queue-lanes.md'))) 'docs alone is not scripts-only'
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
            'sdk/README.md',
            'crates/flex-odbc-proto/README.md',
            'proto/README.md',
            'test-harness/README.md',
            'samples/rust-sample/README.md',
            'test-data/README.md',
            'config/README.md')) {
        Assert-Gate ("rust-surface-yes-" + $surface) (Test-RustSurfacePath -Path $surface) "$surface must be a Rust-surface path"
    }
    foreach ($surfaceMarkdown in @(
            'sdk/README.md',
            'crates/flex-odbc-proto/README.md',
            'proto/README.md',
            'test-harness/README.md',
            'samples/rust-sample/README.md',
            'test-data/README.md',
            'config/README.md')) {
        Assert-Gate ("docs-only-rust-surface-markdown-" + $surfaceMarkdown) (-not (Test-DocsOnly -Paths @($surfaceMarkdown))) "$surfaceMarkdown under a Rust-surface directory must not be docs-only"
        Assert-Gate ("scripts-only-rust-surface-markdown-" + $surfaceMarkdown) (-not (Test-ScriptsOnly -Paths @('scripts/gate.ps1', $surfaceMarkdown))) "$surfaceMarkdown with a script must not be scripts-only"
        $surfaceMarkdownDecision = Get-GateReuseDecision -Cache $cache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @($surfaceMarkdown) -Sequential $false -BranchDocsOnly $false
        Assert-Gate ("reuse-rust-surface-markdown-" + $surfaceMarkdown) ((-not $surfaceMarkdownDecision.Reuse) -and (-not $surfaceMarkdownDecision.SkipRust)) "$surfaceMarkdown changed since the green gate must force the full gate"
    }
    foreach ($nonSurface in @(
            'docs/developer/queue-lanes.md',
            'docs/tracking/items.csv',
            'docs/tracking/README.md',
            'docs/developer/sidecar-guide.md',
            'docs/audits/design-patterns/agreed-findings.md',
            'docs/adr/0016-performance-benchmarking.md',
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
    Assert-Gate 'scripts-changed-docs' (-not (Test-ScriptsChanged -Paths @('docs/developer/queue-lanes.md'))) 'docs alone is not a scripts change'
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
    $tierRustDoc = Get-GateReuseDecision -Cache $tierCache -CurrentCommit 'bbb' -CurrentTree 'uuu' -SincePaths @('docs/tracking/items.csv') -Sequential $false -BranchDocsOnly $false
    Assert-Gate 'reuse-tier-rust-read-doc-invalidates' ($tierRustDoc.Reuse -and $tierRustDoc.SkipRust) 'a formerly Rust-read doc since the tier reuses it'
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

    Assert-Gate 'working-tree-id-empty-root' ((Get-WorkingTreeId '') -eq '') 'an empty repo root must yield an empty working tree id'
    $skipCacheTemp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-skip-cache-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $skipCacheTemp -Force | Out-Null
    try {
        $skipCachePath = Get-GateCachePath $skipCacheTemp
        $skipNoTree = Update-DocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false }) -Cache $null -RepoRoot $skipCacheTemp -Commit 'eee' -Tree '' -Sequential $false
        Assert-Gate 'skip-cache-empty-tree-suppresses-write' ($skipNoTree -eq 'no-tree' -and -not (Test-Path -LiteralPath $skipCachePath)) 'an empty tree id must suppress the skip-path cache write'
        $skipPreserve = Update-DocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false }) -Cache $cache -RepoRoot $skipCacheTemp -Commit 'eee' -Tree '' -Sequential $false
        Assert-Gate 'skip-cache-preserve-ignores-empty-tree' ($skipPreserve -eq 'skipped' -and -not (Test-Path -LiteralPath $skipCachePath)) 'a preserved green cache must not warn or write on an empty tree id'
        $skipWritten = Update-DocsOnlyGateCache -Reuse ([pscustomobject]@{ Reuse = $false }) -Cache $null -RepoRoot $skipCacheTemp -Commit 'eee' -Tree 'ttt' -Sequential $false
        Assert-Gate 'skip-cache-writes-with-tree' ($skipWritten -eq 'written' -and (Test-Path -LiteralPath $skipCachePath)) 'a skip with no green cache and a tree id writes the cache'
    } finally {
        Remove-Item -LiteralPath $skipCacheTemp -Recurse -Force -ErrorAction SilentlyContinue
    }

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
    Assert-Gate 'script-plan-docs-null' ($null -eq (Get-ScriptSelfTestPlan -Paths @('docs/developer/queue-lanes.md'))) 'docs-only changes need no script self-tests'
    Assert-Gate 'script-plan-sdk-null' ($null -eq (Get-ScriptSelfTestPlan -Paths @('sdk/src/lib.rs'))) 'Rust-only changes need no script self-tests'
    Assert-Gate 'script-plan-empty-null' ($null -eq (Get-ScriptSelfTestPlan -Paths @())) 'an empty path list needs no script self-tests'
    $scriptPlan = Get-ScriptSelfTestPlan -Paths @('scripts/gate.ps1')
    Assert-Gate 'script-plan-scripts' ($null -ne $scriptPlan -and [bool]$scriptPlan.Run) 'a scripts change must run the script self-tests'
    $scriptPlanMixed = Get-ScriptSelfTestPlan -Paths @('scripts/gate.ps1', 'sdk/src/lib.rs')
    Assert-Gate 'script-plan-scripts-mixed' ($null -ne $scriptPlanMixed -and [bool]$scriptPlanMixed.Run) 'a mixed scripts and Rust change must run the script self-tests'
    $requiredSwitches = @(
        '-SelfTestCheckWait', '-SelfTestRebalance', '-SelfTestLaneWorktree',
        '-SelfTestRepair', '-SelfTestTooling', '-SelfTestTriage',
        '-SelfTestGracefulStop', '-SelfTestProcessReap', '-SelfTestFixtureFreeze',
        '-SelfTestSplit'
    )
    if ($null -ne $scriptPlan) {
        $planSwitches = @($scriptPlan.RequiredQueueRunnerSwitches)
        $planAllSwitches = @($scriptPlan.QueueRunnerSwitches)
        $missingSwitches = @($requiredSwitches | Where-Object { $planSwitches -notcontains $_ })
        $extraSwitches = @($planSwitches | Where-Object { $requiredSwitches -notcontains $_ })
        $extraAllSwitches = @($planAllSwitches | Where-Object { $requiredSwitches -notcontains $_ })
        Assert-Gate 'script-plan-queue-switches' (
            $planSwitches.Count -eq $requiredSwitches.Count -and
            $planAllSwitches.Count -eq $requiredSwitches.Count -and
            $missingSwitches.Count -eq 0 -and $extraSwitches.Count -eq 0 -and
            $extraAllSwitches.Count -eq 0
        ) ("missing runner switches: " + ($missingSwitches -join ', ') + "; extra: " + ($extraSwitches -join ', ') + "; all=$($planAllSwitches.Count) required=$($planSwitches.Count)")
        $expectedCommands = @(
            @{ Script = 'scripts/test.ps1'; Switch = '-SelfTestJobTimeout' },
            @{ Script = 'scripts/run-test-binaries.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/replay-scenarios.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-proposer.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-control.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-fixture-freeze.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-risky-diff.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/pr-state.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-usage.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/queue-monitor.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/build-dev-bundle.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/test-dev-bundle.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-tracking.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/backfill-tracking-pr-links.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/gate.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/cleanup-local.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/build-sdk.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/dm-provisioning.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/test-dm.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/start-sidecar.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-adr-grill.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-agent-docs.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-audit-deliverable.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-docs-export-surface.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-rs-line-budget.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-secrets.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-doc-consistency.ps1'; Switch = '-SelfTest' },
            @{ Script = 'scripts/check-adr-status.ps1'; Switch = '-SelfTest' },
            @{ Script = 'tools/backlog-dashboard/backlog_scan.py'; Switch = '--self-test' },
            @{ Script = 'tools/backlog-dashboard/server.py'; Switch = '--self-test' },
            @{ Script = 'scripts/run-script-selftests.ps1'; Switch = '-SelfTest' }
        )
        $planCommands = @($scriptPlan.Commands)
        $missingCommands = @($expectedCommands | Where-Object {
                $want = $_
                -not ([bool]($planCommands | Where-Object {
                        ([string]$_.Script -replace '\\', '/') -eq $want.Script -and [string]$_.Switch -eq $want.Switch
                    }))
            })
        Assert-Gate 'script-plan-commands' ($missingCommands.Count -eq 0) ("missing commands: " + (($missingCommands | ForEach-Object { "$($_.Script) $($_.Switch)" }) -join ', '))
        Assert-Gate 'script-plan-command-count' ($planCommands.Count -eq 31) ("expected 31 script self-test commands; got $($planCommands.Count)")
        Assert-Gate 'script-plan-psscriptanalyzer' ([bool]$scriptPlan.RunPSScriptAnalyzer) 'the script self-test plan must run PSScriptAnalyzer'
        $runnerPlan = Get-SelfTestRunnerPlan -RepoRoot $RepoRoot
        $runnerSwitchList = @($runnerPlan.QueueRunnerSwitches)
        $runnerRequiredSwitchList = @($runnerPlan.RequiredQueueRunnerSwitches)
        $expectedCommandList = @($expectedCommands | ForEach-Object { "$($_.Script)|$($_.Switch)" })
        $runnerCommandList = @($runnerPlan.Commands | ForEach-Object { "$([string]$_.Script)|$([string]$_.Switch)" })
        $runnerMissingCommands = @($expectedCommandList | Where-Object { $runnerCommandList -notcontains $_ })
        $runnerExtraCommands = @($runnerCommandList | Where-Object { $expectedCommandList -notcontains $_ })
        $runnerMissingSwitches = @($requiredSwitches | Where-Object { $runnerSwitchList -notcontains $_ })
        $runnerExtraSwitches = @($runnerSwitchList | Where-Object { $requiredSwitches -notcontains $_ })
        $runnerRequiredMissing = @($requiredSwitches | Where-Object { $runnerRequiredSwitchList -notcontains $_ })
        Assert-Gate 'script-plan-runner-parity' (
            $runnerSwitchList.Count -eq $requiredSwitches.Count -and
            $runnerRequiredSwitchList.Count -eq $requiredSwitches.Count -and
            $runnerMissingSwitches.Count -eq 0 -and $runnerExtraSwitches.Count -eq 0 -and
            $runnerRequiredMissing.Count -eq 0 -and
            $runnerCommandList.Count -eq $expectedCommandList.Count -and
            $runnerMissingCommands.Count -eq 0 -and $runnerExtraCommands.Count -eq 0 -and
            [bool]$runnerPlan.RunPSScriptAnalyzer
        ) "runner switches=$($runnerSwitchList -join ','); missing switches=$($runnerMissingSwitches -join ','); extra switches=$($runnerExtraSwitches -join ','); runner commands=$($runnerCommandList.Count), expected=$($expectedCommandList.Count); missing commands=$($runnerMissingCommands -join ','); extra commands=$($runnerExtraCommands -join ',')"
    }
    $badRunner = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-bad-runner-' + [guid]::NewGuid().ToString('N') + '.ps1')
    try {
        Set-Content -LiteralPath $badRunner -Value 'param([switch]$SelfTest)' -Encoding utf8
        $missingSwitchThrew = $false
        try {
            $null = Get-QueueRunnerSelfTestSwitches -QueueRunnerPath $badRunner
        } catch {
            $missingSwitchThrew = $true
        }
        Assert-Gate 'script-plan-missing-switch-throws' $missingSwitchThrew 'a queue-runner missing a required -SelfTest switch must throw'
    } finally {
        Remove-Item -LiteralPath $badRunner -Force -ErrorAction SilentlyContinue
    }

    # --- docs pre-check plan ---
    $docsCheckNames = @(Get-DocsCheckPlan | ForEach-Object { [string]$_.Name })
    foreach ($checkName in @(
            'audit-ledger', 'adr-grill', 'agent-docs',
            'tracking', 'docs-export-surface', 'secrets', 'rs-line-budget',
            'fixture-freeze', 'doc-consistency', 'adr-status')) {
        Assert-Gate ("docs-check-plan-" + $checkName) ($docsCheckNames -contains $checkName) "missing docs check $checkName"
    }
    Assert-Gate 'docs-check-plan-count' ($docsCheckNames.Count -eq 10) ("expected 10 docs checks; got $($docsCheckNames.Count)")

    $fixtureCheckPlan = @(Get-DocsCheckPlan -MergeBase 'abc' | Where-Object { [string]$_.Name -eq 'fixture-freeze' })
    $fixtureCheckOk = $false
    if ($fixtureCheckPlan.Count -eq 1) {
        foreach ($invocation in @($fixtureCheckPlan[0].Invocations)) {
            $invocationArgs = @($invocation.Args | Where-Object { $null -ne $_ })
            $hasPrBase = $false
            for ($argIndex = 0; $argIndex -lt ($invocationArgs.Count - 1); $argIndex++) {
                if ([string]$invocationArgs[$argIndex] -eq '-PrBase' -and [string]$invocationArgs[$argIndex + 1] -eq 'abc') {
                    $hasPrBase = $true
                }
            }
            if (([string]$invocation.Script -replace '\\', '/') -eq 'scripts/check-fixture-freeze.ps1' -and
                $hasPrBase -and [string]$invocation.FailureMessage) {
                $fixtureCheckOk = $true
            }
        }
    }
    Assert-Gate 'gate-docs-check-fixture-freeze' $fixtureCheckOk 'Get-DocsCheckPlan -MergeBase abc must include fixture-freeze invoking scripts/check-fixture-freeze.ps1 -PrBase abc with a failure message'
    Assert-Gate 'gate-docs-check-doc-consistency' (Test-DocsCheckInvocation 'doc-consistency' 'scripts/check-doc-consistency.ps1') 'Get-DocsCheckPlan must include doc-consistency invoking scripts/check-doc-consistency.ps1 with a failure message'
    Assert-Gate 'gate-docs-check-adr-status' (Test-DocsCheckInvocation 'adr-status' 'scripts/check-adr-status.ps1') 'Get-DocsCheckPlan must include adr-status invoking scripts/check-adr-status.ps1 with a failure message'

    # --- CI critical-path workflow and docs-only classification ---
    $ciPath = Join-Path (Split-Path -Parent $PSScriptRoot) '.github/workflows/ci.yml'
    $ciText = Get-Content -Raw -LiteralPath $ciPath
    $triagePath = Join-Path $PSScriptRoot 'queue-runner/triage.ps1'
    $triageText = Get-Content -Raw -LiteralPath $triagePath
    $ciChangesBlock = [string](Get-CiYamlJobBlock $ciText 'changes')
    $ciUnitBlock = [string](Get-CiYamlJobBlock $ciText 'unit_test')
    $ciPerfBlock = [string](Get-CiYamlJobBlock $ciText 'perf_tests')
    $ciScriptsSelfBlock = [string](Get-CiYamlJobBlock $ciText 'scripts_selftest')
    $ciQueueSelfBlock = [string](Get-CiYamlJobBlock $ciText 'queue_runner_selftest')

    $hostRustDocs = $null
    if (Get-Command Get-RustSurfaceDocs -ErrorAction SilentlyContinue) {
        $hostRustDocs = @(Get-RustSurfaceDocs)
    }
    $ciRustDocs = Get-CiRustReadDocs $ciChangesBlock
    $triageRustDocs = Get-TriageRustDocs $triageText
    $rustDocsParityOk = ($null -ne $hostRustDocs) -and ($hostRustDocs.Count -eq 0) -and
        ($null -ne $ciRustDocs) -and ($ciRustDocs.Count -eq 0) -and
        (Test-StringArrayEqual $hostRustDocs $ciRustDocs) -and
        ($null -ne $triageRustDocs) -and ($triageRustDocs.Count -eq 0) -and
        (Test-StringArrayEqual $hostRustDocs $triageRustDocs)
    $hostRustDocsCount = 0
    if ($null -ne $hostRustDocs) { $hostRustDocsCount = $hostRustDocs.Count }
    $ciRustDocsCount = -1
    if ($null -ne $ciRustDocs) { $ciRustDocsCount = $ciRustDocs.Count }
    $triageRustDocsCount = -1
    if ($null -ne $triageRustDocs) { $triageRustDocsCount = $triageRustDocs.Count }
    Assert-Gate 'ci-docs-only-rust-read-docs-parity' $rustDocsParityOk ("Get-RustSurfaceDocs present=$($null -ne $hostRustDocs) count=$hostRustDocsCount; ci=$ciRustDocsCount; triage=$triageRustDocsCount")

    $rustReadClassificationOk = $true
    foreach ($docPath in @(
            'docs/developer/queue-lanes.md',
            'docs/tracking/items.csv',
            'docs/audits/design-patterns/agreed-findings.md',
            'docs/adr/0016-performance-benchmarking.md')) {
        if ((Test-RustSurfaceDoc $docPath) -or (-not (Test-DocsOnly -Paths @($docPath)))) {
            $rustReadClassificationOk = $false
        }
    }
    Assert-Gate 'ci-docs-only-rust-read-doc-classification' $rustReadClassificationOk 'the doc-consistency inputs must not be Rust-surface and must be docs-only'

    $unitNameOk = $ciUnitBlock -match '(?m)^    name:\s*Rust tests\s*$'
    $unitNeedsOk = $ciUnitBlock -match '(?m)^    needs:\s*build_debug\s*$'
    $unitDownloadOk = $ciUnitBlock.Contains('Download debug binaries') -and
        $ciUnitBlock.Contains('flex-odbc-debug-binaries')
    $unitPackages = @('flex-odbc', 'flex-odbc-proto', 'flex-odbc-server', 'flex-odbc-setup', 'flex-odbc-test-support', 'flex-odbc-perf', 'client-simulator')
    $unitRunnerMatch = [regex]::Match($ciUnitBlock, '(?m)^\s*run:\s*\.\\scripts\\run-test-binaries\.ps1 -Package (.+)$')
    $unitRunnerOk = $unitRunnerMatch.Success -and
        (@($unitPackages | Where-Object { -not $unitRunnerMatch.Groups[1].Value.Contains("'$_'") }).Count -eq 0)
    $unitSequentialCommands = @(
        'cargo test -p flex-odbc --lib -- --test-threads=1',
        'cargo test -p flex-odbc-proto -- --test-threads=1',
        'cargo test -p flex-odbc-server -- --test-threads=1',
        'cargo test -p flex-odbc-setup -- --test-threads=1',
        'cargo test -p flex-odbc-test-support -- --test-threads=1',
        'cargo test -p flex-odbc-perf -- --test-threads=1',
        'cargo test -p client-simulator -- --test-threads=1'
    )
    $unitNoSequentialOk = (@($unitSequentialCommands | Where-Object { $ciUnitBlock.Contains($_) }).Count -eq 0)
    $unitPerfOk = $ciUnitBlock.Contains('Perf DLL transport parity') -and
        $ciUnitBlock.Contains('FLEX_ODBC_DLL') -and
        $ciUnitBlock.Contains('artifacts\flex_odbc_test.dll') -and
        $ciUnitBlock.Contains('cargo test -p flex-odbc-perf --test mock_acceptance dll_transport_parity -- --ignored --test-threads=1')
    $unitStageIndex = $ciUnitBlock.IndexOf('Stage test binaries')
    $unitDaclIndex = $ciUnitBlock.IndexOf('restrict-launch-dacl.ps1')
    $unitGuardTestedOk = $ciUnitBlock.Contains("`$tested = @('flex-odbc', 'flex-odbc-proto', 'flex-odbc-server', 'flex-odbc-setup', 'flex-odbc-test-support', 'flex-odbc-perf', 'client-simulator')")
    $unitGuardExcludedOk = $ciUnitBlock.Contains("`$excluded = @('flex-odbc-abi-tests', 'flex-odbc-test-harness', 'flex-odbc-rust-sample')")
    $unitKeepStepsOk = $ciUnitBlock.Contains('fetch-depth: 0') -and
        $ciUnitBlock.Contains('Workspace member coverage guard') -and
        $unitGuardTestedOk -and $unitGuardExcludedOk -and
        $ciUnitBlock.Contains('Stage test binaries') -and
        $ciUnitBlock.Contains('artifacts\flex-odbc-mock-sidecar.exe') -and
        $ciUnitBlock.Contains('target\debug\flex-odbc-mock-sidecar.exe') -and
        $ciUnitBlock.Contains('artifacts\flex_odbc_test.dll') -and
        $ciUnitBlock.Contains('target\test-dll\debug\flex_odbc.dll') -and
        ($unitStageIndex -ge 0) -and ($unitDaclIndex -gt $unitStageIndex) -and
        $ciUnitBlock.Contains('restrict-launch-dacl.ps1') -and
        $ciUnitBlock.Contains('Proto schema compatibility guard') -and
        ($ciUnitBlock -match 'PROTO_COMPAT_BASE\s*[:=]\s*[''"]?origin/main') -and
        $ciUnitBlock.Contains('cargo test -p flex-odbc-proto --test schema_compat -- --test-threads=1') -and
        $ciUnitBlock.Contains('Assert an elevated runner') -and
        ($ciUnitBlock -match 'FLEX_ODBC_REAL_TLS\s*[:=]\s*[''"]?1') -and
        $ciUnitBlock.Contains('Remove any leftover test CA')
    $noPerfTestsJob = [string]::IsNullOrEmpty($ciPerfBlock)
    Assert-Gate 'ci-unit-tests-keep-build-debug' ($unitNameOk -and $unitNeedsOk -and $unitDownloadOk -and $unitRunnerOk -and $unitNoSequentialOk -and $unitPerfOk -and $unitKeepStepsOk -and $noPerfTestsJob) ("unit_test name Rust tests=$unitNameOk, needs build_debug=$unitNeedsOk, downloads debug binaries=$unitDownloadOk, runner packages=$unitRunnerOk, no sequential package commands=$unitNoSequentialOk, perf parity=$unitPerfOk, kept steps=$unitKeepStepsOk (guard tested=$unitGuardTestedOk excluded=$unitGuardExcludedOk stage=$unitStageIndex dacl=$unitDaclIndex), no perf_tests job=$noPerfTestsJob")

    # CI033-ci-speedup-followups: the three tail commands (perf DLL parity,
    # proto schema compatibility, TLS 307) run concurrently in one PowerShell
    # step after Unit tests and the elevated-runner assert and before the CA
    # cleanup. Each child gets its own environment; the step fails if any child
    # exits non-zero. No step-level env mapping is allowed.
    $unitStepBlocks = @(Get-CiJobStepBlocks $ciUnitBlock)
    $unitTestsStepIndex = Find-CiStepIndex $unitStepBlocks 'name: Unit tests'
    $elevatedStepIndex = Find-CiStepIndex $unitStepBlocks 'name: Assert an elevated runner'
    $caCleanupStepIndex = Find-CiStepIndex $unitStepBlocks 'name: Remove any leftover test CA'
    $unitPerfCmd = 'cargo test -p flex-odbc-perf --test mock_acceptance dll_transport_parity -- --ignored --test-threads=1'
    $unitProtoCmd = 'cargo test -p flex-odbc-proto --test schema_compat -- --test-threads=1'
    $unitTlsCmd = 'cargo test -p flex-odbc --lib winhttp_does_not_follow_a_307 -- --ignored --test-threads=1'
    $unitPerfStepIndex = Find-CiStepIndex $unitStepBlocks $unitPerfCmd
    $unitProtoStepIndex = Find-CiStepIndex $unitStepBlocks $unitProtoCmd
    $unitTlsStepIndex = Find-CiStepIndex $unitStepBlocks $unitTlsCmd
    $tailSameStepOk = ($unitPerfStepIndex -ge 0) -and
        ($unitPerfStepIndex -eq $unitProtoStepIndex) -and
        ($unitPerfStepIndex -eq $unitTlsStepIndex)
    $tailOrderOk = ($unitTestsStepIndex -ge 0) -and ($elevatedStepIndex -gt $unitTestsStepIndex) -and
        $tailSameStepOk -and ($unitPerfStepIndex -gt $elevatedStepIndex) -and
        ($caCleanupStepIndex -gt $unitPerfStepIndex)
    $tailText = ''
    if ($tailSameStepOk) { $tailText = [string]$unitStepBlocks[$unitPerfStepIndex] }
    $tailShellOk = $tailText -match '(?m)^ {8}shell:\s*pwsh\s*$'
    $tailNoStepEnvOk = $tailText -notmatch '(?m)^ {8}env:\s*\r?$'
    $tailLabelsOk = $tailText.Contains('Perf DLL transport parity') -and
        $tailText.Contains('Proto schema compatibility guard') -and
        $tailText.Contains('TLS 307 tests')
    $tailEnvOk = $tailText.Contains('FLEX_ODBC_DLL') -and
        $tailText.Contains('artifacts\flex_odbc_test.dll') -and
        $tailText.Contains('PROTO_COMPAT_BASE') -and
        $tailText.Contains('origin/main') -and
        ($tailText -match 'FLEX_ODBC_REAL_TLS\s*=\s*[''"]?1\b')
    # Per-child env isolation (review finding 0003): every $env: assignment
    # must sit inside a Start-Job/Start-Process child block, never in the
    # parent shell, and the child block that runs each command must carry that
    # command's variable. A Start-Process -Environment implementation has no
    # $env: assignments and passes this check via the zero-assignment branch.
    $tailLines = @($tailText -split "`r?`n")
    $tailChildBlocks = @()
    $tailCurrentLines = @()
    $tailInChild = $false
    $tailDepth = 0
    $tailBaseDepth = 0
    foreach ($tailLine in $tailLines) {
        $tailLaunches = $tailLine -match '\bStart-Job\b|\bStart-Process\b'
        $tailOpens = ([regex]::Matches($tailLine, '\{')).Count
        $tailCloses = ([regex]::Matches($tailLine, '\}')).Count
        if (-not $tailInChild) {
            if ($tailLaunches -and ($tailOpens -gt 0)) {
                $tailCurrentLines = @($tailLine)
                $tailBaseDepth = $tailDepth
                $tailDepth += $tailOpens - $tailCloses
                if ($tailDepth -gt $tailBaseDepth) { $tailInChild = $true }
                else {
                    $tailChildBlocks += ($tailCurrentLines -join "`n")
                    $tailCurrentLines = @()
                }
            } else {
                $tailDepth += $tailOpens - $tailCloses
            }
            continue
        }
        $tailCurrentLines += $tailLine
        $tailDepth += $tailOpens - $tailCloses
        if ($tailDepth -le $tailBaseDepth) {
            $tailChildBlocks += ($tailCurrentLines -join "`n")
            $tailCurrentLines = @()
            $tailInChild = $false
        }
    }
    if ($tailCurrentLines.Count -gt 0) { $tailChildBlocks += ($tailCurrentLines -join "`n") }
    $tailEnvAssignments = @()
    $tailEnvOutsideChild = @()
    foreach ($tailLine in $tailLines) {
        $tailEnvMatch = [regex]::Match($tailLine, '\$\{?env:([A-Za-z0-9_]+)\}?\s*=')
        if (-not $tailEnvMatch.Success) { continue }
        $tailEnvVar = $tailEnvMatch.Groups[1].Value
        $tailEnvAssignments += $tailEnvVar
        $tailInAnyChild = $false
        foreach ($tailChildBlock in $tailChildBlocks) {
            if ($tailChildBlock.Contains($tailLine.Trim())) { $tailInAnyChild = $true; break }
        }
        if (-not $tailInAnyChild) { $tailEnvOutsideChild += $tailEnvVar }
    }
    $tailEnvPairOk = $true
    if ($tailEnvAssignments.Count -gt 0) {
        $tailEnvTargets = @(
            @{ Cmd = $unitPerfCmd; Var = 'FLEX_ODBC_DLL' },
            @{ Cmd = $unitProtoCmd; Var = 'PROTO_COMPAT_BASE' },
            @{ Cmd = $unitTlsCmd; Var = 'FLEX_ODBC_REAL_TLS' }
        )
        foreach ($tailTarget in $tailEnvTargets) {
            $tailTargetBlock = $null
            foreach ($tailChildBlock in $tailChildBlocks) {
                if ($tailChildBlock.Contains($tailTarget.Cmd)) { $tailTargetBlock = $tailChildBlock; break }
            }
            if ($null -eq $tailTargetBlock) { $tailEnvPairOk = $false; break }
            if ($tailTargetBlock -notmatch ('\$\{?env:' + $tailTarget.Var + '\}?\s*=')) { $tailEnvPairOk = $false; break }
        }
        $tailEnvSetOk = ($tailEnvAssignments.Count -eq 3) -and
            (@($tailEnvAssignments | Where-Object { $_ -notin @('FLEX_ODBC_DLL', 'PROTO_COMPAT_BASE', 'FLEX_ODBC_REAL_TLS') }).Count -eq 0) -and
            (@($tailEnvAssignments | Group-Object | Where-Object { $_.Count -ne 1 }).Count -eq 0)
    } else {
        $tailEnvSetOk = $true
    }
    $tailEnvIsolationOk = ($tailEnvOutsideChild.Count -eq 0) -and $tailEnvSetOk -and $tailEnvPairOk
    $tailLaunchOk = (($tailText -match '\bStart-Process\b') -and ($tailText -match '-PassThru\b') -and ($tailText -notmatch '\s-Wait\b')) -or
        ($tailText -match '\bStart-Job\b')
    $tailWaitOk = $tailText -match '\bWait-Process\b|\bWait-Job\b|\bWaitForExit\s*\(|\bReceive-Job\b'
    $tailExitOk = ($tailText -match '\.ExitCode\b|\$LASTEXITCODE\b') -and
        ($tailText -match '\bexit\s+[1-9]\b|\bthrow\b')
    $tailOverlapOk = $tailSameStepOk -and $tailOrderOk -and $tailShellOk -and $tailNoStepEnvOk -and
        $tailLabelsOk -and $tailEnvOk -and $tailEnvIsolationOk -and $tailLaunchOk -and $tailWaitOk -and $tailExitOk
    Assert-Gate 'ci-unit-tests-tail-overlap' $tailOverlapOk ("unit_test tail commands must run concurrently in one pwsh step after Unit tests and the elevated assert, before CA cleanup, with per-child env isolation and any-failure exit; sameStep=$tailSameStepOk (perf=$unitPerfStepIndex proto=$unitProtoStepIndex tls=$unitTlsStepIndex) order=$tailOrderOk (unit=$unitTestsStepIndex elevated=$elevatedStepIndex ca=$caCleanupStepIndex) shell=$tailShellOk noStepEnv=$tailNoStepEnvOk labels=$tailLabelsOk env=$tailEnvOk envIsolation=$tailEnvIsolationOk (assignments=$($tailEnvAssignments -join ',') outsideChild=$($tailEnvOutsideChild -join ',') pair=$tailEnvPairOk set=$tailEnvSetOk childBlocks=$($tailChildBlocks.Count)) launch=$tailLaunchOk wait=$tailWaitOk exit=$tailExitOk")

    $ciConformanceBlock = [string](Get-CiYamlJobBlock $ciText 'conformance')
    $conformanceRunnerOk = $ciConformanceBlock.Contains('cargo test -p flex-odbc-test-harness --no-run') -and
        $ciConformanceBlock.Contains('restrict-launch-dacl.ps1 -Executable') -and
        $ciConformanceBlock.Contains('.\scripts\run-test-binaries.ps1 -Package flex-odbc-test-harness') -and
        ($ciConformanceBlock -notmatch '(?m)^\s*run:\s*cargo test -p flex-odbc-test-harness -- --test-threads=1\s*$')
    Assert-Gate 'ci-conformance-uses-test-runner' $conformanceRunnerOk 'conformance must keep the harness build and DACL steps and run the harness through scripts/run-test-binaries.ps1'

    $ciAbiBlock = [string](Get-CiYamlJobBlock $ciText 'abi_test')
    $abiReleaseExportOk = $ciAbiBlock.Contains('Release DLL export table') -and
        $ciAbiBlock.Contains('FLEX_ODBC_DLL: ${{ github.workspace }}\artifacts\flex_odbc.dll') -and
        $ciAbiBlock.Contains('cargo test -p flex-odbc-abi-tests --test export_table -- --test-threads=1')
    $abiRunnerIndex = $ciAbiBlock.IndexOf('.\scripts\run-test-binaries.ps1 -Package flex-odbc-abi-tests')
    $abiDmIndex = $ciAbiBlock.IndexOf('Driver Manager tier')
    $abiRunnerOk = ($abiRunnerIndex -ge 0) -and
        $ciAbiBlock.Contains('FLEX_ODBC_DLL: ${{ github.workspace }}\artifacts\flex_odbc_test.dll') -and
        $ciAbiBlock.Contains('FLEX_ODBC_SETUP_DLL: ${{ github.workspace }}\artifacts\flex_odbc_setup.dll') -and
        $ciAbiBlock.Contains('-Env @{ FLEX_ODBC_DLL = $env:FLEX_ODBC_DLL; FLEX_ODBC_SETUP_DLL = $env:FLEX_ODBC_SETUP_DLL }') -and
        ($ciAbiBlock -notmatch '(?m)^\s*run:\s*cargo test -p flex-odbc-abi-tests -- --test-threads=1\s*$') -and
        $abiRunnerIndex -lt $abiDmIndex -and
        $ciAbiBlock.Contains('.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup')
    Assert-Gate 'ci-abi-uses-test-runner' ($abiReleaseExportOk -and $abiRunnerOk) ("release export table=$abiReleaseExportOk; runner=$abiRunnerOk (runner index=$abiRunnerIndex, dm index=$abiDmIndex)")

    $ciRunnerPlan = Get-SelfTestRunnerPlan -RepoRoot $RepoRoot
    $ciRunnerCommands = @($ciRunnerPlan.Commands)
    function Test-CiRunnerCommand([string]$Script, [string]$Switch) {
        return [bool](@($ciRunnerCommands | Where-Object {
                    ([string]$_.Script -replace '\\', '/') -eq $Script -and [string]$_.Switch -eq $Switch
                }))
    }
    $ciSelfRunnerOk = $ciScriptsSelfBlock.Contains('.\scripts\run-script-selftests.ps1') -and
        ($ciScriptsSelfBlock -match '-ScriptsOnly') -and
        (Test-CiRunnerCommand 'scripts/run-test-binaries.ps1' '-SelfTest')
    Assert-Gate 'ci-selftest-runs-test-runner' $ciSelfRunnerOk 'scripts_selftest must invoke scripts/run-script-selftests.ps1 -ScriptsOnly, whose plan runs scripts/run-test-binaries.ps1 -SelfTest'

    $testRunnerPath = Join-Path $RepoRoot 'scripts\run-test-binaries.ps1'
    $testRunnerText = ''
    if (Test-Path -LiteralPath $testRunnerPath) { $testRunnerText = Get-Content -Raw -LiteralPath $testRunnerPath }
    $testScriptText = Get-Content -Raw -LiteralPath (Join-Path $RepoRoot 'scripts\test.ps1')
    # One throttle-3 wave runs every binary; failed binaries are retried
    # serially at throttle 1. The runner keeps no maintained target lists, and
    # every job gets its own FLEX_ODBC_OAUTH_CACHE_ROOT.
    $runnerForbidden = @(
        'SerialTail', 'SlowFirst', 'AuthCacheRootTargets',
        'Select-SerialTailBinaries', 'Assert-AuthCacheRootTargets',
        'Get-OrderedParallelBinaries'
    )
    $runnerAbsentOk = (@($runnerForbidden | Where-Object {
                $testRunnerText.IndexOf($_, [System.StringComparison]::OrdinalIgnoreCase) -ge 0
            }).Count -eq 0)
    $retryHelperMatch = [regex]::Match($testRunnerText, '(?s)function\s+Invoke-BinaryWaveWithRetry\b.*?(?=\r?\nfunction\s)')
    $retryHelperText = if ($retryHelperMatch.Success) { $retryHelperMatch.Value } else { '' }
    $runnerWiringOk = ($testRunnerText -match '\[int\]\$Throttle\s*=\s*3') -and
        ($testRunnerText -match '\[switch\]\$SelfTest') -and
        ($testRunnerText -match 'function Assert-NoDocTests') -and
        ($testRunnerText -match '(?m)\$\w+\[[''"]FLEX_ODBC_OAUTH_CACHE_ROOT[''"]\]\s*=\s*\$\w+') -and
        ($testRunnerText -match 'PASS \(serial retry\)') -and
        ($retryHelperText -match 'Invoke-BinaryWave\b') -and
        ($retryHelperText -match '-Throttle\s+1\b') -and
        ($testScriptText -match '\[int\]\$Throttle\s*=\s*3') -and
        $testScriptText.Contains('run-test-binaries.ps1') -and
        $testScriptText.Contains('PackageTimeoutSeconds') -and
        $testScriptText.Contains('HarnessTimeoutSeconds')
    Assert-Gate 'test-runner-wiring' ($runnerAbsentOk -and $runnerWiringOk) ("removed lists and options absent=$runnerAbsentOk; runner wiring=$runnerWiringOk")

    $ciJobNames = @(Get-CiYamlJobNames $ciText)
    $missingTimeout = @()
    $ciTimeouts = @{}
    foreach ($ciJobName in $ciJobNames) {
        $jobBlock = [string](Get-CiYamlJobBlock $ciText $ciJobName)
        $timeoutMatch = [regex]::Match($jobBlock, '(?m)^\s+timeout-minutes:\s*(\d+)\s*$')
        if ($timeoutMatch.Success) {
            $ciTimeouts[$ciJobName] = [int]$timeoutMatch.Groups[1].Value
        } else {
            $missingTimeout += $ciJobName
        }
    }
    $changesTimeoutOk = $ciTimeouts.ContainsKey('changes') -and $ciTimeouts['changes'] -eq 1
    $samplesTimeoutOk = $true
    foreach ($sampleJob in @('samples_rust', 'samples_csharp', 'samples_java')) {
        if (-not $ciTimeouts.ContainsKey($sampleJob) -or $ciTimeouts[$sampleJob] -ne 5) {
            $samplesTimeoutOk = $false
        }
    }
    $queueSelfTimeoutOk = $ciTimeouts.ContainsKey('queue_runner_selftest') -and $ciTimeouts['queue_runner_selftest'] -eq 10
    $sampleTimeouts = (@('samples_rust', 'samples_csharp', 'samples_java') | ForEach-Object { "$_=$($ciTimeouts[$_])" }) -join ','
    Assert-Gate 'ci-jobs-timeout-minutes' (($ciJobNames.Count -gt 0) -and ($missingTimeout.Count -eq 0) -and $changesTimeoutOk -and $samplesTimeoutOk -and $queueSelfTimeoutOk) ("missing timeout-minutes: " + ($missingTimeout -join ', ') + "; changes=$($ciTimeouts['changes']); $sampleTimeouts; queue_runner_selftest=$($ciTimeouts['queue_runner_selftest'])")

    $scriptsSelfSplitOk = ($ciScriptsSelfBlock -notmatch 'queue-runner\.ps1') -and
        ($ciScriptsSelfBlock -notmatch '-SelfTestCheckWait') -and
        $ciScriptsSelfBlock.Contains('Run script self-tests') -and
        $ciScriptsSelfBlock.Contains('Install PSScriptAnalyzer') -and
        $ciScriptsSelfBlock.Contains('.\scripts\run-script-selftests.ps1') -and
        ($ciScriptsSelfBlock -match '-ScriptsOnly') -and
        ($ciScriptsSelfBlock -match '(?m)^    name:\s*Script self-tests\s*$') -and
        ($ciScriptsSelfBlock -match '(?m)^    needs:\s*changes\s*$') -and
        ($ciScriptsSelfBlock -match "needs\.changes\.outputs\.scripts == 'true'") -and
        ($ciScriptsSelfBlock -match "needs\.changes\.result != 'success'") -and
        ($ciScriptsSelfBlock -match '(?m)^    timeout-minutes:\s*20\s*$')
    $queueSelfOk = (-not [string]::IsNullOrEmpty($ciQueueSelfBlock)) -and
        $ciQueueSelfBlock.Contains('.\scripts\run-script-selftests.ps1') -and
        ($ciQueueSelfBlock -match '-QueueRunnerOnly') -and
        (@($ciRunnerPlan.QueueRunnerSwitches).Count -ge 10) -and
        ($ciQueueSelfBlock -match '(?m)^    needs:\s*changes\s*$') -and
        ($ciQueueSelfBlock -match "needs\.changes\.outputs\.scripts == 'true'") -and
        ($ciQueueSelfBlock -match "needs\.changes\.result != 'success'") -and
        ($ciQueueSelfBlock -match '(?m)^    timeout-minutes:\s*\d+\s*$')
    Assert-Gate 'ci-selftest-jobs-split' ($scriptsSelfSplitOk -and $queueSelfOk) ("scripts_selftest split=$scriptsSelfSplitOk, queue_runner_selftest=$queueSelfOk")

    # --- doc-consistency and ADR status checks (WFL043-doc-consistency-rust-tests) ---
    $ciDocsBlock = [string](Get-CiYamlJobBlock $ciText 'docs_checks')
    Assert-Gate 'ci-docs-checks-run-doc-consistency' ($ciDocsBlock.Contains('.\scripts\check-doc-consistency.ps1')) 'docs_checks must run .\scripts\check-doc-consistency.ps1'
    Assert-Gate 'ci-docs-checks-run-adr-status' ($ciDocsBlock.Contains('.\scripts\check-adr-status.ps1')) 'docs_checks must run .\scripts\check-adr-status.ps1'
    $ciSelfDocConsistencyOk = $ciScriptsSelfBlock.Contains('.\scripts\run-script-selftests.ps1') -and
        (Test-CiRunnerCommand 'scripts/check-doc-consistency.ps1' '-SelfTest')
    $ciSelfAdrStatusOk = $ciScriptsSelfBlock.Contains('.\scripts\run-script-selftests.ps1') -and
        (Test-CiRunnerCommand 'scripts/check-adr-status.ps1' '-SelfTest')
    Assert-Gate 'ci-selftest-runs-doc-consistency' $ciSelfDocConsistencyOk 'scripts_selftest must invoke the runner, whose plan runs scripts/check-doc-consistency.ps1 -SelfTest'
    Assert-Gate 'ci-selftest-runs-adr-status' $ciSelfAdrStatusOk 'scripts_selftest must invoke the runner, whose plan runs scripts/check-adr-status.ps1 -SelfTest'

    $docsConsistencyScript = Join-Path $RepoRoot 'scripts\check-doc-consistency.ps1'
    $adrStatusScript = Join-Path $RepoRoot 'scripts\check-adr-status.ps1'
    Assert-Gate 'doc-consistency-scripts-exist' ((Test-Path -LiteralPath $docsConsistencyScript) -and (Test-Path -LiteralPath $adrStatusScript)) 'scripts/check-doc-consistency.ps1 and scripts/check-adr-status.ps1 must exist'
    $rustDocReadHits = @(Get-RustDocReadHits)
    Assert-Gate 'doc-consistency-no-rust-doc-reads' ($rustDocReadHits.Count -eq 0) ("Rust files still read docs directly: " + ($rustDocReadHits -join ', '))

    # --- CI workflow dedup and cache cleanup (CI6-CI10) ---
    $ciText = Get-Content -Raw -LiteralPath (Join-Path $RepoRoot '.github\workflows\ci.yml')
    $stageBinariesPath = Join-Path $RepoRoot '.github\actions\stage-binaries\action.yml'
    $stageBinariesText = ''
    if (Test-Path -LiteralPath $stageBinariesPath) {
        $stageBinariesText = Get-Content -Raw -LiteralPath $stageBinariesPath
    }

    # CI006-launch-dacl-block-duplicated: one shared DACL script, called from ci.yml and stage-binaries.
    $daclScriptPath = Join-Path $RepoRoot 'scripts\restrict-launch-dacl.ps1'
    $daclScriptOk = $false
    $daclScriptDetail = 'missing scripts/restrict-launch-dacl.ps1'
    if (Test-Path -LiteralPath $daclScriptPath) {
        $daclScript = Get-Content -Raw -LiteralPath $daclScriptPath
        $daclScriptOk = (
            $daclScript -match '(?m)^\s*param\s*\(' -and
            $daclScript -match '\[string\[\]\]\$Executable\s*=\s*@\(\)' -and
            $daclScript -match "ErrorActionPreference\s*=\s*['""]Stop['""]" -and
            $daclScript -match 'S-1-5-18' -and
            $daclScript -match 'S-1-5-32-544' -and
            $daclScript -match 'FullControl' -and
            $daclScript -match 'SetAccessRuleProtection' -and
            $daclScript -match 'ContainerInherit' -and
            $daclScript -match 'ObjectInherit' -and
            $daclScript -match 'Set-Acl' -and
            $daclScript -match 'volume' -and
            $daclScript -match 'catch' -and
            $daclScript -match 'Write-(Host|Output)' -and
            $daclScript -match 'throw'
        )
        $daclScriptDetail = "missing required DACL script content"
    }
    $daclUnitBlock = [string](Get-CiYamlJobBlock $ciText 'unit_test')
    $daclConfBlock = [string](Get-CiYamlJobBlock $ciText 'conformance')
    $daclUnitOk = ($daclUnitBlock -match '\.\\scripts\\restrict-launch-dacl\.ps1') -and ($daclUnitBlock -notmatch '-Executable')
    $daclConfOk = ($daclConfBlock -match 'restrict-launch-dacl\.ps1\s+-Executable') -and
        $daclConfBlock.Contains('target\debug\flex-odbc-stub-provider.exe') -and
        $daclConfBlock.Contains('target\debug\flex-odbc-mock-sidecar.exe')
    $daclStageOk = ($stageBinariesText -match 'restrict-launch-dacl\.ps1\s+-Executable') -and
        $stageBinariesText.Contains('target\debug\flex-odbc-mock-sidecar.exe')
    $daclInlineOk = ($ciText -notmatch 'SetAccessRuleProtection') -and ($stageBinariesText -notmatch 'SetAccessRuleProtection')
    Assert-Gate 'ci-dacl-script-extracted' ($daclScriptOk -and $daclUnitOk -and $daclConfOk -and $daclStageOk -and $daclInlineOk) ("script=$daclScriptOk ($daclScriptDetail); unit_test=$daclUnitOk conformance=$daclConfOk stage_binaries=$daclStageOk no_inline=$daclInlineOk")

    # CI007-ci-cargo-cache-duplication: install-rust composite action.
    $installRustPath = Join-Path $RepoRoot '.github\actions\install-rust\action.yml'
    $installRustActionOk = $false
    if (Test-Path -LiteralPath $installRustPath) {
        $installRustText = Get-Content -Raw -LiteralPath $installRustPath
        $componentsDefault = Get-CiActionInputDefault $installRustText 'components'
        $installRustActionOk = ($installRustText -match 'using:\s*composite') -and
            ($null -ne $componentsDefault) -and ($componentsDefault -eq '') -and
            ($installRustText -match 'dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31') -and
            ($installRustText -match 'toolchain:\s*1\.100\.1') -and
            ($installRustText -match 'components:\s*\$\{\{\s*inputs\.components\s*\}\}')
    }
    $installRustUses = ([regex]::Matches($ciText, '\./\.github/actions/install-rust\b')).Count
    $installRustJobInputsOk = $true
    $installRustInputDetail = ''
    foreach ($job in @(
            'dependency_scan', 'lint', 'build_debug', 'build_release', 'unit_test',
            'abi_test', 'conformance', 'samples_rust', 'perf')) {
        $block = [string](Get-CiYamlJobBlock $ciText $job)
        $use = Get-CiActionUseBlock $block './.github/actions/install-rust'
        if (-not $use) { $installRustJobInputsOk = $false; $installRustInputDetail = "missing use in $job"; break }
        $components = Get-CiActionWithValue $use 'components'
        if ($job -eq 'lint') {
            if ($components -ne 'rustfmt, clippy') { $installRustJobInputsOk = $false; $installRustInputDetail = "$job components '$components'"; break }
        } elseif ($null -ne $components) {
            $installRustJobInputsOk = $false
            $installRustInputDetail = "$job has unexpected components '$components'"
            break
        }
    }
    $installRustInlineOk = $ciText -notmatch 'dtolnay/rust-toolchain'
    Assert-Gate 'ci-install-rust-action' ($installRustActionOk -and ($installRustUses -eq 9) -and $installRustJobInputsOk -and $installRustInlineOk) ("action=$installRustActionOk uses=$installRustUses per_job=$installRustJobInputsOk ($installRustInputDetail) no_inline=$installRustInlineOk")

    # CI007-ci-cargo-cache-duplication: cargo-cache composite action.
    $cargoCachePath = Join-Path $RepoRoot '.github\actions\cargo-cache\action.yml'
    $cargoCacheActionOk = $false
    if (Test-Path -LiteralPath $cargoCachePath) {
        $cargoCacheText = Get-Content -Raw -LiteralPath $cargoCachePath
        $cargoCacheSteps = @(Get-CiActionStepBlocks $cargoCacheText)
        $cacheSha = '55cc8345863c7cc4c66a329aec7e433d2d1c52a9'
        $depsCacheStep = $cargoCacheSteps | Where-Object { $_ -match '~/.cargo/registry' -and $_ -match ('uses:\s*actions/cache@' + $cacheSha) } | Select-Object -First 1
        $depsRestoreStep = $cargoCacheSteps | Where-Object { $_ -match '~/.cargo/registry' -and $_ -match ('uses:\s*actions/cache/restore@' + $cacheSha) } | Select-Object -First 1
        $debugCacheStep = $cargoCacheSteps | Where-Object { $_ -match 'target/debug' -and $_ -match ('uses:\s*actions/cache@' + $cacheSha) } | Select-Object -First 1
        $debugRestoreStep = $cargoCacheSteps | Where-Object { $_ -match 'target/debug' -and $_ -match ('uses:\s*actions/cache/restore@' + $cacheSha) } | Select-Object -First 1
        $releaseCacheStep = $cargoCacheSteps | Where-Object { $_ -match 'target/release' -and $_ -match ('uses:\s*actions/cache@' + $cacheSha) } | Select-Object -First 1
        $releaseRestoreStep = $cargoCacheSteps | Where-Object { $_ -match 'target/release' -and $_ -match ('uses:\s*actions/cache/restore@' + $cacheSha) } | Select-Object -First 1
        $cargoCacheDefaultsOk = ((Get-CiActionInputDefault $cargoCacheText 'save-deps') -eq 'false') -and
            ((Get-CiActionInputDefault $cargoCacheText 'save-target') -eq 'false') -and
            ((Get-CiActionInputDefault $cargoCacheText 'target') -eq 'debug') -and
            ((Get-CiActionInputDefault $cargoCacheText 'test-dll') -eq 'false') -and
            ($null -eq (Get-CiActionInputDefault $cargoCacheText 'save'))
        $cargoCacheLegacyOk = $cargoCacheText -notmatch 'inputs\.save(?![-A-Za-z0-9_])'
        $cargoCacheActionOk = ($cargoCacheText -match 'using:\s*composite') -and
            $cargoCacheDefaultsOk -and
            $cargoCacheLegacyOk -and
            $cargoCacheText.Contains('~/.cargo/registry') -and
            $cargoCacheText.Contains('~/.cargo/git') -and
            ($cargoCacheText -match 'key:\s*["'']?\$\{\{\s*runner\.os\s*\}\}-cargo-deps-\$\{\{\s*hashFiles\(["'']\*\*/Cargo\.lock["''],\s*["'']\*\*/Cargo\.toml["''],\s*["'']rust-toolchain\.toml["'']\)\s*\}\}["'']?') -and
            ($cargoCacheText -match 'restore-keys:\s*(?:\|\s*\r?\n\s*)?\$\{\{\s*runner\.os\s*\}\}-cargo-deps-') -and
            ($cargoCacheText -match 'key:\s*["'']?\$\{\{\s*runner\.os\s*\}\}-cargo-debug-\$\{\{\s*hashFiles\(["'']\*\*/Cargo\.lock["''],\s*["'']\*\*/Cargo\.toml["''],\s*["'']rust-toolchain\.toml["'']\)\s*\}\}-\$\{\{\s*hashFiles\(["'']sdk/\*\*/\*\.rs["''],\s*["'']crates/\*\*/\*\.rs["''],\s*["'']setup/\*\*/\*\.rs["''],\s*["'']test-harness/\*\*/\*\.rs["''],\s*["'']samples/\*\*/\*\.rs["''],\s*["'']tools/client-simulator/\*\*/\*\.rs["''],\s*["'']tools/perf/\*\*/\*\.rs["''],\s*["'']proto/\*\*/\*\.proto["''],\s*["'']config/setup-schema\.json["''],\s*["'']sdk/abi-tests/exported-symbols\.txt["''],\s*["'']tools/client-simulator/power-bi/direct-query/direct-query-cases\.json["''],\s*["'']test-data/expected/sql-normalization\.json["''],\s*["'']setup/flex_odbc_setup\.def["''],\s*["'']test-harness/app\.manifest["''],\s*["'']\*\*/build\.rs["'']\)\s*\}\}["'']?') -and
            ($cargoCacheText -notmatch 'hashFiles\([^)]*["'']\*\*/\*\.rs["'']') -and
            ($cargoCacheText -notmatch '["'']tools/\*\*/\*\.rs["'']') -and
            ($cargoCacheText -match 'restore-keys:\s*(?:\|\s*\r?\n\s*)?\$\{\{\s*runner\.os\s*\}\}-cargo-debug-') -and
            ($cargoCacheText -match 'key:\s*["'']?\$\{\{\s*runner\.os\s*\}\}-cargo-release-\$\{\{\s*hashFiles\(["'']\*\*/Cargo\.lock["''],\s*["'']\*\*/Cargo\.toml["''],\s*["'']rust-toolchain\.toml["'']\)\s*\}\}["'']?') -and
            ($cargoCacheText -match 'restore-keys:\s*(?:\|\s*\r?\n\s*)?\$\{\{\s*runner\.os\s*\}\}-cargo-release-') -and
            $cargoCacheText.Contains('target/debug') -and
            $cargoCacheText.Contains('target/test-dll') -and
            $cargoCacheText.Contains('target/release') -and
            ($cargoCacheText -match "inputs\.test-dll\s*==\s*['""]true['""]") -and
            ($null -ne $depsCacheStep) -and
            ($depsCacheStep -match 'inputs\.save-deps\s*==\s*[''"]true[''"]') -and
            ($null -ne $depsRestoreStep) -and
            ($depsRestoreStep -match '(?:inputs\.save-deps\s*!=\s*[''"]true[''"]|inputs\.save-deps\s*==\s*[''"]false[''"])') -and
            ($null -ne $debugCacheStep) -and
            ($debugCacheStep -match 'inputs\.target\s*==\s*[''"]debug[''"]') -and
            ($debugCacheStep -match 'inputs\.save-target\s*==\s*[''"]true[''"]') -and
            ($debugCacheStep -match 'inputs\.test-dll\s*==\s*[''"]true[''"]') -and
            ($debugCacheStep -match 'target/test-dll') -and
            ($null -ne $debugRestoreStep) -and
            ($debugRestoreStep -match 'inputs\.target\s*==\s*[''"]debug[''"]') -and
            ($debugRestoreStep -match '(?:inputs\.save-target\s*!=\s*[''"]true[''"]|inputs\.save-target\s*==\s*[''"]false[''"])') -and
            ($debugRestoreStep -match 'inputs\.test-dll\s*==\s*[''"]true[''"]') -and
            ($debugRestoreStep -match 'target/test-dll') -and
            ($null -ne $releaseCacheStep) -and
            ($releaseCacheStep -match 'inputs\.target\s*==\s*[''"]release[''"]') -and
            ($releaseCacheStep -match 'inputs\.save-target\s*==\s*[''"]true[''"]') -and
            ($null -ne $releaseRestoreStep) -and
            ($releaseRestoreStep -match 'inputs\.target\s*==\s*[''"]release[''"]') -and
            ($releaseRestoreStep -match '(?:inputs\.save-target\s*!=\s*[''"]true[''"]|inputs\.save-target\s*==\s*[''"]false[''"])')
    }
    $cargoCacheUses = ([regex]::Matches($ciText, '\./\.github/actions/cargo-cache\b')).Count
    $cargoCacheJobInputsOk = $true
    $cargoCacheInputDetail = ''
    $cargoCacheInlineOk = $true
    foreach ($spec in @(
            @{ Job = 'build_debug'; SaveDeps = 'true'; SaveTarget = 'true'; Target = 'debug'; TestDll = 'true' },
            @{ Job = 'lint'; SaveDeps = $null; SaveTarget = $null; Target = 'debug'; TestDll = 'true' },
            @{ Job = 'build_release'; SaveDeps = $null; SaveTarget = 'true'; Target = 'release'; TestDll = $null },
            @{ Job = 'unit_test'; SaveDeps = $null; SaveTarget = $null; Target = 'debug'; TestDll = 'true' },
            @{ Job = 'abi_test'; SaveDeps = $null; SaveTarget = $null; Target = 'debug'; TestDll = 'true' },
            @{ Job = 'conformance'; SaveDeps = $null; SaveTarget = $null; Target = 'debug'; TestDll = 'true' },
            @{ Job = 'samples_rust'; SaveDeps = $null; SaveTarget = $null; Target = 'debug'; TestDll = 'true' })) {
        $block = [string](Get-CiYamlJobBlock $ciText $spec.Job)
        if ($block -match 'actions/cache') { $cargoCacheInlineOk = $false }
        $use = Get-CiActionUseBlock $block './.github/actions/cargo-cache'
        if (-not $use) { $cargoCacheJobInputsOk = $false; $cargoCacheInputDetail = "missing use in $($spec.Job)"; break }
        $actualOldSave = Get-CiActionWithValue $use 'save'
        $actualSaveDeps = Get-CiActionWithValue $use 'save-deps'
        $actualSaveTarget = Get-CiActionWithValue $use 'save-target'
        $actualTarget = Get-CiActionWithValue $use 'target'
        $actualTestDll = Get-CiActionWithValue $use 'test-dll'
        $oldSaveOk = $null -eq $actualOldSave
        $saveDepsOk = if ($null -eq $spec.SaveDeps) { $null -eq $actualSaveDeps } else { $actualSaveDeps -eq $spec.SaveDeps }
        $saveTargetOk = if ($null -eq $spec.SaveTarget) { $null -eq $actualSaveTarget } else { $actualSaveTarget -eq $spec.SaveTarget }
        $targetOk = $actualTarget -eq $spec.Target
        $testDllOk = if ($null -eq $spec.TestDll) { $null -eq $actualTestDll } else { $actualTestDll -eq $spec.TestDll }
        if (-not ($oldSaveOk -and $saveDepsOk -and $saveTargetOk -and $targetOk -and $testDllOk)) {
            $cargoCacheJobInputsOk = $false
            $cargoCacheInputDetail = "$($spec.Job) save='$actualOldSave' save-deps='$actualSaveDeps' save-target='$actualSaveTarget' target='$actualTarget' test-dll='$actualTestDll'"
            break
        }
    }
    Assert-Gate 'ci-cargo-cache-action' ($cargoCacheActionOk -and ($cargoCacheUses -eq 7) -and $cargoCacheJobInputsOk -and $cargoCacheInlineOk) ("action=$cargoCacheActionOk uses=$cargoCacheUses per_job=$cargoCacheJobInputsOk ($cargoCacheInputDetail) no_inline=$cargoCacheInlineOk")

    # CI029-ci-speedup-lint: dedicated Lint job owns workspace and custom-action formatting and clippy.
    $ciLintBlock = [string](Get-CiYamlJobBlock $ciText 'lint')
    $ciLintDebugBlock = [string](Get-CiYamlJobBlock $ciText 'build_debug')
    $ciLintInstallerBlock = [string](Get-CiYamlJobBlock $ciText 'installer_build')
    $ciLintNameOk = $ciLintBlock -match '(?m)^    name:\s*Lint\s*$'
    $ciLintNeedsOk = $ciLintBlock -match '(?m)^    needs:\s*changes\s*$'
    $ciLintIfMatch = [regex]::Match($ciLintBlock, '(?m)^    if:\s*(.+?)\s*$')
    $ciDebugIfMatch = [regex]::Match($ciLintDebugBlock, '(?m)^    if:\s*(.+?)\s*$')
    $ciLintIfOk = $ciLintIfMatch.Success -and $ciDebugIfMatch.Success -and
        ($ciLintIfMatch.Groups[1].Value -eq $ciDebugIfMatch.Groups[1].Value)
    $ciLintRunnerOk = $ciLintBlock -match '(?m)^    runs-on:\s*windows-latest\s*$'
    $ciLintTimeoutOk = $ciLintBlock -match '(?m)^    timeout-minutes:\s*30\s*$'
    $ciLintCheckoutOk = $ciLintBlock -match 'uses:\s*actions/checkout@'
    $ciLintInstallRustUse = [string](Get-CiActionUseBlock $ciLintBlock './.github/actions/install-rust')
    $ciLintComponentsOk = ($ciLintInstallRustUse.Length -gt 0) -and
        ((Get-CiActionWithValue $ciLintInstallRustUse 'components') -eq 'rustfmt, clippy')
    $ciLintCacheUse = [string](Get-CiActionUseBlock $ciLintBlock './.github/actions/cargo-cache')
    $ciLintCacheOk = ($ciLintCacheUse.Length -gt 0) -and
        ((Get-CiActionWithValue $ciLintCacheUse 'target') -eq 'debug') -and
        ($null -eq (Get-CiActionWithValue $ciLintCacheUse 'save')) -and
        ($null -eq (Get-CiActionWithValue $ciLintCacheUse 'save-deps')) -and
        ($null -eq (Get-CiActionWithValue $ciLintCacheUse 'save-target')) -and
        ((Get-CiActionWithValue $ciLintCacheUse 'test-dll') -eq 'true')
    $ciLintWorkspaceFmtOk = $ciLintBlock -match '(?m)^\s*run:\s*cargo fmt --all -- --check\s*$'
    $ciLintWorkspaceClippyOk = $ciLintBlock -match '(?m)^\s*run:\s*cargo clippy --workspace --all-targets -- -D warnings\s*$'
    $ciLintCustomFmtOk = $ciLintBlock -match '(?m)^\s*run:\s*cargo fmt --manifest-path installer\\custom-action\\Cargo\.toml -- --check\s*$'
    $ciLintCustomClippyOk = $ciLintBlock -match '(?m)^\s*run:\s*cargo clippy --manifest-path installer\\custom-action\\Cargo\.toml -- -D warnings\s*$'
    $ciLintNoInlineOk = ($ciLintBlock -notmatch 'actions/cache') -and
        ($ciLintBlock -notmatch 'dtolnay/rust-toolchain')
    $ciLintDebugInstallRustUse = [string](Get-CiActionUseBlock $ciLintDebugBlock './.github/actions/install-rust')
    $ciLintInstallerInstallRustUse = [string](Get-CiActionUseBlock $ciLintInstallerBlock './.github/actions/install-rust')
    $ciLintInstallerNoRustOk = ($null -eq (Get-CiActionUseBlock $ciLintInstallerBlock './.github/actions/install-rust')) -and
        ($ciLintInstallerBlock -cnotmatch '\bcargo\s+(?:build|run|test|fmt|clippy|install)\b')
    $ciLintConsumersCleanOk = ($ciLintDebugBlock -notmatch 'cargo\s+fmt\b') -and
        ($ciLintDebugBlock -notmatch 'cargo\s+clippy\b') -and
        ($null -eq (Get-CiActionWithValue $ciLintDebugInstallRustUse 'components')) -and
        ($ciLintInstallerBlock -notmatch 'cargo\s+fmt\b') -and
        ($ciLintInstallerBlock -notmatch 'cargo\s+clippy\b') -and
        ($null -eq (Get-CiActionWithValue $ciLintInstallerInstallRustUse 'components')) -and
        $ciLintInstallerNoRustOk
    $ciLintOtherJobsCleanOk = $true
    foreach ($ciLintJobName in $ciJobNames) {
        if ($ciLintJobName -eq 'lint') { continue }
        $ciLintJobBlock = [string](Get-CiYamlJobBlock $ciText $ciLintJobName)
        if ($ciLintJobBlock -match '\bcargo\s+(?:fmt|clippy)\b') {
            $ciLintOtherJobsCleanOk = $false
        }
    }
    Assert-Gate 'ci-lint-job' ($ciLintNameOk -and $ciLintNeedsOk -and $ciLintIfOk -and $ciLintRunnerOk -and
        $ciLintTimeoutOk -and $ciLintCheckoutOk -and $ciLintComponentsOk -and $ciLintCacheOk -and
        $ciLintWorkspaceFmtOk -and $ciLintWorkspaceClippyOk -and $ciLintCustomFmtOk -and
        $ciLintCustomClippyOk -and $ciLintNoInlineOk -and $ciLintConsumersCleanOk -and
        $ciLintOtherJobsCleanOk) ("name=$ciLintNameOk needs=$ciLintNeedsOk if=$ciLintIfOk runner=$ciLintRunnerOk timeout=$ciLintTimeoutOk checkout=$ciLintCheckoutOk components=$ciLintComponentsOk cache=$ciLintCacheOk fmt=$ciLintWorkspaceFmtOk clippy=$ciLintWorkspaceClippyOk custom_fmt=$ciLintCustomFmtOk custom_clippy=$ciLintCustomClippyOk no_inline=$ciLintNoInlineOk consumers_clean=$ciLintConsumersCleanOk other_jobs_clean=$ciLintOtherJobsCleanOk")

    $gateLintText = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'gate.ps1')
    $gateLintCustomFmtOk = $gateLintText -match '(?m)^\s*cargo fmt --manifest-path installer\\custom-action\\Cargo\.toml -- --check\s*$'
    $gateLintCustomClippyOk = $gateLintText -match '(?m)^\s*cargo clippy --manifest-path installer\\custom-action\\Cargo\.toml -- -D warnings\s*$'
    Assert-Gate 'gate-lint-custom-action' ($gateLintCustomFmtOk -and $gateLintCustomClippyOk) ("custom_fmt=$gateLintCustomFmtOk custom_clippy=$gateLintCustomClippyOk")

    # CI008-rust-sample-rebuilds-sidecar: samples_rust uses the staged rust-sidecar.exe instead of rebuilding.
    $samplesRustBlock = [string](Get-CiYamlJobBlock $ciText 'samples_rust')
    $samplesRustOk = ($samplesRustBlock -notmatch 'Build Rust sample') -and
        ($samplesRustBlock -notmatch 'cargo\s+build\s+-p\s+flex-odbc-rust-sample') -and
        ($samplesRustBlock -match '(?i)copy-item') -and
        ($samplesRustBlock -match 'artifacts[\\/]rust-sidecar\.exe') -and
        ($samplesRustBlock -match 'target[\\/]debug[\\/]rust-sidecar\.exe') -and
        ($samplesRustBlock -match 'cargo test -p flex-odbc-rust-sample -- --test-threads=1') -and
        $samplesRustBlock.Contains("sidecar-path: 'target\debug\rust-sidecar.exe'")
    Assert-Gate 'ci-samples-rust-uses-artifact' $samplesRustOk 'samples_rust must copy artifacts\rust-sidecar.exe to target\debug\rust-sidecar.exe and not run cargo build -p flex-odbc-rust-sample'

    # CI009-cargo-deny-source-install: dependency_scan caches the cargo-deny binary keyed by version.
    $dependencyScanBlock = [string](Get-CiYamlJobBlock $ciText 'dependency_scan')
    $cargoDenyCacheOk = ($dependencyScanBlock -match 'id:\s*cargo-deny-cache') -and
        ($dependencyScanBlock -match 'uses:\s*actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9') -and
        ($dependencyScanBlock -match 'path:\s*(?:\|\s*\r?\n\s*)?[''"]?~/\.cargo/bin/cargo-deny[''"]?') -and
        ($dependencyScanBlock -match 'key:\s*["'']?\$\{\{\s*runner\.os\s*\}\}-cargo-deny-0\.22\.3["'']?') -and
        ($dependencyScanBlock -match 'if:\s*(?:\$\{\{\s*)?steps\.cargo-deny-cache\.outputs\.cache-hit\s*!=\s*["'']true["'']') -and
        $dependencyScanBlock.Contains('cargo install cargo-deny --locked --version 0.22.3')
    Assert-Gate 'ci-cargo-deny-cache' $cargoDenyCacheOk 'dependency_scan needs a cargo-deny-cache step keyed on 0.22.3 and the install step gated on cache-hit != true'

    # CI010-csharp-sample-baseline-build: samples_csharp no longer builds the SQL Server baseline tool.
    $samplesCsharpBlock = [string](Get-CiYamlJobBlock $ciText 'samples_csharp')
    $samplesCsharpOk = ($samplesCsharpBlock -notmatch 'Build the SQL Server baseline tool') -and
        ($samplesCsharpBlock -notmatch 'SqlServerBaseline\.csproj') -and
        $samplesCsharpBlock.Contains('samples/csharp-sample/test/Sidecar.Tests.csproj') -and
        $samplesCsharpBlock.Contains('samples/csharp-sample/src/Sidecar.csproj')
    Assert-Gate 'ci-samples-csharp-no-baseline-build' $samplesCsharpOk 'samples_csharp must not build tools/sqlserver-baseline/SqlServerBaseline.csproj'

    # CI026-ci-speedup-step1: release perf artifact reuse and merged debug builds.
    $ciDebugBlock = [string](Get-CiYamlJobBlock $ciText 'build_debug')
    $ciReleaseBlock = [string](Get-CiYamlJobBlock $ciText 'build_release')
    $ciPerfJobBlock = [string](Get-CiYamlJobBlock $ciText 'perf')
    $perfDebugDownloadIndex = $ciPerfJobBlock.IndexOf('name: flex-odbc-debug-binaries')
    $perfReleaseDownloadIndex = $ciPerfJobBlock.IndexOf('name: flex-odbc-perf-release')
    $perfUsesReleaseArtifactOk =
        ($null -ne (Get-CiActionUseBlock $ciPerfJobBlock './.github/actions/install-rust')) -and
        ($null -eq (Get-CiActionUseBlock $ciPerfJobBlock './.github/actions/cargo-cache')) -and
        ($ciPerfJobBlock -notmatch 'actions/cache') -and
        ($ciPerfJobBlock -match '(?m)^\s+needs:\s*\[build_debug,\s*build_release\]\s*$') -and
        ($ciPerfJobBlock -match '(?m)^\s+CARGO_BIN_EXE_flex-odbc-perf:\s*\$\{\{\s*github\.workspace\s*\}\}\\artifacts\\flex-odbc-perf\.exe\s*$') -and
        ($ciPerfJobBlock -match '(?ms)- name: Download the release perf benchmark tool.*?name:\s*flex-odbc-perf-release\s*\r?\n\s*path:\s*artifacts') -and
        ($perfDebugDownloadIndex -ge 0 -and $perfReleaseDownloadIndex -gt $perfDebugDownloadIndex) -and
        $ciPerfJobBlock.Contains('-Profile release -Compare target\perf\baseline-local-release.json -Enforce -RequireMatch') -and
        $ciPerfJobBlock.Contains('-Target mock -Dll artifacts\flex_odbc_test.dll -Profile release -ScanRows $scanRows -Compare target\perf\baseline-mock-release.json -Enforce -RequireMatch') -and
        ($ciReleaseBlock -match 'cargo build --release --locked -p flex-odbc-perf') -and
        ($ciReleaseBlock -match '(?ms)- name: Upload release perf benchmark tool.*?name:\s*flex-odbc-perf-release\s*\r?\n\s*path:\s*artifacts-perf') -and
        $ciReleaseBlock.Contains('Join-Path $release "flex-odbc-perf.exe"') -and
        ($ciReleaseBlock -match 'artifacts-perf')
    Assert-Gate 'ci-perf-uses-release-artifact' $perfUsesReleaseArtifactOk 'perf must keep install-rust, need both build jobs, drop cargo-cache, download debug binaries then flex-odbc-perf-release into artifacts with CARGO_BIN_EXE_flex-odbc-perf, and run both enforced benchmarks; build_release must build --locked and upload flex-odbc-perf-release'

    $releaseSkipSampleOk = $ciReleaseBlock.Contains('.\scripts\build-sdk.ps1 -SkipSample') -and
        ($ciReleaseBlock -notmatch '(?m)^\s*run:\s*\.\\scripts\\build-sdk\.ps1\s*$')
    Assert-Gate 'ci-build-release-skip-sample' $releaseSkipSampleOk 'build_release must call build-sdk.ps1 -SkipSample'

    # CI033-ci-speedup-followups (revised after review finding 0002):
    # flex-odbc-setup must stay in its own cargo invocation. Combining it with
    # the harness/perf/sample/client-simulator invocation unifies flex-odbc
    # features (default/driver-exports, sdk-internals, test-seams,
    # test-trust-roots) into the setup DLL, whose exports must stay ConfigDSN
    # and ConfigDSNW (setup/flex_odbc_setup.def,
    # sdk/abi-tests/tests/setup_exports.rs). The harness, perf tool, Rust
    # sample, and client simulator stay in one four-package invocation. The
    # test DLL and dm-proxy builds and the staged artifact set stay as they
    # were.
    $debugBuildLines = @([regex]::Matches($ciDebugBlock, '(?m)^\s*run:\s*(cargo build[^\r\n]*)$') | ForEach-Object { $_.Groups[1].Value.Trim() })
    $debugFourPackages = @('flex-odbc-test-harness', 'flex-odbc-perf', 'flex-odbc-rust-sample', 'client-simulator')
    $debugSetupBuildLines = @($debugBuildLines | Where-Object { $_ -match '-p\s+flex-odbc-setup\b' })
    $debugCombinedBuildLines = @($debugBuildLines | Where-Object {
            $buildLineText = $_
            @($debugFourPackages | Where-Object { $buildLineText -match ("-p\s+" + [regex]::Escape($_) + '\b') }).Count -gt 0
        })
    $debugSetupOk = ($debugSetupBuildLines.Count -eq 1) -and
        ([string]$debugSetupBuildLines[0] -eq 'cargo build -p flex-odbc-setup')
    $debugCombinedOk = $false
    if ($debugCombinedBuildLines.Count -eq 1) {
        $debugCombinedLine = [string]$debugCombinedBuildLines[0]
        $debugCombinedFound = @([regex]::Matches($debugCombinedLine, '(?:^|\s)-p\s+(\S+)') | ForEach-Object { $_.Groups[1].Value })
        $debugCombinedOk = ($debugCombinedLine -match '^cargo build(?:\s+-p\s+\S+)+$') -and
            ($debugCombinedFound.Count -eq $debugFourPackages.Count) -and
            (@($debugFourPackages | Where-Object { $debugCombinedFound -notcontains $_ }).Count -eq 0) -and
            ($debugCombinedFound -notcontains 'flex-odbc-setup')
    }
    $debugNoCombinedSetupOk = @($debugBuildLines | Where-Object {
            $linePackages = @([regex]::Matches($_, '(?:^|\s)-p\s+(\S+)') | ForEach-Object { $_.Groups[1].Value })
            ($linePackages -contains 'flex-odbc-setup') -and
            (@($linePackages | Where-Object { $_ -ne 'flex-odbc-setup' }).Count -gt 0)
        }).Count -eq 0
    $debugOtherBuildsOk = ($debugBuildLines.Count -eq 4) -and
        ($debugBuildLines -contains 'cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll') -and
        ($debugBuildLines -contains 'cargo build -p flex-odbc-setup') -and
        ($debugBuildLines -contains 'cargo build --release --manifest-path tools\dm-proxy\Cargo.toml')
    $debugStagingOk = $ciDebugBlock.Contains('(Join-Path $debug "flex-odbc-test-harness.exe")') -and
        $ciDebugBlock.Contains('(Join-Path $debug "flex-odbc-mock-sidecar.exe")') -and
        $ciDebugBlock.Contains('(Join-Path $debug "rust-sidecar.exe")') -and
        $ciDebugBlock.Contains('(Join-Path $debug "client-simulator.exe")') -and
        $ciDebugBlock.Contains('"target\test-dll\debug\flex_odbc.dll"') -and
        $ciDebugBlock.Contains('"flex_odbc_test.dll"') -and
        $ciDebugBlock.Contains('Join-Path $debug "flex_odbc_setup.dll"') -and
        $ciDebugBlock.Contains('"flex_odbc_setup_debug.dll"') -and
        $ciDebugBlock.Contains('"tools\dm-proxy\target\release\flex_odbc_dm_proxy.dll"') -and
        $ciDebugBlock.Contains('Copy-Item $dmProxy $artifacts') -and
        $ciDebugBlock.Contains('name: flex-odbc-debug-binaries') -and
        ($ciDebugBlock -match '(?m)^\s*path:\s*artifacts\s*$')
    $debugSingleBuildOk = $debugSetupOk -and $debugCombinedOk -and $debugNoCombinedSetupOk -and
        $debugOtherBuildsOk -and $debugStagingOk -and
        ($ciDebugBlock -notmatch 'Build Rust sample sidecar') -and
        ($ciDebugBlock -notmatch '(?m)cargo build -p flex-odbc-test-harness -p flex-odbc-perf\s*$') -and
        ($ciDebugBlock -notmatch '(?m)run:\s*cargo build -p flex-odbc-rust-sample\s*$') -and
        ($ciDebugBlock -notmatch '(?m)run:\s*cargo build -p client-simulator\s*$')
    Assert-Gate 'ci-build-debug-single-rust-build' $debugSingleBuildOk ("build_debug must keep flex-odbc-setup as its own 'cargo build -p flex-odbc-setup' invocation, build harness/perf/Rust sample/client simulator in one four-package cargo invocation, never combine flex-odbc-setup into that invocation, keep the test DLL and dm-proxy builds (four cargo build lines total), and keep the staged artifacts unchanged; setup=$debugSetupOk combined=$debugCombinedOk noCombinedSetup=$debugNoCombinedSetupOk otherBuilds=$debugOtherBuildsOk (buildLines=$($debugBuildLines.Count)) staging=$debugStagingOk")

    # CI032-ci-speedup-e2e-installer-cache: E2E reuses the debug artifact and
    # runs no Rust toolchain; installer_build reuses the release custom action.
    $ciE2eBlock = [string](Get-CiYamlJobBlock $ciText 'client-simulator')
    $e2eNoRustOk = ($null -eq (Get-CiActionUseBlock $ciE2eBlock './.github/actions/install-rust')) -and
        ($null -eq (Get-CiActionUseBlock $ciE2eBlock './.github/actions/cargo-cache')) -and
        ($ciE2eBlock -cnotmatch '\bcargo\s+(?:build|run|test|fmt|clippy|install)\b') -and
        ($ciE2eBlock -notmatch 'actions/cache') -and
        ($ciE2eBlock -notmatch 'dtolnay/rust-toolchain')
    $e2eSkipBuildOk = $ciE2eBlock.Contains('.\scripts\replay-scenarios.ps1 -Parallel -SkipBuild') -and
        $ciE2eBlock.Contains('.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator -SkipBuild') -and
        ($ciE2eBlock -match '(?m)^\s+needs:\s*\[build_debug,\s*build_release\]\s*$') -and
        $ciE2eBlock.Contains('name: flex-odbc-debug-binaries') -and
        $ciE2eBlock.Contains('name: flex-odbc-release-binaries') -and
        ($null -ne (Get-CiActionUseBlock $ciE2eBlock './.github/actions/stage-binaries'))
    Assert-Gate 'ci-e2e-no-rust' ($e2eNoRustOk -and $e2eSkipBuildOk) ("no_rust=$e2eNoRustOk skip_build=$e2eSkipBuildOk")

    $stageClientSimulatorOk = $stageBinariesText.Contains('Copy-Item "artifacts\client-simulator.exe" "target\debug\"')
    Assert-Gate 'ci-stage-binaries-client-simulator' $stageClientSimulatorOk 'stage-binaries must copy artifacts\client-simulator.exe to target\debug\'

    $releaseCustomActionOk = $ciReleaseBlock.Contains('cargo build --release --locked --manifest-path installer\custom-action\Cargo.toml --target-dir target\installer-custom-action') -and
        $ciReleaseBlock.Contains('target\installer-custom-action\release\flex_odbc_installer_ca.dll')
    Assert-Gate 'ci-build-release-installer-custom-action' $releaseCustomActionOk 'build_release must build the installer custom action once and stage flex_odbc_installer_ca.dll'

    $installerReuseOk = ($null -eq (Get-CiActionUseBlock $ciLintInstallerBlock './.github/actions/install-rust')) -and
        ($ciLintInstallerBlock -cnotmatch '\bcargo\s+(?:build|run|test|fmt|clippy|install)\b') -and
        $ciLintInstallerBlock.Contains('Copy-Item artifacts\flex_odbc_installer_ca.dll target\installer-custom-action\release\flex_odbc_installer_ca.dll -Force') -and
        $ciLintInstallerBlock.Contains('.\scripts\build-installer.ps1 -SkipBuild -SkipCustomAction') -and
        $ciLintInstallerBlock.Contains('.\scripts\build-installer.ps1 -SkipBuild -Version $next -SkipCustomAction -SkipToolRestore') -and
        $ciLintInstallerBlock.Contains('actions/setup-dotnet@')
    Assert-Gate 'ci-installer-build-reuses-artifacts' $installerReuseOk 'installer_build must stage the release custom action, pass -SkipCustomAction/-SkipToolRestore, and run no Rust toolchain'

    # CI033-ci-speedup-followups: the item closes with the flex_odbc_server
    # flake either fixed or documented (evidence, candidate test, cause or
    # hypothesis), and the resolution records the tail overlap and the
    # separate setup build (the combined build was investigated and rejected
    # because feature unification changes the setup DLL exports).
    $ci033ItemPath = Join-Path $RepoRoot 'docs\tracking\items\2027-01\CI033-ci-speedup-followups.md'
    $ci033ItemText = ''
    if (Test-Path -LiteralPath $ci033ItemPath) { $ci033ItemText = Get-Content -Raw -LiteralPath $ci033ItemPath }
    $ci033FlakeMatch = [regex]::Match($ci033ItemText, '(?ms)^- Flake:.*?(?=^- |\z)')
    $ci033FlakeText = if ($ci033FlakeMatch.Success) { $ci033FlakeMatch.Value } else { '' }
    $ci033ResolvedMatch = [regex]::Match($ci033ItemText, '(?ms)^- Resolved \([^)]*\):.*?(?=^- |\z)')
    $ci033ResolvedText = if ($ci033ResolvedMatch.Success) { $ci033ResolvedMatch.Value } else { '' }
    $ci033StateOk = ($ci033ItemText -match '(?m)^state:\s*resolved\s*$') -and
        ($ci033ItemText -match '(?m)^status_text:\s*resolved\b')
    $ci033FlakeOk = ($ci033FlakeText -match 'flex_odbc_server') -and
        $ci033FlakeText.Contains('connected_session_activity_resets_the_connected_idle_timer') -and
        ($ci033FlakeText -match 'exit 101') -and
        ($ci033FlakeText -match 'serial retry') -and
        ($ci033FlakeText -match 'cause|hypothesis') -and
        ($ci033FlakeText -match '\bdocumented\b|\bfixed\b')
    $ci033ResolvedOk = ($ci033ResolvedText -match 'tail') -and
        $ci033ResolvedText.Contains('flex-odbc-setup') -and
        $ci033ResolvedText.Contains('concurrent') -and
        ($ci033ResolvedText -match 'rejected') -and
        ($ci033ResolvedText -match 'feature')
    $ci033ClosureOk = $ci033StateOk -and $ci033FlakeOk -and $ci033ResolvedOk
    Assert-Gate 'ci033-server-flake-documented' $ci033ClosureOk ("CI033 item must be resolved with a '- Flake:' record for flex_odbc_server (evidence exit 101/serial retry, candidate test connected_session_activity_resets_the_connected_idle_timer, cause or hypothesis, documented or fixed) and a '- Resolved (date):' record naming the concurrent tail overlap, flex-odbc-setup kept separate because combining it was rejected for feature unification; state=$ci033StateOk flake=$ci033FlakeOk resolved=$ci033ResolvedOk")

    $replayScriptText = Get-Content -Raw -LiteralPath (Join-Path $RepoRoot 'scripts\replay-scenarios.ps1')
    $testDmScriptText = Get-Content -Raw -LiteralPath (Join-Path $RepoRoot 'scripts\test-dm.ps1')
    $buildInstallerScriptText = Get-Content -Raw -LiteralPath (Join-Path $RepoRoot 'scripts\build-installer.ps1')
    $scriptSwitchesOk = ($replayScriptText -match '\[switch\]\$SkipBuild\b') -and
        ($testDmScriptText -match '\[switch\]\$SkipBuild\b') -and
        ($buildInstallerScriptText -match '\[switch\]\$SkipCustomAction\b') -and
        ($buildInstallerScriptText -match '\[switch\]\$SkipToolRestore\b')
    Assert-Gate 'ci-script-skip-build-switches' $scriptSwitchesOk 'replay-scenarios.ps1 and test-dm.ps1 must declare -SkipBuild; build-installer.ps1 must declare -SkipCustomAction and -SkipToolRestore'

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
        & git -C $repo checkout -q -b feat/mem931-sample-issue
        $queue = @{
            version = 1
            tasks = @(
                @{ id = 'MEM931-sample-issue'; branch = 'feat/mem931-sample-issue'; status = 'claimed' },
                @{ id = 'DP931-sample-issue'; branch = 'feat/dp931-sample-issue'; status = 'done' }
            )
        } | ConvertTo-Json -Depth 5
        Set-Content -LiteralPath (Join-Path $queueDir 'tasks.json') -Value $queue -Encoding utf8
        $savedTask = $env:FLEX_ODBC_QUEUE_TASK
        try {
            Remove-Item Env:FLEX_ODBC_QUEUE_TASK -ErrorAction SilentlyContinue
            $resolved = Resolve-GateTaskId -Explicit '' -RepoRoot $repo
            Assert-Gate 'resolve-task-from-branch' ($resolved -eq 'MEM931-sample-issue') ("expected MEM931-sample-issue from the claimed branch; got '$resolved'")
            $env:FLEX_ODBC_QUEUE_TASK = 'OTHER'
            $fromEnv = Resolve-GateTaskId -Explicit '' -RepoRoot $repo
            Assert-Gate 'resolve-task-from-env' ($fromEnv -eq 'OTHER') ("env wins over branch; got '$fromEnv'")
            $explicit = Resolve-GateTaskId -Explicit 'DP931-sample-issue' -RepoRoot $repo
            Assert-Gate 'resolve-task-explicit' ($explicit -eq 'DP931-sample-issue') ("explicit -TaskId wins; got '$explicit'")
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

    # The audit deliverables, ADR grill, agent docs, backlog, tracking store,
    # docs export surface, secret scan, and Rust line budget run for docs-only
    # and scripts-only changes too, and concurrently with the Rust build on a
    # full gate. The test suite runs after the docs checks finish.
    $headCommit = ([string](& git -C $RepoRoot rev-parse HEAD 2>$null)).Trim()
    $workTree = Get-WorkingTreeId $RepoRoot
    $dirty = @(& git -C $RepoRoot status --porcelain 2>$null | Where-Object { $_ })
    $branchDocsOnly = Test-DocsOnly -Paths $changed
    $branchScriptsOnly = Test-ScriptsOnly -Paths $changed
    $scriptPlan = Get-ScriptSelfTestPlan -Paths $changed
    $cache = Read-GateCache $RepoRoot
    $cacheTree = ''
    $cacheCommit = ''
    if ($cache) {
        if ($cache.PSObject.Properties['tiers'] -and $null -ne $cache.tiers -and
            $cache.tiers.PSObject.Properties['rust'] -and $null -ne $cache.tiers.rust) {
            $cacheTree = [string]$cache.tiers.rust.tree
            $cacheCommit = [string]$cache.tiers.rust.commit
        } else {
            $cacheTree = [string]$cache.tree
            $cacheCommit = [string]$cache.commit
        }
    }
    $sincePaths = @()
    if ($cacheTree) {
        $resolvedCacheTree = ([string](& git -C $RepoRoot rev-parse --verify --quiet ("{0}^{{tree}}" -f $cacheTree) 2>$null)).Trim()
        if ($resolvedCacheTree) {
            $sincePaths = @(Get-ChangedPathsSinceTree -RepoRoot $RepoRoot -SinceTree $resolvedCacheTree | Where-Object { $_ })
        }
    }
    $reuse = Get-GateReuseDecision -Cache $cache -CurrentCommit $headCommit -CurrentTree $workTree -SincePaths $sincePaths -Sequential ([bool]$Sequential) -BranchDocsOnly $branchDocsOnly -BranchScriptsOnly $branchScriptsOnly -Full ([bool]$Full)
    if ($dirty.Count -gt 0 -and $reuse.Reuse -and $workTree -ne $cacheTree) {
        $dirtyPaths = @($dirty | ForEach-Object {
            $line = ([string]$_).Trim()
            if ($line.Length -ge 4) { $line.Substring(3).Trim() } else { $line }
        })
        if (-not (Test-DocsOnly -Paths $dirtyPaths) -and -not (Test-ScriptsOnly -Paths $dirtyPaths)) {
            $reuse = [pscustomobject]@{ Reuse = $false; SkipRust = [bool]$reuse.SkipRust; Reason = 'uncommitted non-doc paths' }
        }
    }

    $docsPlan = Get-DocsCheckPlan -MergeBase $mergeBase -TaskId $resolvedTaskId
    $docsStates = Start-DocsChecks -Plan $docsPlan -RepoRoot $RepoRoot

    if ($reuse.SkipRust) {
        if ($reuse.Reuse) {
            $shortCommit = ''
            if ($cacheCommit) {
                $shortCommit = $cacheCommit.Substring(0, [Math]::Min(12, $cacheCommit.Length))
            }
            Write-Host ("Reusing green gate from {0} ({1}); skipping fmt, clippy, and test.ps1." -f $shortCommit, $reuse.Reason) -ForegroundColor Green
        } elseif ($branchScriptsOnly) {
            Write-Host "Scripts-only change ($($changed.Count) path(s)); skipping fmt, clippy, and test.ps1." -ForegroundColor Green
        } else {
            Write-Host "Docs-only change ($($changed.Count) path(s)); skipping fmt, clippy, and test.ps1." -ForegroundColor Green
        }
        $docsFailure = Wait-DocsChecks -States $docsStates
        if ($docsFailure) { throw $docsFailure }
        if ($null -ne $scriptPlan) {
            Invoke-ScriptSelfTests -Plan $scriptPlan -RepoRoot $RepoRoot -ScriptDir $PSScriptRoot -Throttle $Throttle -Sequential:$Sequential
        }
        $cacheOutcome = Update-DocsOnlyGateCache -Reuse $reuse -Cache $cache -RepoRoot $RepoRoot -Commit $headCommit -Tree $workTree -Sequential ([bool]$Sequential)
        if ($cacheOutcome -eq 'no-tree') {
            Write-Host "Working tree id unavailable; not updating the gate cache." -ForegroundColor Yellow
        }
        return
    }

    $testedTree = Get-WorkingTreeId $RepoRoot
    $testedCommit = $headCommit
    $buildError = $null
    try {
        $fmtTimer = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            Write-Host "Running cargo fmt..." -ForegroundColor Cyan
            cargo fmt --all -- --check
            if ($LASTEXITCODE -ne 0) {
                throw "cargo fmt failed with exit code $LASTEXITCODE"
            }
            Write-Host "Running cargo fmt (custom action)..." -ForegroundColor Cyan
            cargo fmt --manifest-path installer\custom-action\Cargo.toml -- --check
            if ($LASTEXITCODE -ne 0) {
                throw "cargo fmt (custom action) failed with exit code $LASTEXITCODE"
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
            Write-Host "Running cargo clippy (custom action)..." -ForegroundColor Cyan
            cargo clippy --manifest-path installer\custom-action\Cargo.toml -- -D warnings
            if ($LASTEXITCODE -ne 0) {
                throw "cargo clippy (custom action) failed with exit code $LASTEXITCODE"
            }
        } finally {
            Write-StageTiming 'clippy' $clippyTimer
        }

        # Build concurrently with the docs checks. The test suite itself runs
        # after the docs checks finish, so their child processes do not contend
        # with timing-sensitive tests.
        $buildOnlyTimer = [System.Diagnostics.Stopwatch]::StartNew()
        try {
            Write-Host "Building with the docs checks in progress..." -ForegroundColor Cyan
            & (Join-Path $PSScriptRoot 'test.ps1') -BuildOnly
        } finally {
            Write-StageTiming 'build-only' $buildOnlyTimer
        }
    } catch {
        $buildError = $_
    }

    $docsFailure = Wait-DocsChecks -States $docsStates
    if ($docsFailure) { throw $docsFailure }
    if ($null -ne $buildError) { throw $buildError }

    # Reuse the artifacts built by the -BuildOnly phase above.
    $testArgs = @{ SkipBuild = $true }
    if (-not $Sequential) {
        $testArgs = @{ Parallel = $true; Throttle = $Throttle; SkipBuild = $true }
    }
    $testsTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        & (Join-Path $PSScriptRoot 'test.ps1') @testArgs
    } finally {
        Write-StageTiming 'tests' $testsTimer
    }

    if ($null -ne $scriptPlan) {
        Invoke-ScriptSelfTests -Plan $scriptPlan -RepoRoot $RepoRoot -ScriptDir $PSScriptRoot -Throttle $Throttle -Sequential:$Sequential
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
