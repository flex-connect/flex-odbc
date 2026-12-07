# Opt-in 64-bit ODBC Data Source Administrator smoke (not referenced by
# scripts/test.ps1 and not run in CI).
#
# Builds nothing. It uses the DLLs staged by .\scripts\build-sdk.ps1, opens the
# 64-bit %SystemRoot%\System32\odbcad32.exe, and a human adds a user DSN, clicks
# the setup dialog's Test button, sees the inline success, and removes the DSN.
# There is no UI automation.
#
#   .\scripts\test-dm.ps1                 # use an already-provisioned setup
#   .\scripts\test-dm.ps1 -Provision      # create HKCU user-scope driver keys first
#
# Without -Provision it skips (exit 0) when the staged DLLs, registry driver
# key, or DSN tree are absent. It never writes HKLM and needs no elevation.
param(
    [switch]$Provision,
    [string]$DriverName = "flex-odbc",
    [string]$DsnName = "flex-odbc Test"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

function Skip([string]$Message) {
    Write-Host "SKIP: $Message" -ForegroundColor Yellow
    exit 0
}

function Fail([string]$Message) {
    Write-Host "FAIL: $Message" -ForegroundColor Red
    exit 1
}

# --- 64-bit host and tool ------------------------------------------------
if (-not [Environment]::Is64BitOperatingSystem) {
    Fail "32-bit Windows is not supported; this smoke needs a 64-bit ODBC setup."
}
if (-not [Environment]::Is64BitProcess) {
    Fail "Run this script from 64-bit PowerShell. The 32-bit SysWOW64 odbcad32.exe is not supported."
}
$Odbcad32 = Join-Path $env:SystemRoot "System32\odbcad32.exe"
if (-not (Test-Path $Odbcad32)) {
    Fail "The 64-bit ODBC Data Source Administrator was not found at $Odbcad32."
}
if ($Odbcad32 -match '\\SysWOW64\\') {
    Fail "Resolved the 32-bit SysWOW64 odbcad32.exe; a 64-bit host must use System32."
}

# --- Staged artifacts ----------------------------------------------------
$Dll = Join-Path $RepoRoot "target\release\flex_odbc.dll"
$SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
$Config = Join-Path $RepoRoot "target\release\config\driver.properties"
foreach ($path in @($Dll, $SetupDll, $Config)) {
    if (-not (Test-Path $path)) {
        Skip "the staged setup is missing $path; run .\scripts\build-sdk.ps1 first."
    }
}

# --- Registry keys (HKCU user scope only) --------------------------------
$InstallerRoot = "HKCU:\SOFTWARE\ODBC\ODBCINST.INI"
$DriverKey = Join-Path $InstallerRoot $DriverName
$DriverListKey = Join-Path $InstallerRoot "ODBC Drivers"
$IniRoot = "HKCU:\SOFTWARE\ODBC\ODBC.INI"
$DsnKey = Join-Path $IniRoot $DsnName

$createdDriverKey = $false
$createdDriverListKey = $false
$createdDriverListValue = $false

function Test-DriverValue([string]$Key, [string]$Name) {
    $item = Get-ItemProperty -Path $Key -ErrorAction SilentlyContinue
    return ($null -ne $item -and $null -ne $item.PSObject.Properties[$Name])
}

function Test-DriverListValue {
    return Test-DriverValue $DriverListKey $DriverName
}

try {
    if ($Provision) {
        if (-not (Test-Path $DriverKey)) {
            New-Item -Path $DriverKey -Force | Out-Null
            $createdDriverKey = $true
        }
        # Only a key the script created is populated, so an existing setup is
        # never modified and later cleanup cannot remove another user's values.
        if ($createdDriverKey) {
            New-ItemProperty -Path $DriverKey -Name "Driver" -Value "`"$Dll`"" -PropertyType String -Force | Out-Null
            New-ItemProperty -Path $DriverKey -Name "Setup" -Value "`"$SetupDll`"" -PropertyType String -Force | Out-Null
        }

        if (-not (Test-Path $DriverListKey)) {
            New-Item -Path $DriverListKey -Force | Out-Null
            $createdDriverListKey = $true
        }
        if (-not (Test-DriverListValue)) {
            New-ItemProperty -Path $DriverListKey -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
            $createdDriverListValue = $true
        }
        if (-not (Test-Path $IniRoot)) {
            New-Item -Path $IniRoot -Force | Out-Null
        }
    }

    # Preconditions for the smoke: a driver key and a user DSN tree.
    if (-not (Test-Path $DriverKey)) {
        Skip "no HKCU driver key $DriverKey; rerun with -Provision or register the driver."
    }
    if (-not (Test-DriverValue $DriverKey "Driver") -or -not (Test-DriverValue $DriverKey "Setup")) {
        Skip "the HKCU driver key $DriverKey is missing Driver/Setup; rerun with -Provision."
    }
    if (-not (Test-DriverListValue)) {
        Skip "the driver is not listed under $DriverListKey; rerun with -Provision."
    }
    if (-not (Test-Path $IniRoot)) {
        Skip "no HKCU user DSN tree at $IniRoot; rerun with -Provision."
    }
    if (Test-Path $DsnKey) {
        Skip "the user DSN '$DsnName' already exists; remove it or choose another -DsnName."
    }

    Write-Host "Opening the 64-bit ODBC Data Source Administrator: $Odbcad32" -ForegroundColor Cyan
    Write-Host "In the dialog:"
    Write-Host "  1. Add a User DSN named '$DsnName' using driver '$DriverName'."
    Write-Host "  2. Fill the required connection values and click Test."
    Write-Host "  3. Confirm the inline success status (no modal dialog)."
    Write-Host "  4. Remove the DSN, then close the administrator."
    Start-Process -FilePath $Odbcad32 -Wait

    # Verify only what the smoke was asked to leave behind: nothing.
    $dsnLeft = Test-Path $DsnKey
    $sourcesKey = Join-Path $IniRoot "ODBC Data Sources"
    $sourceLeft = Test-DriverValue $sourcesKey $DsnName
    if ($dsnLeft -or $sourceLeft) {
        Fail "verification failed: the user DSN '$DsnName' still exists after the smoke."
    }
    Write-Host "Verification passed: no DSN was written and the driver key is intact." -ForegroundColor Green
}
finally {
    # Clean up only the keys and values this invocation created.
    if ($Provision) {
        if ($createdDriverListValue) {
            Remove-ItemProperty -Path $DriverListKey -Name $DriverName -ErrorAction SilentlyContinue
        }
        if ($createdDriverKey) {
            Remove-Item -Path $DriverKey -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($createdDriverListKey) {
            $remaining = Get-ChildItem -Path $DriverListKey -ErrorAction SilentlyContinue
            if (-not $remaining) {
                Remove-Item -Path $DriverListKey -Force -ErrorAction SilentlyContinue
            }
        }
    }
}
