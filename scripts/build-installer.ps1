# Build the flex-odbc Windows installer (MSI). Builds the release driver and
# setup DLLs unless -SkipBuild is passed, stages the payload, builds the Rust
# validation custom action unless -SkipCustomAction is passed, runs WiX v5
# from .config/dotnet-tools.json (unless -SkipToolRestore is passed), and
# writes target\installer\flex-odbc-<version>-x64.msi plus a .sha256 file.
# -Version overrides the workspace Cargo.toml version. -SignThumbprint or
# -SignPfx signs the MSI with signtool; unsigned otherwise.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Reuse an existing release build of flex_odbc.dll and flex_odbc_setup.dll.
    [switch]$SkipBuild,
    # Reuse an existing installer custom action DLL instead of building it.
    [switch]$SkipCustomAction,
    # Skip `dotnet tool restore`; the pinned WiX tool must already be restored.
    [switch]$SkipToolRestore,
    # Override the workspace Cargo.toml version (numeric x.y.z or x.y.z.w).
    [string]$Version = '',
    # Certificate thumbprint in the current user's certificate store.
    [string]$SignThumbprint = '',
    # Unprotected PFX file used to sign the MSI. A password-protected PFX
    # should be imported into the certificate store and signed with
    # -SignThumbprint; a password on the signtool command line is visible to
    # other processes.
    [string]$SignPfx = '',
    # RFC 3161 timestamp server used when signing.
    [string]$TimestampUrl = 'http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'

function Get-WorkspaceVersion {
    param([string]$RepoRoot)
    $cargoToml = Join-Path $RepoRoot 'Cargo.toml'
    if (-not (Test-Path -LiteralPath $cargoToml -PathType Leaf)) {
        throw "Cargo.toml was not found at $cargoToml."
    }
    $inWorkspacePackage = $false
    foreach ($line in Get-Content -LiteralPath $cargoToml) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') {
            $inWorkspacePackage = $Matches[1] -eq 'workspace.package'
            continue
        }
        if ($inWorkspacePackage -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw 'The workspace.package version was not found in Cargo.toml.'
}

function Assert-MsiVersion {
    param([string]$Value)
    if ($Value -notmatch '^\d+\.\d+\.\d+(\.\d+)?$') {
        throw "-Version must be numeric x.y.z or x.y.z.w; got '$Value'."
    }
}

function Find-SignTool {
    $command = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }
    $kitsRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    if (Test-Path -LiteralPath $kitsRoot) {
        $candidate = Get-ChildItem -LiteralPath $kitsRoot -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($candidate) {
            return $candidate.FullName
        }
    }
    throw 'signtool.exe was not found; install the Windows SDK or add signtool to PATH.'
}

function Invoke-SignMsi {
    param(
        [string]$MsiPath,
        [string]$Thumbprint,
        [string]$Pfx,
        [string]$Timestamp
    )
    if ($Thumbprint -and $Pfx) {
        throw 'Pass either -SignThumbprint or -SignPfx, not both.'
    }
    $signTool = Find-SignTool
    $arguments = @('sign', '/fd', 'SHA256', '/tr', $Timestamp, '/td', 'SHA256')
    if ($Thumbprint) {
        $arguments += @('/sha1', $Thumbprint)
    }
    else {
        $resolvedPfx = (Resolve-Path -LiteralPath $Pfx).Path
        $arguments += @('/f', $resolvedPfx)
    }
    $arguments += $MsiPath
    & $signTool @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed with exit code $LASTEXITCODE."
    }
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $Version) {
    $Version = Get-WorkspaceVersion -RepoRoot $RepoRoot
}
Assert-MsiVersion -Value $Version
if ($SignPfx -and -not (Test-Path -LiteralPath $SignPfx -PathType Leaf)) {
    throw "-SignPfx was not found: $SignPfx"
}

$installerDir = Join-Path $RepoRoot 'installer'
$wxsPath = Join-Path $installerDir 'flex-odbc.wxs'
if (-not (Test-Path -LiteralPath $wxsPath -PathType Leaf)) {
    throw "The WiX project was not found at $wxsPath."
}

