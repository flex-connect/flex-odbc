# Test the flex-odbc Windows installer (MSI). Requires an elevated 64-bit
# PowerShell for the HKLM registration and uninstall assertions; skips with a
# clear message when not elevated, and -RequireRun turns the skip into a
# failure (CI uses -RequireRun). Covers the build artifact, value-map parity
# with scripts/build-sdk.ps1, remote and launch installs, validation failures,
# uninstall, major upgrade, and a Driver Manager smoke through odbc32.dll.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Path to the MSI under test.
    [Parameter(Mandatory = $true)]
    [string]$Msi,
    # Optional second MSI with a higher version for the major-upgrade test.
    # When omitted, the script builds one with build-installer.ps1 -SkipBuild.
    [string]$UpgradeMsi = '',
    # Turn a skip (non-elevated shell or missing DM smoke prerequisites) into a
    # failure.
    [switch]$RequireRun,
    # Skip the Driver Manager smoke (the rest of the matrix still runs).
    [switch]$SkipDmSmoke
)
$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'dm-provisioning.ps1')
. (Join-Path $PSScriptRoot 'build-sdk.ps1')

$RepoRoot = Split-Path -Parent $PSScriptRoot
$InstallDir = Join-Path $env:ProgramFiles 'flex-odbc'
$OdbcInstRoot = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI'
$OdbcDriversKey = Join-Path $OdbcInstRoot 'ODBC Drivers'
$UninstallRoot = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall'
$ScratchRoot = Join-Path $RepoRoot ("target\installer\test-scratch-" + [guid]::NewGuid().ToString('N'))
$Msi = (Resolve-Path -LiteralPath $Msi).Path
if ($UpgradeMsi) {
    $UpgradeMsi = (Resolve-Path -LiteralPath $UpgradeMsi).Path
}

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) {
        throw $Message
    }
}

# Sort-Object is culture-sensitive, so punctuation order (for example
# flex_odbc.dll vs flex_odbc_setup.dll) varies with the runner's collation.
# Use a deterministic ordinal comparison wherever a sorted list is compared
# against a fixed order.
function Sort-OrdinalIgnoreCase {
    param([string[]]$Values)
    $items = [string[]]@($Values)
    [Array]::Sort($items, [System.StringComparer]::OrdinalIgnoreCase)
    return $items
}

function Assert-Equal {
    param([string]$Actual, [string]$Expected, [string]$Label)
    if ($Actual -ne $Expected) {
        throw "$Label expected '$Expected' but was '$Actual'."
    }
}

function Assert-FileExists {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "expected file is missing: $Path"
    }
}

function Assert-FileAbsent {
    param([string]$Path)
    if (Test-Path -LiteralPath $Path) {
        throw "expected file to be removed: $Path"
    }
}

function Assert-RegistryValue {
    param([string]$Path, [string]$Name, [string]$Expected)
    if (-not (Test-RegistryValue -Path $Path -Name $Name)) {
        throw "expected registry value $Path\$Name to exist."
    }
    $actual = [string](Get-ItemPropertyValue -LiteralPath $Path -Name $Name)
    Assert-Equal -Actual $actual -Expected $Expected -Label "$Path\$Name"
}

function Assert-RegistryValueAbsent {
    param([string]$Path, [string]$Name)
    if (Test-RegistryValue -Path $Path -Name $Name) {
        throw "expected registry value $Path\$Name to be absent."
    }
}

function Assert-DriverKeyAbsent {
    param([string]$DriverName)
    $keyPath = Join-Path $OdbcInstRoot $DriverName
    if (Test-Path -LiteralPath $keyPath) {
        throw "expected driver key to be absent: $keyPath"
    }
    if (Test-RegistryValue -Path $OdbcDriversKey -Name $DriverName) {
        throw "expected ODBC Drivers entry to be absent: $DriverName"
    }
}

function Remove-DriverRegistration {
    param([string]$DriverName)
    $keyPath = Join-Path $OdbcInstRoot $DriverName
    if (Test-Path -LiteralPath $keyPath) {
        Remove-Item -LiteralPath $keyPath -Recurse -Force -ErrorAction SilentlyContinue
    }
    if (Test-RegistryValue -Path $OdbcDriversKey -Name $DriverName) {
        Remove-ItemProperty -LiteralPath $OdbcDriversKey -Name $DriverName -ErrorAction SilentlyContinue
    }
}

function Format-ProcessArgument {
    param([string]$Value)
    if ($Value -match '\s') {
        return '"' + $Value + '"'
    }
    return $Value
}

function Format-MsiProperty {
    param([string]$Name, [string]$Value)
    # msiexec parses the command line with Windows quoting rules: a value with
    # whitespace or quotes is wrapped in quotes, and an embedded quote is
    # doubled. A bare embedded quote splits the property and msiexec waits on
    # an error dialog even under /qn.
    if ($Value -match '[\s"]') {
        return "$Name=`"" + ($Value -replace '"', '""') + "`""
    }
    return "$Name=$Value"
}

function Invoke-MsiExec {
    param([string[]]$Tokens)
    $argumentLine = $Tokens -join ' '
    $process = Start-Process -FilePath 'msiexec.exe' -ArgumentList $argumentLine -Wait -PassThru -NoNewWindow
    return $process.ExitCode
}

function Install-Msi {
    param([string]$MsiPath, [hashtable]$Properties, [string]$LogPath)
    $tokens = @('/i', (Format-ProcessArgument $MsiPath), '/qn', '/norestart', '/l*v', (Format-ProcessArgument $LogPath))
    foreach ($key in $Properties.Keys) {
        $tokens += (Format-MsiProperty -Name $key -Value ([string]$Properties[$key]))
    }
    return Invoke-MsiExec -Tokens $tokens
}

function Uninstall-Msi {
    param([string]$MsiPath, [string]$LogPath)
    $tokens = @('/x', (Format-ProcessArgument $MsiPath), '/qn', '/norestart', '/l*v', (Format-ProcessArgument $LogPath))
    return Invoke-MsiExec -Tokens $tokens
}

function Get-MsiProperty {
    param([string]$Path, [string]$Name)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = $installer.OpenDatabase($Path, 0)
    $view = $database.OpenView("SELECT Value FROM Property WHERE Property='$Name'")
    [void]$view.Execute()
    $record = $view.Fetch()
    $value = if ($record) { [string]$record.StringData(1) } else { $null }
    if ($record) { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($record) }
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($view)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($database)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($installer)
    return $value
}

function Get-MsiUpgradeCode {
    param([string]$Path)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = $installer.OpenDatabase($Path, 0)
    $view = $database.OpenView('SELECT UpgradeCode FROM Upgrade')
    [void]$view.Execute()
    $record = $view.Fetch()
    $value = if ($record) { [string]$record.StringData(1) } else { $null }
    if ($record) { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($record) }
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($view)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($database)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($installer)
    return $value
}

