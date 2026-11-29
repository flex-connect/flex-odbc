# Build the flex-odbc driver DLL.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot

Push-Location $RepoRoot
try {
    cargo build --release -p flex-odbc

    $Dll = Join-Path $RepoRoot "target\release\flex_odbc.dll"
    if (-not (Test-Path $Dll)) {
        $Dll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc") `
            -Recurse -Filter "flex_odbc.dll" -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $Dll) {
        throw "flex_odbc.dll was not produced by the build."
    }

    # The driver discovers driver.properties beside the DLL, so stage the
    # repository default next to the build output.
    $ConfigDirectory = Join-Path (Split-Path -Parent $Dll) "config"
    New-Item -ItemType Directory -Force -Path $ConfigDirectory | Out-Null
    Copy-Item (Join-Path $RepoRoot "config\driver.properties") $ConfigDirectory -Force

    Write-Host "Built $Dll"
} finally {
    Pop-Location
}
