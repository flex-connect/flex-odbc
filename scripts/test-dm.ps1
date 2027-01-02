# 64-bit ODBC Driver Manager tier. scripts/test.ps1 stays hermetic and does not
# reference this script; CI's `abi_test` job runs it on a GitHub-hosted
# `windows-latest` runner, and the `client-simulator` job (E2E tests) runs it
# with -ClientSimulator to replay the Power BI fixture over the Driver Manager.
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
#   .\scripts\test-dm.ps1 -Persist        # one-time elevated persistent provisioning for this worktree
#   .\scripts\test-dm.ps1 -Unpersist      # remove the persistent provisioning (elevated)
#   .\scripts\test-dm.ps1 -Provision      # mint TLS material, start the gRPC server, register (elevated)
#   .\scripts\test-dm.ps1 -RequireRun     # a skip or a harness SKIP/no-PASS is a failure
#   .\scripts\test-dm.ps1 -VerifyCleanup  # assert this invocation left nothing behind
#   .\scripts\test-dm.ps1 -SetupSmoke     # interactive odbcad32 Test-button smoke
#   .\scripts\test-dm.ps1 -SkipBuild      # run the staged harness/client-simulator directly
#   .\scripts\test-dm.ps1 -SelfTest       # unprivileged self-test of the provisioning/state path
#
# -SkipBuild runs target\debug\flex-odbc-test-harness.exe and
# target\debug\client-simulator.exe directly instead of `cargo run -q -p ...`;
# both must already be staged. The default builds them through cargo.
#
# -Persist writes a persistent, per-worktree registration once from an elevated
# shell: it mints a ~365-day self-signed localhost/127.0.0.1 certificate, its
# key, and a token into %LOCALAPPDATA%\flex-odbc-dm\<DriverName>\, picks a free
# loopback port, records the choice in provisioning.json, and writes the same
# HKLM driver values and HKCU DSN tree -Provision writes. The non-elevated lane
# then runs the script without -Provision: it auto-detects the state file,
# treats the registration as read-only input, starts the mock sidecar on the
# recorded port with the persisted material, injects the persisted certificate
# through the test seam, and runs the tier. -Unpersist removes exactly what
# -Persist recorded. The persisted certificate is never added to the Windows
# system trust store, so -SetupSmoke remains unavailable in this mode.
#
# -Provision requires mandatory TLS. It mints a self-signed leaf for
# `localhost`/`127.0.0.1`, a private key, and a random token; starts the mock
# sidecar's gRPC server once for the tier on an ephemeral port; writes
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
#
# The HKLM/HKCU registration and its cleanup live in
# scripts/dm-provisioning.ps1, shared with scripts/perf.ps1.
param(
    [switch]$SelfTest,
    [switch]$Provision,
    [switch]$Persist,
    [switch]$Unpersist,
    [switch]$RequireRun,
    [switch]$VerifyCleanup,
    [switch]$ClientSimulator,
    [switch]$SetupSmoke,
    [switch]$SkipBuild,
    [string]$DriverName = "flex-odbc",
    [string]$DsnName = "flex-odbc Test"
)

$ErrorActionPreference = "Stop"

# The HKLM/HKCU registration and its cleanup are shared with scripts/perf.ps1.
. (Join-Path $PSScriptRoot "dm-provisioning.ps1")

$RepoRoot = Split-Path -Parent $PSScriptRoot
$StateRoot = if ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA "flex-odbc-dm" } else { $null }
$StateRequiredFields = @(
    "version", "driverName", "dsnName", "dll", "setupDll", "setupSchema",
    "endpoint", "port", "certPath", "keyPath", "tokenPath", "certNotAfter",
    "createdAt", "createdDriverKey", "createdDriverListValue", "createdDriverListKey",
    "createdIniRoot", "createdSourcesValue", "createdSourcesKey", "createdDsnKey",
    "createdParentKeys"
)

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
    return Test-RegistryValue -Path $Key -Name $Name
}

