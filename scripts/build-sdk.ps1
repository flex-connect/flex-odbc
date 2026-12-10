# Build the flex-odbc driver DLL; -Register also writes the local ODBC
# registry entries (prompting for elevation). Registration describes the TLS
# gRPC sidecar endpoint and its trust material: -TransportEndpoint, -TlsCa,
# -TlsServerName, and -TokenFile. Use -DriverName to change the registered
# name.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Register the built 64-bit driver and setup DLL locally (prompts for
    # elevation). The default build stays unregistered for the Driver Manager
    # tier step at the end of CI's abi job.
    [switch]$Register,
    # Internal: the elevated registration half of -Register; skips the build.
    [switch]$RegisterOnly,
    [string]$DriverName = 'flex-odbc',
    [string]$DriverDll = '',
    [string]$SetupDll = '',
    [string]$SetupSchema = '',
    [string]$TransportEndpoint = '',
    [string]$TlsCa = '',
    [string]$TlsServerName = 'localhost',
    [string]$TokenFile = '',
    [string]$SampleData = '',
    [string]$DsnName = ''
)
$ErrorActionPreference = "Stop"

function Register-Driver {
    param(
        [Parameter(Mandatory = $true)][string]$DriverDll,
        [Parameter(Mandatory = $true)][string]$SetupDll,
        [Parameter(Mandatory = $true)][string]$SetupSchema,
        [Parameter(Mandatory = $true)][string]$TransportEndpoint,
        [Parameter(Mandatory = $true)][string]$TlsCa,
        [Parameter(Mandatory = $true)][string]$TokenFile,
        [string]$TlsServerName = 'localhost',
        [string]$DriverName = 'flex-odbc',
        [string]$SampleData = '',
        [string]$DsnName = ''
    )

    if (-not $TransportEndpoint) {
        throw "-Register requires -TransportEndpoint <https://host[:port]> for the TLS gRPC sidecar."
    }
    if (-not $TlsCa) {
        throw "-Register requires -TlsCa <PEM>; TLS is mandatory."
    }
    if (-not $TokenFile) {
        throw "-Register requires -TokenFile <PATH>; the sidecar needs a token or client certificate."
    }
    $DriverDll = (Resolve-Path -LiteralPath $DriverDll).Path
    $SetupDll = (Resolve-Path -LiteralPath $SetupDll).Path
    $SetupSchema = (Resolve-Path -LiteralPath $SetupSchema).Path
    $TlsCa = (Resolve-Path -LiteralPath $TlsCa).Path
    $TokenFile = (Resolve-Path -LiteralPath $TokenFile).Path
    if (-not [IO.Path]::IsPathRooted($SetupSchema)) {
        throw "the setup schema path must be absolute: $SetupSchema"
    }

    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        $arguments = @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath,
            '-RegisterOnly',
            '-DriverName', $DriverName,
            '-DriverDll', $DriverDll,
            '-SetupDll', $SetupDll,
            '-SetupSchema', $SetupSchema,
            '-TransportEndpoint', $TransportEndpoint,
            '-TlsCa', $TlsCa,
            '-TlsServerName', $TlsServerName,
            '-TokenFile', $TokenFile
        )
        if ($SampleData) { $arguments += @('-SampleData', $SampleData) }
        if ($DsnName) { $arguments += @('-DsnName', $DsnName) }
        $quoted = $arguments | ForEach-Object {
            if ($_ -match '\s') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
        }
        $process = Start-Process -FilePath (Get-Command pwsh).Source -Verb RunAs `
            -ArgumentList $quoted -Wait -PassThru
        exit $process.ExitCode
    }

    $driverKey = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI\$DriverName"
    if (-not (Test-Path $driverKey)) {
        New-Item -Path $driverKey -Force | Out-Null
    }
    $values = [ordered]@{
        Driver           = $DriverDll
        Setup            = $SetupDll
        APILevel         = '1'
        ConnectFunctions = 'YYN'
        DriverODBCVer    = '03.50'
        FileUsage        = '0'
        SQLLevel         = '0'
        SetupSchema      = $SetupSchema
        ProtocolType     = 'protobuf'
        TransportEndpoint = $TransportEndpoint
        TransportTlsCa   = $TlsCa
        TransportTlsServerName = $TlsServerName
        TransportTokenFile = $TokenFile
    }
    foreach ($name in $values.Keys) {
        New-ItemProperty -Path $driverKey -Name $name -Value $values[$name] `
            -PropertyType String -Force | Out-Null
    }
    # A provider owns its own UI; the built sample has none, so use the schema dialog.
    Remove-ItemProperty -Path $driverKey -Name 'SetupProvider' -ErrorAction SilentlyContinue

    $driverListKey = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers'
    if (-not (Test-Path $driverListKey)) {
        New-Item -Path $driverListKey -Force | Out-Null
    }
    New-ItemProperty -Path $driverListKey -Name $DriverName -Value 'Installed' `
        -PropertyType String -Force | Out-Null

    if ($SampleData) {
        $samplePath = (Resolve-Path -LiteralPath $SampleData).Path
        [Environment]::SetEnvironmentVariable('FLEX_ODBC_SAMPLE_DATA', $samplePath, 'User')
        $env:FLEX_ODBC_SAMPLE_DATA = $samplePath
    }

    if ($DsnName) {
        $dsnKey = "HKCU:\SOFTWARE\ODBC\ODBC.INI\$DsnName"
        if (-not (Test-Path $dsnKey)) {
            New-Item -Path $dsnKey -Force | Out-Null
        }
        New-ItemProperty -Path $dsnKey -Name 'DSN' -Value $DsnName `
            -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $dsnKey -Name 'Driver' -Value $DriverName `
            -PropertyType String -Force | Out-Null
        $sourcesKey = 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources'
        if (-not (Test-Path $sourcesKey)) {
            New-Item -Path $sourcesKey -Force | Out-Null
        }
        New-ItemProperty -Path $sourcesKey -Name $DsnName -Value $DriverName `
            -PropertyType String -Force | Out-Null
    }

    Write-Host "Registered $DriverName (64-bit)" -ForegroundColor Green
    Write-Host "  Driver:  $DriverDll"
    Write-Host "  Setup:   $SetupDll"
    Write-Host "  Schema:  $SetupSchema"
    if ($SampleData) {
        Write-Host "  FLEX_ODBC_SAMPLE_DATA=$SampleData (User)"
    }
    if ($DsnName) {
        Write-Host "  User DSN: $DsnName"
    }
}