Push-Location $RepoRoot
try {
    if (-not $SkipBuild) {
        Write-Host 'Building the release driver DLL...' -ForegroundColor Cyan
        & cargo build --release -p flex-odbc
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p flex-odbc failed with exit code $LASTEXITCODE."
        }
        Write-Host 'Building the release setup DLL...' -ForegroundColor Cyan
        & cargo build --release -p flex-odbc-setup
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p flex-odbc-setup failed with exit code $LASTEXITCODE."
        }
    }

    $driverDll = Join-Path $RepoRoot 'target\release\flex_odbc.dll'
    $setupDll = Join-Path $RepoRoot 'target\release\flex_odbc_setup.dll'
    if (-not (Test-Path -LiteralPath $driverDll -PathType Leaf)) {
        throw "flex_odbc.dll was not found at $driverDll; run without -SkipBuild."
    }
    if (-not (Test-Path -LiteralPath $setupDll -PathType Leaf)) {
        throw "flex_odbc_setup.dll was not found at $setupDll; run without -SkipBuild."
    }
    $licensePath = Join-Path $RepoRoot 'LICENSE'
    if (-not (Test-Path -LiteralPath $licensePath -PathType Leaf)) {
        throw "LICENSE was not found at $licensePath."
    }
    $schemaPath = Join-Path $RepoRoot 'config\setup-schema.json'
    if (-not (Test-Path -LiteralPath $schemaPath -PathType Leaf)) {
        throw "config\setup-schema.json was not found at $schemaPath."
    }
    $logoPath = Join-Path $installerDir 'assets\flex-connect-icon.png'
    if (-not (Test-Path -LiteralPath $logoPath -PathType Leaf)) {
        throw "The installer logo icon was not found at $logoPath."
    }

    if (-not $SkipCustomAction) {
        Write-Host 'Building the installer validation custom action...' -ForegroundColor Cyan
        & cargo build --manifest-path (Join-Path $installerDir 'custom-action\Cargo.toml') `
            --release --target-dir (Join-Path $RepoRoot 'target\installer-custom-action')
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build for the installer custom action failed with exit code $LASTEXITCODE."
        }
    }
    $customActionDll = Join-Path $RepoRoot 'target\installer-custom-action\release\flex_odbc_installer_ca.dll'
    if (-not (Test-Path -LiteralPath $customActionDll -PathType Leaf)) {
        if ($SkipCustomAction) {
            throw "The installer custom action DLL was not found at $customActionDll; run without -SkipCustomAction."
        }
        throw "The installer custom action DLL was not found at $customActionDll."
    }

    $outputDir = Join-Path $RepoRoot 'target\installer'
    $payloadDir = Join-Path $outputDir 'payload'
    if (Test-Path -LiteralPath $payloadDir) {
        Remove-Item -LiteralPath $payloadDir -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path (Join-Path $payloadDir 'config') | Out-Null
    Copy-Item -LiteralPath $driverDll -Destination (Join-Path $payloadDir 'flex_odbc.dll') -Force
    Copy-Item -LiteralPath $setupDll -Destination (Join-Path $payloadDir 'flex_odbc_setup.dll') -Force
    Copy-Item -LiteralPath $licensePath -Destination (Join-Path $payloadDir 'LICENSE') -Force
    Copy-Item -LiteralPath $schemaPath -Destination (Join-Path $payloadDir 'config\setup-schema.json') -Force

    if (-not $SkipToolRestore) {
        Write-Host 'Restoring the pinned WiX tool...' -ForegroundColor Cyan
        & dotnet tool restore
        if ($LASTEXITCODE -ne 0) {
            throw "dotnet tool restore failed with exit code $LASTEXITCODE."
        }
    }

    $msiPath = Join-Path $outputDir "flex-odbc-$Version-x64.msi"
    if (Test-Path -LiteralPath $msiPath) {
        Remove-Item -LiteralPath $msiPath -Force
    }
    Write-Host "Building $msiPath..." -ForegroundColor Cyan
    & dotnet tool run wix -- build $wxsPath -arch x64 `
        -d "Version=$Version" `
        -d "PayloadDir=$payloadDir" `
        -d "CustomActionDll=$customActionDll" `
        -d "LogoFile=$logoPath" `
        -o $msiPath
    if ($LASTEXITCODE -ne 0) {
        throw "wix build failed with exit code $LASTEXITCODE."
    }
    if (-not (Test-Path -LiteralPath $msiPath -PathType Leaf)) {
        throw "The MSI was not produced at $msiPath."
    }

    if ($SignThumbprint -or $SignPfx) {
        Write-Host 'Signing the MSI...' -ForegroundColor Cyan
        Invoke-SignMsi -MsiPath $msiPath -Thumbprint $SignThumbprint -Pfx $SignPfx `
            -Timestamp $TimestampUrl
    }

    $hash = (Get-FileHash -LiteralPath $msiPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $shaPath = "$msiPath.sha256"
    Set-Content -LiteralPath $shaPath -Value "$hash  $(Split-Path -Leaf $msiPath)" -Encoding ascii
    Write-Host "Built $msiPath"
    Write-Host "Wrote $shaPath"
}
finally {
    Pop-Location
}
