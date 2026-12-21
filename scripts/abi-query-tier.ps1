# The single definition of the ABI query tier. CI's `abi_test` job and
# scripts/test.ps1 both invoke this script, so the harness argument list lives
# here and the two cannot drift.
#
# The tier runs the harness against a built flex_odbc DLL with no --sidecar, so
# the harness starts its in-process TLS server and exercises the same gRPC
# transport the shipped driver uses. The argument list is
# `--dll <Dll> --queries --case <Case...>`. The default cases are the reduced
# starter's `customer_types` and `longvarchar_200kb` queries (ADR 0015 §4).
#
# Hermetic PowerShell 7: absolute input paths, no working-directory dependence,
# no elevation, and no network.
#Requires -Version 7
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Harness,
    [Parameter(Mandatory)][string]$Dll,
    [string[]]$Case = @('customer_types', 'longvarchar_200kb')
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

foreach ($path in @($Harness, $Dll)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "abi-query-tier: missing required file: $path"
    }
}

if ($Case.Count -eq 0) {
    $Case = @('customer_types', 'longvarchar_200kb')
}

$arguments = @('--dll', $Dll, '--queries')
foreach ($name in $Case) { $arguments += @('--case', $name) }

# A non-zero harness exit surfaces as a terminating error through the
# preference set above, so a failing tier fails this script non-zero.
& $Harness @arguments
if ($LASTEXITCODE -ne 0) {
    throw "the DLL query tier failed with exit code $LASTEXITCODE"
}