function Get-MsiSummaryProperty {
    param([string]$Path, [int]$PropertyId)
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = $installer.OpenDatabase($Path, 0)
    $summary = $database.SummaryInformation(0)
    $value = [string]$summary.Property($PropertyId)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($summary)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($database)
    [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($installer)
    return $value
}

function Get-PeMachine {
    param([string]$Path)
    $bytes = [IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 0x40) { return 0 }
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset + 6 -gt $bytes.Length) { return 0 }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { return 0 }
    return [BitConverter]::ToUInt16($bytes, $peOffset + 4)
}

function Get-NextVersion {
    param([string]$Version)
    $parts = $Version.Split('.')
    $parts[$parts.Length - 1] = [string]([int]$parts[$parts.Length - 1] + 1)
    return ($parts -join '.')
}

function Get-InstalledFiles {
    param([string]$Directory)
    if (-not (Test-Path -LiteralPath $Directory)) {
        return @()
    }
    $files = @(Get-ChildItem -LiteralPath $Directory -Recurse -File |
        ForEach-Object { $_.FullName.Substring($Directory.Length + 1) })
    return @(Sort-OrdinalIgnoreCase -Values $files)
}

function Assert-InstalledPayload {
    $expected = Sort-OrdinalIgnoreCase -Values @('config\setup-schema.json', 'flex_odbc.dll', 'flex_odbc_setup.dll', 'LICENSE')
    $actual = @(Get-InstalledFiles -Directory $InstallDir)
    Assert-Equal -Actual ($actual -join '|') -Expected ($expected -join '|') -Label 'installed payload'
    Assert-Equal -Actual ([string](Get-PeMachine -Path (Join-Path $InstallDir 'flex_odbc.dll'))) -Expected '34404' -Label 'flex_odbc.dll machine'
    Assert-Equal -Actual ([string](Get-PeMachine -Path (Join-Path $InstallDir 'flex_odbc_setup.dll'))) -Expected '34404' -Label 'flex_odbc_setup.dll machine'
}

function Assert-CommonDriverValues {
    param([string]$DriverName)
    $keyPath = Join-Path $OdbcInstRoot $DriverName
    Assert-RegistryValue -Path $keyPath -Name 'Driver' -Expected (Join-Path $InstallDir 'flex_odbc.dll')
    Assert-RegistryValue -Path $keyPath -Name 'Setup' -Expected (Join-Path $InstallDir 'flex_odbc_setup.dll')
    Assert-RegistryValue -Path $keyPath -Name 'SetupSchema' -Expected (Join-Path $InstallDir 'config\setup-schema.json')
    Assert-RegistryValue -Path $keyPath -Name 'APILevel' -Expected '1'
    Assert-RegistryValue -Path $keyPath -Name 'ConnectFunctions' -Expected 'YYN'
    Assert-RegistryValue -Path $keyPath -Name 'DriverODBCVer' -Expected '03.50'
    Assert-RegistryValue -Path $keyPath -Name 'FileUsage' -Expected '0'
    Assert-RegistryValue -Path $keyPath -Name 'SQLLevel' -Expected '0'
    Assert-RegistryValue -Path $keyPath -Name 'ProtocolType' -Expected 'protobuf'
    Assert-RegistryValue -Path $OdbcDriversKey -Name $DriverName -Expected 'Installed'
}

function Assert-StaleValuesAbsent {
    param([string]$DriverName)
    $keyPath = Join-Path $OdbcInstRoot $DriverName
    foreach ($name in @('SidecarCommand', 'TransportType', 'IpcTimeoutMs', 'TransportTlsCa')) {
        Assert-RegistryValueAbsent -Path $keyPath -Name $name
    }
}

function Test-BuildArtifact {
    param([string]$MsiPath)
    Assert-FileExists -Path $MsiPath
    $shaPath = "$MsiPath.sha256"
    Assert-FileExists -Path $shaPath
    $expectedHash = ((Get-Content -LiteralPath $shaPath -Raw).Trim() -split '\s+')[0]
    $actualHash = (Get-FileHash -LiteralPath $MsiPath -Algorithm SHA256).Hash
    Assert-Equal -Actual $actualHash.ToLowerInvariant() -Expected $expectedHash.ToLowerInvariant() -Label 'MSI SHA256'
    $template = Get-MsiSummaryProperty -Path $MsiPath -PropertyId 7
    Assert-True -Condition ($template -like 'x64;*') -Message "MSI template '$template' is not x64."
    $productCode = Get-MsiProperty -Path $MsiPath -Name 'ProductCode'
    Assert-True -Condition (-not [string]::IsNullOrWhiteSpace($productCode)) -Message 'MSI ProductCode is empty.'
    $upgradeCode = Get-MsiUpgradeCode -Path $MsiPath
    Assert-True -Condition (-not [string]::IsNullOrWhiteSpace($upgradeCode)) -Message 'MSI UpgradeCode is empty.'
    $productVersion = Get-MsiProperty -Path $MsiPath -Name 'ProductVersion'
    Assert-True -Condition (-not [string]::IsNullOrWhiteSpace($productVersion)) -Message 'MSI ProductVersion is empty.'
    Write-Host "PASS: build artifact ($productVersion, $template)"
}

