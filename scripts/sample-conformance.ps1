# CI helper: runs the cross-implementation conformance tiers against one sample
# sidecar, using the flex-odbc-debug-binaries artifact downloaded to artifacts/.
#
# The `--sidecar` argument is a command line: the harness splits it once more
# with CommandLineToArgvW before spawning. Quote the executable path so a
# workspace path that contains spaces stays one token through that second parse.
# The construction and invocation helpers live in scripts/harness-invocation.ps1,
# shared with the local sample tiers in scripts/test.ps1.
#
# `-SelfTest` exercises the same construction and invocation against the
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
    # Opt-in starter-tier switch: runs the lifecycle and the query cases instead
    # of the full function-replay wave (ADR 0015). The mock and the Java sample
    # are strict and leave it off.
    [Parameter(ParameterSetName = 'Run')]
    [switch]$AllowUnsupported,
    # Query bisection names: forwarded as repeated --case to --queries waves.
    [Parameter(ParameterSetName = 'Run')]
    [string[]]$Case = @(),
    # Strict acceptance: the unified run with the harness's derived count
    # checks (ADR 0015 §8). Mutually exclusive with -AllowUnsupported and
    # -Case; it requires the explicit sidecar this script always passes.
    [Parameter(ParameterSetName = 'Run')]
    [switch]$StrictAcceptance,
    [Parameter(ParameterSetName = 'SelfTest', Mandatory)]
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

# `New-SidecarCommandLine`, `ConvertTo-CommandLineArgument`, and
# `Invoke-SampleHarness` are shared with the local sample tiers in test.ps1.
. (Join-Path $PSScriptRoot 'harness-invocation.ps1')

# The reduced starter's second invocation: query cases only. `--case` filters
# only the query tier, and a starter has no function-replay obligation
# (ADR 0015); the replay wave would fail on host-pre-round-trip scenarios.
function Get-StarterQueryArgs {
    param([string[]]$Case = @())
    $names = if ($Case.Count -gt 0) { $Case } else { @('customer_types', 'longvarchar_20kb') }
    $arguments = @('--queries')
    foreach ($name in $names) { $arguments += @('--case', $name) }
    $arguments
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
        # Capture stdout and stderr in files; never merge stderr into the
        # success stream (Windows PowerShell 5.1 turns that into error records).
        foreach ($mode in $modes) {
            # A host without the preference behaves as Legacy; do not set it.
            $probeMode = if ($hasArgumentMode) { $mode } else { '' }
            $exitCode = Invoke-SampleHarness -Harness $harness -Mode library -SidecarCommand $sidecar `
                -ExtraArgs @('--queries', '--case', 'customer_types') `
                -ArgumentPassingMode $probeMode -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            $output = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) +
                      @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)
            $received = ($output -join "`n").Contains('PASS  ' + $sidecar)
            if (($exitCode -ne 0) -or -not $received) {
                Write-Output ("self-test {0}: the harness did not receive --sidecar {1}" -f $mode, $sidecar)
                Write-Output ("  exit {0}: {1}" -f $exitCode, ($output -join ' '))
                $failed++
            }
        }

        # Two negative forwarding probes. Each value must reach the harness and
        # be rejected there, proving it survived the invocation without running
        # a wave. The first probe uses --parameters (not a query-bearing tier)
        # so --case is rejected by the harness's query-bearing requirement.
        $savedFunctions = [Environment]::GetEnvironmentVariable('MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS')
        try {
            # Clear the advertisement so the mock is strict for the second probe.
            [Environment]::SetEnvironmentVariable('MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS', $null)

            $exitCode = Invoke-SampleHarness -Harness $harness -Mode library -SidecarCommand $sidecar `
                -ExtraArgs @('--parameters', '--case', 'self-test-case') `
                -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            $output = (@(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) +
                       @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)) -join "`n"
            if (($exitCode -eq 0) -or -not ($output.Contains('--case') -and $output.Contains('query-bearing'))) {
                Write-Output 'self-test case-forwarding: --case without a query-bearing run was not rejected'
                Write-Output ("  exit {0}: {1}" -f $exitCode, $output)
                $failed++
            }

            $exitCode = Invoke-SampleHarness -Harness $harness -Mode library -SidecarCommand $sidecar `
                -ExtraArgs @('--replay', '--allow-unsupported') `
                -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            $output = (@(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) +
                       @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)) -join "`n"
            if (($exitCode -eq 0) -or -not $output.Contains('declares no unimplemented functions')) {
                Write-Output 'self-test allow-unsupported-forwarding: the strict mock did not reject the flag'
                Write-Output ("  exit {0}: {1}" -f $exitCode, $output)
                $failed++
            }

            # The starter-mode path must run just the query case against the
            # strict mock. A forwarded --replay --allow-unsupported would print
            # the strict-sidecar message, so this probe pins both the
            # query-bearing selection and the dropped replay wave.
            $starterArgs = Get-StarterQueryArgs -Case @('customer_types', 'longvarchar_20kb')
            $exitCode = Invoke-SampleHarness -Harness $harness -Mode library -SidecarCommand $sidecar `
                -ExtraArgs $starterArgs `
                -RedirectStandardOutput $stdout -RedirectStandardError $stderr
            $output = (@(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue) +
                       @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)) -join "`n"
            if (($exitCode -ne 0) -or -not $output.Contains('PASS  customer_types') -or
                -not $output.Contains('PASS  longvarchar_20kb') -or
                $output.Contains('declares no unimplemented functions')) {
                Write-Output 'self-test starter-mode: the query-only starter path did not run cleanly'
                Write-Output ("  exit {0}: {1}" -f $exitCode, $output)
                $failed++
            }
        }
        finally {
            [Environment]::SetEnvironmentVariable('MOCK_SIDECAR_UNIMPLEMENTED_FUNCTIONS', $savedFunctions)
        }
    }
    finally {
        Remove-Item -LiteralPath $probe -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($failed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $failed)
        exit 1
    }
    Write-Host ("self-test: {0} passed" -f ($modes.Count + 3)) -ForegroundColor Green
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

# The base invocation with no tier flag is the unified run. Starter mode runs
# the query cases and no function-replay wave; strict acceptance runs the
# unified form with --strict-acceptance; every other form runs the unified
# tiers with the caller's case selection.
if ($StrictAcceptance -and $AllowUnsupported) {
    throw 'sample-conformance.ps1: -StrictAcceptance cannot be combined with -AllowUnsupported'
}
if ($StrictAcceptance -and $Case.Count -gt 0) {
    throw 'sample-conformance.ps1: -StrictAcceptance cannot be combined with -Case'
}
if ($AllowUnsupported) {
    $extra = Get-StarterQueryArgs -Case $Case
} else {
    $caseArgs = @()
    foreach ($name in $Case) { $caseArgs += @('--case', $name) }
    $extra = $caseArgs
    if ($StrictAcceptance) { $extra += @('--strict-acceptance') }
}

$exitCode = Invoke-SampleHarness -Harness $harness -Mode dll -Dll $dll -SidecarCommand $sidecar -ExtraArgs $extra
if ($exitCode -ne 0) { throw 'conformance invocation failed' }
