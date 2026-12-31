# Register the extracted flex-odbc developer bundle as the flex-odbc ODBC
# driver and create a sample user DSN. The driver key is written under
# HKLM\SOFTWARE\ODBC\ODBCINST.INI (requires an elevated PowerShell); the DSN
# is a user DSN under HKCU\SOFTWARE\ODBC\ODBC.INI.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Driver key name. The default matches the MSI-installed driver so tools
    # that look for flex-odbc work unchanged.
    [string]$DriverName = 'flex-odbc',
    # Sample user DSN name.
    [string]$DsnName = 'flex-odbc-dev',
    # Launch mode: sidecar executable the host starts on demand. Empty selects
    # the bundled mock sidecar.
    [string]$SidecarLaunchExecutable = '',
    # Launch mode: optional verbatim arguments. The host appends
    # --bind 127.0.0.1:<port> and --launch-material-stdin.
    [string]$SidecarLaunchArgs = '',
    # Endpoint mode: sidecar endpoint. Supplying it selects endpoint mode
    # instead of launch mode.
    [string]$TransportEndpoint = '',
    # Endpoint mode: bearer token file.
    [string]$TokenFile = '',
    # Do not create the sample user DSN.
    [switch]$NoDsn,
    # Print the registry operations without writing anything.
    [switch]$WhatIf
)
$ErrorActionPreference = 'Stop'

$bundleRoot = $PSScriptRoot
$driverDll = Join-Path $bundleRoot 'flex_odbc.dll'
$setupDll = Join-Path $bundleRoot 'flex_odbc_setup.dll'
$setupSchema = Join-Path $bundleRoot 'config\setup-schema.json'
$mockSidecar = Join-Path $bundleRoot 'flex-odbc-mock-sidecar.exe'

foreach ($required in @($driverDll, $setupDll, $setupSchema)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw "the developer bundle is incomplete: $required was not found."
    }
}

if (-not [string]::IsNullOrWhiteSpace($TransportEndpoint) -and
    -not [string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)) {
    throw 'choose either -TransportEndpoint (endpoint mode) or -SidecarLaunchExecutable (launch mode), not both.'
}

$launchMode = [string]::IsNullOrWhiteSpace($TransportEndpoint)
if ($launchMode -and [string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)) {
    $SidecarLaunchExecutable = $mockSidecar
}
if ($launchMode -and -not (Test-Path -LiteralPath $SidecarLaunchExecutable -PathType Leaf)) {
    throw "the sidecar launch executable was not found: $SidecarLaunchExecutable"
}

$driverKey = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI\$DriverName"
$driversKey = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers'
$dsnKey = "HKCU:\SOFTWARE\ODBC\ODBC.INI\$DsnName"
$dataSourcesKey = 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources'

$values = [ordered]@{
    Driver           = $driverDll
    Setup            = $setupDll
    SetupSchema      = $setupSchema
    APILevel         = '1'
    ConnectFunctions = 'YYN'
    DriverODBCVer    = '03.50'
    FileUsage        = '0'
    SQLLevel         = '0'
    ProtocolType     = 'protobuf'
}
if ($launchMode) {
    $values['SidecarLaunchExecutable'] = $SidecarLaunchExecutable
    if (-not [string]::IsNullOrWhiteSpace($SidecarLaunchArgs)) {
        $values['SidecarLaunchArgs'] = $SidecarLaunchArgs
    }
    $values['SidecarLaunchTimeoutMs'] = '10000'
    $values['SidecarIdleTimeoutMs'] = '300000'
}
else {
    $values['TransportEndpoint'] = $TransportEndpoint
    if (-not [string]::IsNullOrWhiteSpace($TokenFile)) {
        $values['TransportTokenFile'] = $TokenFile
    }
}

$removals = @(
    'SidecarCommand', 'TransportType', 'IpcTimeoutMs', 'TransportTlsCa',
    'SidecarLaunch', 'TransportTlsServerName', 'TransportIdleTimeoutMs',
    'TransportMaxCallMs'
)
if ($launchMode) {
    $removals += @(
        'TransportEndpoint', 'TransportTokenFile', 'TransportTlsCert',
        'TransportTlsKey'
    )
}
else {
    $removals += @(
        'SidecarLaunchExecutable', 'SidecarLaunchArgs',
        'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs'
    )
}

function Test-Administrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if ($WhatIf) {
    Write-Host "Would write $driverKey"
    foreach ($name in $values.Keys) {
        Write-Host "  $name = $($values[$name])"
    }
    foreach ($name in $removals) {
        Write-Host "  remove $name (if present)"
    }
    Write-Host "Would set $driversKey\$DriverName = Installed"
    if (-not $NoDsn) {
        Write-Host "Would write $dsnKey"
        Write-Host "  Driver = $driverDll"
        Write-Host "  DSN = $DsnName"
        Write-Host "Would set $dataSourcesKey\$DsnName = $DriverName"
    }
    return
}

if (-not (Test-Administrator)) {
    throw "register.ps1 writes HKLM\SOFTWARE\ODBC\ODBCINST.INI\$DriverName; run it from an elevated PowerShell (Run as administrator)."
}

New-Item -Path $driverKey -Force | Out-Null
foreach ($name in $values.Keys) {
    New-ItemProperty -Path $driverKey -Name $name -Value $values[$name] -PropertyType String -Force | Out-Null
}
foreach ($name in $removals) {
    Remove-ItemProperty -Path $driverKey -Name $name -ErrorAction SilentlyContinue
}
New-Item -Path $driversKey -Force | Out-Null
New-ItemProperty -Path $driversKey -Name $DriverName -Value 'Installed' -PropertyType String -Force | Out-Null

if (-not $NoDsn) {
    New-Item -Path $dsnKey -Force | Out-Null
    New-ItemProperty -Path $dsnKey -Name 'Driver' -Value $driverDll -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $dsnKey -Name 'DSN' -Value $DsnName -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $dsnKey -Name 'Description' -Value 'flex-odbc developer bundle sample DSN' -PropertyType String -Force | Out-Null
    New-Item -Path $dataSourcesKey -Force | Out-Null
    New-ItemProperty -Path $dataSourcesKey -Name $DsnName -Value $DriverName -PropertyType String -Force | Out-Null
}

Write-Host "Registered driver '$DriverName' -> $driverDll"
if ($launchMode) {
    Write-Host "  launch mode: $SidecarLaunchExecutable"
}
else {
    Write-Host "  endpoint mode: $TransportEndpoint"
}
if (-not $NoDsn) {
    Write-Host "Created user DSN '$DsnName' (Driver = $driverDll)"
}
