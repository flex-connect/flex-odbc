# Run the handoff gate: formatting, lint, and the full test script.
#
# A documentation-only change (only docs/ and *.md outside the tooling
# directories, the same rule the CI changes job uses) skips all three: it
# cannot change the Rust build or the test surface.
#
# test.ps1 runs with -Parallel by default because the handoff gate is the
# longest local step. Pass -Sequential for the canonical sequential run, for
# example to confirm a parallel failure.
param(
    [string]$Base = 'main',
    [switch]$Sequential,
    [int]$Throttle = 4
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot

function Get-ChangedPaths {
    param([string]$RepoRoot, [string]$Base)

    $mergeBase = [string](git -C $RepoRoot merge-base $Base HEAD)
    if ($LASTEXITCODE -ne 0 -or -not $mergeBase) {
        throw "git merge-base $Base HEAD failed; pass -Base with the branch point."
    }
    $mergeBase = ($mergeBase -split "`n")[0].Trim()

    $paths = @()
    $paths += git -C $RepoRoot diff --name-only --no-renames $mergeBase HEAD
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
    $changed = Get-ChangedPaths -RepoRoot $RepoRoot -Base $Base
    if (Test-DocsOnly -Paths $changed) {
        Write-Host "Docs-only change ($($changed.Count) path(s)); skipping fmt, clippy, and test.ps1." -ForegroundColor Green
        return
    }

    Write-Host "Running cargo fmt..." -ForegroundColor Cyan
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) {
        throw "cargo fmt failed with exit code $LASTEXITCODE"
    }

    Write-Host "Running cargo clippy..." -ForegroundColor Cyan
    cargo clippy --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) {
        throw "cargo clippy failed with exit code $LASTEXITCODE"
    }

    $testArgs = @{}
    if (-not $Sequential) {
        $testArgs = @{ Parallel = $true; Throttle = $Throttle }
    }
    & (Join-Path $PSScriptRoot 'test.ps1') @testArgs
} finally {
    Pop-Location
}
