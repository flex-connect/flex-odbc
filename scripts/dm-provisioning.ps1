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

# Read the mock sidecar's listening line from its stderr log. The sidecar writes
# the line in several chunks, so a poll can observe a partial address such as
# "127.0."; only a newline-terminated line whose address parses as an IP
# endpoint with a non-zero port is accepted, and the caller keeps waiting
# otherwise.
function Get-GrpcListeningEndpoint {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return $null
    }
    $stream = $null
    $reader = $null
    try {
        $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        $reader = [IO.StreamReader]::new($stream)
        $text = $reader.ReadToEnd()
    }
    catch {
        return $null
    }
    finally {
        if ($reader) {
            $reader.Dispose()
        }
        elseif ($stream) {
            $stream.Dispose()
        }
    }
    $match = [regex]::Match($text, '(?m)^mock-sidecar: grpc listening on (?<address>\S+)\r?\n')
    if (-not $match.Success) {
        return $null
    }
    $address = $match.Groups["address"].Value
    $endpoint = $null
    if (-not [System.Net.IPEndPoint]::TryParse($address, [ref]$endpoint) -or $endpoint.Port -le 0) {
        return $null
    }
    return "https://" + $address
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

# Capture a registry key and its subtree (values, value kinds, and data) so the
# self-test can assert the real ODBC trees are state-for-state unchanged. Only
# the paths the caller names are enumerated.
function Get-RegistrySnapshot {
    param([string]$Path)
    if (-not (Test-Path $Path)) {
        return [pscustomobject]@{ Exists = $false; Values = @(); Children = @{} }
    }

    $item = Get-Item -LiteralPath $Path
    $values = @()
    foreach ($name in @($item.GetValueNames())) {
        $data = $item.GetValue($name)
        if ($null -eq $data) {
            $text = "<null>"
        }
        elseif ($data -is [byte[]]) {
            $text = ($data | ForEach-Object { $_.ToString("X2") }) -join ""
        }
        elseif ($data -is [array]) {
            $text = $data -join ([char]0x1F)
        }
        else {
            $text = [string]$data
        }
        $values += [pscustomobject]@{
            Name = $name
            Kind = $item.GetValueKind($name).ToString()
            Data = $text
        }
    }

    $children = @{}
    foreach ($child in @(Get-ChildItem -LiteralPath $Path)) {
        $children[$child.PSChildName] = Get-RegistrySnapshot -Path $child.PSPath
    }

    return [pscustomobject]@{ Exists = $true; Values = @($values); Children = $children }
}

# Flatten a snapshot to a canonical, order-insensitive string for equality.
function Get-RegistryStateText {
    param($Snapshot)
    if (-not $Snapshot.Exists) {
        return "<absent>"
    }

    $parts = @()
    foreach ($value in @($Snapshot.Values | Sort-Object -Property Name)) {
        $parts += ("value|{0}|{1}|{2}" -f $value.Name, $value.Kind, $value.Data)
    }
    foreach ($name in @($Snapshot.Children.Keys | Sort-Object)) {
        $parts += ("key|{0}|{1}" -f $name, (Get-RegistryStateText -Snapshot $Snapshot.Children[$name]))
    }
    return $parts -join "`n"
}

