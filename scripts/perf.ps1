<#
.SYNOPSIS
    Run the flex-odbc performance benchmark (report-only by default).

.DESCRIPTION
    Runs the `--local` benchmark, or the Java/H2 sidecar target with
    `-Target java/h2`, from the repository root and writes the JSON report to
    -Out. `-Compare <baseline.json>` compares against a prior report, and
    `-Enforce` makes an enforced regression exit 3. The tool creates the output
    directory; stdout stays empty and the summary goes to stderr.

    `-Target java/h2` exports `FLEX_ODBC_SAMPLE_DATA` (default
    `<RepoRoot>/test-data`) and runs `--target sidecar --sidecar "<Sidecar>"
    --library`. `-Target local` is today's behavior and exports nothing.
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Compare,
    [switch]$Enforce,
    [string]$Out,
    [int]$Iterations = 30,
    [int]$Warmup = 5,
    [ValidateSet("local", "java/h2")][string]$Target = "local",
    [string]$Sidecar = "java -jar samples/java-sample/target/java-sidecar.jar",
    [string]$SampleData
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
if ($Target -eq "java/h2" -and [string]::IsNullOrWhiteSpace($Sidecar)) {
    [Console]::Error.WriteLine("perf.ps1: -Sidecar must not be empty for -Target java/h2")
    exit 2
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $PSBoundParameters.ContainsKey('Out')) {
    $Out = if ($Target -eq "java/h2") { "target/perf/java-h2.json" } else { "target/perf/local.json" }
}
if (-not $PSBoundParameters.ContainsKey('SampleData')) {
    $SampleData = Join-Path $RepoRoot "test-data"
}

$exitCode = 1
Push-Location $RepoRoot
try {
    if ($Target -eq "java/h2") {
        $env:FLEX_ODBC_SAMPLE_DATA = $SampleData
        $arguments = @(
            'run', '-q', '-p', 'flex-odbc-perf', '--',
            '--target', 'sidecar',
            '--sidecar', $Sidecar,
            '--library',
            '--iterations', "$Iterations",
            '--warmup', "$Warmup",
            '--out', $Out
        )
    }
    else {
        $arguments = @(
            'run', '-q', '-p', 'flex-odbc-perf', '--',
            '--local',
            '--iterations', "$Iterations",
            '--warmup', "$Warmup",
            '--out', $Out
        )
    }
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