# Reject a driver name that cannot be a directory name before any path is
# built. Path separators, path-invalid characters, `.`/`..`, and the reserved
# device names are refused.
function Assert-DriverName {
    param([string]$Name)
    if ([string]::IsNullOrWhiteSpace($Name)) {
        Fail "a -DriverName is required."
    }
    if ($Name -eq "." -or $Name -eq "..") {
        Fail "the driver name '$Name' is not a valid state directory name."
    }
    $invalid = @([IO.Path]::GetInvalidFileNameChars()) + @('\', '/')
    foreach ($character in $invalid) {
        if ($Name.IndexOf($character) -ge 0) {
            Fail "the driver name '$Name' contains a path-invalid character."
        }
    }
    $reserved = @(
        "CON", "PRN", "AUX", "NUL",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
    )
    $base = ($Name -split '\.')[0].ToUpperInvariant()
    if ($reserved -contains $base) {
        Fail "the driver name '$Name' is a reserved device name."
    }
}

# The persistent state file for this driver name. Returns $null when the
# process has no LOCALAPPDATA.
function Get-StateFilePath {
    if (-not $StateRoot) {
        return $null
    }
    return Join-Path (Join-Path $StateRoot $DriverName) "provisioning.json"
}

# A persisted material path is user-writable, so a deletion or read path must be
# a direct child of the state directory. Refuse a null/empty value or one that
# escapes it.
function Assert-MaterialPath {
    param([string]$Path, [string]$StateDirectory)
    if ([string]::IsNullOrWhiteSpace($Path)) {
        throw "the persisted material path is empty; refusing to modify it"
    }
    $full = [IO.Path]::GetFullPath([string]$Path)
    $leaf = [IO.Path]::GetFileName($full)
    $recordedLeaf = [IO.Path]::GetFileName([string]$Path)
    $parent = [IO.Path]::GetDirectoryName($full)
    $expected = [IO.Path]::GetFullPath([string]$StateDirectory)
    if ([string]::IsNullOrEmpty($leaf) -or
        -not [string]::Equals($leaf, $recordedLeaf, [StringComparison]::OrdinalIgnoreCase) -or
        -not [string]::Equals($parent, $expected, [StringComparison]::OrdinalIgnoreCase)) {
        throw "the persisted material path $Path points outside the state directory; refusing to modify it"
    }
}

function Save-ProvisioningState {
    param($State, [string]$Path)
    $json = $State | ConvertTo-Json -Depth 6
    [IO.File]::WriteAllText($Path, $json, [Text.UTF8Encoding]::new($false))
}

# Read and validate the state file. A missing field, a version other than 1, or
# an unparseable file is rejected with the path and reason; nothing is repaired
# or guessed.
function Read-ProvisioningState {
    param([string]$Path)
    if (-not (Test-Path $Path)) {
        throw "the provisioning state $Path is missing"
    }
    $text = $null
    try {
        $text = [IO.File]::ReadAllText($Path)
    }
    catch {
        throw "cannot read ${Path}: $($_.Exception.Message)"
    }
    try {
        $state = $text | ConvertFrom-Json
    }
    catch {
        throw "$Path is not valid JSON: $($_.Exception.Message)"
    }
    if ($null -eq $state -or $state -isnot [pscustomobject]) {
        throw "$Path does not contain a provisioning object"
    }
    foreach ($field in $StateRequiredFields) {
        if ($null -eq $state.PSObject.Properties[$field]) {
            throw "$Path is missing the required field '$field'"
        }
    }
    # ConvertFrom-Json (PowerShell 7.5+) turns ISO-8601 timestamp strings into
    # DateTime values; restore the recorded round-trip strings so the state
    # contract is the same on every PowerShell 7 version.
    foreach ($field in @("certNotAfter", "createdAt")) {
        if ($state.$field -is [DateTime]) {
            $state.$field = $state.$field.ToUniversalTime().ToString("o")
        }
    }
    $version = 0
    if (-not [int]::TryParse([string]$state.version, [ref]$version) -or $version -ne 1) {
        throw "$Path has unsupported version '$($state.version)' (expected 1)"
    }
    $port = 0
    if (-not [int]::TryParse([string]$state.port, [ref]$port) -or $port -lt 1 -or $port -gt 65535) {
        throw "$Path has an invalid port '$($state.port)' (expected 1-65535)"
    }
    foreach ($field in @("certPath", "keyPath", "tokenPath")) {
        $value = $state.$field
        if ($value -isnot [string] -or [string]::IsNullOrWhiteSpace($value)) {
            throw "$Path has an empty or non-string '$field'"
        }
    }
    return $state
}

# Parse a `https://host:port` transport endpoint to its port. Returns $null for
# plaintext, a missing port, a non-numeric port, or a port outside 1-65535, so
# a corrupt record is rejected rather than throwing.
function ConvertFrom-Endpoint {
    param([string]$Endpoint)
    if ([string]::IsNullOrWhiteSpace($Endpoint)) {
        return $null
    }
    if (-not $Endpoint.StartsWith("https://", [StringComparison]::OrdinalIgnoreCase)) {
        return $null
    }
    $rest = $Endpoint.Substring(8)
    if ($rest.Contains("/")) {
        return $null
    }
    $colon = $rest.LastIndexOf(":")
    if ($colon -lt 0) {
        return $null
    }
    $portText = $rest.Substring($colon + 1)
    $port = 0
    if (-not [int]::TryParse($portText, [ref]$port)) {
        return $null
    }
    if ($port -lt 1 -or $port -gt 65535) {
        return $null
    }
    return $port
}

# Ask the OS for an unused loopback port, then release it for the sidecar.
function Get-FreeTcpPort {
    $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try {
        return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    }
    finally {
        $listener.Stop()
    }
}

# Mint a self-signed TLS leaf for localhost/127.0.0.1, its PKCS#8 key, and a
# random token. The certificate PEM is the root injected through the test
# seam. With no -Directory the files live in a unique temporary directory that
# Stop-TlsMaterial removes; a persistent caller passes the state directory and
# a longer lifetime.
function New-TlsMaterial {
    param([string]$Directory = $null, [int]$Days = 1)
    $ephemeral = [string]::IsNullOrEmpty($Directory)
    if ($ephemeral) {
        $Directory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-" + [guid]::NewGuid().ToString("N"))
        $script:MintedDirectory = $Directory
    }
    New-Item -ItemType Directory -Force -Path $Directory | Out-Null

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
            [DateTimeOffset]::UtcNow.AddDays($Days))
        $notAfter = $certificate.NotAfter.ToUniversalTime().ToString("o")

        $certPath = Join-Path $Directory "server-cert.pem"
        $keyPath = Join-Path $Directory "server-key.pem"
        [IO.File]::WriteAllText($certPath, $certificate.ExportCertificatePem())
        [IO.File]::WriteAllText($keyPath, $rsa.ExportPkcs8PrivateKeyPem())
    }
    finally {
        $rsa.Dispose()
    }

    $tokenPath = Join-Path $Directory "token.txt"
    $token = [Convert]::ToBase64String([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    [IO.File]::WriteAllText($tokenPath, $token)

    return [pscustomobject]@{
        Directory = $Directory
        CertPath = $certPath
        KeyPath = $keyPath
        TokenPath = $tokenPath
        NotAfter = $notAfter
    }
}

# Start the mock sidecar's gRPC server and wait (bounded) for its listening
# line. An ephemeral bind (`--bind 127.0.0.1:0`) is the -Provision path. A
# fixed -Port tolerates a listener still closing from the prior run with a
# bounded retry, then fails naming the port.
function Start-GrpcSidecar {
    param($Material, [int]$Port = 0)
    if (-not (Test-Path $Sidecar)) {
        throw "the mock sidecar $Sidecar is missing; run cargo build -p flex-odbc-test-harness to build it, or stage target\debug\flex-odbc-mock-sidecar.exe for -SkipBuild."
    }

    if ($Port -le 0) {
        return Start-GrpcSidecarProcess -Material $Material -Bind "127.0.0.1:0" -TimeoutSeconds 30
    }

    # Probe for the port up to a bounded number of attempts; a listener still
    # closing from the prior run is tolerated. Once the port is free, start the
    # server exactly once so a real startup failure (bad cert/token) surfaces as
    # its own error rather than the port message.
    $attempts = 10
    $free = $false
    for ($attempt = 1; $attempt -le $attempts; $attempt++) {
        $listener = $null
        try {
            $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $Port)
            $listener.Start()
            $free = $true
        }
        catch {
            $free = $false
        }
        finally {
            if ($listener) {
                $listener.Stop()
            }
        }
        if ($free) {
            break
        }
        Start-Sleep -Milliseconds 500
    }
    if (-not $free) {
        throw "the recorded port $Port is still in use after $attempts attempts; stop the holder or rotate"
    }

    try {
        return Start-GrpcSidecarProcess -Material $Material -Bind "127.0.0.1:$Port" -TimeoutSeconds 30
    }
    catch {
        Stop-GrpcSidecar
        throw
    }
}