if ($RegisterOnly) {
    Register-Driver -DriverDll $DriverDll -SetupDll $SetupDll -SetupSchema $SetupSchema `
        -TransportEndpoint $TransportEndpoint -TlsCa $TlsCa -TlsServerName $TlsServerName `
        -TokenFile $TokenFile -DriverName $DriverName -SampleData $SampleData -DsnName $DsnName
    exit 0
}

$RepoRoot = Split-Path -Parent $PSScriptRoot

Push-Location $RepoRoot
try {
    cargo build --release -p flex-odbc
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p flex-odbc failed with exit code $LASTEXITCODE"
    }

    # Build the Rust sample so the default setup has a sidecar server to run.
    Write-Host "Building the sample sidecar..." -ForegroundColor Cyan
    cargo build -p flex-odbc-rust-sample
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build -p flex-odbc-rust-sample failed with exit code $LASTEXITCODE"
    }

    $Dll = Join-Path $RepoRoot "target\release\flex_odbc.dll"
    if (-not (Test-Path $Dll)) {
        $Dll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc") `
            -Recurse -Filter "flex_odbc.dll" -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $Dll) {
        throw "flex_odbc.dll was not produced by the build."
    }

    Write-Host "Building the setup DLL..." -ForegroundColor Cyan
    cargo build --release -p flex-odbc-setup
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p flex-odbc-setup failed with exit code $LASTEXITCODE"
    }

    # The custom-scheme OAuth2 callback helper is staged beside the driver DLL;
    # setup registers its path as the scheme's shell\open\command.
    Write-Host "Building the OAuth2 callback helper..." -ForegroundColor Cyan
    cargo build --release -p flex-odbc-oauth-callback
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p flex-odbc-oauth-callback failed with exit code $LASTEXITCODE"
    }
    $Helper = Join-Path $RepoRoot "target\release\flex-odbc-oauth-callback.exe"
    if (-not (Test-Path $Helper)) {
        throw "flex-odbc-oauth-callback.exe was not produced by the build."
    }

    $SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
    if (-not (Test-Path $SetupDll)) {
        $SetupDll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc-setup") `
            -Recurse -Filter "flex_odbc_setup.dll" -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $SetupDll) {
        throw "flex_odbc_setup.dll was not produced by the build."
    }
    if ((Split-Path -Parent $SetupDll) -ne (Split-Path -Parent $Dll)) {
        Copy-Item -Path $SetupDll `
            -Destination (Join-Path (Split-Path -Parent $Dll) "flex_odbc_setup.dll") -Force
    }
    $HelperDestination = Join-Path (Split-Path -Parent $Dll) "flex-odbc-oauth-callback.exe"
    if ((Resolve-Path -LiteralPath $Helper).Path -ne $HelperDestination) {
        Copy-Item -Path $Helper -Destination $HelperDestination -Force
    }
    Write-Host "Built $SetupDll"

    # Stage the setup schema beside the DLL. The driver values themselves live
    # in the registered ODBCINST.INI key, which -Register writes.
    $ConfigDirectory = Join-Path (Split-Path -Parent $Dll) "config"
    New-Item -ItemType Directory -Force -Path $ConfigDirectory | Out-Null
    $SetupSchemaSource = Join-Path $RepoRoot "config\setup-schema.json"
    if (-not (Test-Path $SetupSchemaSource)) {
        throw "config\setup-schema.json was not found."
    }
    $StagedSchema = Join-Path $ConfigDirectory "setup-schema.json"
    Copy-Item -Path $SetupSchemaSource -Destination $StagedSchema -Force

    Write-Host "Built $Dll"
} finally {
    Pop-Location
}

if ($Register) {
    $StagedSetup = Join-Path (Split-Path -Parent $Dll) "flex_odbc_setup.dll"
    $registerSampleData = if ($SampleData) { $SampleData } else { Join-Path $RepoRoot "test-data" }
    Register-Driver `
        -DriverDll $Dll `
        -SetupDll $StagedSetup `
        -SetupSchema $StagedSchema `
        -TransportEndpoint $TransportEndpoint `
        -TlsCa $TlsCa `
        -TlsServerName $TlsServerName `
        -TokenFile $TokenFile `
        -DriverName $DriverName `
        -SampleData $registerSampleData `
        -DsnName $DsnName
}
