# CI helper: runs the cross-implementation conformance tiers against one sample
# sidecar, using the flex-odbc-binaries artifact downloaded to artifacts/.
[CmdletBinding()]
param(
    [string]$SidecarPrefix = '',
    [Parameter(Mandatory)][string]$SidecarPath
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$workspace = if ($env:GITHUB_WORKSPACE) { $env:GITHUB_WORKSPACE } else { Split-Path -Parent $PSScriptRoot }
$harness = Join-Path $workspace 'artifacts\flex-odbc-test-harness.exe'
$dll = Join-Path $workspace 'artifacts\flex_odbc_test.dll'
$path = Join-Path $workspace $SidecarPath
$sidecar = if ($SidecarPrefix) { $SidecarPrefix + ' "' + $path + '"' } else { '"' + $path + '"' }

& $harness --dll $dll --sidecar $sidecar
if ($LASTEXITCODE -ne 0) { throw 'base conformance failed' }

& $harness --dll $dll --replay --queries --sidecar $sidecar
if ($LASTEXITCODE -ne 0) { throw 'replay/query conformance failed' }