function Test-ValueMapParity {
    $wxsPath = Join-Path $RepoRoot 'installer\flex-odbc.wxs'
    Assert-FileExists -Path $wxsPath
    $xml = [xml](Get-Content -LiteralPath $wxsPath -Raw)
    $ns = [System.Xml.XmlNamespaceManager]::new($xml.NameTable)
    $ns.AddNamespace('w', 'http://wixtoolset.org/schemas/v4/wxs')
    $components = @{}
    foreach ($component in $xml.SelectNodes('//w:Component', $ns)) {
        $id = $component.GetAttribute('Id')
        $values = @{}
        $removals = @()
        foreach ($rv in $component.SelectNodes('.//w:RegistryValue', $ns)) {
            $values[$rv.GetAttribute('Name')] = $rv.GetAttribute('Value')
        }
        foreach ($rr in $component.SelectNodes('.//w:RemoveRegistryValue', $ns)) {
            $removals += $rr.GetAttribute('Name')
        }
        $components[$id] = [pscustomobject]@{ Values = $values; Removals = $removals }
    }

    $common = $components['DriverKey'].Values
    $remote = @{}
    foreach ($id in @('RemoteValues', 'RemoteTokenFile', 'RemoteTlsCert', 'RemoteTlsKey', 'RemoteMaxCall')) {
        foreach ($entry in $components[$id].Values.GetEnumerator()) {
            $remote[$entry.Key] = $entry.Value
        }
    }
    $launch = @{}
    foreach ($id in @('LaunchValues', 'LaunchArgs', 'LaunchTimeout', 'LaunchIdleTimeout')) {
        foreach ($entry in $components[$id].Values.GetEnumerator()) {
            $launch[$entry.Key] = $entry.Value
        }
    }

    $installerRemote = @{}
    foreach ($entry in $common.GetEnumerator()) { $installerRemote[$entry.Key] = $entry.Value }
    foreach ($entry in $remote.GetEnumerator()) { $installerRemote[$entry.Key] = $entry.Value }
    $installerLaunch = @{}
    foreach ($entry in $common.GetEnumerator()) { $installerLaunch[$entry.Key] = $entry.Value }
    foreach ($entry in $launch.GetEnumerator()) { $installerLaunch[$entry.Key] = $entry.Value }

    $remoteSamples = @{
        '[TRANSPORTENDPOINT]'  = 'https://127.0.0.1:8443'
        '[TRANSPORTTOKENFILE]' = 'C:\token.txt'
        '[TRANSPORTTLSCERT]'   = 'C:\cert.pem'
        '[TRANSPORTTLSKEY]'    = 'C:\key.pem'
        '[TRANSPORTMAXCALLMS]' = '23456'
    }
    $launchSamples = @{
        '[SIDECARLAUNCEXECUTABLE]' = 'C:\sidecar.exe'
        '[SIDECARLAUNCHARGS]'      = '-jar "C:\sidecar.jar"'
        '[SIDECARLAUNCHTIMEOUTMS]' = '15000'
        '[SIDECARIDLETIMEOUTMS]'   = '250000'
    }
    $normalize = {
        param([hashtable]$Map, [hashtable]$Samples)
        $result = @{}
        foreach ($entry in $Map.GetEnumerator()) {
            $value = $entry.Value
            if ($Samples.ContainsKey($value)) { $value = $Samples[$value] }
            $result[$entry.Key] = $value
        }
        return $result
    }
    $normalizedRemote = & $normalize $installerRemote $remoteSamples
    $normalizedLaunch = & $normalize $installerLaunch $launchSamples

    $expectedRemote = New-DriverValueMap -DriverDll '[INSTALLDIR]flex_odbc.dll' `
        -SetupDll '[INSTALLDIR]flex_odbc_setup.dll' `
        -SetupSchema '[INSTALLDIR]config\setup-schema.json' `
        -TokenFile 'C:\token.txt' `
        -TransportEndpoint 'https://127.0.0.1:8443' `
        -TransportTlsCert 'C:\cert.pem' -TransportTlsKey 'C:\key.pem' `
        -TransportMaxCallMs '23456'
    $expectedLaunch = New-DriverValueMap -DriverDll '[INSTALLDIR]flex_odbc.dll' `
        -SetupDll '[INSTALLDIR]flex_odbc_setup.dll' `
        -SetupSchema '[INSTALLDIR]config\setup-schema.json' `
        -SidecarLaunchExecutable 'C:\sidecar.exe' -SidecarLaunchArgs '-jar "C:\sidecar.jar"' `
        -SidecarLaunchTimeoutMs 15000 -SidecarIdleTimeoutMs 250000

    $launchKeys = @('SidecarLaunchExecutable', 'SidecarLaunchArgs', 'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs')
    $remoteKeys = @('TransportEndpoint', 'TransportTokenFile',
        'TransportTlsCert', 'TransportTlsKey', 'TransportMaxCallMs')
    foreach ($name in $launchKeys) {
        Assert-True -Condition (-not $normalizedRemote.ContainsKey($name)) -Message "installer remote map contains launch key $name."
    }
    foreach ($name in $remoteKeys) {
        Assert-True -Condition (-not $normalizedLaunch.ContainsKey($name)) -Message "installer launch map contains remote key $name."
    }
    Assert-Equal -Actual ((Sort-OrdinalIgnoreCase -Values @($normalizedRemote.Keys)) -join '|') `
        -Expected ((Sort-OrdinalIgnoreCase -Values @($expectedRemote.Keys)) -join '|') -Label 'remote key set'
    Assert-Equal -Actual ((Sort-OrdinalIgnoreCase -Values @($normalizedLaunch.Keys)) -join '|') `
        -Expected ((Sort-OrdinalIgnoreCase -Values @($expectedLaunch.Keys)) -join '|') -Label 'launch key set'
    foreach ($entry in $expectedRemote.GetEnumerator()) {
        Assert-True -Condition ($normalizedRemote.ContainsKey($entry.Key)) -Message "installer remote map lacks $($entry.Key)."
        Assert-Equal -Actual ([string]$normalizedRemote[$entry.Key]) -Expected ([string]$entry.Value) -Label "remote value $($entry.Key)"
    }
    foreach ($entry in $expectedLaunch.GetEnumerator()) {
        Assert-True -Condition ($normalizedLaunch.ContainsKey($entry.Key)) -Message "installer launch map lacks $($entry.Key)."
        Assert-Equal -Actual ([string]$normalizedLaunch[$entry.Key]) -Expected ([string]$entry.Value) -Label "launch value $($entry.Key)"
    }

    $commonRemovals = @($components['DriverKey'].Removals)
    $remoteRemovals = Sort-OrdinalIgnoreCase -Values @($commonRemovals + @($components['RemoveLaunchValues'].Removals))
    $launchRemovals = Sort-OrdinalIgnoreCase -Values @($commonRemovals + @($components['RemoveRemoteValues'].Removals))
    $expectedRemoteRemovals = Sort-OrdinalIgnoreCase -Values @(Get-DriverValueRemovals)
    $expectedLaunchRemovals = Sort-OrdinalIgnoreCase -Values @(Get-DriverValueRemovals -LaunchMode)
    Assert-Equal -Actual ($remoteRemovals -join '|') -Expected ($expectedRemoteRemovals -join '|') -Label 'remote removals'
    Assert-Equal -Actual ($launchRemovals -join '|') -Expected ($expectedLaunchRemovals -join '|') -Label 'launch removals'

    $driverList = $components['DriverList'].Values
    Assert-True -Condition ($driverList.ContainsKey('[DRIVERNAME]')) -Message 'installer lacks the ODBC Drivers entry.'
    Assert-Equal -Actual ([string]$driverList['[DRIVERNAME]']) -Expected 'Installed' -Label 'ODBC Drivers entry'
    Write-Host 'PASS: value-map parity'
}