# Unprivileged self-test of the shared provisioning helper's mutating branches.
# It drives New/Remove-DmRegistryProvisioning and the survivor check directly
# against a unique HKCU throwaway tree: never Test-Elevated, never HKLM, never
# the real ODBC.INI, and never -DriverRegistration. Each case owns its
# exception; the finally removes the per-run tree and the base keys this helper
# created itself, then reports the residue.
function Invoke-DmRegistryProvisioningSelfTest {
    param(
        [string]$BasePath = "",
        [string]$RootKey = "",
        [string]$DriverName = "flex-odbc",
        [string]$DsnName = "flex-odbc SelfTest"
    )

    if (-not $RootKey) {
        if ($BasePath) {
            $RootKey = Split-Path -Parent $BasePath
        } else {
            $RootKey = "HKCU:\SOFTWARE\FlexOdbcTests-$PID-$([guid]::NewGuid().ToString('N'))"
        }
    }
    if (-not $BasePath) {
        $BasePath = Join-Path $RootKey "TestDmProvisioningSelfTest-$PID-$([guid]::NewGuid().ToString('N'))"
    }
    $results = [System.Collections.Generic.List[object]]::new()
    $flexTestsKey = $RootKey
    $baseExistedBefore = Test-Path -LiteralPath $BasePath
    $flexTestsExistedBefore = Test-Path -LiteralPath $flexTestsKey

    $runId = [guid]::NewGuid().ToString("N")
    $runKey = Join-Path $BasePath $runId
    $root = Join-Path $runKey "ODBC.INI"
    $driverKey = Join-Path $runKey "ODBCINST.INI\$DriverName"
    $driverListKey = Join-Path $runKey "ODBCINST.INI\ODBC Drivers"
    $parents = @($runKey, $BasePath, $flexTestsKey)
    $parentExistedBefore = @{}
    foreach ($parent in $parents) {
        $parentExistedBefore[$parent] = Test-Path -LiteralPath $parent
    }

    $sourcesKey = Join-Path $root "ODBC Data Sources"
    $dsnKey = Join-Path $root $DsnName
    $state = $null
    $createSucceeded = $false

    try {
        # provisioning-create: create the user DSN tree without a driver
        # registration and verify exactly the tracked parts.
        try {
            $state = New-DmRegistryProvisioning -CreateUserDsn -IniRootPath $root `
                -ParentKeys $parents -DriverName $DriverName -DsnName $DsnName `
                -DriverKeyPath $driverKey -DriverListKeyPath $driverListKey

            foreach ($path in @($root, $sourcesKey, $dsnKey)) {
                if (-not (Test-Path -LiteralPath $path)) {
                    throw "provisioning did not create $path"
                }
            }
            foreach ($flag in @("CreatedIniRoot", "CreatedSourcesKey", "CreatedSourcesValue", "CreatedDsnKey")) {
                if (-not $state.$flag) {
                    throw "$flag is false"
                }
            }
            foreach ($flag in @("CreatedDriverKey", "CreatedDriverListKey", "CreatedDriverListValue")) {
                if ($state.$flag) {
                    throw "$flag is true"
                }
            }
            $dsnItem = Get-ItemProperty -LiteralPath $dsnKey
            if ($dsnItem.DSN -ne $DsnName) {
                throw "the DSN key DSN value is '$($dsnItem.DSN)', expected '$DsnName'"
            }
            if ($dsnItem.Driver -ne $DriverName) {
                throw "the DSN key Driver value is '$($dsnItem.Driver)', expected '$DriverName'"
            }
            $sourceValue = (Get-ItemProperty -LiteralPath $sourcesKey).$DsnName
            if ($sourceValue -ne $DriverName) {
                throw "the ODBC Data Sources value is '$sourceValue', expected '$DriverName'"
            }
            foreach ($path in @($driverKey, $driverListKey)) {
                if (Test-Path -LiteralPath $path) {
                    throw "the unprivileged self-test created $path"
                }
            }

            $createSucceeded = $true
            $results.Add([pscustomobject]@{ Name = "provisioning-create"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "provisioning-create"; Status = "fail"; Detail = $_.Exception.Message })
        }

        # provisioning-refuse: a second call with -RefusePreExisting throws and
        # leaves the canonical snapshot byte-identical.
        try {
            if (-not $createSucceeded) {
                throw "requires a successful provisioning-create"
            }
            $beforeText = Get-RegistryStateText -Snapshot (Get-RegistrySnapshot -Path $runKey)
            $refused = $false
            try {
                $null = New-DmRegistryProvisioning -CreateUserDsn -IniRootPath $root `
                    -ParentKeys $parents -DriverName $DriverName -DsnName $DsnName `
                    -DriverKeyPath $driverKey -DriverListKeyPath $driverListKey -RefusePreExisting
            }
            catch {
                $refused = $true
            }
            if (-not $refused) {
                throw "the -RefusePreExisting provisioning did not throw"
            }
            $afterText = Get-RegistryStateText -Snapshot (Get-RegistrySnapshot -Path $runKey)
            if ($beforeText -ne $afterText) {
                throw "the refused call mutated an existing registration"
            }
            $results.Add([pscustomobject]@{ Name = "provisioning-refuse"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "provisioning-refuse"; Status = "fail"; Detail = $_.Exception.Message })
        }

        # provisioning-clean: removal leaves no part of the tree behind and the
        # survivor check stays quiet.
        try {
            if (-not $createSucceeded) {
                throw "requires a successful provisioning-create"
            }
            Remove-DmRegistryProvisioning -State $state -DriverName $DriverName -DsnName $DsnName
            foreach ($path in @($runKey, $root, $sourcesKey, $dsnKey)) {
                if (Test-Path -LiteralPath $path) {
                    throw "$path survived cleanup"
                }
            }
            foreach ($parent in $parents) {
                if (-not $parentExistedBefore[$parent] -and (Test-Path -LiteralPath $parent)) {
                    throw "the tracked parent $parent survived cleanup"
                }
            }
            Test-DmRegistryProvisioningClean -State $state -DriverName $DriverName -DsnName $DsnName
            $results.Add([pscustomobject]@{ Name = "provisioning-clean"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "provisioning-clean"; Status = "fail"; Detail = $_.Exception.Message })
        }

        # provisioning-survivor: a recreated DSN key makes the survivor check
        # throw; remove it so the finally starts from a clean tree.
        try {
            if (-not $createSucceeded) {
                throw "requires a successful provisioning-create"
            }
            New-Item -Path $state.DsnKeyPath -Force | Out-Null
            New-ItemProperty -Path $state.DsnKeyPath -Name "DSN" -Value $DsnName -PropertyType String -Force | Out-Null
            $caught = $false
            try {
                Test-DmRegistryProvisioningClean -State $state -DriverName $DriverName -DsnName $DsnName
            }
            catch {
                $caught = $true
            }
            Remove-Item -Path $state.DsnKeyPath -Recurse -Force -ErrorAction SilentlyContinue
            if (-not $caught) {
                throw "the survivor check did not throw for a recreated DSN key"
            }
            $results.Add([pscustomobject]@{ Name = "provisioning-survivor"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "provisioning-survivor"; Status = "fail"; Detail = $_.Exception.Message })
        }

        # listening-line: the sidecar writes its listening line in several
        # chunks, so a partial line such as "127.0." must not be accepted; only
        # a newline-terminated line with a parseable IP endpoint yields the
        # https endpoint, including while the log is held open for writing.
        $logPath = $null
        try {
            $logPath = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-selftest-" + [guid]::NewGuid().ToString("N") + ".log")
            [IO.File]::WriteAllText($logPath, "mock-sidecar: grpc listening on 127.0.")
            if ($null -ne (Get-GrpcListeningEndpoint -Path $logPath)) {
                throw "a partial listening line was accepted"
            }
            [IO.File]::WriteAllText($logPath, "mock-sidecar: grpc listening on 127.0.0.1:54321")
            if ($null -ne (Get-GrpcListeningEndpoint -Path $logPath)) {
                throw "a listening line without a newline was accepted"
            }
            [IO.File]::WriteAllText($logPath, "mock-sidecar: grpc listening on 127.0.0.1:54321`n")
            if ((Get-GrpcListeningEndpoint -Path $logPath) -ne "https://127.0.0.1:54321") {
                throw "a complete listening line did not yield the endpoint"
            }
            [IO.File]::WriteAllText($logPath, "mock-sidecar: grpc listening on 127.0.`n")
            if ($null -ne (Get-GrpcListeningEndpoint -Path $logPath)) {
                throw "an unparseable address was accepted"
            }
            [IO.File]::WriteAllText($logPath, "mock-sidecar: grpc listening on 127.0.0.1`n")
            if ($null -ne (Get-GrpcListeningEndpoint -Path $logPath)) {
                throw "an address without a port was accepted"
            }
            [IO.File]::WriteAllText($logPath, "mock-sidecar: grpc listening on [::1]:54321`n")
            if ((Get-GrpcListeningEndpoint -Path $logPath) -ne "https://[::1]:54321") {
                throw "an IPv6 listening line did not yield the endpoint"
            }
            $stream = [IO.File]::Open($logPath, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite)
            try {
                $writer = [IO.StreamWriter]::new($stream)
                try {
                    $writer.Write("mock-sidecar: grpc listening on 127.0.")
                    $writer.Flush()
                    if ($null -ne (Get-GrpcListeningEndpoint -Path $logPath)) {
                        throw "a partial line held open for writing was accepted"
                    }
                    $writer.Write("0.1:54321`n")
                    $writer.Flush()
                    if ((Get-GrpcListeningEndpoint -Path $logPath) -ne "https://127.0.0.1:54321") {
                        throw "a completed line held open for writing did not yield the endpoint"
                    }
                }
                finally {
                    $writer.Dispose()
                }
            }
            finally {
                $stream.Dispose()
            }
            $results.Add([pscustomobject]@{ Name = "listening-line"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "listening-line"; Status = "fail"; Detail = $_.Exception.Message })
        }
        finally {
            if ($logPath) {
                Remove-Item -LiteralPath $logPath -Force -ErrorAction SilentlyContinue
            }
        }
    }
    finally {
        if (Test-Path -LiteralPath $runKey) {
            Remove-Item -Path $runKey -Recurse -Force -ErrorAction SilentlyContinue
        }
        if (-not $baseExistedBefore -and (Test-Path -LiteralPath $BasePath)) {
            # Non-recursive: a key another process populated meanwhile survives.
            Remove-Item -Path $BasePath -Force -ErrorAction SilentlyContinue
        }
        if (-not $flexTestsExistedBefore -and (Test-Path -LiteralPath $flexTestsKey)) {
            # Only remove the shared parent when this run created it and no
            # sibling self-test or provisioning left children or values; a
            # sibling may remove the parent between Test-Path and Get-Item.
            $children = @(Get-ChildItem -LiteralPath $flexTestsKey -ErrorAction SilentlyContinue)
            $values = @()
            $parentItem = Get-Item -LiteralPath $flexTestsKey -ErrorAction SilentlyContinue
            if ($null -ne $parentItem) { $values = @($parentItem.GetValueNames()) }
            if ($children.Count -eq 0 -and $values.Count -eq 0) {
                Remove-Item -Path $flexTestsKey -Force -ErrorAction SilentlyContinue
            }
        }

        $basePresent = Test-Path -LiteralPath $BasePath
        if ($baseExistedBefore -eq $basePresent) {
            $results.Add([pscustomobject]@{ Name = "provisioning-residue"; Status = "pass"; Detail = $null })
        }
        elseif ($baseExistedBefore) {
            $results.Add([pscustomobject]@{ Name = "provisioning-residue"; Status = "fail"; Detail = "the pre-existing base path $BasePath was removed" })
        }
        else {
            $results.Add([pscustomobject]@{ Name = "provisioning-residue"; Status = "fail"; Detail = "the base path $BasePath survived cleanup" })
        }
    }

    return @($results)
}

# Standalone unprivileged self-test entry. scripts/test-dm.ps1 and
# scripts/perf.ps1 dot-source this file, so no param() block is added (it would
# rebind the caller's variables); the switch is read from $args, and
# dot-sourcing executes none of this.
if ($MyInvocation.InvocationName -ne '.') {
    if ($args -contains '-SelfTest') {
        $ErrorActionPreference = 'Stop'
        $selfTestResults = @(Invoke-DmRegistryProvisioningSelfTest)
        $selfTestFailed = 0
        foreach ($result in $selfTestResults) {
            if ($result.Status -eq 'pass') {
                Write-Output ("self-test {0}: pass" -f $result.Name)
            }
            else {
                Write-Output ("self-test {0}: fail - {1}" -f $result.Name, $result.Detail)
                $selfTestFailed++
            }
        }
        if ($selfTestFailed -gt 0) {
            Write-Output ("self-test: {0} failed" -f $selfTestFailed)
            exit 1
        }
        Write-Output ("self-test: {0} passed" -f $selfTestResults.Count)
        exit 0
    }
    Write-Output "usage: dm-provisioning.ps1 -SelfTest"
    exit 1
}
