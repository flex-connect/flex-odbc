# Run the handoff gate: formatting, lint, and the full test script.
#
# A documentation-only change (only docs/ and *.md outside the tooling
# directories, the same rule the CI changes job uses) skips all three: it
# cannot change the Rust build or the test surface.
#
# test.ps1 runs with -Parallel by default because the handoff gate is the
# longest local step. Pass -Sequential for the canonical sequential run, for
# example to confirm a parallel failure.
#
# -Security adds the offline-by-default dependency scan (`cargo deny check`).
# It runs even for a docs-only change; the default gate stays offline.
param(
    [string]$Base = 'main',
    [switch]$Sequential,
    [switch]$Security,
    [int]$Throttle = 4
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

function Test-DocsOnly {
    param([string[]]$Paths)

    if ($Paths.Count -eq 0) { return $false }
    foreach ($path in $Paths) {
        $normalized = $path -replace '\\', '/'
        if ($normalized -like 'docs/*') { continue }
        # Tooling and configuration are code even when they hold markdown.
        if ($normalized -like '.claude/*' -or
            $normalized -eq 'CLAUDE.md' -or
            $normalized -like 'config/*' -or
            $normalized -like 'scripts/*' -or
            $normalized -like '.github/*') {
            return $false
        }
        if ($normalized -like '*.md') { continue }
        return $false
    }
    return $true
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
                @{ Deliverable = 'docs/architecture/design-patterns-agreed-findings.md'; Prefix = 'DP' },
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

    # The cumulative backlog audit ledger must keep every prior id and agree
    # with the deferred log and queue. This runs for docs-only changes too.
    $backlogAuditTimer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        Write-Host "Checking backlog audit ledger..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot 'check-backlog-audit.ps1') -BaselineRef $mergeBase
        if ($LASTEXITCODE -ne 0) {
            throw "backlog audit ledger check failed with exit code $LASTEXITCODE"
        }
    } finally {
        Write-StageTiming 'backlog-audit' $backlogAuditTimer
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

    if (Test-DocsOnly -Paths $changed) {
        Write-Host "Docs-only change ($($changed.Count) path(s)); skipping fmt, clippy, and test.ps1." -ForegroundColor Green
        return
    }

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
        # flex-odbc-perf` works from the root, but it stays outside the
        # default gate (ADR 0016 decision 6). CI builds it explicitly.
        cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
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
} finally {
    Pop-Location
}