function Test-RemoteInstall {
    $driverName = 'flex-odbc-installer-remote-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $tokenPath = Join-Path $ScratchRoot 'remote-token.txt'
    $certPath = Join-Path $ScratchRoot 'remote-cert.pem'
    $keyPath = Join-Path $ScratchRoot 'remote-key.pem'
    $logPath = Join-Path $ScratchRoot 'remote-install.log'
    $uninstallLog = Join-Path $ScratchRoot 'remote-uninstall.log'
    [IO.File]::WriteAllText($tokenPath, [Convert]::ToBase64String([Security.Cryptography.RandomNumberGenerator]::GetBytes(32)))
    [IO.File]::WriteAllText($certPath, 'dummy cert')
    [IO.File]::WriteAllText($keyPath, 'dummy key')
    $keyPathReg = Join-Path $OdbcInstRoot $driverName
    $installed = $false
    try {
        Assert-DriverKeyAbsent -DriverName $driverName
        New-Item -Path $keyPathReg -Force | Out-Null
        foreach ($name in @('SidecarCommand', 'TransportType', 'IpcTimeoutMs', 'TransportTlsCa',
                'SidecarLaunch', 'SidecarLaunchExecutable', 'SidecarLaunchArgs', 'SidecarLaunchTimeoutMs',
                'SidecarIdleTimeoutMs', 'TransportTlsServerName', 'TransportIdleTimeoutMs')) {
            New-ItemProperty -Path $keyPathReg -Name $name -Value 'stale' -PropertyType String -Force | Out-Null
        }
        $properties = @{
            DRIVERNAME              = $driverName
            TRANSPORTENDPOINT       = 'https://127.0.0.1:8443'
            TRANSPORTTOKENFILE      = $tokenPath
            TRANSPORTTLSCERT        = $certPath
            TRANSPORTTLSKEY         = $keyPath
            TRANSPORTMAXCALLMS      = '23456'
        }
        $code = Install-Msi -MsiPath $Msi -Properties $properties -LogPath $logPath
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'remote install exit code'
        $installed = $true
        Assert-InstalledPayload
        Assert-CommonDriverValues -DriverName $driverName
        Assert-StaleValuesAbsent -DriverName $driverName
        Assert-RegistryValue -Path $keyPathReg -Name 'TransportEndpoint' -Expected 'https://127.0.0.1:8443'
        Assert-RegistryValue -Path $keyPathReg -Name 'TransportTokenFile' -Expected $tokenPath
        Assert-RegistryValue -Path $keyPathReg -Name 'TransportTlsCert' -Expected $certPath
        Assert-RegistryValue -Path $keyPathReg -Name 'TransportTlsKey' -Expected $keyPath
        Assert-RegistryValue -Path $keyPathReg -Name 'TransportMaxCallMs' -Expected '23456'
        Assert-RegistryValue -Path 'HKLM:\SOFTWARE\flex-odbc\Installer' -Name 'DriverName' -Expected $driverName
        foreach ($name in @('SidecarLaunch', 'SidecarLaunchExecutable', 'SidecarLaunchArgs',
                'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs', 'TransportTlsServerName', 'TransportIdleTimeoutMs')) {
            Assert-RegistryValueAbsent -Path $keyPathReg -Name $name
        }
        $code = Uninstall-Msi -MsiPath $Msi -LogPath $uninstallLog
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'remote uninstall exit code'
        $installed = $false
        Assert-FileAbsent -Path (Join-Path $InstallDir 'flex_odbc.dll')
        Assert-FileAbsent -Path (Join-Path $InstallDir 'flex_odbc_setup.dll')
        Assert-FileAbsent -Path (Join-Path $InstallDir 'config\setup-schema.json')
        Assert-FileAbsent -Path (Join-Path $InstallDir 'LICENSE')
        Assert-DriverKeyAbsent -DriverName $driverName
        Assert-True -Condition (-not (Test-Path -LiteralPath 'HKLM:\SOFTWARE\flex-odbc\Installer')) -Message 'installer state key survived uninstall.'
        Write-Host 'PASS: remote install and uninstall'
    }
    finally {
        if ($installed) {
            [void](Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'remote-cleanup.log'))
        }
        Remove-DriverRegistration -DriverName $driverName
    }
}

function Test-LaunchInstall {
    $driverName = 'flex-odbc-installer-launch-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $sidecarPath = Join-Path $ScratchRoot 'dummy-sidecar.exe'
    $logPath = Join-Path $ScratchRoot 'launch-install.log'
    $uninstallLog = Join-Path $ScratchRoot 'launch-uninstall.log'
    [IO.File]::WriteAllText($sidecarPath, 'dummy')
    $keyPathReg = Join-Path $OdbcInstRoot $driverName
    $installed = $false
    try {
        Assert-DriverKeyAbsent -DriverName $driverName
        New-Item -Path $keyPathReg -Force | Out-Null
        foreach ($name in @('SidecarCommand', 'TransportType', 'IpcTimeoutMs', 'TransportTlsCa',
                'SidecarLaunch', 'TransportEndpoint', 'TransportTlsServerName', 'TransportTokenFile',
                'TransportTlsCert', 'TransportTlsKey', 'TransportIdleTimeoutMs', 'TransportMaxCallMs')) {
            New-ItemProperty -Path $keyPathReg -Name $name -Value 'stale' -PropertyType String -Force | Out-Null
        }
        $properties = @{
            DRIVERNAME              = $driverName
            SIDECARLAUNCEXECUTABLE  = $sidecarPath
            SIDECARLAUNCHARGS       = '-jar "C:\sidecar.jar"'
            SIDECARLAUNCHTIMEOUTMS  = '15000'
            SIDECARIDLETIMEOUTMS    = '250000'
        }
        $code = Install-Msi -MsiPath $Msi -Properties $properties -LogPath $logPath
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'launch install exit code'
        $installed = $true
        Assert-InstalledPayload
        Assert-CommonDriverValues -DriverName $driverName
        Assert-StaleValuesAbsent -DriverName $driverName
        Assert-RegistryValue -Path $keyPathReg -Name 'SidecarLaunchExecutable' -Expected $sidecarPath
        Assert-RegistryValue -Path $keyPathReg -Name 'SidecarLaunchArgs' -Expected '-jar "C:\sidecar.jar"'
        Assert-RegistryValue -Path $keyPathReg -Name 'SidecarLaunchTimeoutMs' -Expected '15000'
        Assert-RegistryValue -Path $keyPathReg -Name 'SidecarIdleTimeoutMs' -Expected '250000'
        Assert-RegistryValue -Path 'HKLM:\SOFTWARE\flex-odbc\Installer' -Name 'DriverName' -Expected $driverName
        foreach ($name in @('SidecarLaunch', 'TransportEndpoint', 'TransportTlsServerName', 'TransportTokenFile',
                'TransportTlsCert', 'TransportTlsKey', 'TransportIdleTimeoutMs', 'TransportMaxCallMs')) {
            Assert-RegistryValueAbsent -Path $keyPathReg -Name $name
        }
        $code = Uninstall-Msi -MsiPath $Msi -LogPath $uninstallLog
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'launch uninstall exit code'
        $installed = $false
        Assert-FileAbsent -Path (Join-Path $InstallDir 'flex_odbc.dll')
        Assert-DriverKeyAbsent -DriverName $driverName
        Assert-True -Condition (-not (Test-Path -LiteralPath 'HKLM:\SOFTWARE\flex-odbc\Installer')) -Message 'installer state key survived uninstall.'
        Write-Host 'PASS: launch install and uninstall'
    }
    finally {
        if ($installed) {
            [void](Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'launch-cleanup.log'))
        }
        Remove-DriverRegistration -DriverName $driverName
    }
}

