<#
.SYNOPSIS
    Run the flex-odbc performance benchmark (report-only by default).

.DESCRIPTION
    Runs the `--local` benchmark from the repository root and writes the JSON
    report to -Out. `-Compare <baseline.json>` compares against a prior report,
    and `-Enforce` makes an enforced regression exit 3. The tool creates the
    output directory; stdout stays empty and the summary goes to stderr.
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Compare,
    [switch]$Enforce,
    [string]$Out = "target/perf/local.json",
    [int]$Iterations = 30,
    [int]$Warmup = 5
)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ($Enforce -and -not $Compare) {
    [Console]::Error.WriteLine("perf.ps1: -Enforce requires -Compare")
    exit 2
}
if ($Iterations -lt 1) {
    [Console]::Error.WriteLine("perf.ps1: -Iterations must be at least 1")
    exit 2
}
if ($Warmup -lt 0) {
    [Console]::Error.WriteLine("perf.ps1: -Warmup must be at least 0")
    exit 2
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$exitCode = 1
Push-Location $RepoRoot
try {
    $arguments = @(
        'run', '-q', '-p', 'flex-odbc-perf', '--',
        '--local',
        '--iterations', "$Iterations",
        '--warmup', "$Warmup",
        '--out', $Out
    )
    if ($Compare) {
        $arguments += @('--compare', $Compare)
    }
    if ($Enforce) {
        $arguments += '--enforce'
    }
    cargo @arguments
    $exitCode = $LASTEXITCODE
}
finally {
    Pop-Location
}

exit $exitCode
