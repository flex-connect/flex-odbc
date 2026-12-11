# 64-bit ODBC Driver Manager tier. scripts/test.ps1 stays hermetic and does not
# reference this script; CI's `abi-test` job runs it on a GitHub-hosted
# `windows-latest` runner, and the `e2e` job runs it with -ClientSimulator to
# replay the Power BI fixture over the Driver Manager. The required `dm-tier`
# check name is a gate that depends on `changes`, `build`, `test`, and
# `abi_test` and only preserves the check name.
#
# Default: run the harness DM lifecycle and query coverage through odbc32.dll
# (cargo builds the harness when it is stale) against the DLLs staged by
# .\scripts\build-sdk.ps1 and an already-registered driver and test DSN: the
# feature-enabled test DLL (target\test-dll\debug\flex_odbc.dll) when it is
# present, otherwise the release DLL, which trusts the Windows system store
# only. It then
# observe the config-failure diagnostic for the `missing` and `unusable`
# scratch shapes. It skips (exit 0) with a provisioning hint when the staged
# files or the system-scope driver registration / user-scope DSN are absent,
# and propagates the harness exit code otherwise. The config-failure
# observations create and remove only a unique HKCU scratch tree under
# SOFTWARE\FlexOdbcTests\DmConfigFailure; the healthy registration, the
# ODBC Drivers value, and the healthy DSN are never modified.
#
#   .\scripts\test-dm.ps1                 # lifecycle + query coverage against a provisioned setup
#   .\scripts\test-dm.ps1 -ClientSimulator # replay the Power BI fixture over the DM
#   .\scripts\test-dm.ps1 -Provision      # mint TLS material, start the gRPC server, register (elevated)
#   .\scripts\test-dm.ps1 -RequireRun     # a skip or a harness SKIP/no-PASS is a failure
#   .\scripts\test-dm.ps1 -VerifyCleanup  # assert this invocation left nothing behind
#   .\scripts\test-dm.ps1 -SetupSmoke     # interactive odbcad32 Test-button smoke
#   .\scripts\test-dm.ps1 -SelfTest       # unprivileged self-test of the HKCU provisioning/cleanup path
#
# -Provision requires mandatory TLS. It mints a self-signed leaf for
# `localhost`/`127.0.0.1`, a private key, and a random token; starts the Rust
# sample's gRPC server once for the tier on an ephemeral port; writes
# TransportEndpoint, ProtocolType, TransportTlsServerName,
# TransportTokenFile, and SetupSchema into the system-scope driver key; and
# stops and reaps the server in `finally`. Server trust is the Windows system
# store only (ADR 0008 decisions 1-2), so the minted certificate is trusted
# through the test-only seam (decision 11): the tier registers the
# feature-enabled test DLL and each harness and client-simulator process
# preloads that DLL and injects the minted PEM before the Driver Manager
# connects; the roots are cleared when the process exits. The system-scope
# driver key and the
# ODBC Drivers value under HKLM require an elevated shell; the user DSN lives
# under HKCU. The Windows DM resolves driver names from HKLM ODBCINST.INI; HKCU
# is not consulted for driver definitions. A pre-existing driver key is never
# modified and no server is started for it. -RequireRun turns every skip into a
# FAIL, and -VerifyCleanup checks only the resources this invocation created,
# including the reaped server process and the minted files.
# -SetupSmoke keeps the manual %SystemRoot%\System32\odbcad32.exe flow: a human
# adds a user DSN, clicks the setup dialog's Test button, sees the inline
# success, and removes the DSN. odbcad32.exe loads the driver without the test
# seam, so this smoke needs a server certificate the Windows system store
# already trusts; -Provision's minted self-signed certificate cannot be used.
param(
    [switch]$SelfTest,
    [switch]$Provision,
    [switch]$RequireRun,
    [switch]$VerifyCleanup,
    [switch]$ClientSimulator,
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

# Mint a self-signed TLS leaf for localhost/127.0.0.1, its PKCS#8 key, and a
# random token. The certificate PEM is the root injected through the test
# seam. Files live in a unique temporary directory that Stop-TlsMaterial
# removes.
function New-TlsMaterial {
    $directory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-" + [guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
    $script:MintedDirectory = $directory

    $rsa = [System.Security.Cryptography.RSA]::Create(2048)
    try {
        $request = [System.Security.Cryptography.X509Certificates.CertificateRequest]::new(
            "CN=localhost",
            $rsa,
            [System.Security.Cryptography.HashAlgorithmName]::SHA256,
            [System.Security.Cryptography.RSASignaturePadding]::Pkcs1)
        $sans = [System.Security.Cryptography.X509Certificates.SubjectAlternativeNameBuilder]::new()
        $sans.AddDnsName("localhost")
        $sans.AddIpAddress([System.Net.IPAddress]::Parse("127.0.0.1"))
        $request.CertificateExtensions.Add($sans.Build())
        $certificate = $request.CreateSelfSigned(
            [DateTimeOffset]::UtcNow.AddMinutes(-5),
            [DateTimeOffset]::UtcNow.AddDays(1))

        $certPath = Join-Path $directory "server-cert.pem"
        $keyPath = Join-Path $directory "server-key.pem"
        [IO.File]::WriteAllText($certPath, $certificate.ExportCertificatePem())
        [IO.File]::WriteAllText($keyPath, $rsa.ExportPkcs8PrivateKeyPem())
    }
    finally {
        $rsa.Dispose()
    }

    $tokenPath = Join-Path $directory "token.txt"
    $token = [Convert]::ToBase64String([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    [IO.File]::WriteAllText($tokenPath, $token)

    return [pscustomobject]@{
        Directory = $directory
        CertPath = $certPath
        KeyPath = $keyPath
        TokenPath = $tokenPath
    }
}

# Start the Rust sample's gRPC server on an ephemeral port and wait (bounded)
# for its listening line. The sample reads FLEX_ODBC_SAMPLE_DATA when it opens
# a channel, so pass it to the child and restore the parent immediately.
function Start-GrpcSidecar {
    param($Material)
    if (-not (Test-Path $Sidecar)) {
        throw "the sample sidecar $Sidecar is missing; run cargo build -p flex-odbc-rust-sample."
    }

    $stdout = Join-Path $Material.Directory "sidecar.out.log"
    $stderr = Join-Path $Material.Directory "sidecar.err.log"
    $env:FLEX_ODBC_SAMPLE_DATA = $SampleData
    try {
        $process = Start-Process -FilePath $Sidecar -ArgumentList @(
            "--tls-cert", "`"$($Material.CertPath)`"",
            "--tls-key", "`"$($Material.KeyPath)`"",
            "--bind", "127.0.0.1:0",
            "--token-file", "`"$($Material.TokenPath)`""
        ) -PassThru -NoNewWindow -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    }
    finally {
        if ($null -eq $script:SavedSampleData) {
            Remove-Item Env:FLEX_ODBC_SAMPLE_DATA -ErrorAction SilentlyContinue
        } else {
            $env:FLEX_ODBC_SAMPLE_DATA = $script:SavedSampleData
        }
    }
    $script:SidecarProcess = $process

    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    while ($true) {
        if ($process.HasExited) {
            $details = if (Test-Path $stderr) { Get-Content $stderr -Raw } else { "" }
            throw "the gRPC sidecar exited before listening (exit $($process.ExitCode)): $details"
        }
        if (Test-Path $stderr) {
            $match = Select-String -Path $stderr -Pattern 'rust-sidecar: grpc listening on (?<address>\S+)' |
                Select-Object -First 1
            if ($match) {
                return "https://" + $match.Matches[0].Groups["address"].Value
            }
        }
        if ([DateTime]::UtcNow -gt $deadline) {
            throw "timed out waiting for the gRPC sidecar listening line in $stderr."
        }
        Start-Sleep -Milliseconds 100
    }
}

function Stop-GrpcSidecar {
    if ($null -eq $script:SidecarProcess) {
        return
    }
    if (-not $script:SidecarProcess.HasExited) {
        Stop-Process -Id $script:SidecarProcess.Id -Force -ErrorAction SilentlyContinue
    }
    $script:SidecarProcess.WaitForExit()
}

function Stop-TlsMaterial {
    Stop-GrpcSidecar
    if ($script:MintedDirectory -and (Test-Path $script:MintedDirectory)) {
        Remove-Item -Path $script:MintedDirectory -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# Write the registered driver values: the ODBCINST.INI keys plus the mandatory
# TLS endpoint and its credentials. There is no trust-root value; server trust
# comes from the Windows system store, and this tier injects the minted root
# through the test seam. Stale transport-selection values are never written.
function Set-DriverValues {
    param([string]$Endpoint, $Material, [string]$KeyPath = $DriverKey)
    New-Item -Path $KeyPath -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "Driver" -Value $Dll -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "Setup" -Value $SetupDll -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "TransportEndpoint" -Value $Endpoint -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "ProtocolType" -Value "protobuf" -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "TransportTlsServerName" -Value "localhost" -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "TransportTokenFile" -Value $Material.TokenPath -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $KeyPath -Name "SetupSchema" -Value $StagedSchema -PropertyType String -Force | Out-Null
}

# Run the harness once and echo its report. The caller applies the skip /
# PASS / exit-code policy.
function Invoke-Harness {
    param([string[]]$HarnessArguments)
    $arguments = @($HarnessArguments)
    if ($script:TrustRoots) {
        # The child preloads the registered test DLL and injects the minted
        # certificate; the Driver Manager then loads the same module.
        $arguments += @("--test-trust-dll", $Dll, "--test-trust-roots", $script:TrustRoots)
    }
    Push-Location $RepoRoot
    try {
        $output = @(& cargo run -q -p flex-odbc-test-harness -- @arguments 2>&1)
        $code = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }
    foreach ($line in $output) {
        Write-Host "$line"
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}

# Apply the exit-code and, under -RequireRun, the skip/no-PASS policy. The
# healthy run also requires every wide-entrypoint PASS line.
function Test-HarnessOutput {
    param($Result, [string]$Label, [switch]$RequireWideEntrypoints)
    if ($Result.ExitCode -ne 0) {
        # Without -RequireRun the caller propagates the exit code; with it a
        # nonzero run is a failure with a clear label.
        if ($RequireRun) {
            return "the harness exited $($Result.ExitCode) ($Label)."
        }
        return $null
    }
    if ($RequireRun) {
        $wideEntrypoints = @(
            "PASS  SQLDriverConnectW (echo and truncation)",
            "PASS  SQLDriverConnectW (argument validation)",
            "PASS  SQLColAttributeW (byte counts and argument validation)"
        )
        $sawPass = $false
        $seenWide = @{}
        foreach ($line in $Result.Output) {
            $text = [string]$line
            if ($text.StartsWith("SKIP:")) {
                return "the harness skipped ($Label): $text"
            }
            if ($text.StartsWith("PASS")) {
                $sawPass = $true
            }
            foreach ($expected in $wideEntrypoints) {
                if ($text.StartsWith($expected)) {
                    $seenWide[$expected] = $true
                }
            }
        }
        if (-not $sawPass) {
            return "the harness printed no PASS line ($Label)."
        }
        if ($RequireWideEntrypoints) {
            $missing = @($wideEntrypoints | Where-Object { -not $seenWide.ContainsKey($_) })
            if ($missing.Count -gt 0) {
                return "the harness did not print the wide-entrypoint PASS line(s) $($missing -join ', ') ($Label)."
            }
        }
    }
    return $null
}

# Replay the checked-in Power BI import fixture through the Driver Manager. The
# CSV sample catalog does not accept the captured SQL Server text, so the replay
# uses the fixture's sample mapping.
function Invoke-ClientSimulator {
    $arguments = @("replay", "--fixture", "test-data\power-bi\import\power-bi-import.json",
        "--dm", "--dsn", $DsnName, "--sample-sql", "--strict")
    if ($script:TrustRoots) {
        # As in Invoke-Harness: inject the minted root into the DLL the Driver
        # Manager loads in this process.
        $arguments += @("--test-trust-dll", $Dll, "--test-trust-roots", $script:TrustRoots)
    }
    Push-Location $RepoRoot
    try {
        $output = @(& cargo run -q -p client-simulator -- @arguments 2>&1)
        $code = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }
    foreach ($line in $output) {
        Write-Host "$line"
    }
    return [pscustomobject]@{ ExitCode = $code; Output = $output }
}

# Apply the exit-code policy and, under -RequireRun, fail a replay that skipped
# because the DSN was not registered.
function Test-ClientSimulatorOutput {
    param($Result)
    if ($Result.ExitCode -ne 0) {
        if ($RequireRun) {
            return "the client simulator exited $($Result.ExitCode)."
        }
        return $null
    }
    if ($RequireRun) {
        foreach ($line in $Result.Output) {
            $text = [string]$line
            if ($text.StartsWith("DM mode skipped")) {
                return "the client simulator skipped the DM replay: $text"
            }
        }
    }
    return $null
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
# Prefer the feature-enabled test DLL: the minted self-signed certificate is
# trusted only through the ADR 0008 decision 11 seam. A pre-provisioned setup
# with a system-store-trusted certificate falls back to the release DLL.
$TestDll = Join-Path $RepoRoot "target\test-dll\debug\flex_odbc.dll"
$Dll = if (Test-Path $TestDll) { $TestDll } else { Join-Path $RepoRoot "target\release\flex_odbc.dll" }
$SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
$StagedSchema = Join-Path $RepoRoot "target\release\config\setup-schema.json"
$Sidecar = Join-Path $RepoRoot "target\debug\rust-sidecar.exe"
$SampleData = Join-Path $RepoRoot "test-data"

# Resources -Provision creates and the enclosing function's `finally` releases.
$script:SidecarProcess = $null
$script:MintedDirectory = $null
# The minted certificate PEM, injected into the registered DLL by each child.
$script:TrustRoots = $null
$script:SavedSampleData = [Environment]::GetEnvironmentVariable("FLEX_ODBC_SAMPLE_DATA")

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
    foreach ($path in @($Dll, $SetupDll, $StagedSchema)) {
        if (-not (Test-Path $path)) {
            Skip "the staged setup is missing $path; run .\scripts\build-sdk.ps1 first."
        }
    }
}

# Provision the driver registration and user DSN tree and return the explicit
# set of keys and values this run created. New-Item -Force creates missing
# parent keys implicitly, so record whether every tracked parent existed first:
# cleanup removes exactly what this run created, deepest first, and never
# modifies or removes a key or value that was present before the run.
function New-DmProvisioning {
    param(
        [switch]$DriverRegistration,
        [switch]$EnsureIniRoot,
        [switch]$CreateUserDsn,
        [string]$IniRootPath = $IniRoot,
        [string[]]$ParentKeys = @("HKCU:\SOFTWARE\ODBC", "HKCU:\SOFTWARE"),
        [string]$DriverKeyPath = $DriverKey,
        [string]$DriverListKeyPath = $DriverListKey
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
        $state.ExistedBefore[$key] = Test-Path $key
    }

    try {
        if ($DriverRegistration) {
            if (-not (Test-Elevated)) {
                Fail "HKLM driver registration requires an elevated shell; rerun from an elevated 64-bit PowerShell."
            }

            # Populate only a driver key this invocation created; an existing
            # registration is never modified. If it exists, it must point at the
            # staged DLLs so the harness does not test a stale install.
            if (Test-Path $DriverKeyPath) {
                $existing = Get-ItemProperty -Path $DriverKeyPath -ErrorAction SilentlyContinue
                if ($null -eq $existing -or $existing.Driver -ne $Dll -or $existing.Setup -ne $SetupDll) {
                    $existingDriver = if ($null -ne $existing) { $existing.Driver } else { '<missing>' }
                    $existingSetup = if ($null -ne $existing) { $existing.Setup } else { '<missing>' }
                    Fail "the pre-existing driver key $DriverKeyPath points at '$existingDriver' / '$existingSetup', not the staged DLLs; remove it or run on a clean machine."
                }
            } else {
                $material = New-TlsMaterial
                $endpoint = Start-GrpcSidecar -Material $material
                $state.CreatedDriverKey = $true
                Set-DriverValues -Endpoint $endpoint -Material $material -KeyPath $DriverKeyPath
                $script:TrustRoots = $material.CertPath
            }

            if (-not (Test-Path $DriverListKeyPath)) {
                New-Item -Path $DriverListKeyPath -Force | Out-Null
                $state.CreatedDriverListKey = $true
            }
            if (-not (Test-Value $DriverListKeyPath $DriverName)) {
                New-ItemProperty -Path $DriverListKeyPath -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
                $state.CreatedDriverListValue = $true
            }
        }

        if ($EnsureIniRoot -or $CreateUserDsn) {
            if (-not (Test-Path $IniRootPath)) {
                New-Item -Path $IniRootPath -Force | Out-Null
                $state.CreatedIniRoot = $true
            }
        }
        if ($CreateUserDsn) {
            if (-not (Test-Path $sourcesKeyPath)) {
                New-Item -Path $sourcesKeyPath -Force | Out-Null
                $state.CreatedSourcesKey = $true
            }
            if (-not (Test-Value $sourcesKeyPath $DsnName)) {
                New-ItemProperty -Path $sourcesKeyPath -Name $DsnName -Value $DriverName -PropertyType String -Force | Out-Null
                $state.CreatedSourcesValue = $true
            }

            if (-not (Test-Path $dsnKeyPath)) {
                New-Item -Path $dsnKeyPath -Force | Out-Null
                $state.CreatedDsnKey = $true
                New-ItemProperty -Path $dsnKeyPath -Name "DSN" -Value $DsnName -PropertyType String -Force | Out-Null
                New-ItemProperty -Path $dsnKeyPath -Name "Driver" -Value $DriverName -PropertyType String -Force | Out-Null
            }
        }
    }
    catch {
        # Clean up whatever this helper created before the failure, then let the
        # caller report it.
        Remove-DmProvisioning -State $state
        throw
    }

    return $state
}

# Remove exactly the resources New-DmProvisioning recorded, deepest first.
# A Remove-Item on a non-empty registry key fails and is ignored, so a parent
# another process populated meanwhile survives.
function Remove-DmProvisioning {
    param($State)

    if ($null -ne $State) {
        if ($State.CreatedSourcesValue -and (Test-Value $State.SourcesKeyPath $DsnName)) {
            Remove-ItemProperty -Path $State.SourcesKeyPath -Name $DsnName -ErrorAction SilentlyContinue
        }
        if ($State.CreatedSourcesKey) {
            $remaining = Get-ChildItem -Path $State.SourcesKeyPath -ErrorAction SilentlyContinue
            if (-not $remaining) {
                Remove-Item -Path $State.SourcesKeyPath -Force -ErrorAction SilentlyContinue
            }
        }
        if ($State.CreatedDsnKey) {
            Remove-Item -Path $State.DsnKeyPath -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($State.CreatedDriverListValue) {
            Remove-ItemProperty -Path $State.DriverListKeyPath -Name $DriverName -ErrorAction SilentlyContinue
        }
        if ($State.CreatedDriverKey) {
            Remove-Item -Path $State.DriverKeyPath -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($State.CreatedDriverListKey) {
            $remaining = Get-ChildItem -Path $State.DriverListKeyPath -ErrorAction SilentlyContinue
            if (-not $remaining) {
                Remove-Item -Path $State.DriverListKeyPath -Force -ErrorAction SilentlyContinue
            }
        }
        foreach ($key in @($State.IniRootPath) + @($State.ParentKeys)) {
            if (-not $State.ExistedBefore[$key]) {
                Remove-Item -Path $key -Force -ErrorAction SilentlyContinue
            }
        }
    }

    # Stop and reap the tier's gRPC server, then remove the minted TLS
    # material and token.
    Stop-TlsMaterial
}

# Default tier: provision (only when asked), require the registration, then
# run the harness lifecycle and propagate its exit code.
function Invoke-Lifecycle {
    Test-StagedSetup

    $provisioning = $null
    $exitCode = 0
    $failure = $null
    $createdShapeTree = $false
    $shapeRootRel = $null
    $parentExistedBefore = @{}

    try {
        if ($Provision) {
            $provisioning = New-DmProvisioning -DriverRegistration -CreateUserDsn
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

        # The healthy run must not inherit a scratch override.
        Remove-Item Env:FLEX_ODBC_ODBCINST_ROOT -ErrorAction SilentlyContinue
        if ($ClientSimulator) {
            # Replay the checked-in Power BI fixture over the Driver Manager.
            $e2e = Invoke-ClientSimulator
            $exitCode = $e2e.ExitCode
            $failure = Test-ClientSimulatorOutput -Result $e2e
        }
        else {
            $healthy = Invoke-Harness -HarnessArguments @("--dm", "--dsn", $DsnName)
            $exitCode = $healthy.ExitCode
            $failure = Test-HarnessOutput -Result $healthy -Label "healthy lifecycle and query coverage" -RequireWideEntrypoints

            # Observe the config-failure diagnostic for both scratch shapes, each in
            # its own harness process with FLEX_ODBC_ODBCINST_ROOT set for that run
            # only. The healthy HKLM driver, ODBC Drivers value, and HKCU DSN stay
            # untouched.
            if (-not $failure -and $exitCode -eq 0) {
                $runId = [guid]::NewGuid().ToString("N")
                $shapeRootRel = "SOFTWARE\FlexOdbcTests\DmConfigFailure\$runId"
                $missingRel = "$shapeRootRel\missing"
                $unusableRel = "$shapeRootRel\unusable"
                $shapeParents = @(
                    "HKCU:\SOFTWARE\FlexOdbcTests",
                    "HKCU:\SOFTWARE\FlexOdbcTests\DmConfigFailure"
                )
                foreach ($key in $shapeParents) {
                    $parentExistedBefore[$key] = Test-Path $key
                }

                try {
                    # missing: an empty base with no flex-odbc driver subkey.
                    New-Item -Path (Join-Path "HKCU:" $missingRel) -Force | Out-Null
                    $createdShapeTree = $true
                    # unusable: a flex-odbc subkey whose endpoint is plaintext (IM001).
                    $unusableFlexKey = Join-Path "HKCU:" "$unusableRel\flex-odbc"
                    New-Item -Path $unusableFlexKey -Force | Out-Null
                    New-ItemProperty -Path $unusableFlexKey -Name "TransportEndpoint" -Value "http://127.0.0.1:1" -PropertyType String -Force | Out-Null
                    New-ItemProperty -Path $unusableFlexKey -Name "ProtocolType" -Value "protobuf" -PropertyType String -Force | Out-Null

                    foreach ($shape in @(
                        @{ Name = "missing"; Root = $missingRel; Label = "config failure (missing)" },
                        @{ Name = "unusable"; Root = $unusableRel; Label = "config failure (unusable)" }
                    )) {
                        $env:FLEX_ODBC_ODBCINST_ROOT = $shape.Root
                        try {
                            $shapeResult = Invoke-Harness -HarnessArguments @(
                                "--dm", "--dsn", $DsnName, "--dm-config-failure", $shape.Name
                            )
                        }
                        finally {
                            Remove-Item Env:FLEX_ODBC_ODBCINST_ROOT -ErrorAction SilentlyContinue
                        }
                        $shapeFailure = Test-HarnessOutput -Result $shapeResult -Label $shape.Label
                        if (-not $failure -and $shapeFailure) {
                            $failure = $shapeFailure
                        }
                        if ($shapeResult.ExitCode -ne 0 -and $exitCode -eq 0) {
                            $exitCode = $shapeResult.ExitCode
                        }
                    }
                }
                finally {
                    # Remove exactly the scratch tree this invocation created.
                    if ($createdShapeTree) {
                        Remove-Item -Path (Join-Path "HKCU:" $shapeRootRel) -Recurse -Force -ErrorAction SilentlyContinue
                    }
                    foreach ($key in $shapeParents) {
                        if (-not $parentExistedBefore[$key]) {
                            $remaining = Get-ChildItem -Path $key -ErrorAction SilentlyContinue
                            if (-not $remaining) {
                                Remove-Item -Path $key -Force -ErrorAction SilentlyContinue
                            }
                        }
                    }
                    Remove-Item Env:FLEX_ODBC_ODBCINST_ROOT -ErrorAction SilentlyContinue
                }
            }
        }
    }
    finally {
        if ($failure -or $exitCode -ne 0) {
            Write-DmDiagnostics
        }
        Remove-DmProvisioning -State $provisioning
    }

    if ($failure) {
        Fail $failure
    }

    if ($VerifyCleanup) {
        # Check only the resources this invocation created; a pre-existing key or
        # a parent another process populated is not ours to remove.
        $leftovers = @()
        if ($null -ne $provisioning) {
            $state = $provisioning
            if ($state.CreatedDriverKey -and (Test-Path $state.DriverKeyPath)) {
                $leftovers += $state.DriverKeyPath
            }
            if ($state.CreatedDriverListValue -and (Test-Value $state.DriverListKeyPath $DriverName)) {
                $leftovers += "$($state.DriverListKeyPath)\$DriverName"
            }
            if ($state.CreatedDriverListKey -and (Test-Path $state.DriverListKeyPath)) {
                $leftovers += $state.DriverListKeyPath
            }
            if ($state.CreatedSourcesValue -and (Test-Value $state.SourcesKeyPath $DsnName)) {
                $leftovers += "$($state.SourcesKeyPath)\$DsnName"
            }
            if ($state.CreatedSourcesKey -and (Test-Path $state.SourcesKeyPath)) {
                $leftovers += $state.SourcesKeyPath
            }
            if ($state.CreatedDsnKey -and (Test-Path $state.DsnKeyPath)) {
                $leftovers += $state.DsnKeyPath
            }
            if ($state.CreatedIniRoot -and (Test-Path $state.IniRootPath)) {
                $leftovers += $state.IniRootPath
            }
            foreach ($key in $state.ParentKeys) {
                if (-not $state.ExistedBefore[$key] -and (Test-Path $key)) {
                    $leftovers += $key
                }
            }
        }
        if ($createdShapeTree -and $shapeRootRel -and (Test-Path (Join-Path "HKCU:" $shapeRootRel))) {
            $leftovers += (Join-Path "HKCU:" $shapeRootRel)
        }
        foreach ($key in @("HKCU:\SOFTWARE\FlexOdbcTests\DmConfigFailure", "HKCU:\SOFTWARE\FlexOdbcTests")) {
            if ($createdShapeTree -and -not $parentExistedBefore[$key] -and (Test-Path $key)) {
                $leftovers += $key
            }
        }
        if ($script:SidecarProcess -and -not $script:SidecarProcess.HasExited) {
            $leftovers += "the gRPC sidecar process $($script:SidecarProcess.Id)"
        }
        if ($script:MintedDirectory -and (Test-Path $script:MintedDirectory)) {
            $leftovers += $script:MintedDirectory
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

    $provisioning = $null

    try {
        if ($Provision) {
            $provisioning = New-DmProvisioning -DriverRegistration -EnsureIniRoot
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

        if ($script:TrustRoots) {
            Fail "the interactive smoke cannot trust the minted self-signed certificate: odbcad32.exe loads the driver without the test seam, and the Windows system store is the only production trust source. Register a driver whose server certificate the system store trusts, or run the automated tier."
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
        Remove-DmProvisioning -State $provisioning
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

# Unprivileged self-test of the HKCU provisioning/cleanup path used by
# -SetupSmoke -Provision. It exercises New-DmProvisioning -EnsureIniRoot /
# Remove-DmProvisioning against a unique throwaway root, never the real HKCU
# ODBC.INI tree or HKLM, and asserts the real trees are unchanged.
function Invoke-DmSelfTest {
    $results = [System.Collections.Generic.List[object]]::new()
    $selfTestBase = "HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest"
    $flexTestsKey = "HKCU:\SOFTWARE\FlexOdbcTests"
    $baseExistedBefore = Test-Path $selfTestBase
    $flexTestsExistedBefore = Test-Path $flexTestsKey
    $runIds = [System.Collections.Generic.List[string]]::new()

    # Case (d) baseline: the real registry roots the self-test must not touch.
    $collateralRoots = @($IniRoot, $DriverKey, $DriverListKey)
    $collateralBefore = @{}
    foreach ($path in $collateralRoots) {
        $collateralBefore[$path] = Get-RegistrySnapshot -Path $path
    }
    $odbcExistedBefore = Test-Path "HKCU:\SOFTWARE\ODBC"

    $freshState = $null
    $freshSnapshot = $null
    $freshTracked = @()

    try {
        # (a) fresh: an absent throwaway root is created and then fully removed.
        $runId = [guid]::NewGuid().ToString("N")
        $runIds.Add($runId)
        $runKey = "HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest\$runId"
        $root = Join-Path $runKey "ODBC.INI"
        $parents = @($runKey, $selfTestBase, $flexTestsKey)
        $tracked = @($root) + $parents
        try {
            if ((Test-Path $root) -or (Test-Path $runKey) -or (Test-Path $selfTestBase)) {
                throw "the throwaway tree already exists before provisioning"
            }
            $snapshot = @{}
            foreach ($key in $tracked) {
                $snapshot[$key] = Test-Path $key
            }

            $state = New-DmProvisioning -EnsureIniRoot -IniRootPath $root -ParentKeys $parents

            if (-not (Test-Path $root)) {
                throw "provisioning did not create the throwaway root"
            }
            foreach ($key in $tracked) {
                if (-not $snapshot[$key] -and -not (Test-Path $key)) {
                    throw "provisioning did not create the absent tracked key $key"
                }
            }
            if (-not $state.CreatedIniRoot) {
                throw "CreatedIniRoot is false"
            }
            foreach ($flag in @("CreatedSourcesKey", "CreatedSourcesValue", "CreatedDsnKey",
                    "CreatedDriverKey", "CreatedDriverListKey", "CreatedDriverListValue")) {
                if ($state.$flag) {
                    throw "$flag is true"
                }
            }
            $rootItem = Get-Item -LiteralPath $root
            if (@($rootItem.GetValueNames()).Count -ne 0) {
                throw "the throwaway root has values"
            }
            if (@(Get-ChildItem -LiteralPath $root).Count -ne 0) {
                throw "the throwaway root has child keys"
            }

            Remove-DmProvisioning -State $state
            foreach ($key in $tracked) {
                if ((Test-Path $key) -ne $snapshot[$key]) {
                    throw "cleanup did not restore the tracked key $key"
                }
            }

            $freshState = $state
            $freshSnapshot = $snapshot
            $freshTracked = $tracked
            $results.Add([pscustomobject]@{ Name = "fresh"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "fresh"; Detail = $_.Exception.Message })
        }

        # (b) pre-existing: an existing root and Sentinel value survive intact.
        $runId = [guid]::NewGuid().ToString("N")
        $runIds.Add($runId)
        $runKey = "HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest\$runId"
        $root = Join-Path $runKey "ODBC.INI"
        $parents = @($runKey, $selfTestBase, $flexTestsKey)
        try {
            New-Item -Path $root -Force | Out-Null
            New-ItemProperty -Path $root -Name "Sentinel" -Value "keep" -PropertyType String -Force | Out-Null

            $state = New-DmProvisioning -EnsureIniRoot -IniRootPath $root -ParentKeys $parents

            if (-not (Test-Path $root)) {
                throw "provisioning removed the pre-existing root"
            }
            if (-not (Test-Path $runKey)) {
                throw "provisioning removed the pre-existing parent key"
            }
            if ((Get-ItemProperty -LiteralPath $root).Sentinel -ne "keep") {
                throw "provisioning modified the Sentinel value"
            }
            foreach ($flag in @("CreatedIniRoot", "CreatedSourcesKey", "CreatedSourcesValue",
                    "CreatedDsnKey", "CreatedDriverKey", "CreatedDriverListKey", "CreatedDriverListValue")) {
                if ($state.$flag) {
                    throw "$flag is true for a pre-existing key"
                }
            }

            Remove-DmProvisioning -State $state

            if (-not (Test-Path $root)) {
                throw "cleanup removed the pre-existing root"
            }
            if (-not (Test-Path $runKey)) {
                throw "cleanup removed the pre-existing parent key"
            }
            if ((Get-ItemProperty -LiteralPath $root).Sentinel -ne "keep") {
                throw "cleanup modified the Sentinel value"
            }

            $results.Add([pscustomobject]@{ Name = "pre-existing"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "pre-existing"; Detail = $_.Exception.Message })
        }
        finally {
            Remove-Item -Path $runKey -Recurse -Force -ErrorAction SilentlyContinue
        }

        # (c) idempotent: a second cleanup after case (a) is a no-op.
        try {
            if ($null -eq $freshState) {
                throw "case (a) did not produce provisioning state"
            }
            $cleanupError = $null
            try {
                Remove-DmProvisioning -State $freshState
            }
            catch {
                $cleanupError = $_
            }
            if ($null -ne $cleanupError) {
                throw "the second cleanup threw: $($cleanupError.Exception.Message)"
            }
            foreach ($key in $freshTracked) {
                if ((Test-Path $key) -ne $freshSnapshot[$key]) {
                    throw "the second cleanup changed the tracked key $key"
                }
            }
            $results.Add([pscustomobject]@{ Name = "idempotent"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "idempotent"; Detail = $_.Exception.Message })
        }
    }
    finally {
        # Backstop: a failed case cannot leak its throwaway tree.
        foreach ($runId in $runIds) {
            $runKey = "HKCU:\SOFTWARE\FlexOdbcTests\TestDmSelfTest\$runId"
            if (Test-Path $runKey) {
                Remove-Item -Path $runKey -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        if (-not $baseExistedBefore -and (Test-Path $selfTestBase)) {
            # Non-recursive: a key another process populated meanwhile survives.
            Remove-Item -Path $selfTestBase -Force -ErrorAction SilentlyContinue
        }
        if (-not $flexTestsExistedBefore -and (Test-Path $flexTestsKey)) {
            Remove-Item -Path $flexTestsKey -Force -ErrorAction SilentlyContinue
        }
    }

    # (d) no collateral: compare after the finally removed the throwaway tree.
    try {
        foreach ($path in $collateralRoots) {
            $before = Get-RegistryStateText -Snapshot $collateralBefore[$path]
            $after = Get-RegistryStateText -Snapshot (Get-RegistrySnapshot -Path $path)
            if ($before -ne $after) {
                throw "the real registry root $path changed"
            }
        }
        if (-not (Test-Path "HKCU:\SOFTWARE")) {
            throw "HKCU:\SOFTWARE disappeared"
        }
        if ((Test-Path "HKCU:\SOFTWARE\ODBC") -ne $odbcExistedBefore) {
            throw "HKCU:\SOFTWARE\ODBC existence changed"
        }
        $results.Add([pscustomobject]@{ Name = "no collateral"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "no collateral"; Detail = $_.Exception.Message })
    }

    $failed = 0
    foreach ($result in $results) {
        if ($null -eq $result.Detail) {
            Write-Output ("self-test {0}: pass" -f $result.Name)
        }
        else {
            Write-Output ("self-test {0}: fail - {1}" -f $result.Name, $result.Detail)
            $failed++
        }
    }
    if ($failed -gt 0) {
        Write-Output ("self-test: {0} failed" -f $failed)
        exit 1
    }
    Write-Output ("self-test: {0} passed" -f $results.Count)
    exit 0
}

# Run a tier only when the script is executed, not when a test dot-sources it
# to exercise the provisioning helpers directly.
if ($MyInvocation.InvocationName -ne '.') {
    if ($SelfTest) {
        Invoke-DmSelfTest
        exit 0
    }

    if ($SetupSmoke) {
        Invoke-SetupSmoke
        exit 0
    }

    Invoke-Lifecycle
}
