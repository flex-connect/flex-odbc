# Replay every scenario in the Power BI scenario manifest, one OS process per
# scenario. Separate processes keep the process-global sidecar configuration
# (`FLEX_ODBC_ODBCINST_ROOT`, the mock's environment) isolated, so `-Parallel`
# is safe.
#
#   .\scripts\replay-scenarios.ps1                       # all scenarios, serial
#   .\scripts\replay-scenarios.ps1 -Parallel             # all scenarios at once
#   .\scripts\replay-scenarios.ps1 -Scenario power-bi-import
#   .\scripts\replay-scenarios.ps1 -Manifest .\tools\client-simulator\power-bi\scenarios.json
#
# Builds the simulator and the mock once, writes one log per scenario under
# .local\client-simulator\, and exits non-zero if any replay fails. Each replay
# runs with --summary --strict, so a DIFF fails the scenario as well.
[CmdletBinding()]
param(
    [switch]$Parallel,
    [string]$Scenario = '',
    [string]$Manifest = ''
)

$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$Simulator = Join-Path $RepoRoot 'target\debug\client-simulator.exe'
$Sidecar = Join-Path $RepoRoot 'target\debug\flex-odbc-mock-sidecar.exe'
$LogDirectory = Join-Path $RepoRoot '.local\client-simulator'

function Fail([string]$Message) {
    Write-Host "FAIL: $Message" -ForegroundColor Red
    exit 1
}

if (-not $Manifest) {
    $Manifest = Join-Path $RepoRoot 'tools\client-simulator\power-bi\scenarios.json'
} elseif (-not [System.IO.Path]::IsPathRooted($Manifest)) {
    $Manifest = Join-Path (Get-Location) $Manifest
}
$Manifest = [System.IO.Path]::GetFullPath($Manifest)
if (-not (Test-Path -LiteralPath $Manifest -PathType Leaf)) {
    Fail "manifest not found: $Manifest"
}

# The scenario list is read from the manifest so the runner starts one process
# per entry; each replay also validates and resolves its fixture.
try {
    $manifestJson = Get-Content -Raw -LiteralPath $Manifest | ConvertFrom-Json
} catch {
    Fail "could not read $Manifest`: $($_.Exception.Message)"
}
$names = @($manifestJson.scenarios | ForEach-Object { $_.name })
if ($names.Count -eq 0) {
    Fail "$Manifest lists no scenarios"
}
if ($Scenario) {
    if ($names -notcontains $Scenario) {
        Fail "no scenario named '$Scenario'; known scenarios: $($names -join ', ')"
    }
    $names = @($Scenario)
}

Push-Location $RepoRoot
try {
    & cargo build -q -p client-simulator -p flex-odbc-test-harness
    if ($LASTEXITCODE -ne 0) {
        Fail "cargo build failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

foreach ($path in @($Simulator, $Sidecar)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        Fail "$path is missing after the build"
    }
}

New-Item -ItemType Directory -Force -Path $LogDirectory | Out-Null

function Start-Scenario {
    param([string]$Name)

    $info = [System.Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $Simulator
    $info.WorkingDirectory = $RepoRoot
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($argument in @(
            'replay',
            '--scenario', $Name,
            '--manifest', $Manifest,
            '--direct', '--library',
            # The simulator re-splits this value as a command line, so quote the
            # path; .NET keeps the embedded quotes as one argument.
            '--sidecar', ('"' + $Sidecar + '"'),
            '--summary', '--strict'
        )) {
        $info.ArgumentList.Add($argument)
    }

    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $info
    if (-not $process.Start()) {
        throw "could not start $Simulator for scenario '$Name'"
    }
    $log = Join-Path $LogDirectory (($Name -replace '[^A-Za-z0-9._-]', '_') + '.log')
    [pscustomobject]@{
        Name = $Name
        Log = $log
        Process = $process
        StandardOutput = $process.StandardOutput.ReadToEndAsync()
        StandardError = $process.StandardError.ReadToEndAsync()
    }
}

function Complete-Scenario {
    param($Run)

    $Run.Process.WaitForExit()
    $exitCode = $Run.Process.ExitCode
    $header = "# client-simulator scenario '$($Run.Name)' exit $exitCode"
    Set-Content -LiteralPath $Run.Log -Value $header
    $stdout = $Run.StandardOutput.Result
    if ($stdout) {
        Add-Content -LiteralPath $Run.Log -Value $stdout
    }
    $stderr = $Run.StandardError.Result
    if ($stderr) {
        Add-Content -LiteralPath $Run.Log -Value $stderr
    }
    $Run.Process.Dispose()
    return [pscustomobject]@{ Name = $Run.Name; ExitCode = $exitCode; Log = $Run.Log }
}

$runs = @()
foreach ($name in $names) {
    Write-Host "running scenario '$name'"
    if ($Parallel) {
        $runs += Start-Scenario -Name $name
    } else {
        $runs += Complete-Scenario -Run (Start-Scenario -Name $name)
    }
}
if ($Parallel) {
    $runs = @($runs | ForEach-Object { Complete-Scenario -Run $_ })
}

$failed = @($runs | Where-Object { $_.ExitCode -ne 0 })
foreach ($run in $runs) {
    $status = if ($run.ExitCode -eq 0) { 'PASS' } else { 'FAIL' }
    Write-Host "scenario '$($run.Name)': $status (exit $($run.ExitCode), log $($run.Log))"
}
if ($failed.Count -gt 0) {
    Write-Host "FAIL: $($failed.Count) of $($runs.Count) scenario(s) failed" -ForegroundColor Red
    exit 1
}
Write-Host "all $($runs.Count) scenario(s) passed"
exit 0
