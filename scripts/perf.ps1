<#
.SYNOPSIS
    Run the flex-odbc performance benchmark (report-only by default).

.DESCRIPTION
    Runs the `--local` benchmark, the Java/H2 sidecar target with
    `-Target java/h2`, or the mock target with `-Target mock`, from the
    repository root and writes the JSON report to -Out. `-Compare
    <baseline.json>` compares against a prior report, and `-Enforce` makes an
    enforced regression exit 3. A matched regression re-runs only the regressed
    phases (up to 3 retries, 1 s cooldown, 120 s budget; the calibrator is
    never re-run) before exiting 3. `-RequireMatch` makes a baseline whose
    machine tag does not match this machine exit 4, so a stale baseline fails
    the run instead of silently skipping the comparison. The tool creates the
    output directory; stdout stays empty and the summary goes to stderr.

    `-Dm` drives the same target through the in-process Driver Manager
    (`odbc32.dll`) instead of the linked SDK: it requires `-Dsn`, resolves
    `-Dll` to the registered driver DLL (also exported as `FLEX_ODBC_DLL`),
    and passes `--dm --dsn <Dsn>` to the tool. `-Provision` registers the
    driver and DSN in HKLM/HKCU and removes exactly what it created;
    `-VerifyCleanup` asserts the removal. Both require an elevated shell.

    `-Target mock -Dll <path>` (without `-Dm`) selects the direct-DLL
    transport: the path is resolved against the repository root when not
    rooted, must name an existing file, is exported as `FLEX_ODBC_DLL`, and
    is passed as `--dll <path>` instead of `--library`. `-Dll` without `-Dm`
    is valid only with `-Target mock`.

    `-Target java/h2` exports `FLEX_ODBC_SAMPLE_DATA` (default
    `<RepoRoot>/test-data`). `-Target local` exports nothing.

    `-ScanRows N` (mock only) bounds the mock scan instead of the tool's
    1000000-row default; it is passed through as `--scan-rows`.

    `-SkipLob` (mock only) omits the two LOB phases instead of running the
    LOB workload; it is passed through as `--skip-lob`.

    `-Environments N` (mock or java/h2, not local) sets the parallel
    environment count; it is passed through as `--environments <N>`.

    `-Profile debug` (the default) or `-Profile release` selects the cargo
    build profile of the benchmark tool. `release` inserts `--release`
    immediately after `--locked` in the cargo fallback; `debug` leaves the
    fallback argv unchanged. Any other value (matched case-sensitively,
    including `Release` and the empty string) is a usage error. The prebuilt
    `CARGO_BIN_EXE_flex-odbc-perf` binary runs directly for either profile and
    reports its own cfg, and the default `-Out` does not change with `-Profile`.
    When `CARGO_BIN_EXE_flex-odbc-perf` is set to a path that does not exist,
    the script exits 1 naming the path instead of falling back to cargo.

    The privileged HKLM/HKCU registration, its cleanup, and the survivor check
    live in `scripts/dm-provisioning.ps1`, shared with `scripts/test-dm.ps1`.
