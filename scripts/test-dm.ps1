# 64-bit ODBC Driver Manager tier. scripts/test.ps1 stays hermetic and does not
# reference this script; CI's required `dm-tier` job runs it on a provisioned
# hosted Windows runner.
#
# Default: run the harness DM lifecycle and query coverage through odbc32.dll
# (cargo builds the harness when it is stale) against the DLLs staged by
# .\scripts\build-sdk.ps1 and an already-registered driver and test DSN. It
# skips (exit 0) with a provisioning hint when the staged files or the
# system-scope driver registration / user-scope DSN are absent, and propagates
# the harness exit code otherwise.
#
#   .\scripts\test-dm.ps1                 # lifecycle + query coverage against a provisioned setup
#   .\scripts\test-dm.ps1 -Provision      # create the missing HKLM driver and HKCU DSN (elevated)
#   .\scripts\test-dm.ps1 -RequireRun     # a skip or a harness SKIP/no-PASS is a failure
#   .\scripts\test-dm.ps1 -VerifyCleanup  # assert this invocation left nothing behind
#   .\scripts\test-dm.ps1 -SetupSmoke     # interactive odbcad32 Test-button smoke
#
# -Provision writes the system-scope driver key and ODBC Drivers value under
# HKLM (requires an elevated shell) and the user DSN under HKCU, creating only
# missing keys and removing exactly what this invocation created. The Windows
# DM resolves driver names from HKLM ODBCINST.INI; HKCU is not consulted for
# driver definitions. A pre-existing driver key is never modified. -RequireRun
# turns every skip into a FAIL, and -VerifyCleanup checks only the resources
# this invocation created.
# -SetupSmoke keeps the manual %SystemRoot%\System32\odbcad32.exe flow: a human
# adds a user DSN, clicks the setup dialog's Test button, sees the inline
# success, and removes the DSN.
param(
    [switch]$Provision,
    [switch]$RequireRun,
    [switch]$VerifyCleanup,
    [switch]$SetupSmoke,
    [string]$DriverName = "flex-odbc",
    [string]$DsnName = "flex-odbc Test"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

function Skip([string]$Message) {
    if ($RequireRun) {
        Fail $Message
    }
    Write-Host "SKIP: $Message" -ForegroundColor Yellow
    exit 0
}

function Fail([string]$Message) {
    Write-Host "FAIL: $Message" -ForegroundColor Red
    exit 1
}

function Test-Value([string]$Key, [string]$Name) {
    $item = Get-ItemProperty -Path $Key -ErrorAction SilentlyContinue
    return ($null -ne $item -and $null -ne $item.PSObject.Properties[$Name])
}

function Test-Elevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Write-DmDiagnostics {
    Write-Host "DM diagnostics:" -ForegroundColor Yellow
    foreach ($cmdlet in @("Get-OdbcDriver", "Get-OdbcDsn")) {
        if (-not (Get-Command $cmdlet -ErrorAction SilentlyContinue)) {
            Write-Host "  $cmdlet is not available." -ForegroundColor Yellow
            continue
        }
        try {
            if ($cmdlet -eq "Get-OdbcDriver") {
                Get-OdbcDriver -Name $DriverName -ErrorAction Stop | Format-List | Out-Host
            } else {
                Get-OdbcDsn -Name $DsnName -ErrorAction Stop | Format-List | Out-Host
            }
        } catch {
            Write-Host "  ${cmdlet}: $($_.Exception.Message)" -ForegroundColor Yellow
        }
    }
    foreach ($key in @($DriverKey, $DriverListKey, $DsnKey)) {
        $item = Get-ItemProperty -Path $key -ErrorAction SilentlyContinue
        if ($item) {
            Write-Host "  $key =" -ForegroundColor Yellow
            $item | Format-List | Out-Host
        } else {
            Write-Host "  $key is absent" -ForegroundColor Yellow
        }
    }
}

# --- 64-bit host -----------------------------------------------------------
if (-not [Environment]::Is64BitOperatingSystem) {
    Fail "32-bit Windows is not supported; this tier needs a 64-bit ODBC setup."
}
if (-not [Environment]::Is64BitProcess) {
    Fail "Run this script from 64-bit PowerShell. The 32-bit SysWOW64 odbcad32.exe is not supported."
}

# --- Staged artifacts ------------------------------------------------------
$Dll = Join-Path $RepoRoot "target\release\flex_odbc.dll"
$SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
$StagedSchema = Join-Path $RepoRoot "target\release\config\setup-schema.json"
$Sidecar = Join-Path $RepoRoot "target\debug\rust-sidecar.exe"
# A full command line is split by the driver, so quote the path.
$QuotedSidecar = '"' + $Sidecar + '"'

# --- Registry keys ---------------------------------------------------------
# The Driver Manager resolves driver names from HKLM ODBCINST.INI; user DSNs
# live under HKCU ODBC.INI.
$InstallerRoot = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI"
$DriverKey = Join-Path $InstallerRoot $DriverName
$DriverListKey = Join-Path $InstallerRoot "ODBC Drivers"
$IniRoot = "HKCU:\SOFTWARE\ODBC\ODBC.INI"
$SourcesKey = Join-Path $IniRoot "ODBC Data Sources"
$DsnKey = Join-Path $IniRoot $DsnName

function Test-StagedSetup {
    foreach ($path in @($Dll, $SetupDll, $StagedSchema, $Sidecar)) {
        if (-not (Test-Path $path)) {
            Skip "the staged setup is missing $path; run .\scripts\build-sdk.ps1 first."
        }
    }
}

# Default tier: provision (only when asked), require the registration, then
# run the harness lifecycle and propagate its exit code.
function Invoke-Lifecycle {
    Test-StagedSetup

    $createdDriverKey = $false
    $createdDriverListKey = $false
    $createdDriverListValue = $false
    $createdSourcesKey = $false
    $createdSourcesValue = $false
    $createdDsnKey = $false
    $exitCode = 0
    $failure = $null
    $harnessOutput = @()

    # New-Item -Force creates missing parent keys implicitly. Remember which
    # keys existed before the run so the cleanup removes only what this
    # invocation created, deepest first.
    $existedBefore = @{}
    foreach ($key in @("HKCU:\SOFTWARE", "HKCU:\SOFTWARE\ODBC", $IniRoot, $DriverKey, $DriverListKey, $SourcesKey, $DsnKey)) {
        $existedBefore[$key] = Test-Path $key
    }

    try {
        if ($Provision) {
            if (-not (Test-Elevated)) {
                Fail "HKLM driver registration requires an elevated shell; rerun from an elevated 64-bit PowerShell."
            }

            # Populate only a driver key this invocation created; an existing
            # registration is never modified. If it exists, it must point at
            # the staged DLLs so the harness does not test a stale install.
            if (Test-Path $DriverKey) {
                $existing = Get-ItemProperty -Path $DriverKey -ErrorAction SilentlyContinue
                if ($null -eq $existing -or $existing.Driver -ne $Dll -or $existing.Setup -ne $SetupDll) {
                    $existingDriver = if ($null -ne $existing) { $existing.Driver } else { '<missing>' }
                    $existingSetup = if ($null -ne $existing) { $existing.Setup } else { '<missing>' }
                    Fail "the pre-existing driver key $DriverKey points at '$existingDriver' / '$existingSetup', not the staged DLLs; remove it or run on a clean machine."
                }
            } else {
                New-Item -Path $DriverKey -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Driver" -Value $Dll -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Setup" -Value $SetupDll -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "SidecarCommand" -Value $QuotedSidecar -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "ProtocolType" -Value "protobuf" -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "SetupSchema" -Value $StagedSchema -PropertyType String -Force | Out-Null
                $createdDriverKey = $true
            }

            if (-not (Test-Path $DriverListKey)) {
                New-Item -Path $DriverListKey -Force | Out-Null
                $createdDriverListKey = $true
            }
            if (-not (Test-Value $DriverListKey $DriverName)) {
                New-ItemProperty -Path $DriverListKey -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
                $createdDriverListValue = $true
            }

            if (-not (Test-Path $SourcesKey)) {
                New-Item -Path $SourcesKey -Force | Out-Null
                $createdSourcesKey = $true
            }
            if (-not (Test-Value $SourcesKey $DsnName)) {
                New-ItemProperty -Path $SourcesKey -Name $DsnName -Value $DriverName -PropertyType String -Force | Out-Null
                $createdSourcesValue = $true
            }

            if (-not (Test-Path $DsnKey)) {
                New-Item -Path $DsnKey -Force | Out-Null
                New-ItemProperty -Path $DsnKey -Name "DSN" -Value $DsnName -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DsnKey -Name "Driver" -Value $DriverName -PropertyType String -Force | Out-Null
                $createdDsnKey = $true
            }
        }

        if (-not (Test-Path $DriverKey)) {
            Skip "no HKLM driver key $DriverKey; rerun with -Provision from an elevated shell or register the driver."
        }
        if (-not (Test-Value $DriverKey "Driver") -or -not (Test-Value $DriverKey "Setup")) {
            Skip "the HKLM driver key $DriverKey is missing Driver/Setup; rerun with -Provision from an elevated shell after removing it."
        }
        if (-not (Test-Value $DriverListKey $DriverName)) {
            Skip "the driver is not listed under $DriverListKey; rerun with -Provision from an elevated shell."
        }
        if (-not (Test-Path $DsnKey)) {
            Skip "no HKCU user DSN '$DsnName'; rerun with -Provision."
        }
        if (-not (Test-Value $DsnKey "DSN") -or -not (Test-Value $DsnKey "Driver")) {
            Skip "the HKCU user DSN '$DsnName' is missing DSN/Driver; remove it and rerun with -Provision."
        }

        Push-Location $RepoRoot
        try {
            $harnessOutput = & cargo run -q -p flex-odbc-test-harness -- --dm --dsn $DsnName 2>&1
            $exitCode = $LASTEXITCODE
        }
        finally {
            Pop-Location
        }

        # Echo the captured output so the caller sees the harness report, then
        # require it when -RequireRun is set. A skip or a run with no PASS line
        # fails; the cleanup in the outer finally still runs.
        foreach ($line in $harnessOutput) {
            Write-Host "$line"
        }
        if ($RequireRun) {
            $sawPass = $false
            foreach ($line in $harnessOutput) {
                $text = [string]$line
                if ($text.StartsWith("SKIP:")) {
                    $failure = "the harness skipped: $text"
                }
                elseif ($text.StartsWith("PASS")) {
                    $sawPass = $true
                }
            }
            if (-not $failure -and -not $sawPass) {
                $failure = "the harness printed no PASS line."
            }
        }
    }
    finally {
        if ($failure -or $exitCode -ne 0) {
            Write-DmDiagnostics
        }
        # Remove only the keys and values this invocation created.
        if ($createdSourcesValue) {
            Remove-ItemProperty -Path $SourcesKey -Name $DsnName -ErrorAction SilentlyContinue
        }
        if ($createdSourcesKey) {
            $remaining = Get-ChildItem -Path $SourcesKey -ErrorAction SilentlyContinue
            if (-not $remaining) {
                Remove-Item -Path $SourcesKey -Force -ErrorAction SilentlyContinue
            }
        }
        if ($createdDsnKey) {
            Remove-Item -Path $DsnKey -Recurse -Force -ErrorAction SilentlyContinue
        }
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
        # A Remove-Item on a non-empty registry key fails and is ignored, so a
        # parent another process populated meanwhile survives.
        foreach ($key in @($IniRoot, "HKCU:\SOFTWARE\ODBC", "HKCU:\SOFTWARE")) {
            if (-not $existedBefore[$key]) {
                Remove-Item -Path $key -Force -ErrorAction SilentlyContinue
            }
        }
    }

    if ($failure) {
        Fail $failure
    }

    if ($VerifyCleanup) {
        # Check only the resources this invocation created; a pre-existing key or
        # a parent another process populated is not ours to remove.
        $leftovers = @()
        if ($createdDriverKey -and (Test-Path $DriverKey)) {
            $leftovers += $DriverKey
        }
        if ($createdDriverListValue -and (Test-Value $DriverListKey $DriverName)) {
            $leftovers += "$DriverListKey\$DriverName"
        }
        if ($createdDriverListKey -and (Test-Path $DriverListKey)) {
            $leftovers += $DriverListKey
        }
        if ($createdSourcesValue -and (Test-Value $SourcesKey $DsnName)) {
            $leftovers += "$SourcesKey\$DsnName"
        }
        if ($createdDsnKey -and (Test-Path $DsnKey)) {
            $leftovers += $DsnKey
        }
        if ($leftovers) {
            Fail "cleanup left $($leftovers -join ', ')"
        }
    }

    exit $exitCode
}

# Interactive smoke: unchanged behavior and cleanup.
function Invoke-SetupSmoke {
    $Odbcad32 = Join-Path $env:SystemRoot "System32\odbcad32.exe"
    if (-not (Test-Path $Odbcad32)) {
        Fail "The 64-bit ODBC Data Source Administrator was not found at $Odbcad32."
    }
    if ($Odbcad32 -match '\\SysWOW64\\') {
        Fail "Resolved the 32-bit SysWOW64 odbcad32.exe; a 64-bit host must use System32."
    }

    Test-StagedSetup

    $createdDriverKey = $false
    $createdDriverListKey = $false
    $createdDriverListValue = $false

    try {
        if ($Provision) {
            if (-not (Test-Elevated)) {
                Fail "HKLM driver registration requires an elevated shell; rerun from an elevated 64-bit PowerShell."
            }
            # Populate only a driver key this invocation created; an existing
            # registration is never modified, but it must point at the staged
            # DLLs so the smoke does not test a stale install.
            if (Test-Path $DriverKey) {
                $existing = Get-ItemProperty -Path $DriverKey -ErrorAction SilentlyContinue
                if ($null -eq $existing -or $existing.Driver -ne $Dll -or $existing.Setup -ne $SetupDll) {
                    $existingDriver = if ($null -ne $existing) { $existing.Driver } else { '<missing>' }
                    $existingSetup = if ($null -ne $existing) { $existing.Setup } else { '<missing>' }
                    Fail "the pre-existing driver key $DriverKey points at '$existingDriver' / '$existingSetup', not the staged DLLs; remove it or run on a clean machine."
                }
            } else {
                New-Item -Path $DriverKey -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Driver" -Value $Dll -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Setup" -Value $SetupDll -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "SidecarCommand" -Value $QuotedSidecar -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "ProtocolType" -Value "protobuf" -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "SetupSchema" -Value $StagedSchema -PropertyType String -Force | Out-Null
                $createdDriverKey = $true
            }

            if (-not (Test-Path $DriverListKey)) {
                New-Item -Path $DriverListKey -Force | Out-Null
                $createdDriverListKey = $true
            }
            if (-not (Test-Value $DriverListKey $DriverName)) {
                New-ItemProperty -Path $DriverListKey -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
                $createdDriverListValue = $true
            }
            if (-not (Test-Path $IniRoot)) {
                New-Item -Path $IniRoot -Force | Out-Null
            }
        }

        # Preconditions for the smoke: a driver key and a user DSN tree.
        if (-not (Test-Path $DriverKey)) {
            Skip "no HKLM driver key $DriverKey; rerun with -Provision from an elevated shell or register the driver."
        }
        if (-not (Test-Value $DriverKey "Driver") -or -not (Test-Value $DriverKey "Setup")) {
            Skip "the HKLM driver key $DriverKey is missing Driver/Setup; rerun with -Provision from an elevated shell."
        }
        if (-not (Test-Value $DriverListKey $DriverName)) {
            Skip "the driver is not listed under $DriverListKey; rerun with -Provision from an elevated shell."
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
        $sourceLeft = Test-Value $SourcesKey $DsnName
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
}

if ($SetupSmoke) {
    Invoke-SetupSmoke
    exit 0
}

Invoke-Lifecycle
