<#
.SYNOPSIS
    Run the flex-odbc performance benchmark (report-only by default).

.DESCRIPTION
    Runs the `--local` benchmark, the Java/H2 sidecar target with
    `-Target java/h2`, or the mock target with `-Target mock`, from the
    repository root and writes the JSON report to -Out. `-Compare
    <baseline.json>` compares against a prior report, and `-Enforce` makes an
    enforced regression exit 3. The tool creates the output directory; stdout
    stays empty and the summary goes to stderr.

    `-Dm` drives the same target through the in-process Driver Manager
    (`odbc32.dll`) instead of the linked SDK: it requires `-Dsn`, resolves
    `-Dll` to the registered driver DLL (also exported as `FLEX_ODBC_DLL`),
    and passes `--dm --dsn <Dsn>` to the tool. `-Provision` registers the
    driver and DSN in HKLM/HKCU and removes exactly what it created;
    `-VerifyCleanup` asserts the removal. Both require an elevated shell.

    `-Target java/h2` exports `FLEX_ODBC_SAMPLE_DATA` (default
    `<RepoRoot>/test-data`). `-Target local` exports nothing.
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Compare,
    [switch]$Enforce,
    [string]$Out,
    [int]$Iterations = 30,
    [int]$Warmup = 5,
    [string]$Target = "local",
    [string]$Sidecar = "java -jar samples/java-sample/target/java-sidecar.jar",
    [string]$SampleData,
    [switch]$Dm,
    [string]$Dll,
    [string]$Dsn = "flex-odbc-perf Test",
    [string]$DriverName = "flex-odbc-perf",
    [switch]$Provision,
    [switch]$VerifyCleanup
)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Write-UsageError([string]$Message) {
    [Console]::Error.WriteLine("perf.ps1: $Message")
    exit 2
}

function Test-Elevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-RegistryName([string]$Name) {
    # A registry subkey path and the `DSN=<name>;` text cannot carry a
    # separator or an attribute delimiter, and a wildcard would let the
    # tracked path expand across other keys during cleanup.
    return ($Name -notmatch '[\\/;*?\[\]]') -and ($Name -notin @(".", ".."))
}

function Test-RegistryValue {
    param([string]$Path, [string]$Name)
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    $item = Get-ItemProperty -LiteralPath $Path -Name $Name -ErrorAction SilentlyContinue
    return ($null -ne $item)
}

function Test-KeyEmpty {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return $false }
    $children = @(Get-ChildItem -LiteralPath $Path -ErrorAction SilentlyContinue)
    if ($children.Count -gt 0) { return $false }
    $item = Get-Item -LiteralPath $Path -ErrorAction SilentlyContinue
    if ($null -eq $item) { return $true }
    $values = @($item.Property)
    return ($values.Count -eq 0)
}

# Register the driver and user DSN, tracking every key and value this run
# creates so cleanup removes exactly those. A pre-existing registration is
# refused rather than modified.
function New-PerfProvisioning {
    param([string]$Dll, [string]$DriverName, [string]$Dsn)

    $installerRoot = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI"
    $iniRoot = "HKCU:\SOFTWARE\ODBC\ODBC.INI"
    $state = [pscustomobject]@{
        DriverKey             = Join-Path $installerRoot $DriverName
        DriverListKey         = Join-Path $installerRoot "ODBC Drivers"
        IniRoot               = $iniRoot
        SourcesKey            = Join-Path $iniRoot "ODBC Data Sources"
        DsnKey                = Join-Path $iniRoot $Dsn
        Parents               = @(
            "HKLM:\SOFTWARE\ODBC\ODBCINST.INI",
            "HKLM:\SOFTWARE\ODBC",
            "HKLM:\SOFTWARE",
            "HKCU:\SOFTWARE\ODBC\ODBC.INI",
            "HKCU:\SOFTWARE\ODBC",
            "HKCU:\SOFTWARE"
        )
        ExistedBefore         = @{}
        CreatedDriverKey      = $false
        CreatedDriverListKey  = $false
        CreatedDriverListValue = $false
        CreatedIniRoot        = $false
        CreatedSourcesKey     = $false
        CreatedSourcesValue   = $false
        CreatedDsnKey         = $false
    }
    foreach ($key in $state.Parents) {
        $state.ExistedBefore[$key] = Test-Path -LiteralPath $key
    }

    $existing = @()
    if (Test-Path -LiteralPath $state.DriverKey) { $existing += $state.DriverKey }
    if (Test-RegistryValue -Path $state.DriverListKey -Name $DriverName) {
        $existing += "$($state.DriverListKey)\$DriverName"
    }
    if (Test-Path -LiteralPath $state.DsnKey) { $existing += $state.DsnKey }
    if (Test-RegistryValue -Path $state.SourcesKey -Name $Dsn) {
        $existing += "$($state.SourcesKey)\$Dsn"
    }
    if ($existing.Count -gt 0) {
        throw "refusing to modify a pre-existing registration: $($existing -join ', ')"
    }

    try {
        New-Item -Path $state.DriverKey -Force | Out-Null
        $state.CreatedDriverKey = $true
        New-ItemProperty -Path $state.DriverKey -Name "Driver" -Value $Dll -PropertyType String -Force | Out-Null

        if (-not (Test-Path -LiteralPath $state.DriverListKey)) {
            New-Item -Path $state.DriverListKey -Force | Out-Null
            $state.CreatedDriverListKey = $true
        }
        New-ItemProperty -Path $state.DriverListKey -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
        $state.CreatedDriverListValue = $true

        if (-not (Test-Path -LiteralPath $state.IniRoot)) {
            New-Item -Path $state.IniRoot -Force | Out-Null
            $state.CreatedIniRoot = $true
        }
        if (-not (Test-Path -LiteralPath $state.SourcesKey)) {
            New-Item -Path $state.SourcesKey -Force | Out-Null
            $state.CreatedSourcesKey = $true
        }
        New-ItemProperty -Path $state.SourcesKey -Name $Dsn -Value $DriverName -PropertyType String -Force | Out-Null
        $state.CreatedSourcesValue = $true

        New-Item -Path $state.DsnKey -Force | Out-Null
        $state.CreatedDsnKey = $true
        New-ItemProperty -Path $state.DsnKey -Name "DSN" -Value $Dsn -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $state.DsnKey -Name "Driver" -Value $DriverName -PropertyType String -Force | Out-Null
    }
    catch {
        Remove-PerfProvisioning -State $state
        throw
    }

    return $state
}

