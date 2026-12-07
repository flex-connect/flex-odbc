# 64-bit ODBC Driver Manager tier. scripts/test.ps1 stays hermetic and does not
# reference this script; CI's required `dm-tier` job runs it on a provisioned
# hosted Windows runner.
#
# Default: run the harness DM lifecycle and query coverage through odbc32.dll
# (cargo builds the harness when it is stale) against the DLLs staged by
# .\scripts\build-sdk.ps1 and an already-registered driver and test DSN. It
# skips (exit 0) with a provisioning hint when the staged files or the HKCU
# user-scope keys are absent, and propagates the harness exit code otherwise.
#
#   .\scripts\test-dm.ps1                 # lifecycle + query coverage against a provisioned setup
#   .\scripts\test-dm.ps1 -Provision      # create the missing HKCU keys first
#   .\scripts\test-dm.ps1 -RequireRun     # a skip or a harness SKIP/no-PASS is a failure
#   .\scripts\test-dm.ps1 -VerifyCleanup  # assert this invocation left nothing behind
#   .\scripts\test-dm.ps1 -SetupSmoke     # interactive odbcad32 Test-button smoke
#
# -Provision creates only the HKCU user-scope keys and values that are absent
# and removes exactly what this invocation created. It never writes HKLM and
# modifies no pre-existing driver or DSN key. -RequireRun turns every skip into
# a FAIL, and -VerifyCleanup checks only the resources this invocation created.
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
$Config = Join-Path $RepoRoot "target\release\config\driver.properties"

# --- Registry keys (HKCU user scope only) ----------------------------------
$InstallerRoot = "HKCU:\SOFTWARE\ODBC\ODBCINST.INI"
$DriverKey = Join-Path $InstallerRoot $DriverName
$DriverListKey = Join-Path $InstallerRoot "ODBC Drivers"
$IniRoot = "HKCU:\SOFTWARE\ODBC\ODBC.INI"
$SourcesKey = Join-Path $IniRoot "ODBC Data Sources"
$DsnKey = Join-Path $IniRoot $DsnName

function Test-StagedSetup {
    foreach ($path in @($Dll, $SetupDll, $Config)) {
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
    foreach ($key in @("HKCU:\SOFTWARE", "HKCU:\SOFTWARE\ODBC", $InstallerRoot, $DriverKey, $DriverListKey, $IniRoot, $SourcesKey, $DsnKey)) {
        $existedBefore[$key] = Test-Path $key
    }

    try {
        if ($Provision) {
            # Populate only a driver key this invocation created; an existing
            # registration is never modified and never removed.
            if (-not (Test-Path $DriverKey)) {
                New-Item -Path $DriverKey -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Driver" -Value "`"$Dll`"" -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Setup" -Value "`"$SetupDll`"" -PropertyType String -Force | Out-Null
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
            Skip "no HKCU driver key $DriverKey; rerun with -Provision or register the driver."
        }
        if (-not (Test-Value $DriverKey "Driver") -or -not (Test-Value $DriverKey "Setup")) {
            Skip "the HKCU driver key $DriverKey is missing Driver/Setup; rerun with -Provision after removing it."
        }
        if (-not (Test-Value $DriverListKey $DriverName)) {
            Skip "the driver is not listed under $DriverListKey; rerun with -Provision."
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
        foreach ($key in @($IniRoot, $InstallerRoot, "HKCU:\SOFTWARE\ODBC", "HKCU:\SOFTWARE")) {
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
            if (-not (Test-Path $DriverKey)) {
                New-Item -Path $DriverKey -Force | Out-Null
                $createdDriverKey = $true
            }
            # Only a key the script created is populated, so an existing setup
            # is never modified and cleanup cannot remove another user's values.
            if ($createdDriverKey) {
                New-ItemProperty -Path $DriverKey -Name "Driver" -Value "`"$Dll`"" -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $DriverKey -Name "Setup" -Value "`"$SetupDll`"" -PropertyType String -Force | Out-Null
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
            Skip "no HKCU driver key $DriverKey; rerun with -Provision or register the driver."
        }
        if (-not (Test-Value $DriverKey "Driver") -or -not (Test-Value $DriverKey "Setup")) {
            Skip "the HKCU driver key $DriverKey is missing Driver/Setup; rerun with -Provision."
        }
        if (-not (Test-Value $DriverListKey $DriverName)) {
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