function Test-LaunchMinimalInstall {
    $driverName = 'flex-odbc-installer-launch-min-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $sidecarPath = Join-Path $ScratchRoot 'minimal-sidecar.exe'
    $logPath = Join-Path $ScratchRoot 'launch-minimal-install.log'
    $uninstallLog = Join-Path $ScratchRoot 'launch-minimal-uninstall.log'
    [IO.File]::WriteAllText($sidecarPath, 'dummy')
    $keyPathReg = Join-Path $OdbcInstRoot $driverName
    $installed = $false
    try {
        Assert-DriverKeyAbsent -DriverName $driverName
        New-Item -Path $keyPathReg -Force | Out-Null
        foreach ($name in @('SidecarLaunch', 'SidecarLaunchArgs', 'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs')) {
            New-ItemProperty -Path $keyPathReg -Name $name -Value 'stale' -PropertyType String -Force | Out-Null
        }
        $code = Install-Msi -MsiPath $Msi -Properties @{
            DRIVERNAME = $driverName; SIDECARLAUNCEXECUTABLE = $sidecarPath
        } -LogPath $logPath
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'minimal launch install exit code'
        $installed = $true
        Assert-InstalledPayload
        Assert-CommonDriverValues -DriverName $driverName
        Assert-RegistryValue -Path $keyPathReg -Name 'SidecarLaunchExecutable' -Expected $sidecarPath
        foreach ($name in @('SidecarLaunch', 'SidecarLaunchArgs', 'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs')) {
            Assert-RegistryValueAbsent -Path $keyPathReg -Name $name
        }
        $code = Uninstall-Msi -MsiPath $Msi -LogPath $uninstallLog
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'minimal launch uninstall exit code'
        $installed = $false
        Assert-DriverKeyAbsent -DriverName $driverName
        Write-Host 'PASS: minimal launch install (optional values omitted)'
    }
    finally {
        if ($installed) {
            [void](Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'launch-minimal-cleanup.log'))
        }
        Remove-DriverRegistration -DriverName $driverName
    }
}

function Test-InvalidPersistedDriverName {
    $driverName = 'flex-odbc-installer-persisted-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $tokenPath = Join-Path $ScratchRoot 'persisted-token.txt'
    $installLog = Join-Path $ScratchRoot 'persisted-install.log'
    $badUninstallLog = Join-Path $ScratchRoot 'persisted-bad-uninstall.log'
    $uninstallLog = Join-Path $ScratchRoot 'persisted-uninstall.log'
    $stateKey = 'HKLM:\SOFTWARE\flex-odbc\Installer'
    $keyPathReg = Join-Path $OdbcInstRoot $driverName
    [IO.File]::WriteAllText($tokenPath, 'token')
    $installed = $false
    try {
        Assert-DriverKeyAbsent -DriverName $driverName
        $code = Install-Msi -MsiPath $Msi -Properties @{
            DRIVERNAME = $driverName; TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath
        } -LogPath $installLog
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'persisted-name install exit code'
        $installed = $true
        Assert-RegistryValue -Path $stateKey -Name 'DriverName' -Expected $driverName
        Assert-RegistryValue -Path $keyPathReg -Name 'Driver' -Expected (Join-Path $InstallDir 'flex_odbc.dll')
        Set-ItemProperty -LiteralPath $stateKey -Name 'DriverName' -Value 'bad\name'
        $code = Uninstall-Msi -MsiPath $Msi -LogPath $badUninstallLog
        Assert-True -Condition ($code -ne 0) -Message 'uninstall with an invalid persisted driver name unexpectedly succeeded.'
        $logText = if (Test-Path -LiteralPath $badUninstallLog) { Get-Content -LiteralPath $badUninstallLog -Raw } else { '' }
        Assert-True -Condition ($logText -match 'persisted driver name is invalid') -Message 'invalid persisted driver name log does not name the failure.'
        Assert-RegistryValue -Path $keyPathReg -Name 'Driver' -Expected (Join-Path $InstallDir 'flex_odbc.dll')
        Assert-RegistryValue -Path $OdbcDriversKey -Name $driverName -Expected 'Installed'
        Assert-FileExists -Path (Join-Path $InstallDir 'flex_odbc.dll')
        Set-ItemProperty -LiteralPath $stateKey -Name 'DriverName' -Value $driverName
        $code = Uninstall-Msi -MsiPath $Msi -LogPath $uninstallLog
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'persisted-name uninstall exit code'
        $installed = $false
        Assert-FileAbsent -Path (Join-Path $InstallDir 'flex_odbc.dll')
        Assert-DriverKeyAbsent -DriverName $driverName
        Assert-True -Condition (-not (Test-Path -LiteralPath $stateKey)) -Message 'installer state key survived uninstall.'
        Write-Host 'PASS: invalid persisted driver name rejected on uninstall'
    }
    finally {
        if ($installed) {
            if (Test-Path -LiteralPath $stateKey) {
                Set-ItemProperty -LiteralPath $stateKey -Name 'DriverName' -Value $driverName -ErrorAction SilentlyContinue
            }
            [void](Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'persisted-cleanup.log'))
        }
        if (Test-Path -LiteralPath $stateKey) {
            Remove-Item -LiteralPath $stateKey -Recurse -Force -ErrorAction SilentlyContinue
        }
        Remove-DriverRegistration -DriverName $driverName
    }
}

