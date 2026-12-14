<#
.SYNOPSIS
    Shared Driver Manager registry provisioning for scripts/test-dm.ps1 and
    scripts/perf.ps1.

.DESCRIPTION
    Dot-sourced by scripts/test-dm.ps1 and scripts/perf.ps1. It owns the
    elevated HKLM/HKCU registration the two scripts share: the driver key and
    its values, the `ODBC Drivers` list value, the `ODBC Data Sources` value,
    and the user DSN key, plus the removal of exactly the keys and values an
    invocation created and the survivor check that confirms the removal.

    Every function takes the names and paths it needs as parameters, so the
    same helper serves both callers without reading script-scope variables.
    Nothing here starts or stops a sidecar or TLS material; the caller owns
    that lifecycle.
#>

function Test-Elevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-RegistryValue {
    param([string]$Path, [string]$Name)
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    $item = Get-ItemProperty -LiteralPath $Path -Name $Name -ErrorAction SilentlyContinue
    return ($null -ne $item)
}

# True when a registry key exists, has no child keys, and has no values, so a key
# this run created is only removed when a foreign process left nothing in it.
function Test-KeyEmpty {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return $false
    }
    $item = Get-Item -LiteralPath $Path -ErrorAction SilentlyContinue
    if ($null -eq $item) {
        return $false
    }
    if (@($item.GetValueNames()).Count -gt 0) {
        return $false
    }
    return (@(Get-ChildItem -LiteralPath $Path -ErrorAction SilentlyContinue).Count -eq 0)
}

# Record the tracked keys and paths and whether each one existed before the
# invocation, with every Created flag cleared. New-Item -Force creates missing
# parent keys implicitly, so cleanup removes exactly what this run created.
function New-DmProvisioningState {
    param(
        [string]$IniRootPath,
        [string[]]$ParentKeys,
        [string]$DriverKeyPath,
        [string]$DriverListKeyPath,
        [string]$DsnName
    )

    $sourcesKeyPath = Join-Path $IniRootPath "ODBC Data Sources"
    $dsnKeyPath = Join-Path $IniRootPath $DsnName
    $state = [pscustomobject]@{
        ParentKeys             = @($ParentKeys)
        IniRootPath            = $IniRootPath
        SourcesKeyPath         = $sourcesKeyPath
        DsnKeyPath             = $dsnKeyPath
        DriverKeyPath          = $DriverKeyPath
        DriverListKeyPath      = $DriverListKeyPath
        ExistedBefore          = @{}
        CreatedDriverKey       = $false
        CreatedDriverListKey   = $false
        CreatedDriverListValue = $false
        CreatedIniRoot         = $false
        CreatedSourcesKey      = $false
        CreatedSourcesValue    = $false
        CreatedDsnKey          = $false
    }
    foreach ($key in @($ParentKeys) + @($IniRootPath, $DriverKeyPath, $DriverListKeyPath)) {
        $state.ExistedBefore[$key] = Test-Path -LiteralPath $key
    }
    return $state
}