# Start one mock sidecar process and wait for its listening line.
function Start-GrpcSidecarProcess {
    param($Material, [string]$Bind, [int]$TimeoutSeconds = 30)

    $stdout = Join-Path $Material.Directory "sidecar.out.log"
    $stderr = Join-Path $Material.Directory "sidecar.err.log"
    $process = Start-Process -FilePath $Sidecar -ArgumentList @(
        "--tls-cert", "`"$($Material.CertPath)`"",
        "--tls-key", "`"$($Material.KeyPath)`"",
        "--bind", $Bind,
        "--token-file", "`"$($Material.TokenPath)`""
    ) -PassThru -NoNewWindow -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $script:SidecarProcess = $process

    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    while ($true) {
        if ($process.HasExited) {
            $details = if (Test-Path $stderr) { Get-Content $stderr -Raw } else { "" }
            throw "the gRPC sidecar exited before listening (exit $($process.ExitCode)): $details"
        }
        if (Test-Path $stderr) {
            $endpoint = Get-GrpcListeningEndpoint -Path $stderr
            if ($endpoint) {
                return $endpoint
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

# Resolve how to run a workspace binary: `cargo run -q -p <package> -- <args>`
# by default, or the staged target\debug executable under -SkipBuild. Throws a
# clear message when -SkipBuild names a missing staged binary.
function Resolve-ToolInvocation {
    param(
        [string]$Package,
        [string]$ExecutableName,
        [string[]]$Arguments,
        [switch]$SkipBuild,
        [string]$Root = $RepoRoot
    )
    if ($SkipBuild) {
        $path = Join-Path $Root "target\debug\$ExecutableName"
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            throw "-SkipBuild requires the staged $ExecutableName at $path; build it or run without -SkipBuild."
        }
        return [pscustomobject]@{ FilePath = $path; Arguments = @($Arguments) }
    }
    return [pscustomobject]@{
        FilePath  = 'cargo'
        Arguments = @('run', '-q', '-p', $Package, '--') + @($Arguments)
    }
}

# Run the harness once and echo its report. The caller applies the skip /
# PASS / exit-code policy.
function Invoke-Harness {
    param([string[]]$HarnessArguments)
    $arguments = @($HarnessArguments)
    if ($script:TrustRoots) {
        # The child preloads the registered test DLL and injects the minted
        # certificate; the Driver Manager then loads the same module.
        $trustDll = if ($script:TrustDll) { $script:TrustDll } else { $Dll }
        $arguments += @("--test-trust-dll", $trustDll, "--test-trust-roots", $script:TrustRoots)
    }
    $invocation = Resolve-ToolInvocation -Package 'flex-odbc-test-harness' `
        -ExecutableName 'flex-odbc-test-harness.exe' -Arguments $arguments -SkipBuild:$SkipBuild
    $commandArguments = @($invocation.Arguments)
    Push-Location $RepoRoot
    try {
        $output = @(& $invocation.FilePath @commandArguments 2>&1)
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
    $arguments = @("replay", "--fixture", "tools\client-simulator\power-bi\import\power-bi-import.json",
        "--dm", "--dsn", $DsnName, "--sample-sql", "--strict")
    if ($script:TrustRoots) {
        # As in Invoke-Harness: inject the minted root into the DLL the Driver
        # Manager loads in this process.
        $trustDll = if ($script:TrustDll) { $script:TrustDll } else { $Dll }
        $arguments += @("--test-trust-dll", $trustDll, "--test-trust-roots", $script:TrustRoots)
    }
    $invocation = Resolve-ToolInvocation -Package 'client-simulator' `
        -ExecutableName 'client-simulator.exe' -Arguments $arguments -SkipBuild:$SkipBuild
    $commandArguments = @($invocation.Arguments)
    Push-Location $RepoRoot
    try {
        $output = @(& $invocation.FilePath @commandArguments 2>&1)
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
$Sidecar = Join-Path $RepoRoot "target\debug\flex-odbc-mock-sidecar.exe"

# Resources -Provision creates and the enclosing function's `finally` releases.
$script:SidecarProcess = $null
$script:MintedDirectory = $null
# Per-run server logs for the persistent lane; removed at the end and never
# written into the persistent state directory.
$script:RunDirectory = $null
# The minted certificate PEM, injected into the registered DLL by each child.
$script:TrustRoots = $null
# The DLL each child preloads for the injected roots; defaults to $Dll.
$script:TrustDll = $null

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
            Skip "the staged setup is missing $path; run .\scripts\build-sdk.ps1 first, or stage the artifact (CI's E2E job does this for -SkipBuild)."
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

    if ($DriverRegistration -and -not (Test-Elevated)) {
        Fail "HKLM driver registration requires an elevated shell; rerun from an elevated 64-bit PowerShell."
    }

    try {
        return New-DmRegistryProvisioning -DriverRegistration:$DriverRegistration -EnsureIniRoot:$EnsureIniRoot `
            -CreateUserDsn:$CreateUserDsn -Dll $Dll -DriverName $DriverName -DsnName $DsnName `
            -IniRootPath $IniRootPath -ParentKeys $ParentKeys -DriverKeyPath $DriverKeyPath `
            -DriverListKeyPath $DriverListKeyPath `
            -TestExistingDriverKey {
                param($Existing, [string]$KeyPath)
                # An existing registration is never modified. If it exists, it
                # must point at the staged DLLs so the harness does not test a
                # stale install.
                if ($null -eq $Existing -or $Existing.Driver -ne $Dll -or $Existing.Setup -ne $SetupDll) {
                    $existingDriver = if ($null -ne $Existing) { $Existing.Driver } else { '<missing>' }
                    $existingSetup = if ($null -ne $Existing) { $Existing.Setup } else { '<missing>' }
                    Fail "the pre-existing driver key $KeyPath points at '$existingDriver' / '$existingSetup', not the staged DLLs; remove it or run on a clean machine."
                }
            } `
            -WriteDriverValues {
                param([string]$KeyPath)
                $material = New-TlsMaterial
                $endpoint = Start-GrpcSidecar -Material $material
                Set-DriverValues -Endpoint $endpoint -Material $material -KeyPath $KeyPath
                $script:TrustRoots = $material.CertPath
            }
    }
    catch {
        # The shared removal already ran for the registry; release the tier's
        # gRPC server and minted TLS material, then let the caller report it.
        Stop-TlsMaterial
        throw
    }
}

# Remove exactly the resources New-DmProvisioning recorded, deepest first.
# A Remove-Item on a non-empty registry key fails and is ignored, so a parent
# another process populated meanwhile survives.
function Remove-DmProvisioning {
    param($State)

    Remove-DmRegistryProvisioning -State $State -DriverName $DriverName -DsnName $DsnName

    # Stop and reap the tier's gRPC server, then remove the minted TLS
    # material and token.
    Stop-TlsMaterial
}

# Resolve and validate the persistent state against the registration and this
# worktree's staged paths. The lane treats the registration as read-only input.
function Resolve-PersistentContext {
    param(
        [string]$StatePath,
        [string]$DriverKeyPath,
        [string]$ExpectedDll,
        [string]$ExpectedSetupDll,
        [string]$ExpectedSchema,
        [switch]$RequireFresh
    )

    $state = Read-ProvisioningState -Path $StatePath
    $stateDirectory = Split-Path -Parent $StatePath
    foreach ($path in @($state.certPath, $state.keyPath, $state.tokenPath)) {
        Assert-MaterialPath -Path $path -StateDirectory $stateDirectory
        if (-not (Test-Path $path)) {
            throw "the persisted file $path is missing; run -Unpersist then -Persist."
        }
    }
    $buildGuidance = "cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll; cargo build -p flex-odbc-test-harness; cargo build -p client-simulator; .\scripts\build-sdk.ps1"
    foreach ($path in @($state.dll, $state.setupDll, $state.setupSchema)) {
        if (-not (Test-Path $path)) {
            throw "the persisted staged artifact $path is missing; run: $buildGuidance"
        }
    }

    if ($ExpectedDll -and ($state.dll -ne $ExpectedDll -or $state.setupDll -ne $ExpectedSetupDll -or $state.setupSchema -ne $ExpectedSchema)) {
        throw "the persisted driver records $($state.dll); this worktree stages $ExpectedDll; run -Unpersist and -Persist from this worktree"
    }

    if (-not (Test-Path $DriverKeyPath)) {
        throw "the recorded driver key $DriverKeyPath is missing; run -Unpersist then -Persist."
    }
    $item = Get-ItemProperty -Path $DriverKeyPath -ErrorAction SilentlyContinue
    if ($null -eq $item -or $item.Driver -ne $state.dll -or $item.Setup -ne $state.setupDll -or
        $item.TransportEndpoint -ne $state.endpoint -or $item.TransportTokenFile -ne $state.tokenPath) {
        throw "the registered driver key $DriverKeyPath does not agree with the persisted record; run -Unpersist and -Persist."
    }

    if ($RequireFresh) {
        $notAfter = $null
        try {
            $notAfter = [DateTimeOffset]::Parse($state.certNotAfter, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal)
        }
        catch {
            throw "the persisted certNotAfter '$($state.certNotAfter)' is not a valid date; run -Unpersist then -Persist."
        }
        if ($notAfter -le [DateTimeOffset]::UtcNow.AddDays(1)) {
            throw "the persisted server certificate expires $($state.certNotAfter); run -Unpersist then -Persist to rotate"
        }
    }

    $port = ConvertFrom-Endpoint -Endpoint $state.endpoint
    if (-not $port -or $port -ne [int]$state.port) {
        throw "the persisted endpoint $($state.endpoint) does not match the recorded port $($state.port); run -Unpersist then -Persist."
    }

    return [pscustomobject]@{
        State = $state
        Dll = $state.dll
        SetupDll = $state.setupDll
        SetupSchema = $state.setupSchema
        Endpoint = $state.endpoint
        Port = $port
        CertPath = $state.certPath
        KeyPath = $state.keyPath
        TokenPath = $state.tokenPath
        DsnName = $state.dsnName
        DriverName = $state.driverName
        CertNotAfter = $state.certNotAfter
        CreatedParentKeys = @($state.createdParentKeys)
    }
}

# One-time elevated provisioning: mint persistent material, pick a free port,
# and write the driver registration, ODBC Drivers value, HKCU DSN tree, and the
# state file. Only absent state is created; a foreign or differing resource
# fails before any mutation. A mid-way failure rolls back what this invocation
# created, state file last.
function Invoke-Persist {
    if (-not (Test-Elevated)) {
        Fail "-Persist requires an elevated 64-bit PowerShell."
    }
    Assert-DriverName $DriverName
    $buildGuidance = "cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll; cargo build -p flex-odbc-test-harness; cargo build -p client-simulator; .\scripts\build-sdk.ps1"
    if (-not (Test-Path $TestDll)) {
        Fail "-Persist requires the feature-enabled test DLL $TestDll; run: $buildGuidance"
    }
    foreach ($path in @($SetupDll, $StagedSchema)) {
        if (-not (Test-Path $path)) {
            Fail "-Persist requires the staged setup $path; run: $buildGuidance"
        }
    }

    $statePath = Get-StateFilePath
    if (-not $statePath) {
        Fail "-Persist requires LOCALAPPDATA to locate the persistent state directory."
    }
    $stateDirectory = Split-Path -Parent $statePath

    if (Test-Path $statePath) {
        try {
            $existing = Read-ProvisioningState -Path $statePath
        }
        catch {
            Fail $_.Exception.Message
        }
        if ($existing.dll -eq $TestDll -and $existing.setupDll -eq $SetupDll -and $existing.setupSchema -eq $StagedSchema) {
            Write-Host "already provisioned at $stateDirectory for $TestDll" -ForegroundColor Green
            exit 0
        }
        Fail "the persisted driver records $($existing.dll); this worktree stages $TestDll; run -Unpersist and -Persist from this worktree"
    }

    if (Test-Path $DriverKey) {
        Fail "the driver key $DriverKey exists but is not the one recorded in $statePath; refusing to modify it"
    }
    if (Test-Value $DriverListKey $DriverName) {
        Fail "the ODBC Drivers value '$DriverName' exists but is not the one recorded in $statePath; refusing to modify it"
    }
    if (Test-Path $DsnKey) {
        Fail "the DSN key $DsnKey exists but is not the one recorded in $statePath; refusing to modify it"
    }
    if (Test-Value $SourcesKey $DsnName) {
        Fail "the ODBC Data Sources value '$DsnName' exists but is not the one recorded in $statePath; refusing to modify it"
    }

    $stateDirectoryExisted = Test-Path $stateDirectory
    $state = [pscustomobject]@{
        ParentKeys = @("HKCU:\SOFTWARE\ODBC", "HKCU:\SOFTWARE")
        IniRootPath = $IniRoot
        SourcesKeyPath = $SourcesKey
        DsnKeyPath = $DsnKey
        DriverKeyPath = $DriverKey
        DriverListKeyPath = $DriverListKey
        ExistedBefore = @{}
        CreatedDriverKey = $false
        CreatedDriverListKey = $false
        CreatedDriverListValue = $false
        CreatedIniRoot = $false
        CreatedSourcesKey = $false
        CreatedSourcesValue = $false
        CreatedDsnKey = $false
    }
    foreach ($key in @("HKCU:\SOFTWARE\ODBC", "HKCU:\SOFTWARE", $IniRoot, $DriverKey, $DriverListKey, $SourcesKey)) {
        $state.ExistedBefore[$key] = Test-Path $key
    }

    $material = $null
    $port = 0
    $endpoint = $null
    try {
        $material = New-TlsMaterial -Directory $stateDirectory -Days 365
        $port = Get-FreeTcpPort
        $endpoint = "https://127.0.0.1:$port"

        New-Item -Path $DriverKey -Force | Out-Null
        $state.CreatedDriverKey = $true
        Set-DriverValues -Endpoint $endpoint -Material $material -KeyPath $DriverKey

        if (-not (Test-Path $DriverListKey)) {
            New-Item -Path $DriverListKey -Force | Out-Null
            $state.CreatedDriverListKey = $true
        }
        New-ItemProperty -Path $DriverListKey -Name $DriverName -Value "Installed" -PropertyType String -Force | Out-Null
        $state.CreatedDriverListValue = $true

        if (-not (Test-Path $IniRoot)) {
            New-Item -Path $IniRoot -Force | Out-Null
            $state.CreatedIniRoot = $true
        }
        if (-not (Test-Path $SourcesKey)) {
            New-Item -Path $SourcesKey -Force | Out-Null
            $state.CreatedSourcesKey = $true
        }
        New-ItemProperty -Path $SourcesKey -Name $DsnName -Value $DriverName -PropertyType String -Force | Out-Null
        $state.CreatedSourcesValue = $true

        New-Item -Path $DsnKey -Force | Out-Null
        $state.CreatedDsnKey = $true
        New-ItemProperty -Path $DsnKey -Name "DSN" -Value $DsnName -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $DsnKey -Name "Driver" -Value $DriverName -PropertyType String -Force | Out-Null

        $createdParentKeys = @()
        foreach ($key in @("HKCU:\SOFTWARE\ODBC", "HKCU:\SOFTWARE")) {
            if (-not $state.ExistedBefore[$key]) {
                $createdParentKeys += $key
            }
        }

        $record = [ordered]@{
            version                 = 1
            driverName              = $DriverName
            dsnName                 = $DsnName
            dll                     = $TestDll
            setupDll                = $SetupDll
            setupSchema             = $StagedSchema
            endpoint                = $endpoint
            port                    = $port
            certPath                = $material.CertPath
            keyPath                 = $material.KeyPath
            tokenPath               = $material.TokenPath
            certNotAfter            = $material.NotAfter
            createdAt               = [DateTime]::UtcNow.ToString("o")
            createdDriverKey        = $state.CreatedDriverKey
            createdDriverListValue  = $state.CreatedDriverListValue
            createdDriverListKey    = $state.CreatedDriverListKey
            createdIniRoot          = $state.CreatedIniRoot
            createdSourcesValue     = $state.CreatedSourcesValue
            createdSourcesKey       = $state.CreatedSourcesKey
            createdDsnKey           = $state.CreatedDsnKey
            createdParentKeys       = $createdParentKeys
        }
        Save-ProvisioningState -State $record -Path $statePath
    }
    catch {
        Remove-DmProvisioning -State $state
        if ($stateDirectory) {
            if (-not $stateDirectoryExisted) {
                Remove-Item -Path $stateDirectory -Recurse -Force -ErrorAction SilentlyContinue
            }
            else {
                $files = @($statePath)
                if ($material) {
                    $files = @($material.CertPath, $material.KeyPath, $material.TokenPath) + $files
                }
                foreach ($path in $files) {
                    Remove-Item -Path $path -Force -ErrorAction SilentlyContinue
                }
            }
        }
        Fail "persistent provisioning failed: $($_.Exception.Message)"
    }

    Write-Host "persistent provisioning written to $stateDirectory (endpoint $endpoint)" -ForegroundColor Green
    exit 0
}

# Remove exactly what Invoke-Persist recorded: the driver key, list value/key if
# created, DSN key and Sources value/key if created, created empty parents, then
# the state directory with the state file last. A recorded resource that no
# longer matches fails before anything is removed.
function Invoke-Unpersist {
    if (-not (Test-Elevated)) {
        Fail "-Unpersist requires an elevated 64-bit PowerShell."
    }
    Assert-DriverName $DriverName
    $statePath = Get-StateFilePath
    if (-not $statePath -or -not (Test-Path $statePath)) {
        Fail "no persistent provisioning state at $statePath; nothing to remove."
    }
    try {
        $state = Read-ProvisioningState -Path $statePath
    }
    catch {
        Fail $_.Exception.Message
    }

    # The state file is user-writable; this run is elevated. Refuse a material
    # path or parent key that could target anything but this state directory or
    # the two known ODBC parents.
    $stateDirectory = Split-Path -Parent $statePath
    try {
        foreach ($path in @($state.certPath, $state.keyPath, $state.tokenPath)) {
            Assert-MaterialPath -Path $path -StateDirectory $stateDirectory
        }
        $createdParentKeys = @()
        if ($null -ne $state.createdParentKeys) {
            $createdParentKeys = @($state.createdParentKeys)
        }
        foreach ($key in $createdParentKeys) {
            $text = [string]$key
            if (-not ([string]::Equals($text, "HKCU:\SOFTWARE\ODBC", [StringComparison]::OrdinalIgnoreCase) -or
                    [string]::Equals($text, "HKCU:\SOFTWARE", [StringComparison]::OrdinalIgnoreCase))) {
                throw "the persisted createdParentKeys entry '$text' is not an ODBC parent key; refusing to modify it"
            }
        }
    }
    catch {
        Fail $_.Exception.Message
    }

    if ($state.driverName -ne $DriverName) {
        Fail "the persisted state records driver '$($state.driverName)', not '$DriverName'; refusing to modify it"
    }
    if ($state.dsnName -ne $DsnName) {
        Fail "the persisted state records DSN '$($state.dsnName)'; rerun with -DsnName '$($state.dsnName)'"
    }

    if ($state.createdDriverKey -and -not (Test-Path $DriverKey)) {
        Fail "the recorded driver key $DriverKey is missing; refusing to modify the persisted record"
    }
    if (Test-Path $DriverKey) {
        $item = Get-ItemProperty -Path $DriverKey -ErrorAction SilentlyContinue
        if ($null -eq $item -or $item.Driver -ne $state.dll) {
            Fail "the driver key $DriverKey does not point at the recorded Driver $($state.dll); refusing to modify it"
        }
    }
    if ($state.createdDriverListValue -and -not (Test-Value $DriverListKey $DriverName)) {
        Fail "the recorded ODBC Drivers value '$DriverName' is missing; refusing to modify it"
    }
    if ($state.createdSourcesValue -and -not (Test-Value $SourcesKey $DsnName)) {
        Fail "the recorded ODBC Data Sources value '$DsnName' is missing; refusing to modify it"
    }
    if ($state.createdDsnKey) {
        if (-not (Test-Path $DsnKey)) {
            Fail "the recorded DSN key $DsnKey is missing; refusing to modify it"
        }
        $dsn = Get-ItemProperty -Path $DsnKey -ErrorAction SilentlyContinue
        if ($null -eq $dsn -or $dsn.DSN -ne $state.dsnName -or $dsn.Driver -ne $state.driverName) {
            Fail "the DSN key $DsnKey does not match the recorded '$($state.dsnName)' / '$($state.driverName)'; refusing to modify it"
        }
    }

    if ($state.createdSourcesValue -and (Test-Value $SourcesKey $DsnName)) {
        Remove-ItemProperty -Path $SourcesKey -Name $DsnName -ErrorAction SilentlyContinue
    }
    if ($state.createdSourcesKey -and (Test-KeyEmpty -Path $SourcesKey)) {
        Remove-Item -Path $SourcesKey -Force -ErrorAction SilentlyContinue
    }
    if ($state.createdDsnKey) {
        Remove-Item -Path $DsnKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($state.createdDriverListValue) {
        Remove-ItemProperty -Path $DriverListKey -Name $DriverName -ErrorAction SilentlyContinue
    }
    if ($state.createdDriverKey) {
        Remove-Item -Path $DriverKey -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($state.createdDriverListKey -and (Test-KeyEmpty -Path $DriverListKey)) {
        Remove-Item -Path $DriverListKey -Force -ErrorAction SilentlyContinue
    }
    if ($state.createdIniRoot -and (Test-KeyEmpty -Path $IniRoot)) {
        Remove-Item -Path $IniRoot -Force -ErrorAction SilentlyContinue
    }
    foreach ($key in $createdParentKeys) {
        if (Test-KeyEmpty -Path $key) {
            Remove-Item -Path $key -Force -ErrorAction SilentlyContinue
        }
    }

    foreach ($path in @($state.certPath, $state.keyPath, $state.tokenPath)) {
        Remove-Item -Path $path -Force -ErrorAction SilentlyContinue
    }
    Remove-Item -Path $statePath -Force -ErrorAction SilentlyContinue
    if ((Test-Path $stateDirectory) -and -not (Get-ChildItem -Path $stateDirectory -ErrorAction SilentlyContinue)) {
        Remove-Item -Path $stateDirectory -Force -ErrorAction SilentlyContinue
    }

    Write-Host "removed persistent provisioning at $stateDirectory" -ForegroundColor Green
    exit 0
}

# Non-elevated lane with persistent state: the registration is read-only input.
# Start the mock sidecar on the recorded port with the persisted material,
# inject the persisted certificate through the test seam, run the tier, and reap
# everything this invocation started.
function Invoke-PersistentLifecycle {
    param([string]$StatePath)

    $exitCode = 0
    $failure = $null
    $createdShapeTree = $false
    $shapeRootRel = $null
    $parentExistedBefore = @{}
    $script:RunDirectory = $null

    try {
        $context = $null
        try {
            $context = Resolve-PersistentContext -StatePath $StatePath -DriverKeyPath $DriverKey `
                -ExpectedDll $TestDll -ExpectedSetupDll $SetupDll -ExpectedSchema $StagedSchema -RequireFresh
        }
        catch {
            Fail $_.Exception.Message
        }
        if ($DriverName -ne $context.DriverName) {
            Fail "the persisted state records driver '$($context.DriverName)', not '$DriverName'; run with -DriverName '$($context.DriverName)'"
        }
        if ($DsnName -ne $context.DsnName) {
            Fail "the persisted DSN is '$($context.DsnName)', not '$DsnName'; run with -DsnName '$($context.DsnName)'"
        }

        Remove-Item Env:FLEX_ODBC_ODBCINST_ROOT -ErrorAction SilentlyContinue
        $script:RunDirectory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-run-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $script:RunDirectory | Out-Null
        $material = [pscustomobject]@{
            Directory = $script:RunDirectory
            CertPath = $context.CertPath
            KeyPath = $context.KeyPath
            TokenPath = $context.TokenPath
        }
        try {
            $null = Start-GrpcSidecar -Material $material -Port $context.Port
        }
        catch {
            Fail $_.Exception.Message
        }
        $script:TrustRoots = $context.CertPath
        $script:TrustDll = $context.Dll
        if ($ClientSimulator) {
            $e2e = Invoke-ClientSimulator
            $exitCode = $e2e.ExitCode
            $failure = Test-ClientSimulatorOutput -Result $e2e
        }
        else {
            $healthy = Invoke-Harness -HarnessArguments @("--dm", "--dsn", $context.DsnName)
            $exitCode = $healthy.ExitCode
            $failure = Test-HarnessOutput -Result $healthy -Label "healthy lifecycle and query coverage" -RequireWideEntrypoints

            # Observe the config-failure diagnostic for both scratch shapes, each
            # in its own harness process with FLEX_ODBC_ODBCINST_ROOT set for that
            # run only. The registration stays read-only input; the scratch tree
            # lives under HKCU\SOFTWARE\FlexOdbcTests and is removed here.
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
                    New-Item -Path (Join-Path "HKCU:" $missingRel) -Force | Out-Null
                    $createdShapeTree = $true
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
                                "--dm", "--dsn", $context.DsnName, "--dm-config-failure", $shape.Name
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
        Stop-GrpcSidecar
        if ($script:RunDirectory -and (Test-Path $script:RunDirectory)) {
            Remove-Item -Path $script:RunDirectory -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    if ($failure) {
        Fail $failure
    }

    if ($VerifyCleanup) {
        # Only per-run resources: the registration and the state directory are
        # read-only input in this mode.
        $leftovers = @()
        if ($script:SidecarProcess -and -not $script:SidecarProcess.HasExited) {
            $leftovers += "the gRPC sidecar process $($script:SidecarProcess.Id)"
        }
        if ($script:RunDirectory -and (Test-Path $script:RunDirectory)) {
            $leftovers += $script:RunDirectory
        }
        if ($createdShapeTree -and $shapeRootRel -and (Test-Path (Join-Path "HKCU:" $shapeRootRel))) {
            $leftovers += (Join-Path "HKCU:" $shapeRootRel)
        }
        foreach ($key in @("HKCU:\SOFTWARE\FlexOdbcTests\DmConfigFailure", "HKCU:\SOFTWARE\FlexOdbcTests")) {
            if ($createdShapeTree -and -not $parentExistedBefore[$key] -and (Test-Path $key)) {
                $leftovers += $key
            }
        }
        if ($leftovers) {
            Fail "cleanup left $($leftovers -join ', ')"
        }
    }

    exit $exitCode
}

# -Persist and -Unpersist are provisioning-only and mutually exclusive.
function Assert-ParameterContract {
    if ($Persist -and $Unpersist) {
        Fail "-Persist and -Unpersist are mutually exclusive."
    }
    if ($Persist -or $Unpersist) {
        $mode = if ($Persist) { "-Persist" } else { "-Unpersist" }
        $conflicts = @()
        if ($Provision) { $conflicts += "-Provision" }
        if ($SelfTest) { $conflicts += "-SelfTest" }
        if ($SetupSmoke) { $conflicts += "-SetupSmoke" }
        if ($RequireRun) { $conflicts += "-RequireRun" }
        if ($VerifyCleanup) { $conflicts += "-VerifyCleanup" }
        if ($ClientSimulator) { $conflicts += "-ClientSimulator" }
        if ($SkipBuild) { $conflicts += "-SkipBuild" }
        if ($conflicts.Count -gt 0) {
            Fail "$mode cannot be combined with $($conflicts -join ', '); it is a provisioning-only mode."
        }
    }
    if ($SetupSmoke -and $SkipBuild) {
        Fail "-SetupSmoke cannot be combined with -SkipBuild; the interactive smoke does not run the harness or client simulator."
    }
}

# Default tier: provision (only when asked), require the registration, then
# run the harness lifecycle and propagate its exit code.
function Invoke-Lifecycle {
    $persistentStatePath = Get-StateFilePath
    if ($Provision -and $persistentStatePath -and (Test-Path $persistentStatePath)) {
        Fail "persistent provisioning exists at $persistentStatePath; run without -Provision, or run -Unpersist first"
    }
    if ($persistentStatePath -and (Test-Path $persistentStatePath)) {
        Invoke-PersistentLifecycle -StatePath $persistentStatePath
        return
    }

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
    $persistentStatePath = Get-StateFilePath
    if ($persistentStatePath -and (Test-Path $persistentStatePath)) {
        Fail "the interactive smoke cannot trust the persisted self-signed certificate at ${persistentStatePath}: odbcad32.exe loads the driver without the test seam, and the Windows system store is the only production trust source. Run -Unpersist first, or run the automated DM lane without -SetupSmoke."
    }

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

# Unprivileged self-test of the HKCU provisioning/cleanup path used by
# -SetupSmoke -Provision. It exercises New-DmProvisioning -EnsureIniRoot /
# Remove-DmProvisioning against a unique throwaway root, never the real HKCU
# ODBC.INI tree or HKLM, and asserts the real trees are unchanged.
function Invoke-DmSelfTest {
    $results = [System.Collections.Generic.List[object]]::new()
    $flexTestsKey = "HKCU:\SOFTWARE\FlexOdbcTests-$PID-$([guid]::NewGuid().ToString('N'))"
    $selfTestBase = Join-Path $flexTestsKey "TestDmSelfTest-$PID-$([guid]::NewGuid().ToString('N'))"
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

    # (e) persistent-material: mint into a temp state dir and validate it.
    try {
        $runDirectory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-selftest-" + [guid]::NewGuid().ToString("N"))
        $material = New-TlsMaterial -Directory $runDirectory -Days 365
        foreach ($path in @($material.CertPath, $material.KeyPath, $material.TokenPath)) {
            if (-not (Test-Path $path)) {
                throw "missing $path"
            }
        }
        $certificate = [System.Security.Cryptography.X509Certificates.X509Certificate2]::CreateFromPemFile($material.CertPath, $material.KeyPath)
        $san = $certificate.Extensions | Where-Object { $_.Oid.Value -eq "2.5.29.17" } | Select-Object -First 1
        if (-not $san) {
            throw "the certificate has no subject alternative name"
        }
        $names = [System.Security.Cryptography.X509Certificates.X509SubjectAlternativeNameExtension]::new($san.RawData, $san.Critical)
        $dns = @($names.EnumerateDnsNames())
        if ($dns -notcontains "localhost") {
            throw "the certificate lacks the localhost SAN"
        }
        $addresses = @($names.EnumerateIPAddresses())
        if (-not ($addresses | Where-Object { $_.ToString() -eq "127.0.0.1" })) {
            throw "the certificate lacks the 127.0.0.1 SAN"
        }
        if ($certificate.NotAfter -le [DateTime]::UtcNow.AddDays(300)) {
            throw "the certificate expires within 300 days"
        }
        $token = [Convert]::FromBase64String((Get-Content -Raw $material.TokenPath).Trim())
        if ($token.Length -ne 32) {
            throw "the token is not 32 bytes"
        }
        Remove-Item -Path $runDirectory -Recurse -Force
        if (Test-Path $runDirectory) {
            throw "removal did not delete the state directory"
        }
        $results.Add([pscustomobject]@{ Name = "persistent-material"; Status = "pass"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "persistent-material"; Status = "fail"; Detail = $_.Exception.Message })
        if ($runDirectory) {
            Remove-Item -Path $runDirectory -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # (f) state-roundtrip: write every field, read it back, and reject a missing
    # field, corrupt JSON, and an unknown version.
    try {
        $runDirectory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-selftest-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $runDirectory | Out-Null
        $statePath = Join-Path $runDirectory "provisioning.json"
        $synthetic = [ordered]@{
            version                 = 1
            driverName              = "flex-odbc"
            dsnName                 = "flex-odbc Test"
            dll                     = "C:\work\flex_odbc.dll"
            setupDll                = "C:\work\flex_odbc_setup.dll"
            setupSchema             = "C:\work\schema.json"
            endpoint                = "https://127.0.0.1:54321"
            port                    = 54321
            certPath                = "C:\state\server-cert.pem"
            keyPath                 = "C:\state\server-key.pem"
            tokenPath               = "C:\state\token.txt"
            certNotAfter            = [DateTime]::UtcNow.AddDays(365).ToString("o")
            createdAt               = [DateTime]::UtcNow.ToString("o")
            createdDriverKey        = $true
            createdDriverListValue  = $true
            createdDriverListKey    = $false
            createdIniRoot          = $false
            createdSourcesValue     = $true
            createdSourcesKey       = $false
            createdDsnKey           = $true
            createdParentKeys       = @("HKCU:\SOFTWARE\ODBC")
        }
        Save-ProvisioningState -State $synthetic -Path $statePath
        $read = Read-ProvisioningState -Path $statePath
        foreach ($field in $StateRequiredFields) {
            $expected = $synthetic[$field]
            $actual = $read.$field
            if ("$expected" -ne "$actual") {
                throw "field $field round-tripped '$actual', expected '$expected'"
            }
        }

        $missing = [ordered]@{}
        foreach ($key in $synthetic.Keys) { $missing[$key] = $synthetic[$key] }
        $missing.Remove("port")
        Save-ProvisioningState -State $missing -Path $statePath
        $rejected = $false
        try { $null = Read-ProvisioningState -Path $statePath } catch { $rejected = $true }
        if (-not $rejected) {
            throw "a missing port was accepted"
        }

        [IO.File]::WriteAllText($statePath, "{ not json", [Text.UTF8Encoding]::new($false))
        $rejected = $false
        try { $null = Read-ProvisioningState -Path $statePath } catch { $rejected = $true }
        if (-not $rejected) {
            throw "corrupt JSON was accepted"
        }

        $wrongVersion = [ordered]@{}
        foreach ($key in $synthetic.Keys) { $wrongVersion[$key] = $synthetic[$key] }
        $wrongVersion["version"] = 2
        Save-ProvisioningState -State $wrongVersion -Path $statePath
        $rejected = $false
        try { $null = Read-ProvisioningState -Path $statePath } catch { $rejected = $true }
        if (-not $rejected) {
            throw "an unknown version was accepted"
        }

        Remove-Item -Path $runDirectory -Recurse -Force
        $results.Add([pscustomobject]@{ Name = "state-roundtrip"; Status = "pass"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "state-roundtrip"; Status = "fail"; Detail = $_.Exception.Message })
        if ($runDirectory) {
            Remove-Item -Path $runDirectory -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # (g) endpoint-parse: a valid endpoint yields the port and round-trips; the
    # bad shapes are rejected without throwing.
    try {
        if ((ConvertFrom-Endpoint -Endpoint "https://127.0.0.1:54321") -ne 54321) {
            throw "a valid endpoint did not parse to 54321"
        }
        $parsedPort = ConvertFrom-Endpoint -Endpoint "https://127.0.0.1:54321"
        if ("https://127.0.0.1:$parsedPort" -ne "https://127.0.0.1:54321") {
            throw "the parsed port did not round-trip"
        }
        foreach ($bad in @(
            "http://127.0.0.1:54321",
            "https://127.0.0.1",
            "https://127.0.0.1:abc",
            "https://127.0.0.1:70000",
            "https://127.0.0.1:0"
        )) {
            if ($null -ne (ConvertFrom-Endpoint -Endpoint $bad)) {
                throw "accepted the invalid endpoint $bad"
            }
        }
        $results.Add([pscustomobject]@{ Name = "endpoint-parse"; Status = "pass"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "endpoint-parse"; Status = "fail"; Detail = $_.Exception.Message })
    }

    # (g2) tool-invocation: the default runs cargo; -SkipBuild runs the staged
    # executable directly and rejects a missing one with a clear message.
    $runDirectory = $null
    try {
        $defaultInvocation = Resolve-ToolInvocation -Package 'flex-odbc-test-harness' `
            -ExecutableName 'flex-odbc-test-harness.exe' -Arguments @('--dm', '--dsn', 'x') -Root $selfTestBase
        if ($defaultInvocation.FilePath -ne 'cargo') {
            throw "the default invocation used '$($defaultInvocation.FilePath)', expected cargo"
        }
        $expectedDefault = @('run', '-q', '-p', 'flex-odbc-test-harness', '--', '--dm', '--dsn', 'x')
        if (($defaultInvocation.Arguments -join '|') -ne ($expectedDefault -join '|')) {
            throw "the default arguments were '$($defaultInvocation.Arguments -join ' ')', expected '$($expectedDefault -join ' ')'"
        }
        $runDirectory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-selftest-" + [guid]::NewGuid().ToString("N"))
        $debugDir = Join-Path $runDirectory 'target\debug'
        New-Item -ItemType Directory -Force -Path $debugDir | Out-Null
        $harnessPath = Join-Path $debugDir 'flex-odbc-test-harness.exe'
        $simulatorPath = Join-Path $debugDir 'client-simulator.exe'
        Set-Content -LiteralPath $harnessPath -Value ''
        Set-Content -LiteralPath $simulatorPath -Value ''
        $stagedHarness = Resolve-ToolInvocation -Package 'flex-odbc-test-harness' `
            -ExecutableName 'flex-odbc-test-harness.exe' -Arguments @('--dm') -SkipBuild -Root $runDirectory
        if ($stagedHarness.FilePath -ne $harnessPath) {
            throw "the -SkipBuild harness path was '$($stagedHarness.FilePath)', expected '$harnessPath'"
        }
        if (($stagedHarness.Arguments -join '|') -ne '--dm') {
            throw "the -SkipBuild harness arguments were '$($stagedHarness.Arguments -join ' ')', expected '--dm'"
        }
        $stagedSimulator = Resolve-ToolInvocation -Package 'client-simulator' `
            -ExecutableName 'client-simulator.exe' -Arguments @('replay') -SkipBuild -Root $runDirectory
        if ($stagedSimulator.FilePath -ne $simulatorPath) {
            throw "the -SkipBuild simulator path was '$($stagedSimulator.FilePath)', expected '$simulatorPath'"
        }
        $missingPath = Join-Path $debugDir 'absent.exe'
        $missingMessage = ''
        try {
            $null = Resolve-ToolInvocation -Package 'client-simulator' `
                -ExecutableName 'absent.exe' -Arguments @('replay') -SkipBuild -Root $runDirectory
        }
        catch {
            $missingMessage = $_.Exception.Message
        }
        if (-not $missingMessage.Contains('-SkipBuild') -or -not $missingMessage.Contains($missingPath)) {
            throw "the missing-binary message did not name -SkipBuild and ${missingPath}: '$missingMessage'"
        }
        Remove-Item -Path $runDirectory -Recurse -Force
        $results.Add([pscustomobject]@{ Name = "tool-invocation"; Status = "pass"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "tool-invocation"; Status = "fail"; Detail = $_.Exception.Message })
        if ($runDirectory) {
            Remove-Item -Path $runDirectory -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # (h) persistent-run-context: a fake driver key under the throwaway
    # FlexOdbcTests root resolves against a temp state dir; a differing recorded
    # Driver and a missing cert/key/token are rejected.
    try {
        $runId = [guid]::NewGuid().ToString("N")
        $runIds.Add($runId)
        $key = Join-Path $selfTestBase $runId
        $runDirectory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-selftest-" + [guid]::NewGuid().ToString("N"))
        New-Item -Path $key -Force | Out-Null
        New-Item -ItemType Directory -Force -Path $runDirectory | Out-Null
        $material = New-TlsMaterial -Directory $runDirectory -Days 365
        $dll = Join-Path $runDirectory "flex_odbc.dll"
        $setup = Join-Path $runDirectory "flex_odbc_setup.dll"
        $schema = Join-Path $runDirectory "setup-schema.json"
        foreach ($path in @($dll, $setup, $schema)) {
            [IO.File]::WriteAllText($path, "x")
        }
        $statePath = Join-Path $runDirectory "provisioning.json"
        $record = [ordered]@{
            version                 = 1
            driverName              = "flex-odbc"
            dsnName                 = "flex-odbc Test"
            dll                     = $dll
            setupDll                = $setup
            setupSchema             = $schema
            endpoint                = "https://127.0.0.1:54321"
            port                    = 54321
            certPath                = $material.CertPath
            keyPath                 = $material.KeyPath
            tokenPath               = $material.TokenPath
            certNotAfter            = $material.NotAfter
            createdAt               = [DateTime]::UtcNow.ToString("o")
            createdDriverKey        = $true
            createdDriverListValue  = $true
            createdDriverListKey    = $true
            createdIniRoot          = $true
            createdSourcesValue     = $true
            createdSourcesKey       = $false
            createdDsnKey           = $true
            createdParentKeys       = @()
        }
        Save-ProvisioningState -State $record -Path $statePath
        New-ItemProperty -Path $key -Name "Driver" -Value $dll -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $key -Name "Setup" -Value $setup -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $key -Name "TransportEndpoint" -Value "https://127.0.0.1:54321" -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $key -Name "TransportTokenFile" -Value $material.TokenPath -PropertyType String -Force | Out-Null

        $context = Resolve-PersistentContext -StatePath $statePath -DriverKeyPath $key `
            -ExpectedDll $dll -ExpectedSetupDll $setup -ExpectedSchema $schema
        if ($context.Dll -ne $dll -or $context.Port -ne 54321 -or
            $context.CertPath -ne $material.CertPath -or $context.KeyPath -ne $material.KeyPath -or
            $context.TokenPath -ne $material.TokenPath -or $context.Endpoint -ne "https://127.0.0.1:54321") {
            throw "the resolved context does not match the record"
        }

        New-ItemProperty -Path $key -Name "Driver" -Value "C:\other\flex_odbc.dll" -PropertyType String -Force | Out-Null
        $rejected = $false
        try {
            $null = Resolve-PersistentContext -StatePath $statePath -DriverKeyPath $key `
                -ExpectedDll $dll -ExpectedSetupDll $setup -ExpectedSchema $schema
        }
        catch { $rejected = $true }
        if (-not $rejected) {
            throw "a differing Driver was accepted"
        }
        New-ItemProperty -Path $key -Name "Driver" -Value $dll -PropertyType String -Force | Out-Null

        foreach ($path in @($material.CertPath, $material.KeyPath, $material.TokenPath)) {
            $original = [IO.File]::ReadAllText($path)
            Remove-Item -Path $path -Force
            $rejected = $false
            try {
                $null = Resolve-PersistentContext -StatePath $statePath -DriverKeyPath $key `
                    -ExpectedDll $dll -ExpectedSetupDll $setup -ExpectedSchema $schema
            }
            catch { $rejected = $true }
            [IO.File]::WriteAllText($path, $original)
            if (-not $rejected) {
                throw "a missing $path was accepted"
            }
        }

        Remove-Item -Path $key -Recurse -Force -ErrorAction SilentlyContinue
        if (-not $baseExistedBefore -and (Test-Path $selfTestBase)) {
            Remove-Item -Path $selfTestBase -Force -ErrorAction SilentlyContinue
        }
        Remove-Item -Path $runDirectory -Recurse -Force -ErrorAction SilentlyContinue
        $results.Add([pscustomobject]@{ Name = "persistent-run-context"; Status = "pass"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "persistent-run-context"; Status = "fail"; Detail = $_.Exception.Message })
        if ($key) {
            Remove-Item -Path $key -Recurse -Force -ErrorAction SilentlyContinue
        }
        if (-not $baseExistedBefore -and (Test-Path $selfTestBase)) {
            Remove-Item -Path $selfTestBase -Force -ErrorAction SilentlyContinue
        }
        if ($runDirectory) {
            Remove-Item -Path $runDirectory -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    # (i) sidecar-rebind: start on a fixed port, connect, stop, and start again
    # on the same port within the bounded retry.
    try {
        if (-not (Test-Path $Sidecar)) {
            $results.Add([pscustomobject]@{ Name = "sidecar-rebind"; Status = "skip"; Detail = "the mock sidecar $Sidecar is absent" })
        }
        else {
            $runDirectory = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dm-selftest-" + [guid]::NewGuid().ToString("N"))
            New-Item -ItemType Directory -Force -Path $runDirectory | Out-Null
            $material = New-TlsMaterial -Directory $runDirectory -Days 365
            $port = Get-FreeTcpPort

            $first = Start-GrpcSidecar -Material $material -Port $port
            if ((ConvertFrom-Endpoint -Endpoint $first) -ne $port) {
                throw "the first listener did not use the port $port"
            }
            $client = [System.Net.Sockets.TcpClient]::new()
            try { $client.Connect("127.0.0.1", $port) } finally { $client.Dispose() }
            Stop-GrpcSidecar
            if (-not $script:SidecarProcess.HasExited) {
                throw "the first server did not exit"
            }

            $second = Start-GrpcSidecar -Material $material -Port $port
            if ((ConvertFrom-Endpoint -Endpoint $second) -ne $port) {
                throw "the second listener did not use the port $port"
            }
            $client = [System.Net.Sockets.TcpClient]::new()
            try { $client.Connect("127.0.0.1", $port) } finally { $client.Dispose() }
            Stop-GrpcSidecar
            if (-not $script:SidecarProcess.HasExited) {
                throw "the second server did not exit"
            }

            Remove-Item -Path $runDirectory -Recurse -Force
            $results.Add([pscustomobject]@{ Name = "sidecar-rebind"; Status = "pass"; Detail = $null })
        }
    }
    catch {
        Stop-GrpcSidecar
        $results.Add([pscustomobject]@{ Name = "sidecar-rebind"; Status = "fail"; Detail = $_.Exception.Message })
        if ($runDirectory) {
            Remove-Item -Path $runDirectory -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    try {
        # (a) fresh: an absent throwaway root is created and then fully removed.
        $runId = [guid]::NewGuid().ToString("N")
        $runIds.Add($runId)
        $runKey = Join-Path $selfTestBase $runId
        $root = Join-Path $runKey "ODBC.INI"
        $parents = @($runKey, $selfTestBase, $flexTestsKey)
        $tracked = @($root) + $parents
        try {
            if ((Test-Path $root) -or (Test-Path $runKey)) {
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
            $results.Add([pscustomobject]@{ Name = "fresh"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "fresh"; Status = "fail"; Detail = $_.Exception.Message })
        }

        # (b) pre-existing: an existing root and Sentinel value survive intact.
        $runId = [guid]::NewGuid().ToString("N")
        $runIds.Add($runId)
        $runKey = Join-Path $selfTestBase $runId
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

            $results.Add([pscustomobject]@{ Name = "pre-existing"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "pre-existing"; Status = "fail"; Detail = $_.Exception.Message })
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
            $results.Add([pscustomobject]@{ Name = "idempotent"; Status = "pass"; Detail = $null })
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "idempotent"; Status = "fail"; Detail = $_.Exception.Message })
        }

        # The shared provisioning helper's six unprivileged cases, appended in
        # order. The helper owns its own cleanup, so an unexpected throw is the
        # only thing to catch here.
        try {
            $helperBase = Join-Path $flexTestsKey "TestDmProvisioningSelfTest-$PID-$([guid]::NewGuid().ToString('N'))"
            $helperResults = @(Invoke-DmRegistryProvisioningSelfTest -BasePath $helperBase -RootKey $flexTestsKey)
            foreach ($result in $helperResults) {
                $results.Add($result)
            }
        }
        catch {
            $results.Add([pscustomobject]@{ Name = "provisioning-helper"; Status = "fail"; Detail = $_.Exception.Message })
        }
    }
    finally {
        # Backstop: a failed case cannot leak its throwaway tree.
        foreach ($runId in $runIds) {
            $runKey = Join-Path $selfTestBase $runId
            if (Test-Path $runKey) {
                Remove-Item -Path $runKey -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
        if (-not $baseExistedBefore -and (Test-Path $selfTestBase)) {
            # Non-recursive: a key another process populated meanwhile survives.
            Remove-Item -Path $selfTestBase -Force -ErrorAction SilentlyContinue
        }
        if (-not $flexTestsExistedBefore -and (Test-Path $flexTestsKey)) {
            # Only remove the per-process root when no helper key or value
            # remains; a sibling process may remove it between Test-Path and Get-Item.
            $children = @(Get-ChildItem -LiteralPath $flexTestsKey -ErrorAction SilentlyContinue)
            $values = @()
            $parentItem = Get-Item -LiteralPath $flexTestsKey -ErrorAction SilentlyContinue
            if ($null -ne $parentItem) { $values = @($parentItem.GetValueNames()) }
            if ($children.Count -eq 0 -and $values.Count -eq 0) {
                Remove-Item -Path $flexTestsKey -Force -ErrorAction SilentlyContinue
            }
        }
    }

    # (d) no-collateral: compare after the finally removed the throwaway tree.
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
        $results.Add([pscustomobject]@{ Name = "no-collateral"; Status = "pass"; Detail = $null })
    }
    catch {
        $results.Add([pscustomobject]@{ Name = "no-collateral"; Status = "fail"; Detail = $_.Exception.Message })
    }

    $failed = 0
    foreach ($result in $results) {
        if ($result.Status -eq "pass") {
            Write-Output ("self-test {0}: pass" -f $result.Name)
        }
        elseif ($result.Status -eq "skip") {
            Write-Output ("self-test {0}: skip - {1}" -f $result.Name, $result.Detail)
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
    Assert-ParameterContract

    if ($Persist) {
        Invoke-Persist
        exit 0
    }

    if ($Unpersist) {
        Invoke-Unpersist
        exit 0
    }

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
