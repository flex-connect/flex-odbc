# CI helper: runs the cross-implementation conformance tiers against one sample
# sidecar, using the flex-odbc-binaries artifact downloaded to artifacts/.
#
# The `--sidecar` argument is a command line: the harness splits it once more
# with CommandLineToArgvW before spawning. Quote the executable path so a
# workspace path that contains spaces stays one token through that second parse.
#
# `-SelfTest` exercises the same construction and native invocation against the
# mock sidecar staged under a path that contains spaces, under every
# `$PSNativeCommandArgumentPassing` mode the host supports, and exits non-zero
# if the harness does not receive the value and start the sidecar. It is
# hermetic (a throwaway directory under the temp path, removed afterwards) and
# needs only target\debug\flex-odbc-test-harness.exe and
# target\debug\flex-odbc-mock-sidecar.exe from
# `cargo build -p flex-odbc-test-harness`.
[CmdletBinding(DefaultParameterSetName = 'Run')]
param(
    [Parameter(ParameterSetName = 'Run')]
    [string]$SidecarPrefix = '',
    [Parameter(ParameterSetName = 'Run', Mandatory)]
    [string]$SidecarPath,
    [Parameter(ParameterSetName = 'SelfTest', Mandatory)]
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

# Build the single `--sidecar` argv element: the prefix (for example `dotnet`)
# followed by the quoted executable path. The harness re-splits this value, so
# the quotes keep a path with spaces as one token.
function New-SidecarCommandLine {
    param([string]$Prefix, [string]$Path)
    if ($Prefix) { $Prefix + ' "' + $Path + '"' } else { '"' + $Path + '"' }
}

# The one native invocation, shared by the CI run and the self-test so the test
# locks the real path. It leaves the exit code in $LASTEXITCODE.
function Invoke-SampleHarness {
    param(
        [Parameter(Mandatory)][string]$Harness,
        [Parameter(Mandatory)][ValidateSet('library', 'dll')][string]$Mode,
        [string]$Dll,
        [Parameter(Mandatory)][string]$SidecarCommand,
        [string[]]$ExtraArgs = @(),
        [string]$ArgumentPassingMode,
        [switch]$NoThrow
    )
    if ($ArgumentPassingMode) { $PSNativeCommandArgumentPassing = $ArgumentPassingMode }
    if ($NoThrow) { $PSNativeCommandUseErrorActionPreference = $false }
    if ($Mode -eq 'dll') {
        & $Harness --dll $Dll @ExtraArgs --sidecar $SidecarCommand
    } else {
        & $Harness --library @ExtraArgs --sidecar $SidecarCommand
    }
}

function Invoke-SelfTest {
    $repoRoot = Split-Path -Parent $PSScriptRoot
    $harness = Join-Path $repoRoot 'target\debug\flex-odbc-test-harness.exe'
    $mock = Join-Path $repoRoot 'target\debug\flex-odbc-mock-sidecar.exe'
    foreach ($candidate in @($harness, $mock)) {
        if (-not (Test-Path -LiteralPath $candidate)) {
            throw "self-test needs $candidate; run 'cargo build -p flex-odbc-test-harness' first"
        }
    }

    $hasArgumentMode = $null -ne (Get-Variable -Name PSNativeCommandArgumentPassing -ErrorAction SilentlyContinue)
    $modes = @('Legacy')
    if ($hasArgumentMode) {
        $modes += 'Standard'
        if ($IsWindows) { $modes += 'Windows' }
    }

    $probe = Join-Path ([System.IO.Path]::GetTempPath()) ('flex odbc quoting ' + [guid]::NewGuid().ToString('N'))
    $spacedMock = Join-Path $probe 'mock sidecar.exe'
    $stdout = Join-Path $probe 'harness stdout.txt'
    $stderr = Join-Path $probe 'harness stderr.txt'
    $sidecar = New-SidecarCommandLine -Prefix '' -Path $spacedMock
    $failed = 0
    try {
        New-Item -ItemType Directory -Path $probe -Force | Out-Null
        Copy-Item -LiteralPath $mock -Destination $spacedMock
        New-Item -ItemType File -Path $stdout, $stderr -Force | Out-Null
        # A wrong value is the fixture, not a terminating error: gate on the
        # harness exit code and on the command line it reports it received.
        # Redirect native stderr to a file, never merge it into the success
        # stream (Windows PowerShell 5.1 turns that into error records).
        foreach ($mode in $modes) {
            # A host without the preference behaves as Legacy; do not set it.
            $probeMode = if ($hasArgumentMode) { $mode } else { '' }
            Invoke-SampleHarness -Harness $harness -Mode library -SidecarCommand $sidecar -ArgumentPassingMode $probeMode -NoThrow 1> $stdout 2> $stderr
            $output = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) +
                      @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)
            $received = ($output -join "`n").Contains('PASS  ' + $sidecar)
            if (($LASTEXITCODE -ne 0) -or -not $received) {
                Write-Output ("self-test {0}: the harness did not receive --sidecar {1}" -f $mode, $sidecar)
                Write-Output ("  exit {0}: {1}" -f $LASTEXITCODE, ($output -join ' '))
                $failed++
            }
        }
    }
    finally {
        Remove-Item -LiteralPath $probe -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($failed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $failed)
        exit 1
    }
    Write-Host ("self-test: {0} passed" -f $modes.Count) -ForegroundColor Green
    exit 0
}

if ($SelfTest) {
    Invoke-SelfTest
}

$workspace = if ($env:GITHUB_WORKSPACE) { $env:GITHUB_WORKSPACE } else { Split-Path -Parent $PSScriptRoot }
$harness = Join-Path $workspace 'artifacts\flex-odbc-test-harness.exe'
$dll = Join-Path $workspace 'artifacts\flex_odbc_test.dll'
$path = Join-Path $workspace $SidecarPath
$sidecar = New-SidecarCommandLine -Prefix $SidecarPrefix -Path $path

Invoke-SampleHarness -Harness $harness -Mode dll -Dll $dll -SidecarCommand $sidecar
if ($LASTEXITCODE -ne 0) { throw 'base conformance failed' }

Invoke-SampleHarness -Harness $harness -Mode dll -Dll $dll -SidecarCommand $sidecar -ExtraArgs @('--replay', '--queries')
if ($LASTEXITCODE -ne 0) { throw 'replay/query conformance failed' }