# Remove exactly the tracked resources, deepest first; a parent key and a
# shared key are removed only when this run created them and they are empty.
function Remove-PerfProvisioning {
    param($State)
    if ($null -eq $State) { return }

    if ($State.CreatedDsnKey) {
        Remove-Item -Path $State.DsnKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($State.CreatedSourcesValue -and (Test-RegistryValue -Path $State.SourcesKey -Name $script:Dsn)) {
        Remove-ItemProperty -Path $State.SourcesKey -Name $script:Dsn -ErrorAction SilentlyContinue
    }
    if ($State.CreatedSourcesKey -and (Test-KeyEmpty -Path $State.SourcesKey)) {
        Remove-Item -Path $State.SourcesKey -Force -ErrorAction SilentlyContinue
    }
    if ($State.CreatedDriverKey) {
        Remove-Item -Path $State.DriverKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($State.CreatedDriverListValue -and (Test-RegistryValue -Path $State.DriverListKey -Name $script:DriverName)) {
        Remove-ItemProperty -Path $State.DriverListKey -Name $script:DriverName -ErrorAction SilentlyContinue
    }
    if ($State.CreatedDriverListKey -and (Test-KeyEmpty -Path $State.DriverListKey)) {
        Remove-Item -Path $State.DriverListKey -Force -ErrorAction SilentlyContinue
    }
    foreach ($key in @($State.IniRoot) + @($State.Parents)) {
        if (-not $State.ExistedBefore[$key] -and (Test-KeyEmpty -Path $key)) {
            Remove-Item -Path $key -Force -ErrorAction SilentlyContinue
        }
    }
}

function Assert-PerfCleanup {
    param($State)
    if ($null -eq $State) { return }

    $survivors = @()
    if (Test-Path -LiteralPath $State.DriverKey) { $survivors += $State.DriverKey }
    if (Test-RegistryValue -Path $State.DriverListKey -Name $script:DriverName) {
        $survivors += "$($State.DriverListKey)\$script:DriverName"
    }
    if (Test-Path -LiteralPath $State.DsnKey) { $survivors += $State.DsnKey }
    if (Test-RegistryValue -Path $State.SourcesKey -Name $script:Dsn) {
        $survivors += "$($State.SourcesKey)\$script:Dsn"
    }
    if ($survivors.Count -gt 0) {
        throw "the Driver Manager registration survived cleanup: $($survivors -join ', ')"
    }
}

if ($Target -notin @("local", "java/h2", "mock")) {
    Write-UsageError "-Target must be one of local, java/h2, mock; got '$Target'"
}
if ($Enforce -and -not $Compare) {
    Write-UsageError "-Enforce requires -Compare"
}
if ($Iterations -lt 1) {
    Write-UsageError "-Iterations must be at least 1"
}
if ($Warmup -lt 0) {
    Write-UsageError "-Warmup must be at least 0"
}
if ($Target -eq "java/h2" -and [string]::IsNullOrWhiteSpace($Sidecar)) {
    Write-UsageError "-Sidecar must not be empty for -Target java/h2"
}
if ($Dm -and [string]::IsNullOrWhiteSpace($Dsn)) {
    Write-UsageError "-Dsn must not be empty with -Dm"
}
if ($Dm -and [string]::IsNullOrWhiteSpace($DriverName)) {
    Write-UsageError "-DriverName must not be empty with -Dm"
}
if ($Dm -and -not (Test-RegistryName $Dsn)) {
    Write-UsageError "-Dsn must be valid as a DSN name"
}
if ($Dm -and -not (Test-RegistryName $DriverName)) {
    Write-UsageError "-DriverName must be valid as a driver name"
}
if ($Dm -and $Target -eq "local") {
    Write-UsageError "-Dm is not valid with -Target local"
}
foreach ($name in @("Dll", "Dsn", "DriverName", "Provision", "VerifyCleanup")) {
    if ($PSBoundParameters.ContainsKey($name) -and -not $Dm) {
        Write-UsageError "-$name is valid only with -Dm"
    }
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $PSBoundParameters.ContainsKey('Out')) {
    if ($Target -eq "local") {
        $Out = "target/perf/local.json"
    }
    elseif ($Target -eq "mock") {
        $Out = if ($Dm) { "target/perf/mock-dm.json" } else { "target/perf/mock.json" }
    }
    else {
        $Out = if ($Dm) { "target/perf/java-h2-dm.json" } else { "target/perf/java-h2.json" }
    }
}
if (-not $PSBoundParameters.ContainsKey('SampleData')) {
    $SampleData = Join-Path $RepoRoot "test-data"
}

if ($Dm) {
    if (-not $PSBoundParameters.ContainsKey('Dll')) {
        $Dll = Join-Path $RepoRoot "target\test-dll\debug\flex_odbc.dll"
    }
    elseif (-not [System.IO.Path]::IsPathRooted($Dll)) {
        $Dll = Join-Path $RepoRoot $Dll
    }
    $Dll = [System.IO.Path]::GetFullPath($Dll)
    if (-not (Test-Path -LiteralPath $Dll -PathType Leaf)) {
        [Console]::Error.WriteLine("perf.ps1: the -Dll file '$Dll' does not exist")
        exit 1
    }
    if ($Provision -and -not (Test-Elevated)) {
        [Console]::Error.WriteLine("perf.ps1: -Provision requires an elevated 64-bit PowerShell")
        exit 1
    }
    if ($Provision -and -not [Environment]::Is64BitProcess) {
        [Console]::Error.WriteLine("perf.ps1: run -Provision from 64-bit PowerShell; the 32-bit WOW6432Node registration is not supported")
        exit 1
    }
    $env:FLEX_ODBC_DLL = $Dll
}

$arguments = @('run', '-q', '-p', 'flex-odbc-perf', '--')
if ($Target -eq "local") {
    $arguments += '--local'
}
elseif ($Target -eq "mock") {
    $arguments += @('--target', 'mock')
    if ($Dm) { $arguments += @('--dm', '--dsn', $Dsn) } else { $arguments += '--library' }
}
else {
    $env:FLEX_ODBC_SAMPLE_DATA = $SampleData
    $arguments += @('--target', 'sidecar', '--sidecar', $Sidecar)
    if ($Dm) { $arguments += @('--dm', '--dsn', $Dsn) } else { $arguments += '--library' }
}
$arguments += @('--iterations', "$Iterations", '--warmup', "$Warmup", '--out', $Out)
if ($Compare) {
    $arguments += @('--compare', $Compare)
}
if ($Enforce) {
    $arguments += '--enforce'
}

$exitCode = 1
$failure = $null
$provisionState = $null
Push-Location $RepoRoot
try {
    if ($Provision) {
        $provisionState = New-PerfProvisioning -Dll $Dll -DriverName $DriverName -Dsn $Dsn
    }
    cargo @arguments
    $exitCode = $LASTEXITCODE
    if ($null -eq $exitCode) { $exitCode = 1 }
}
catch {
    $failure = $_.Exception.Message
    $exitCode = 1
}
finally {
    if ($null -ne $provisionState) {
        try {
            Remove-PerfProvisioning -State $provisionState
        }
        catch {
            if (-not $failure) { $failure = "cleanup failed: $($_.Exception.Message)" }
            if ($exitCode -eq 0) { $exitCode = 1 }
        }
        if ($VerifyCleanup) {
            try {
                Assert-PerfCleanup -State $provisionState
            }
            catch {
                if (-not $failure) { $failure = $_.Exception.Message }
                if ($exitCode -eq 0) { $exitCode = 1 }
            }
        }
    }
    Pop-Location
}
if ($failure) {
    [Console]::Error.WriteLine("perf.ps1: $failure")
}
exit $exitCode