function Test-ValidationFailures {
    $tokenPath = Join-Path $ScratchRoot 'validation-token.txt'
    $certPath = Join-Path $ScratchRoot 'validation-cert.pem'
    $keyPath = Join-Path $ScratchRoot 'validation-key.pem'
    $sidecarPath = Join-Path $ScratchRoot 'validation-sidecar.exe'
    [IO.File]::WriteAllText($tokenPath, 'token')
    [IO.File]::WriteAllText($certPath, 'cert')
    [IO.File]::WriteAllText($keyPath, 'key')
    [IO.File]::WriteAllText($sidecarPath, 'exe')
    $missingPath = Join-Path $ScratchRoot 'does-not-exist.bin'
    $badRootName = 'bad-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $cases = @(
        @{ Name = 'both modes'; Expected = 'SIDECARLAUNCEXECUTABLE'; Properties = @{ SIDECARLAUNCEXECUTABLE = $sidecarPath; TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'neither mode'; Expected = 'SIDECARLAUNCEXECUTABLE'; Properties = @{} },
        @{ Name = 'bad endpoint scheme'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'http://host'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'bad endpoint path'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://host/path'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint userinfo'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://user@127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint query'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443?x=1'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint fragment'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443#frag'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint no scheme'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = '127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint bad port'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:0'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint unbracketed IPv6'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://::1'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint bracketed non-IPv6'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://[127.0.0.1]'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint unspecified IPv4'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://0.0.0.0'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint unspecified IPv6'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://[::]'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint multicast IPv4'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://224.0.0.1'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'endpoint multicast IPv6'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = 'https://[ff02::1]'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'whitespace-padded endpoint'; Expected = 'TRANSPORTENDPOINT'; Properties = @{ TRANSPORTENDPOINT = ' https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'missing credential'; Expected = 'TRANSPORTTOKENFILE'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443' } },
        @{ Name = 'half cert pair'; Expected = 'TRANSPORTTLSKEY'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTLSCERT = $certPath } },
        @{ Name = 'key without cert'; Expected = 'TRANSPORTTLSCERT'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTLSKEY = $keyPath } },
        @{ Name = 'missing cert file'; Expected = 'TRANSPORTTLSCERT'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTLSCERT = $missingPath; TRANSPORTTLSKEY = $keyPath } },
        @{ Name = 'missing key file'; Expected = 'TRANSPORTTLSKEY'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTLSCERT = $certPath; TRANSPORTTLSKEY = $missingPath } },
        @{ Name = 'whitespace-padded cert path'; Expected = 'TRANSPORTTLSCERT'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTLSCERT = " $certPath"; TRANSPORTTLSKEY = $keyPath } },
        @{ Name = 'whitespace-padded key path'; Expected = 'TRANSPORTTLSKEY'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTLSCERT = $certPath; TRANSPORTTLSKEY = " $keyPath" } },
        @{ Name = 'port placeholder in launch args'; Expected = 'SIDECARLAUNCHARGS'; Properties = @{ SIDECARLAUNCEXECUTABLE = $sidecarPath; SIDECARLAUNCHARGS = '--bind 127.0.0.1:{port}' } },
        @{ Name = 'bind option in launch args'; Expected = 'SIDECARLAUNCHARGS'; Properties = @{ SIDECARLAUNCEXECUTABLE = $sidecarPath; SIDECARLAUNCHARGS = '--bind 127.0.0.1:8443' } },
        @{ Name = 'bind equals option in launch args'; Expected = 'SIDECARLAUNCHARGS'; Properties = @{ SIDECARLAUNCEXECUTABLE = $sidecarPath; SIDECARLAUNCHARGS = '--bind=127.0.0.1:8443' } },
        @{ Name = 'missing sidecar file'; Expected = 'SIDECARLAUNCEXECUTABLE'; Properties = @{ SIDECARLAUNCEXECUTABLE = $missingPath } },
        @{ Name = 'sidecar is directory'; Expected = 'SIDECARLAUNCEXECUTABLE'; Properties = @{ SIDECARLAUNCEXECUTABLE = $ScratchRoot } },
        @{ Name = 'whitespace-padded sidecar path'; Expected = 'SIDECARLAUNCEXECUTABLE'; Properties = @{ SIDECARLAUNCEXECUTABLE = " $sidecarPath" } },
        @{ Name = 'missing token file'; Expected = 'TRANSPORTTOKENFILE'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $missingPath } },
        @{ Name = 'whitespace-padded token path'; Expected = 'TRANSPORTTOKENFILE'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = " $tokenPath" } },
        @{ Name = 'whitespace-padded install dir'; Expected = 'INSTALLDIR'; Properties = @{ INSTALLDIR = ' C:\flex-odbc'; TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'bad driver name'; Expected = 'DRIVERNAME'; Properties = @{ DRIVERNAME = "$badRootName\child"; TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'empty driver name'; Expected = 'DRIVERNAME'; Properties = @{ DRIVERNAME = ''; TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath } },
        @{ Name = 'bad max-call timeout'; Expected = 'TRANSPORTMAXCALLMS'; Properties = @{ TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath; TRANSPORTMAXCALLMS = 'abc' } },
        @{ Name = 'bad launch timeout'; Expected = 'SIDECARLAUNCHTIMEOUTMS'; Properties = @{ SIDECARLAUNCEXECUTABLE = $sidecarPath; SIDECARLAUNCHTIMEOUTMS = 'abc' } },
        @{ Name = 'bad launch idle timeout'; Expected = 'SIDECARIDLETIMEOUTMS'; Properties = @{ SIDECARLAUNCEXECUTABLE = $sidecarPath; SIDECARIDLETIMEOUTMS = 'abc' } }
    )
    $index = 0
    foreach ($case in $cases) {
        $index++
        $driverName = 'flex-odbc-installer-invalid-' + $index + '-' + [guid]::NewGuid().ToString('N').Substring(0, 6)
        $properties = @{}
        foreach ($entry in $case.Properties.GetEnumerator()) { $properties[$entry.Key] = $entry.Value }
        if (-not $properties.ContainsKey('DRIVERNAME')) {
            $properties['DRIVERNAME'] = $driverName
        }
        $logPath = Join-Path $ScratchRoot ("validation-$index.log")
        try {
            $code = Install-Msi -MsiPath $Msi -Properties $properties -LogPath $logPath
            Assert-True -Condition ($code -ne 0) -Message "validation case '$($case.Name)' unexpectedly succeeded."
            $logText = if (Test-Path -LiteralPath $logPath) { Get-Content -LiteralPath $logPath -Raw } else { '' }
            Assert-True -Condition ($logText -match [regex]::Escape($case.Expected)) -Message "validation case '$($case.Name)' log does not name $($case.Expected)."
            if ($case.Name -eq 'bad driver name') {
                $badRoot = Join-Path $OdbcInstRoot $badRootName
                Assert-True -Condition (-not (Test-Path -LiteralPath $badRoot)) -Message 'bad driver name wrote a driver key.'
            }
            else {
                Assert-DriverKeyAbsent -DriverName $driverName
            }
            Assert-FileAbsent -Path (Join-Path $InstallDir 'flex_odbc.dll')
        }
        finally {
            Remove-DriverRegistration -DriverName $driverName
            if ($case.Name -eq 'bad driver name') {
                $badRoot = Join-Path $OdbcInstRoot $badRootName
                if (Test-Path -LiteralPath $badRoot) {
                    Remove-Item -LiteralPath $badRoot -Recurse -Force -ErrorAction SilentlyContinue
                }
            }
        }
    }
    Write-Host "PASS: validation failures ($($cases.Count) cases)"
}

