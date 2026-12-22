# Remove the flex-odbc driver registration and sample user DSN created by
# register.ps1. The driver key is under HKLM\SOFTWARE\ODBC\ODBCINST.INI
# (requires an elevated PowerShell); the DSN is under HKCU.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Driver key name to remove.
    [string]$DriverName = 'flex-odbc',
    # Sample user DSN name to remove.
    [string]$DsnName = 'flex-odbc-dev',
    # Print the registry operations without removing anything.
    [switch]$WhatIf
)
$ErrorActionPreference = 'Stop'

$driverKey = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI\$DriverName"
$driversKey = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers'
$dsnKey = "HKCU:\SOFTWARE\ODBC\ODBC.INI\$DsnName"
$dataSourcesKey = 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources'

function Test-Administrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if ($WhatIf) {
    Write-Host "Would remove $driverKey"
    Write-Host "Would remove $driversKey\$DriverName"
    Write-Host "Would remove $dsnKey"
    Write-Host "Would remove $dataSourcesKey\$DsnName"
    return
}

if (-not (Test-Administrator)) {
    throw "unregister.ps1 removes HKLM\SOFTWARE\ODBC\ODBCINST.INI\$DriverName; run it from an elevated PowerShell (Run as administrator)."
}

if (Test-Path -LiteralPath $driverKey) {
    Remove-Item -LiteralPath $driverKey -Recurse -Force
}
if (Test-Path -LiteralPath $driversKey) {
    Remove-ItemProperty -Path $driversKey -Name $DriverName -ErrorAction SilentlyContinue
}
if (Test-Path -LiteralPath $dsnKey) {
    Remove-Item -LiteralPath $dsnKey -Recurse -Force
}
if (Test-Path -LiteralPath $dataSourcesKey) {
    Remove-ItemProperty -Path $dataSourcesKey -Name $DsnName -ErrorAction SilentlyContinue
}

Write-Host "Removed driver '$DriverName' and user DSN '$DsnName'."