# Create the requested parts of the registration, tracking every key and value
# this invocation creates. -RefusePreExisting throws before any mutation when
# any part of the registration already exists. For an existing driver key the
# caller's -TestExistingDriverKey validates it instead of modifying it; for an
# absent one the caller's -WriteDriverValues owns the write, otherwise this
# writes Driver = -Dll. On failure the created resources are removed first.
function New-DmRegistryProvisioning {
    param(
        [switch]$DriverRegistration,
        [switch]$EnsureIniRoot,
        [switch]$CreateUserDsn,
        [switch]$RefusePreExisting,
        [string]$Dll,
        [string]$DriverName,
        [string]$DsnName,
        [string]$IniRootPath,
        [string[]]$ParentKeys = @(),
        [string]$DriverKeyPath,
        [string]$DriverListKeyPath,
        [scriptblock]$TestExistingDriverKey,
        [scriptblock]$WriteDriverValues
    )

    $state = New-DmProvisioningState -IniRootPath $IniRootPath -ParentKeys $ParentKeys `
        -DriverKeyPath $DriverKeyPath -DriverListKeyPath $DriverListKeyPath -DsnName $DsnName

    if ($RefusePreExisting) {
        $existing = @()
        if (Test-Path -LiteralPath $state.DriverKeyPath) { $existing += $state.DriverKeyPath }
        if (Test-RegistryValue -Path $state.DriverListKeyPath -Name $DriverName) {
            $existing += "$($state.DriverListKeyPath)\$DriverName"
        }
        if (Test-Path -LiteralPath $state.DsnKeyPath) { $existing += $state.DsnKeyPath }
        if (Test-RegistryValue -Path $state.SourcesKeyPath -Name $DsnName) {
            $existing += "$($state.SourcesKeyPath)\$DsnName"
        }
        if ($existing.Count -gt 0) {
            throw "refusing to modify a pre-existing registration: $($existing -join ', ')"
        }
    }

    try {
        if ($DriverRegistration) {
            # Populate only a driver key this invocation created; an existing
            # registration is never modified.
            if (Test-Path -LiteralPath $state.DriverKeyPath) {
                if ($null -ne $TestExistingDriverKey) {
                    $existingItem = Get-ItemProperty -Path $state.DriverKeyPath -ErrorAction SilentlyContinue
                    & $TestExistingDriverKey $existingItem $state.DriverKeyPath
                }
            }
            else {
                # Track the key before writing so a failed write still cleans up.
                $state.CreatedDriverKey = $true
                if ($null -ne $WriteDriverValues) {
                    & $WriteDriverValues $state.DriverKeyPath
                }
                else {
                    New-Item -Path $state.DriverKeyPath -Force | Out-Null
                    New-ItemProperty -Path $state.DriverKeyPath -Name "Driver" -Value $Dll -PropertyType String -Force | Out-Null
                }
            }

            if (-not (Test-Path -LiteralPath $state.DriverListKeyPath)) {
                New-Item -Path $state.DriverListKeyPath -Force | Out-Null
                $state.CreatedDriverListKey = $true
            }
            if (-not (Test-RegistryValue -Path $state.DriverListKeyPath -Name $DriverName)) {
                New-ItemProperty -Path $state.DriverListKeyPath -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
                $state.CreatedDriverListValue = $true
            }
        }

        if ($EnsureIniRoot -or $CreateUserDsn) {
            if (-not (Test-Path -LiteralPath $state.IniRootPath)) {
                New-Item -Path $state.IniRootPath -Force | Out-Null
                $state.CreatedIniRoot = $true
            }
        }
        if ($CreateUserDsn) {
            if (-not (Test-Path -LiteralPath $state.SourcesKeyPath)) {
                New-Item -Path $state.SourcesKeyPath -Force | Out-Null
                $state.CreatedSourcesKey = $true
            }
            if (-not (Test-RegistryValue -Path $state.SourcesKeyPath -Name $DsnName)) {
                New-ItemProperty -Path $state.SourcesKeyPath -Name $DsnName -Value $DriverName -PropertyType String -Force | Out-Null
                $state.CreatedSourcesValue = $true
            }

            if (-not (Test-Path -LiteralPath $state.DsnKeyPath)) {
                New-Item -Path $state.DsnKeyPath -Force | Out-Null
                $state.CreatedDsnKey = $true
                New-ItemProperty -Path $state.DsnKeyPath -Name "DSN" -Value $DsnName -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $state.DsnKeyPath -Name "Driver" -Value $DriverName -PropertyType String -Force | Out-Null
            }
        }
    }
    catch {
        # Remove whatever this helper created before the failure, then let the
        # caller report it.
        Remove-DmRegistryProvisioning -State $state -DriverName $DriverName -DsnName $DsnName
        throw
    }

    return $state
}

# Remove exactly the tracked resources, deepest first. A Remove-Item on a
# non-empty registry key fails and is ignored, so a parent another process
# populated meanwhile survives. A parent key and a shared key are removed only
# when this run created them and they are empty.
function Remove-DmRegistryProvisioning {
    param($State, [string]$DriverName, [string]$DsnName)
    if ($null -eq $State) { return }

    if ($State.CreatedDsnKey) {
        Remove-Item -Path $State.DsnKeyPath -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($State.CreatedSourcesValue -and (Test-RegistryValue -Path $State.SourcesKeyPath -Name $DsnName)) {
        Remove-ItemProperty -Path $State.SourcesKeyPath -Name $DsnName -ErrorAction SilentlyContinue
    }
    if ($State.CreatedSourcesKey -and (Test-KeyEmpty -Path $State.SourcesKeyPath)) {
        Remove-Item -Path $State.SourcesKeyPath -Force -ErrorAction SilentlyContinue
    }
    if ($State.CreatedDriverKey) {
        Remove-Item -Path $State.DriverKeyPath -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($State.CreatedDriverListValue -and (Test-RegistryValue -Path $State.DriverListKeyPath -Name $DriverName)) {
        Remove-ItemProperty -Path $State.DriverListKeyPath -Name $DriverName -ErrorAction SilentlyContinue
    }
    if ($State.CreatedDriverListKey -and (Test-KeyEmpty -Path $State.DriverListKeyPath)) {
        Remove-Item -Path $State.DriverListKeyPath -Force -ErrorAction SilentlyContinue
    }
    foreach ($key in @($State.IniRootPath) + @($State.ParentKeys)) {
        if (-not $State.ExistedBefore[$key] -and (Test-KeyEmpty -Path $key)) {
            Remove-Item -Path $key -Force -ErrorAction SilentlyContinue
        }
    }
}

# Throw when any part of the registration survived cleanup.
function Test-DmRegistryProvisioningClean {
    param($State, [string]$DriverName, [string]$DsnName)
    if ($null -eq $State) { return }

    $survivors = @()
    if (Test-Path -LiteralPath $State.DriverKeyPath) { $survivors += $State.DriverKeyPath }
    if (Test-RegistryValue -Path $State.DriverListKeyPath -Name $DriverName) {
        $survivors += "$($State.DriverListKeyPath)\$DriverName"
    }
    if (Test-Path -LiteralPath $State.DsnKeyPath) { $survivors += $State.DsnKeyPath }
    if (Test-RegistryValue -Path $State.SourcesKeyPath -Name $DsnName) {
        $survivors += "$($State.SourcesKeyPath)\$DsnName"
    }
    if ($survivors.Count -gt 0) {
        throw "the Driver Manager registration survived cleanup: $($survivors -join ', ')"
    }
}