function Test-Upgrade {
    $driverName = 'flex-odbc-installer-upgrade-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $tokenPath = Join-Path $ScratchRoot 'upgrade-token.txt'
    [IO.File]::WriteAllText($tokenPath, 'token')
    $v1Version = Get-MsiProperty -Path $Msi -Name 'ProductVersion'
    $v1Code = Get-MsiProperty -Path $Msi -Name 'ProductCode'
    $v1Upgrade = Get-MsiUpgradeCode -Path $Msi
    $v2Path = $UpgradeMsi
    if (-not $v2Path) {
        $nextVersion = Get-NextVersion -Version $v1Version
        & (Join-Path $PSScriptRoot 'build-installer.ps1') -SkipBuild -Version $nextVersion
        if ($LASTEXITCODE -ne 0) {
            throw "building the upgrade MSI failed with exit code $LASTEXITCODE."
        }
        $v2Path = Join-Path $RepoRoot "target\installer\flex-odbc-$nextVersion-x64.msi"
    }
    $v2Path = (Resolve-Path -LiteralPath $v2Path).Path
    $v2Version = Get-MsiProperty -Path $v2Path -Name 'ProductVersion'
    $v2Code = Get-MsiProperty -Path $v2Path -Name 'ProductCode'
    $v2Upgrade = Get-MsiUpgradeCode -Path $v2Path
    Assert-Equal -Actual $v2Upgrade -Expected $v1Upgrade -Label 'UpgradeCode'
    Assert-True -Condition ($v2Code -ne $v1Code) -Message 'v1 and v2 share a ProductCode.'
    Assert-True -Condition ([version]$v2Version -gt [version]$v1Version) -Message "v2 version $v2Version is not greater than v1 version $v1Version."
    $installed = $false
    try {
        Assert-DriverKeyAbsent -DriverName $driverName
        $code = Install-Msi -MsiPath $Msi -Properties @{
            DRIVERNAME = $driverName; TRANSPORTENDPOINT = 'https://127.0.0.1:8443'; TRANSPORTTOKENFILE = $tokenPath
        } -LogPath (Join-Path $ScratchRoot 'upgrade-v1.log')
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'v1 install exit code'
        $installed = $true
        Assert-True -Condition (Test-Path -LiteralPath (Join-Path $UninstallRoot $v1Code)) -Message 'v1 product entry is missing.'
        $code = Install-Msi -MsiPath $v2Path -Properties @{
            DRIVERNAME = $driverName; TRANSPORTENDPOINT = 'http://127.0.0.1:8444'; TRANSPORTTOKENFILE = $tokenPath
        } -LogPath (Join-Path $ScratchRoot 'upgrade-v2-invalid.log')
        Assert-True -Condition ($code -ne 0) -Message 'invalid v2 upgrade unexpectedly succeeded.'
        Assert-True -Condition (Test-Path -LiteralPath (Join-Path $UninstallRoot $v1Code)) -Message 'v1 product entry was removed by a failed upgrade.'
        Assert-True -Condition (Test-Path -LiteralPath (Join-Path $InstallDir 'flex_odbc.dll')) -Message 'v1 files were removed by a failed upgrade.'
        Assert-RegistryValue -Path (Join-Path $OdbcInstRoot $driverName) -Name 'TransportEndpoint' -Expected 'https://127.0.0.1:8443'
        Assert-RegistryValue -Path (Join-Path $OdbcInstRoot $driverName) -Name 'Driver' -Expected (Join-Path $InstallDir 'flex_odbc.dll')
        $code = Install-Msi -MsiPath $v2Path -Properties @{
            DRIVERNAME = $driverName; TRANSPORTENDPOINT = 'https://127.0.0.1:8444'; TRANSPORTTOKENFILE = $tokenPath
        } -LogPath (Join-Path $ScratchRoot 'upgrade-v2.log')
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'v2 install exit code'
        Assert-True -Condition (-not (Test-Path -LiteralPath (Join-Path $UninstallRoot $v1Code))) -Message 'v1 product entry survived the upgrade.'
        Assert-True -Condition (Test-Path -LiteralPath (Join-Path $UninstallRoot $v2Code)) -Message 'v2 product entry is missing.'
        Assert-InstalledPayload
        Assert-CommonDriverValues -DriverName $driverName
        Assert-RegistryValue -Path (Join-Path $OdbcInstRoot $driverName) -Name 'TransportEndpoint' -Expected 'https://127.0.0.1:8444'
        Assert-RegistryValue -Path 'HKLM:\SOFTWARE\flex-odbc\Installer' -Name 'DriverName' -Expected $driverName
        $code = Uninstall-Msi -MsiPath $v2Path -LogPath (Join-Path $ScratchRoot 'upgrade-uninstall.log')
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'v2 uninstall exit code'
        $installed = $false
        Assert-DriverKeyAbsent -DriverName $driverName
        Assert-FileAbsent -Path (Join-Path $InstallDir 'flex_odbc.dll')
        Assert-True -Condition (-not (Test-Path -LiteralPath 'HKLM:\SOFTWARE\flex-odbc\Installer')) -Message 'installer state key survived uninstall.'
        Write-Host "PASS: major upgrade ($v1Version -> $v2Version)"
    }
    finally {
        if ($installed) {
            [void](Uninstall-Msi -MsiPath $v2Path -LogPath (Join-Path $ScratchRoot 'upgrade-cleanup.log'))
            if (Test-Path -LiteralPath (Join-Path $UninstallRoot $v1Code)) {
                [void](Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'upgrade-v1-cleanup.log'))
            }
        }
        Remove-DriverRegistration -DriverName $driverName
    }
}

