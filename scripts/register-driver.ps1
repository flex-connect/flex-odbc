#requires -Version 7
<#
.SYNOPSIS
Register the locally built flex-odbc driver and setup DLL in the 64-bit ODBC
registry.

.DESCRIPTION
Writes the system-scope driver entry and ODBC Drivers value under
HKLM\SOFTWARE\ODBC\ODBCINST.INI, including the setup DLL and the absolute
SetupSchema path. Removes SetupProvider so the generic DSN dialog is used.
Optionally sets the user FLEX_ODBC_SAMPLE_DATA and creates a user DSN.

The script prompts for elevation when it is not already running as
administrator; run it from an elevated shell to avoid the prompt.

.EXAMPLE
.\scripts\register-driver.ps1 -DriverDll target\release\flex_odbc.dll `
    -SetupDll target\release\flex_odbc_setup.dll `
    -SetupSchema target\release\config\setup-schema.json
#>
[CmdletBinding()]
param(
    [string]$DriverName = 'flex-odbc',
    [Parameter(Mandatory = $true)][string]$DriverDll,
    [Parameter(Mandatory = $true)][string]$SetupDll,
    [Parameter(Mandatory = $true)][string]$SetupSchema,
    [string]$SampleData = '',
    [string]$DsnName = ''
)

$ErrorActionPreference = 'Stop'

$DriverDll = (Resolve-Path -LiteralPath $DriverDll).Path
$SetupDll = (Resolve-Path -LiteralPath $SetupDll).Path
$SetupSchema = (Resolve-Path -LiteralPath $SetupSchema).Path
if (-not [IO.Path]::IsPathRooted($SetupSchema)) {
    throw "the setup schema path must be absolute: $SetupSchema"
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $arguments = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath,
        '-DriverName', $DriverName,
        '-DriverDll', $DriverDll,
        '-SetupDll', $SetupDll,
        '-SetupSchema', $SetupSchema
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
    DriverODBCVer    = '03.52'
    FileUsage        = '0'
    SQLLevel         = '0'
    SetupSchema      = $SetupSchema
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