#>
[CmdletBinding(PositionalBinding = $false)]
param(
    [string]$Compare,
    [switch]$Enforce,
    [switch]$RequireMatch,
    [string]$Out,
    [int]$Iterations = 30,
    [int]$Warmup = 5,
    [string]$Profile = "debug",
    [int]$ScanRows,
    [int]$Environments,
    [switch]$SkipLob,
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

# The HKLM/HKCU registration, cleanup, and survivor check are shared with
# scripts/test-dm.ps1.
. (Join-Path $PSScriptRoot "dm-provisioning.ps1")

function Write-UsageError([string]$Message) {
    [Console]::Error.WriteLine("perf.ps1: $Message")
    exit 2
}

function Test-RegistryName([string]$Name) {
    # A registry subkey path and the `DSN=<name>;` text cannot carry a
    # separator or an attribute delimiter, and a wildcard would let the
    # tracked path expand across other keys during cleanup.
    return ($Name -notmatch '[\\/;*?\[\]]') -and ($Name -notin @(".", ".."))
}

# Register the driver and user DSN, tracking every key and value this run
# creates so cleanup removes exactly those. A pre-existing registration is
# refused rather than modified.
function New-PerfProvisioning {
    param([string]$Dll, [string]$DriverName, [string]$Dsn)

    $installerRoot = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI"
    $iniRoot = "HKCU:\SOFTWARE\ODBC\ODBC.INI"
    $parents = @(
        "HKLM:\SOFTWARE\ODBC\ODBCINST.INI",
        "HKLM:\SOFTWARE\ODBC",
        "HKLM:\SOFTWARE",
        "HKCU:\SOFTWARE\ODBC\ODBC.INI",
        "HKCU:\SOFTWARE\ODBC",
        "HKCU:\SOFTWARE"
    )
    return New-DmRegistryProvisioning -DriverRegistration -CreateUserDsn -RefusePreExisting `
        -Dll $Dll -DriverName $DriverName -DsnName $Dsn `
        -IniRootPath $iniRoot -ParentKeys $parents `
        -DriverKeyPath (Join-Path $installerRoot $DriverName) `
        -DriverListKeyPath (Join-Path $installerRoot "ODBC Drivers")
}

# Remove exactly the tracked resources, deepest first; a parent key and a
# shared key are removed only when this run created them and they are empty.
function Remove-PerfProvisioning {
    param($State)
    Remove-DmRegistryProvisioning -State $State -DriverName $DriverName -DsnName $Dsn
}

function Assert-PerfCleanup {
    param($State)
    Test-DmRegistryProvisioningClean -State $State -DriverName $DriverName -DsnName $Dsn
}

if ($Target -notin @("local", "java/h2", "mock")) {
    Write-UsageError "-Target must be one of local, java/h2, mock; got '$Target'"
}
if ($Enforce -and -not $Compare) {
    Write-UsageError "-Enforce requires -Compare"
}
if ($RequireMatch -and -not $Compare) {
    Write-UsageError "-RequireMatch requires -Compare"
}
if ($Iterations -lt 1) {
    Write-UsageError "-Iterations must be at least 1"
}
if ($Warmup -lt 0) {
    Write-UsageError "-Warmup must be at least 0"
}
if ($Profile -cnotin @("debug", "release")) {
    Write-UsageError "-Profile must be debug or release; got '$Profile'"
}
if ($PSBoundParameters.ContainsKey("ScanRows")) {
    if ($Target -ne "mock") {
        Write-UsageError "-ScanRows is valid only with -Target mock"
    }
    if ($ScanRows -lt 1) {
        Write-UsageError "-ScanRows must be at least 1"
    }
}
if ($PSBoundParameters.ContainsKey("Environments")) {
    if ($Target -eq "local") {
        Write-UsageError "-Environments is valid only with -Target mock or -Target java/h2"
    }
    if ($Environments -lt 1) {
        Write-UsageError "-Environments must be at least 1"
    }
}
if ($SkipLob -and $Target -ne "mock") {
    Write-UsageError "-SkipLob is valid only with -Target mock"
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
if ($PSBoundParameters.ContainsKey("Dll") -and -not $Dm -and $Target -ne "mock") {
    Write-UsageError "-Dll is valid only with -Dm or -Target mock"
}
foreach ($name in @("Dsn", "DriverName", "Provision", "VerifyCleanup")) {
    if ($PSBoundParameters.ContainsKey($name) -and -not $Dm) {
        Write-UsageError "-$name is valid only with -Dm"
    }
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
if (-not $PSBoundParameters.ContainsKey('Out')) {
    if ($Target -eq "local") {
        $Out = Join-Path $RepoRoot ".local\perf\local.json"
    }
    elseif ($Target -eq "mock") {
        $Out = Join-Path $RepoRoot $(if ($Dm) { ".local\perf\mock-dm.json" } else { ".local\perf\mock.json" })
    }
    else {
        $Out = Join-Path $RepoRoot $(if ($Dm) { ".local\perf\java-h2-dm.json" } else { ".local\perf\java-h2.json" })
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
elseif ($PSBoundParameters.ContainsKey('Dll')) {
    if (-not [System.IO.Path]::IsPathRooted($Dll)) {
        $Dll = Join-Path $RepoRoot $Dll
    }
    $Dll = [System.IO.Path]::GetFullPath($Dll)
    if (-not (Test-Path -LiteralPath $Dll -PathType Leaf)) {
        [Console]::Error.WriteLine("perf.ps1: the -Dll file '$Dll' does not exist")
        exit 1
    }
    $env:FLEX_ODBC_DLL = $Dll
}

$toolArguments = @()
if ($Target -eq "local") {
    $toolArguments += '--local'
}
elseif ($Target -eq "mock") {
    $toolArguments += @('--target', 'mock')
    if ($Dm) { $toolArguments += @('--dm', '--dsn', $Dsn) }
    elseif ($PSBoundParameters.ContainsKey('Dll')) { $toolArguments += @('--dll', $Dll) }
    else { $toolArguments += '--library' }
    if ($PSBoundParameters.ContainsKey("ScanRows")) { $toolArguments += @('--scan-rows', "$ScanRows") }
    if ($PSBoundParameters.ContainsKey("Environments")) { $toolArguments += @('--environments', "$Environments") }
    if ($SkipLob) { $toolArguments += '--skip-lob' }
}
else {
    $env:FLEX_ODBC_SAMPLE_DATA = $SampleData
    $toolArguments += @('--target', 'sidecar', '--sidecar', $Sidecar)
    if ($Dm) { $toolArguments += @('--dm', '--dsn', $Dsn) } else { $toolArguments += '--library' }
    if ($PSBoundParameters.ContainsKey("Environments")) { $toolArguments += @('--environments', "$Environments") }
}
$toolArguments += @('--iterations', "$Iterations", '--warmup', "$Warmup", '--out', $Out)
if ($Compare) {
    $toolArguments += @('--compare', $Compare)
}
if ($Enforce) {
    $toolArguments += '--enforce'
}
if ($RequireMatch) {
    $toolArguments += '--require-match'
}

$exitCode = 1
$failure = $null
$provisionState = $null
Push-Location $RepoRoot
try {
    if ($Provision) {
        $provisionState = New-PerfProvisioning -Dll $Dll -DriverName $DriverName -Dsn $Dsn
    }
    # Cargo sets CARGO_BIN_EXE_flex-odbc-perf for an integration test to the
    # binary it already built, and CI points it at the downloaded release
    # artifact. Running that binary directly keeps the test from re-entering
    # cargo, which rebuilds the library for the non-test profile. A set
    # variable naming a missing file fails fast instead of silently falling
    # back to a rebuild.
    $prebuilt = ${env:CARGO_BIN_EXE_flex-odbc-perf}
    if ($prebuilt) {
        if (-not (Test-Path -LiteralPath $prebuilt -PathType Leaf)) {
            throw "CARGO_BIN_EXE_flex-odbc-perf does not name an existing file: $prebuilt"
        }
        & $prebuilt @toolArguments
    }
    elseif ($Profile -ceq "release") {
        cargo run --locked --release -q -p flex-odbc-perf -- @toolArguments
    }
    else {
        cargo run --locked -q -p flex-odbc-perf -- @toolArguments
    }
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