function Test-DmSmoke {
    if ($SkipDmSmoke) {
        Write-Host 'SKIP: Driver Manager smoke (-SkipDmSmoke)'
        return
    }
    $sidecar = Join-Path $RepoRoot 'target\debug\flex-odbc-mock-sidecar.exe'
    $harness = Join-Path $RepoRoot 'target\debug\flex-odbc-test-harness.exe'
    if (-not (Test-Path -LiteralPath $sidecar -PathType Leaf) -or -not (Test-Path -LiteralPath $harness -PathType Leaf)) {
        if ($RequireRun) {
            throw "the DM smoke needs $sidecar and $harness; build flex-odbc-test-harness first."
        }
        Write-Host 'SKIP: Driver Manager smoke (mock sidecar or harness not built)'
        return
    }
    # The production driver trusts only the Windows system store, and adding a
    # root to Cert:\CurrentUser\Root shows a confirmation dialog that blocks a
    # non-interactive CI run. Use the ADR 0008 decision 11 test DLL instead:
    # the harness injects the minted root into the installed driver module
    # before the Driver Manager loads it.
    $testDll = @(
        (Join-Path $RepoRoot 'target\test-dll\debug\flex_odbc.dll'),
        (Join-Path $RepoRoot 'artifacts\flex_odbc_test.dll'),
        (Join-Path $RepoRoot 'target\debug\flex_odbc_test.dll')
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if (-not $testDll) {
        if ($RequireRun) {
            throw 'the DM smoke needs the test-trust-roots driver DLL (build flex-odbc with --features test-trust-roots --target-dir target\test-dll, or stage artifacts\flex_odbc_test.dll).'
        }
        Write-Host 'SKIP: Driver Manager smoke (test-trust-roots driver DLL not built)'
        return
    }
    # The driver reads its configuration from the built-in `flex-odbc` key, so
    # the smoke installs under the default driver name and refuses to touch a
    # pre-existing registration.
    $driverName = 'flex-odbc'
    $dsnName = 'flex-odbc-installer-dm-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $materialDir = Join-Path $ScratchRoot 'dm-material'
    $material = Initialize-LocalMaterial -StateDirectory $materialDir
    $sidecarProcess = $null
    $dsnState = $null
    $installed = $false
    try {
        Assert-DriverKeyAbsent -DriverName $driverName
        if (Test-Path -LiteralPath 'HKLM:\SOFTWARE\flex-odbc\Installer') {
            throw 'refusing to run the DM smoke while HKLM:\SOFTWARE\flex-odbc\Installer exists.'
        }
        $stdout = Join-Path $ScratchRoot 'dm-sidecar.out.log'
        $stderr = Join-Path $ScratchRoot 'dm-sidecar.err.log'
        $sidecarProcess = Start-Process -FilePath $sidecar -ArgumentList @(
            '--tls-cert', (Format-ProcessArgument $material.CertPath),
            '--tls-key', (Format-ProcessArgument $material.KeyPath),
            '--bind', '127.0.0.1:0',
            '--token-file', (Format-ProcessArgument $material.TokenPath)
        ) -PassThru -NoNewWindow -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        $deadline = [DateTime]::UtcNow.AddSeconds(30)
        $endpoint = $null
        while (-not $endpoint) {
            if ($sidecarProcess.HasExited) {
                $details = if (Test-Path -LiteralPath $stderr) { Get-Content -LiteralPath $stderr -Raw } else { '' }
                throw "the mock sidecar exited before listening: $details"
            }
            if (Test-Path -LiteralPath $stderr) {
                $match = Select-String -LiteralPath $stderr -Pattern 'mock-sidecar: grpc listening on (?<address>\S+)' | Select-Object -First 1
                if ($match) {
                    $endpoint = 'https://' + $match.Matches[0].Groups['address'].Value
                    break
                }
            }
            if ([DateTime]::UtcNow -gt $deadline) {
                throw 'timed out waiting for the mock sidecar listening line.'
            }
            Start-Sleep -Milliseconds 100
        }
        $code = Install-Msi -MsiPath $Msi -Properties @{
            DRIVERNAME = $driverName; TRANSPORTENDPOINT = $endpoint; TRANSPORTTOKENFILE = $material.TokenPath
        } -LogPath (Join-Path $ScratchRoot 'dm-install.log')
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'DM install exit code'
        $installed = $true
        $installedDll = Join-Path $InstallDir 'flex_odbc.dll'
        Assert-FileExists -Path $installedDll
        Copy-Item -LiteralPath $testDll -Destination $installedDll -Force
        $dsnKeyPath = Join-Path 'HKCU:\SOFTWARE\ODBC\ODBC.INI' $dsnName
        $sourcesKeyPath = 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources'
        if (Test-Path -LiteralPath $dsnKeyPath) {
            throw "refusing to modify a pre-existing DSN: $dsnKeyPath"
        }
        if (Test-RegistryValue -Path $sourcesKeyPath -Name $dsnName) {
            throw "refusing to modify a pre-existing ODBC Data Sources entry: $dsnName"
        }
        $dsnState = New-DmRegistryProvisioning -CreateUserDsn `
            -DriverName $driverName -DsnName $dsnName `
            -IniRootPath 'HKCU:\SOFTWARE\ODBC\ODBC.INI' -ParentKeys @('HKCU:\SOFTWARE\ODBC') `
            -DriverKeyPath (Join-Path $OdbcInstRoot $driverName) -DriverListKeyPath $OdbcDriversKey
        $output = @(& $harness --dm --dsn $dsnName --test-trust-dll $installedDll --test-trust-roots $material.CertPath 2>&1)
        $harnessCode = $LASTEXITCODE
        foreach ($line in $output) { Write-Host "$line" }
        Assert-Equal -Actual ([string]$harnessCode) -Expected '0' -Label 'DM harness exit code'
        Assert-True -Condition (($output -join "`n") -match 'PASS') -Message 'DM harness reported no PASS line.'
        $code = Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'dm-uninstall.log')
        Assert-Equal -Actual ([string]$code) -Expected '0' -Label 'DM uninstall exit code'
        $installed = $false
        Assert-DriverKeyAbsent -DriverName $driverName
        Write-Host 'PASS: Driver Manager smoke'
    }
    finally {
        if ($sidecarProcess -and -not $sidecarProcess.HasExited) {
            Stop-Process -Id $sidecarProcess.Id -Force -ErrorAction SilentlyContinue
            $sidecarProcess.WaitForExit()
        }
        if ($dsnState) {
            Remove-DmRegistryProvisioning -State $dsnState -DriverName $driverName -DsnName $dsnName
        }
        if ($installed) {
            [void](Uninstall-Msi -MsiPath $Msi -LogPath (Join-Path $ScratchRoot 'dm-cleanup.log'))
        }
        Remove-DriverRegistration -DriverName $driverName
    }
}

if (-not [Environment]::Is64BitProcess) {
    if ($RequireRun) {
        Write-Host 'FAIL: the installer tests require a 64-bit PowerShell.' -ForegroundColor Red
        exit 1
    }
    Write-Host 'SKIP: the installer tests require a 64-bit PowerShell.' -ForegroundColor Yellow
    exit 0
}
if (-not (Test-Elevated)) {
    if ($RequireRun) {
        Write-Host 'FAIL: the installer tests require an elevated 64-bit PowerShell.' -ForegroundColor Red
        exit 1
    }
    Write-Host 'SKIP: the installer tests require an elevated 64-bit PowerShell for HKLM registration and uninstall assertions.' -ForegroundColor Yellow
    exit 0
}

$exitCode = 0
try {
    $Msi = (Resolve-Path -LiteralPath $Msi).Path
    New-Item -ItemType Directory -Force -Path $ScratchRoot | Out-Null
    Test-BuildArtifact -MsiPath $Msi
    Test-ValueMapParity
    Test-RemoteInstall
    Test-LaunchInstall
    Test-LaunchMinimalInstall
    Test-InvalidPersistedDriverName
    Test-ValidationFailures
    Test-Upgrade
    Test-DmSmoke
    Write-Host 'PASS: all installer tests'
}
catch {
    Write-Host "FAIL: $($_.Exception.Message)" -ForegroundColor Red
    $exitCode = 1
}
finally {
    if (Test-Path -LiteralPath $ScratchRoot) {
        Remove-Item -LiteralPath $ScratchRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
exit $exitCode
