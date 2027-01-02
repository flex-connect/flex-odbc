# Build the flex-odbc driver DLL; -Register also writes the local ODBC
# registry entries (prompting for elevation). Plain -Register provisions a
# local loopback deployment: it mints or reuses a self-signed server
# certificate, key, and bearer token under
# %LOCALAPPDATA%\flex-odbc\local\<DriverName>\, imports the certificate into
# Cert:\CurrentUser\Root (-NoTrustStore skips it), and registers the endpoint,
# server name, and token file. -Port selects the loopback port (default 8443).
# Passing -TransportEndpoint with -TokenFile keeps the explicit contract: no
# material is minted and no trust store is written. Server trust comes from
# the Windows system store only (ADR 0008 decisions 1-2). Passing
# -SidecarLaunchExecutable (with optional -SidecarLaunchArgs) registers launch
# mode: the host starts the sidecar at the first environment allocation on a
# host-chosen loopback port, appends --bind 127.0.0.1:<port> and
# --launch-material-stdin, and mints the token and server certificate itself
# (ADR 0021 decision 9), so the script writes no material and expands no
# argument token. Use -DriverName to change the registered name. -SkipSample
# skips the debug Rust sample sidecar build; Build (release) in CI uses it
# because Build (debug) already stages rust-sidecar.exe. -SelfTest runs
# an unprivileged self-test of the provisioning helpers and exits before any
# build or registration.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Register the built 64-bit driver and setup DLL locally (prompts for
    # elevation). The default build stays unregistered for the Driver Manager
    # tier step at the end of CI's abi job.
    [switch]$Register,
    # Internal: the elevated registration half of -Register; skips the build.
    [switch]$RegisterOnly,
    [string]$DriverName = 'flex-odbc',
    [string]$DriverDll = '',
    [string]$SetupDll = '',
    [string]$SetupSchema = '',
    [string]$TransportEndpoint = '',
    # Optional TLS server name override for verification and SNI. Empty uses
    # the endpoint host.
    [string]$TlsServerName = '',
    [string]$TokenFile = '',
    # Launch mode: absolute path to the sidecar executable the host starts on
    # demand. Present and non-empty selects launch mode.
    [string]$SidecarLaunchExecutable = '',
    # Launch mode: optional verbatim arguments. The host appends
    # --bind 127.0.0.1:<port> and --launch-material-stdin; the script writes the
    # text unchanged.
    [string]$SidecarLaunchArgs = '',
    # Launch mode: decimal readiness deadline in ms; empty is 10000, 0 disables.
    [string]$SidecarLaunchTimeoutMs = '10000',
    # Launch mode: decimal idle-stop grace in ms; empty is 300000, 0 disables.
    [string]$SidecarIdleTimeoutMs = '300000',
    [string]$SampleData = '',
    [string]$DsnName = '',
    # Loopback port used only when -TransportEndpoint is not supplied.
    [int]$Port = 8443,
    # Local mode only: skip the Cert:\CurrentUser\Root import and print the
    # manual command instead. Launch mode has no effect.
    [switch]$NoTrustStore,
    # Skip the debug Rust sample sidecar build (target\debug\rust-sidecar.exe).
    [switch]$SkipSample,
    # Run the unprivileged in-file self-test and exit before build/register.
    [switch]$SelfTest
)
$ErrorActionPreference = "Stop"

# -DriverName names the per-user state directory, so it must be one safe path
# component.
function Assert-DriverName {
    param([string]$DriverName)
    if ([string]::IsNullOrEmpty($DriverName)) {
        throw "-DriverName must not be empty; it names the per-user state directory."
    }
    if ($DriverName -eq '.' -or $DriverName -eq '..') {
        throw "-DriverName must be a single path component, not '$DriverName'."
    }
    if ($DriverName -match '[\\/:*?"<>|]') {
        throw '-DriverName must not contain any of \ / : * ? " < > |; it names the per-user state directory.'
    }
    if ($DriverName -match '[\x00-\x1f]') {
        throw '-DriverName must not contain control characters.'
    }
    if ($DriverName.EndsWith(' ') -or $DriverName.EndsWith('.')) {
        throw '-DriverName must not end with a space or a dot.'
    }
}

function Assert-LocalPort {
    param([int]$Port)
    if ($Port -lt 1 -or $Port -gt 65535) {
        throw "-Port must be 1..65535; got $Port."
    }
}

# Return $null when the endpoint matches https://host[:port], else a reason.
# Mirrors the common-case rules in sdk/src/transport.rs TransportEndpoint::parse.
function Test-TransportEndpoint {
    param([string]$Endpoint)
    if ([string]::IsNullOrEmpty($Endpoint)) {
        return 'the endpoint is empty'
    }
    $separator = $Endpoint.IndexOf('://')
    if ($separator -lt 0) {
        return 'expected the form https://host[:port]'
    }
    $scheme = $Endpoint.Substring(0, $separator)
    $rest = $Endpoint.Substring($separator + 3)
    if (-not $scheme.Equals('https', [StringComparison]::OrdinalIgnoreCase)) {
        return 'only the https scheme is accepted'
    }
    if ($rest.Contains('@')) {
        return 'userinfo is not accepted'
    }
    if ($rest.Contains('?') -or $rest.Contains('#')) {
        return 'a query or fragment is not accepted'
    }
    $slash = $rest.IndexOf('/')
    if ($slash -ge 0) {
        if ($rest.Substring($slash + 1)) {
            return 'a path is not accepted'
        }
        $rest = $rest.Substring(0, $slash)
    }
    if ([string]::IsNullOrEmpty($rest)) {
        return 'the host is empty'
    }

    $bracketed = $rest.StartsWith('[')
    $rawHost = $null
    $rawPort = $null
    if ($bracketed) {
        $close = $rest.IndexOf(']')
        if ($close -lt 0) {
            return 'an IPv6 literal must be bracketed'
        }
        $rawHost = $rest.Substring(1, $close - 1)
        $after = $rest.Substring($close + 1)
        if ($after) {
            if (-not $after.StartsWith(':')) {
                return 'unexpected characters after the bracketed host'
            }
            $rawPort = $after.Substring(1)
        }
    }
    else {
        $parts = $rest.Split(':')
        if ($parts.Count -gt 2) {
            return 'an IPv6 literal must be bracketed'
        }
        $rawHost = $parts[0]
        if ($parts.Count -eq 2) {
            $rawPort = $parts[1]
        }
    }
    if ([string]::IsNullOrEmpty($rawHost)) {
        return 'the host is empty'
    }

    $address = $null
    $isIp = [System.Net.IPAddress]::TryParse($rawHost, [ref]$address)
    if ($isIp) {
        $isV6 = $address.AddressFamily -eq [System.Net.Sockets.AddressFamily]::InterNetworkV6
        if ($bracketed -and -not $isV6) {
            return 'a bracketed host must be an IPv6 literal'
        }
        if (-not $bracketed -and $isV6) {
            return 'an IPv6 literal must be bracketed'
        }
    }
    else {
        if ($bracketed) {
            return 'a bracketed host must be an IPv6 literal'
        }
        if ($rawHost -match '[\s\x00-\x1f]') {
            return 'the host contains invalid characters'
        }
    }

    if ($null -ne $rawPort) {
        if ($rawPort -notmatch '^\d+$') {
            return 'the port must be 1..=65535'
        }
        $port = 0
        if (-not [int]::TryParse($rawPort, [ref]$port)) {
            return 'the port must be 1..=65535'
        }
        if ($port -lt 1 -or $port -gt 65535) {
            return 'the port must be 1..=65535'
        }
    }
    return $null
}

function Assert-ExplicitEndpoint {
    param([string]$Endpoint)
    if ([string]::IsNullOrEmpty($Endpoint)) {
        throw "-Register requires -TransportEndpoint <https://host[:port]> for the TLS gRPC sidecar."
    }
    $reason = Test-TransportEndpoint -Endpoint $Endpoint
    if ($reason) {
        throw "-TransportEndpoint '$Endpoint' is invalid: $reason."
    }
}

function Get-LocalEndpoint {
    param([int]$Port)
    return "https://127.0.0.1:$Port"
}

# Select the registration mode from the switches: launch, local, or explicit.
# Throws for a conflicting combination so the caller fails before any build.
function Resolve-RegistrationMode {
    param(
        [string]$SidecarLaunchExecutable,
        [string]$TransportEndpoint,
        [string]$TokenFile,
        [switch]$PortSupplied
    )
    if (-not [string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)) {
        if (-not [string]::IsNullOrEmpty($TransportEndpoint)) {
            throw "-SidecarLaunchExecutable and -TransportEndpoint are mutually exclusive; launch mode derives the endpoint from a host-chosen loopback port."
        }
        if ($PortSupplied) {
            throw "-Port is not used in launch mode; the host chooses a free loopback port."
        }
        if (-not [string]::IsNullOrEmpty($TokenFile)) {
            throw "-TokenFile is not accepted in launch mode; the host mints the token at each spawn."
        }
        return [pscustomobject]@{ Mode = 'launch' }
    }
    if (-not [string]::IsNullOrEmpty($TransportEndpoint)) {
        return [pscustomobject]@{ Mode = 'explicit' }
    }
    if (-not [string]::IsNullOrEmpty($TokenFile)) {
        throw "-TokenFile is not accepted in local mode; the token is minted under %LOCALAPPDATA%\flex-odbc\local\$DriverName. Pass -TransportEndpoint with -TokenFile for an explicit deployment."
    }
    return [pscustomobject]@{ Mode = 'local' }
}

# Validate a -SidecarLaunchExecutable path: absolute, existing, and a file.
# Mirrors sdk/src/config.rs validate_launch_path and returns the resolved path.
function Assert-LaunchExecutable {
    param([string]$Path)
    $value = $Path.Trim()
    if (-not [System.IO.Path]::IsPathRooted($value)) {
        throw "-SidecarLaunchExecutable must be an absolute path; got '$value'."
    }
    if (-not (Test-Path -LiteralPath $value)) {
        throw "-SidecarLaunchExecutable was not found: $value"
    }
    if (Test-Path -LiteralPath $value -PathType Container) {
        throw "-SidecarLaunchExecutable must be a file, not a directory: $value"
    }
    return (Resolve-Path -LiteralPath $value).Path
}

# Return $null when the optional launch arguments are usable, else a reason.
# Mirrors sdk/src/config.rs validate_launch_args: the host owns the loopback
# bind address and the per-spawn port, so the arguments must not name either.
function Test-LaunchArguments {
    param([string]$Arguments)
    if ([string]::IsNullOrWhiteSpace($Arguments)) {
        return $null
    }
    if ($Arguments.Contains('{port}')) {
        return 'the host supplies the port; remove the {port} placeholder'
    }
    foreach ($token in ($Arguments -split '\s+')) {
        if ($token -eq '--bind' -or $token -eq '-bind' -or
            $token.StartsWith('--bind=') -or $token.StartsWith('-bind=')) {
            return 'the host supplies --bind 127.0.0.1:<port>; remove the bind option'
        }
    }
    return $null
}

# Parse a launch timeout: decimal milliseconds, empty is $Default, 0 is allowed.
# Mirrors sdk/src/config.rs parse_launch_timeout.
function ConvertTo-LaunchTimeoutMilliseconds {
    param(
        [string]$Text,
        [string]$Property,
        [uint64]$Default
    )
    $trimmed = if ($null -eq $Text) { '' } else { $Text.Trim() }
    if ([string]::IsNullOrEmpty($trimmed)) {
        return $Default
    }
    $millis = [uint64]0
    if (-not [uint64]::TryParse($trimmed, [ref]$millis)) {
        throw "-$Property '$trimmed' is not a decimal millisecond count (0 disables it)."
    }
    return $millis
}

# Compose the launch checks in order and return the normalized configuration.
function Assert-LaunchConfiguration {
    param(
        [string]$SidecarLaunchExecutable,
        [string]$SidecarLaunchArgs,
        [string]$SidecarLaunchTimeoutMs,
        [string]$SidecarIdleTimeoutMs
    )
    $executable = Assert-LaunchExecutable -Path $SidecarLaunchExecutable
    $reason = Test-LaunchArguments -Arguments $SidecarLaunchArgs
    if ($reason) {
        throw "-SidecarLaunchArgs is unusable: $reason."
    }
    $launchTimeout = ConvertTo-LaunchTimeoutMilliseconds -Text $SidecarLaunchTimeoutMs `
        -Property 'SidecarLaunchTimeoutMs' -Default ([uint64]10000)
    $idleTimeout = ConvertTo-LaunchTimeoutMilliseconds -Text $SidecarIdleTimeoutMs `
        -Property 'SidecarIdleTimeoutMs' -Default ([uint64]300000)
    return [pscustomobject]@{
        Executable      = $executable
        Args            = $SidecarLaunchArgs
        LaunchTimeoutMs = $launchTimeout
        IdleTimeoutMs   = $idleTimeout
    }
}

function Get-LocalStateDirectory {
    param([string]$DriverName)
    $base = $env:LOCALAPPDATA
    if ([string]::IsNullOrWhiteSpace($base)) {
        throw "local -Register needs LOCALAPPDATA to hold the minted TLS material; pass -TransportEndpoint with -TokenFile instead."
    }
    return Join-Path $base (Join-Path 'flex-odbc\local' $DriverName)
}

# Remove inherited access and leave full control for the current user only.
function Protect-LocalSecret {
    param([string]$Path)
    $owner = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
    & icacls $Path /inheritance:r /grant:r "${owner}:F" | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "icacls failed to restrict $Path to the current user (exit code $LASTEXITCODE)."
    }
}

# Mint a self-signed server certificate for localhost/127.0.0.1 and its
# unencrypted PKCS#8 key.
function New-SelfSignedServerCertificate {
    param(
        [string]$CertificatePath,
        [string]$KeyPath,
        [DateTimeOffset]$NotBefore = [DateTimeOffset]::UtcNow.AddMinutes(-5),
        [DateTimeOffset]$NotAfter = [DateTimeOffset]::UtcNow.AddDays(825)
    )
    $rsa = [System.Security.Cryptography.RSA]::Create(2048)
    try {
        $request = [System.Security.Cryptography.X509Certificates.CertificateRequest]::new(
            'CN=localhost',
            $rsa,
            [System.Security.Cryptography.HashAlgorithmName]::SHA256,
            [System.Security.Cryptography.RSASignaturePadding]::Pkcs1)
        $sans = [System.Security.Cryptography.X509Certificates.SubjectAlternativeNameBuilder]::new()
        $sans.AddDnsName('localhost')
        $sans.AddIpAddress([System.Net.IPAddress]::Parse('127.0.0.1'))
        $request.CertificateExtensions.Add($sans.Build()) | Out-Null
        $request.CertificateExtensions.Add(
            [System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension]::new($false, $false, 0, $true)) | Out-Null
        $usages = [System.Security.Cryptography.OidCollection]::new()
        $usages.Add([System.Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.1')) | Out-Null
        $request.CertificateExtensions.Add(
            [System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($usages, $false)) | Out-Null
        $certificate = $request.CreateSelfSigned($NotBefore, $NotAfter)
        try {
            [IO.File]::WriteAllText($CertificatePath, $certificate.ExportCertificatePem())
            [IO.File]::WriteAllText($KeyPath, $rsa.ExportPkcs8PrivateKeyPem())
        }
        finally {
            $certificate.Dispose()
        }
    }
    finally {
        $rsa.Dispose()
    }
}

# Load the public certificate from a PEM file. Decoding the PEM block avoids
# PowerShell's string-optional binding on CreateFromPemFile.
function Read-PublicCertificate {
    param([string]$Path)
    $text = [IO.File]::ReadAllText($Path)
    $match = [regex]::Match(
        $text,
        '-----BEGIN CERTIFICATE-----(?<body>.*?)-----END CERTIFICATE-----',
        [Text.RegularExpressions.RegexOptions]::Singleline)
    if (-not $match.Success) {
        throw "no certificate PEM block in $Path"
    }
    $der = [Convert]::FromBase64String(($match.Groups['body'].Value -replace '\s', ''))
    return [System.Security.Cryptography.X509Certificates.X509Certificate2]::new($der)
}

# Mint or reuse the certificate, key, and token in one state directory.
function Initialize-LocalMaterial {
    param([string]$StateDirectory)
    New-Item -ItemType Directory -Force -Path $StateDirectory | Out-Null
    $certPath = Join-Path $StateDirectory 'server-cert.pem'
    $keyPath = Join-Path $StateDirectory 'server-key.pem'
    $tokenPath = Join-Path $StateDirectory 'token.txt'

    $certificate = $null
    $certMinted = $false
    if ((Test-Path -LiteralPath $certPath) -and (Test-Path -LiteralPath $keyPath)) {
        try {
            $certificate = Read-PublicCertificate -Path $certPath
        }
        catch {
            $certificate = $null
        }
    }
    if (-not ($certificate -and $certificate.NotAfter -gt [DateTime]::Now.AddDays(1))) {
        if ($certificate) {
            $certificate.Dispose()
            $certificate = $null
        }
        New-SelfSignedServerCertificate -CertificatePath $certPath -KeyPath $keyPath
        $certificate = Read-PublicCertificate -Path $certPath
        $certMinted = $true
    }
    Protect-LocalSecret -Path $keyPath

    $token = $null
    if (Test-Path -LiteralPath $tokenPath) {
        $token = [IO.File]::ReadAllText($tokenPath).Trim()
    }
    $tokenMinted = [string]::IsNullOrEmpty($token)
    if ($tokenMinted) {
        $token = [Convert]::ToBase64String([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
        [IO.File]::WriteAllText($tokenPath, $token)
    }
    Protect-LocalSecret -Path $tokenPath

    try {
        return [pscustomobject]@{
            StateDirectory = $StateDirectory
            CertPath       = $certPath
            KeyPath        = $keyPath
            TokenPath      = $tokenPath
            Token          = $token
            Thumbprint     = $certificate.Thumbprint
            NotAfter       = $certificate.NotAfter
            CertMinted     = $certMinted
            TokenMinted    = $tokenMinted
        }
    }
    finally {
        $certificate.Dispose()
    }
}

# Import the public certificate into the per-user root store, which is where
# rustls-native-certs 0.8.5 reads Windows trust roots.
function Add-LocalTrustedCertificate {
    param([string]$CertificatePath, [string]$Thumbprint)
    $storePath = "Cert:\CurrentUser\Root\$Thumbprint"
    if (Test-Path -LiteralPath $storePath) {
        Write-Host "  Certificate already trusted in Cert:\CurrentUser\Root (thumbprint $Thumbprint)."
    }
    else {
        Import-Certificate -FilePath $CertificatePath -CertStoreLocation 'Cert:\CurrentUser\Root' | Out-Null
        Write-Host "  Imported the certificate into Cert:\CurrentUser\Root (thumbprint $Thumbprint)."
    }
    Write-Host "  Remove it with: Get-ChildItem '$storePath' | Remove-Item"
}

function Initialize-LocalDeployment {
    param(
        [string]$DriverName,
        [int]$Port,
        [switch]$NoTrustStore
    )
    $stateDirectory = Get-LocalStateDirectory -DriverName $DriverName
    $material = Initialize-LocalMaterial -StateDirectory $stateDirectory
    Write-Host "Local TLS material: $stateDirectory" -ForegroundColor Cyan
    if ($material.CertMinted) {
        Write-Host "  Minted a new self-signed server certificate (thumbprint $($material.Thumbprint))."
    }
    else {
        Write-Host "  Reused the existing server certificate (thumbprint $($material.Thumbprint))."
    }
    if ($material.TokenMinted) {
        Write-Host "  Minted a new bearer token."
    }
    else {
        Write-Host "  Reused the existing bearer token."
    }
    if ($NoTrustStore) {
        Write-Warning "The sidecar will not be trusted until the certificate is imported into Cert:\CurrentUser\Root."
        Write-Host "  Import it manually with:"
        Write-Host "    Import-Certificate -FilePath '$($material.CertPath)' -CertStoreLocation 'Cert:\CurrentUser\Root'"
    }
    else {
        Add-LocalTrustedCertificate -CertificatePath $material.CertPath -Thumbprint $material.Thumbprint
    }
    return [pscustomobject]@{
        StateDirectory = $stateDirectory
        CertPath       = $material.CertPath
        KeyPath        = $material.KeyPath
        TokenPath      = $material.TokenPath
        Endpoint       = Get-LocalEndpoint -Port $Port
        TlsServerName  = ''
        Thumbprint     = $material.Thumbprint
    }
}

# Resolve the endpoint, server name, token file, and sample-data path that the
# registration writes. Launch mode writes no material: the host mints the token
# and server certificate at each spawn (ADR 0021 decision 9). Local mode
# provisions material; explicit mode passes the supplied values through.
function Resolve-Registration {
    param(
        [switch]$LocalMode,
        [switch]$LaunchMode,
        [string]$DriverName,
        [int]$Port,
        [switch]$NoTrustStore,
        [string]$TransportEndpoint,
        [string]$TlsServerName,
        [string]$TokenFile,
        [string]$RepoRoot,
        [string]$SampleData,
        [string]$SidecarLaunchExecutable,
        [string]$SidecarLaunchArgs,
        [uint64]$SidecarLaunchTimeoutMs,
        [uint64]$SidecarIdleTimeoutMs
    )
    if ($LaunchMode) {
        if ($SampleData) {
            if (-not (Test-Path -LiteralPath $SampleData)) {
                throw "-SampleData was not found: $SampleData"
            }
            $sample = (Resolve-Path -LiteralPath $SampleData).Path
        }
        else {
            $sample = Join-Path $RepoRoot 'test-data'
        }

        Write-Host ""
        Write-Host "Launch mode: the host starts the sidecar at the first environment allocation." -ForegroundColor Cyan
        Write-Host "  Sidecar: $SidecarLaunchExecutable"
        Write-Host "  Launch args: $SidecarLaunchArgs"
        Write-Host "  Readiness timeout: $SidecarLaunchTimeoutMs ms; idle stop: $SidecarIdleTimeoutMs ms"

        return [pscustomobject]@{
            TransportEndpoint      = ''
            TlsServerName          = ''
            TokenFile              = ''
            SampleData             = $sample
            SidecarLaunchExecutable = $SidecarLaunchExecutable
            SidecarLaunchArgs      = $SidecarLaunchArgs
            SidecarLaunchTimeoutMs = $SidecarLaunchTimeoutMs
            SidecarIdleTimeoutMs   = $SidecarIdleTimeoutMs
        }
    }

    if (-not $LocalMode) {
        # Explicit mode keeps the original default: an omitted -SampleData
        # registers the repository test-data directory.
        $sample = if ($SampleData) { $SampleData } else { Join-Path $RepoRoot 'test-data' }
        return [pscustomobject]@{
            TransportEndpoint = $TransportEndpoint
            TlsServerName     = $TlsServerName
            TokenFile         = $TokenFile
            SampleData        = $sample
        }
    }

    $deployment = Initialize-LocalDeployment -DriverName $DriverName -Port $Port -NoTrustStore:$NoTrustStore
    if ($SampleData) {
        if (-not (Test-Path -LiteralPath $SampleData)) {
            throw "-SampleData was not found: $SampleData"
        }
        $sample = (Resolve-Path -LiteralPath $SampleData).Path
    }
    else {
        $sample = Join-Path $RepoRoot 'test-data'
    }

    Write-Host ""
    Write-Host "Run the sample sidecar and keep it running while connecting:" -ForegroundColor Cyan
    Write-Host "  `$env:FLEX_ODBC_SAMPLE_DATA = '$sample'"
    $sidecar = Join-Path $RepoRoot 'target\debug\rust-sidecar.exe'
    Write-Host "  `"$sidecar`" --tls-cert `"$($deployment.CertPath)`" --tls-key `"$($deployment.KeyPath)`" --token-file `"$($deployment.TokenPath)`" --bind 127.0.0.1:$Port"

    return [pscustomobject]@{
        TransportEndpoint = $deployment.Endpoint
        TlsServerName     = ''
        TokenFile         = $deployment.TokenPath
        SampleData        = $sample
    }
}

# Build the driver-key values for one registration mode. Launch mode writes the
# SidecarLaunch* values and ProtocolType, and no transport value or token file
# because the host owns that material (ADR 0021 decision 9); non-launch mode
# writes the transport values. Pure: it reads no registry, file, or store.
function New-DriverValueMap {
    param(
        [string]$DriverDll,
        [string]$SetupDll,
        [string]$SetupSchema,
        [string]$TlsServerName,
        [string]$TokenFile,
        [string]$TransportEndpoint,
        [string]$TransportTlsCert = '',
        [string]$TransportTlsKey = '',
        [string]$TransportIdleTimeoutMs = '',
        [string]$SidecarLaunchExecutable,
        [string]$SidecarLaunchArgs,
        [uint64]$SidecarLaunchTimeoutMs,
        [uint64]$SidecarIdleTimeoutMs
    )
    $values = [ordered]@{
        Driver                 = $DriverDll
        Setup                  = $SetupDll
        APILevel               = '1'
        ConnectFunctions       = 'YYN'
        DriverODBCVer          = '03.50'
        FileUsage              = '0'
        SQLLevel               = '0'
        SetupSchema            = $SetupSchema
        ProtocolType           = 'protobuf'
    }
    if (-not [string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)) {
        $values['SidecarLaunchExecutable'] = $SidecarLaunchExecutable
        if (-not [string]::IsNullOrWhiteSpace($SidecarLaunchArgs)) {
            $values['SidecarLaunchArgs'] = $SidecarLaunchArgs
        }
        $values['SidecarLaunchTimeoutMs'] = [string]$SidecarLaunchTimeoutMs
        $values['SidecarIdleTimeoutMs'] = [string]$SidecarIdleTimeoutMs
    }
    else {
        if (-not [string]::IsNullOrWhiteSpace($TlsServerName)) {
            $values['TransportTlsServerName'] = $TlsServerName
        }
        $values['TransportTokenFile'] = $TokenFile
        $values['TransportEndpoint'] = $TransportEndpoint
        if (-not [string]::IsNullOrWhiteSpace($TransportTlsCert)) {
            $values['TransportTlsCert'] = $TransportTlsCert
        }
        if (-not [string]::IsNullOrWhiteSpace($TransportTlsKey)) {
            $values['TransportTlsKey'] = $TransportTlsKey
        }
        if (-not [string]::IsNullOrWhiteSpace($TransportIdleTimeoutMs)) {
            $values['TransportIdleTimeoutMs'] = $TransportIdleTimeoutMs
        }
    }
    return $values
}

# The stale names a registration removes. Launch mode also drops the transport
# values so the key states exactly one mode; the other modes drop a stale launch
# configuration.
function Get-DriverValueRemovals {
    param([switch]$LaunchMode)
    $common = @(
        'SidecarCommand', 'TransportType', 'IpcTimeoutMs', 'TransportTlsCa', 'SidecarLaunch',
        'TransportTlsServerName', 'TransportIdleTimeoutMs', 'TransportMaxCallMs'
    )
    if ($LaunchMode) {
        return @($common + @(
                'TransportEndpoint', 'TransportTokenFile',
                'TransportTlsCert', 'TransportTlsKey'
            ))
    }
    return @($common + @('SidecarLaunchExecutable', 'SidecarLaunchArgs', 'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs'))
}

function Add-SelfTestResult {
    param($Results, [string]$Name, [bool]$Pass, [string]$Detail = '')
    $status = if ($Pass) { 'pass' } else { 'fail' }
    $Results.Add([pscustomobject]@{ Name = $Name; Status = $status; Detail = $Detail })
}

# Unprivileged self-test: mints material in a temporary directory, validates
# it, and asserts the real trust store and ODBC registry tree are untouched.
function Invoke-BuildSdkSelfTest {
    $results = [System.Collections.Generic.List[object]]::new()
    $rootBefore = @(Get-ChildItem -LiteralPath 'Cert:\CurrentUser\Root' -ErrorAction SilentlyContinue).Count
    $odbcBefore = @(Get-ChildItem -LiteralPath 'HKCU:\SOFTWARE\ODBC' -ErrorAction SilentlyContinue |
        ForEach-Object { $_.Name }) -join '|'
    $tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-build-sdk-selftest-" + [guid]::NewGuid().ToString('N'))
    $mintDir = Join-Path $tempRoot 'mint'
    try {
        try {
            $material = Initialize-LocalMaterial -StateDirectory $mintDir
            $failures = [System.Collections.Generic.List[string]]::new()
            foreach ($path in @($material.CertPath, $material.KeyPath, $material.TokenPath)) {
                if (-not (Test-Path -LiteralPath $path)) { $failures.Add("missing $path") }
            }
            $certificate = Read-PublicCertificate -Path $material.CertPath
            try {
                $sanExtension = $certificate.Extensions |
                    Where-Object { $_.Oid.Value -eq '2.5.29.17' } | Select-Object -First 1
                if (-not $sanExtension) {
                    $failures.Add('missing SAN extension')
                }
                else {
                    $san = [System.Security.Cryptography.X509Certificates.X509SubjectAlternativeNameExtension]::new($sanExtension.RawData, $sanExtension.Critical)
                    $dns = @($san.EnumerateDnsNames())
                    $ips = @($san.EnumerateIpAddresses() | ForEach-Object { $_.ToString() })
                    if ($dns -notcontains 'localhost') { $failures.Add('SAN lacks DNS:localhost') }
                    if ($ips -notcontains '127.0.0.1') { $failures.Add('SAN lacks IP:127.0.0.1') }
                }
                $bcExtension = $certificate.Extensions |
                    Where-Object { $_.Oid.Value -eq '2.5.29.19' } | Select-Object -First 1
                if (-not $bcExtension) {
                    $failures.Add('missing BasicConstraints extension')
                }
                else {
                    $constraints = [System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension]::new($bcExtension.RawData, $bcExtension.Critical)
                    if ($constraints.CertificateAuthority) { $failures.Add('BasicConstraints CA=true') }
                }
                $ekuExtension = $certificate.Extensions |
                    Where-Object { $_.Oid.Value -eq '2.5.29.37' } | Select-Object -First 1
                if (-not $ekuExtension) {
                    $failures.Add('missing EKU extension')
                }
                else {
                    $usages = [System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($ekuExtension.RawData, $ekuExtension.Critical)
                    if (@($usages.EnhancedKeyUsages | ForEach-Object { $_.Value }) -notcontains '1.3.6.1.5.5.7.3.1') {
                        $failures.Add('EKU lacks serverAuth')
                    }
                }
            }
            finally {
                $certificate.Dispose()
            }
            $keyText = [IO.File]::ReadAllText($material.KeyPath)
            if (-not $keyText.StartsWith('-----BEGIN PRIVATE KEY-----')) { $failures.Add('key is not PKCS#8 PEM') }
            $tokenBytes = [Convert]::FromBase64String(([IO.File]::ReadAllText($material.TokenPath)).Trim())
            if ($tokenBytes.Length -ne 32) { $failures.Add("token is $($tokenBytes.Length) bytes, not 32") }
            if ($failures.Count -eq 0) {
                Add-SelfTestResult -Results $results -Name 'material-mint' -Pass $true
            }
            else {
                Add-SelfTestResult -Results $results -Name 'material-mint' -Pass $false -Detail ($failures -join '; ')
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'material-mint' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $first = Initialize-LocalMaterial -StateDirectory $mintDir
            $second = Initialize-LocalMaterial -StateDirectory $mintDir
            $detail = $null
            if ($first.Thumbprint -ne $second.Thumbprint) { $detail = 'the certificate thumbprint changed' }
            elseif ($first.Token -ne $second.Token) { $detail = 'the token changed' }
            elseif ($second.CertMinted) { $detail = 'the certificate was reminted' }
            elseif ($second.TokenMinted) { $detail = 'the token was reminted' }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'material-reuse' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'material-reuse' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'material-reuse' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $expiryDir = Join-Path $tempRoot 'expiry'
            New-Item -ItemType Directory -Force -Path $expiryDir | Out-Null
            $expiredCertPath = Join-Path $expiryDir 'server-cert.pem'
            $expiredKeyPath = Join-Path $expiryDir 'server-key.pem'
            New-SelfSignedServerCertificate -CertificatePath $expiredCertPath -KeyPath $expiredKeyPath `
                -NotBefore ([DateTimeOffset]::UtcNow.AddDays(-10)) -NotAfter ([DateTimeOffset]::UtcNow.AddDays(-1))
            $expired = Read-PublicCertificate -Path $expiredCertPath
            try {
                $expiredThumbprint = $expired.Thumbprint
            }
            finally {
                $expired.Dispose()
            }
            $renewed = Initialize-LocalMaterial -StateDirectory $expiryDir
            $detail = $null
            if ($renewed.Thumbprint -eq $expiredThumbprint) { $detail = 'the expired certificate was reused' }
            elseif ($renewed.NotAfter -le [DateTime]::Now) { $detail = 'the reminted certificate is already expired' }
            elseif (-not $renewed.CertMinted) { $detail = 'the certificate was not reminted' }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'material-expiry' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'material-expiry' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'material-expiry' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $tokenDir = Join-Path $tempRoot 'token'
            $firstToken = Initialize-LocalMaterial -StateDirectory $tokenDir
            Remove-Item -LiteralPath $firstToken.TokenPath -Force
            $secondToken = Initialize-LocalMaterial -StateDirectory $tokenDir
            $thirdToken = Initialize-LocalMaterial -StateDirectory $tokenDir
            $detail = $null
            if ($secondToken.Token -eq $firstToken.Token) { $detail = 'a new token was not minted' }
            elseif (-not $secondToken.TokenMinted) { $detail = 'TokenMinted was false after minting' }
            elseif ($thirdToken.Token -ne $secondToken.Token) { $detail = 'the token changed on the next run' }
            elseif ($thirdToken.TokenMinted) { $detail = 'the token was reminted' }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'token-reuse' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'token-reuse' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'token-reuse' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            if ((Get-LocalEndpoint -Port 8443) -ne 'https://127.0.0.1:8443') {
                $detail = 'the local endpoint is not https://127.0.0.1:<port>'
            }
            foreach ($badPort in @(0, 65536)) {
                if (-not $detail) {
                    try {
                        Assert-LocalPort -Port $badPort
                        $detail = "local port $badPort was accepted"
                    }
                    catch {
                    }
                }
            }
            if (-not $detail -and -not (Test-TransportEndpoint -Endpoint 'https://127.0.0.1:abc')) {
                $detail = 'a non-numeric port was accepted'
            }
            foreach ($good in @('https://127.0.0.1:8443', 'https://host:1234')) {
                if (-not $detail) {
                    $reason = Test-TransportEndpoint -Endpoint $good
                    if ($reason) { $detail = "rejected $good ($reason)" }
                }
            }
            foreach ($bad in @('http://127.0.0.1:8443', 'https://', 'https://host:0', 'https://host:65536', 'https://host:99999', 'ftp://host')) {
                if (-not $detail -and -not (Test-TransportEndpoint -Endpoint $bad)) {
                    $detail = "accepted $bad"
                }
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'endpoint-parse' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'endpoint-parse' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'endpoint-parse' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            foreach ($good in @('flex-odbc', 'flex odbc', 'flex.odbc')) {
                try {
                    Assert-DriverName -DriverName $good
                }
                catch {
                    $detail = "rejected '$good'"
                    break
                }
            }
            if (-not $detail) {
                foreach ($bad in @('', '.', '..', 'a/b', 'a\b', 'a:b', 'a*b', 'a?b', 'a|b')) {
                    $accepted = $true
                    try {
                        Assert-DriverName -DriverName $bad
                    }
                    catch {
                        $accepted = $false
                    }
                    if ($accepted) {
                        $detail = "accepted '$bad'"
                        break
                    }
                }
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'drivername-validation' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'drivername-validation' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'drivername-validation' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            foreach ($bad in @(
                    '--bind 127.0.0.1:8443', '--bind=127.0.0.1:8443', '-bind localhost:8443',
                    '--flag --bind', '--flag {port}'
                )) {
                if ($detail) { break }
                $reason = Test-LaunchArguments -Arguments $bad
                if (-not $reason) { $detail = "accepted launch args '$bad'" }
            }
            foreach ($good in @('', '   ', '--flag "a b"', '-jar "C:\sidecar.jar"')) {
                if ($detail) { break }
                $reason = Test-LaunchArguments -Arguments $good
                if ($reason) { $detail = "rejected '$good' ($reason)" }
            }
            if (-not $detail) {
                $sidecar = Join-Path $tempRoot 'launch-sidecar.exe'
                [IO.File]::WriteAllText($sidecar, '')
                $resolved = Assert-LaunchExecutable -Path $sidecar
                if ($resolved -ne $sidecar) { $detail = "Assert-LaunchExecutable returned '$resolved'" }
            }
            foreach ($bad in @('relative\sidecar.exe', (Join-Path $tempRoot 'missing.exe'), $tempRoot)) {
                if ($detail) { break }
                $accepted = $true
                try {
                    Assert-LaunchExecutable -Path $bad | Out-Null
                }
                catch {
                    $accepted = $false
                }
                if ($accepted) { $detail = "accepted launch executable '$bad'" }
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'launch-inputs' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'launch-inputs' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'launch-inputs' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $accepted = $true
            try {
                Resolve-RegistrationMode -SidecarLaunchExecutable 'C:\sidecar.exe' `
                    -TransportEndpoint 'https://127.0.0.1:8443' -TokenFile '' -PortSupplied:$false | Out-Null
            }
            catch {
                $accepted = $false
            }
            if ($accepted) { $detail = '-TransportEndpoint was accepted with -SidecarLaunchExecutable' }
            if (-not $detail) {
                $accepted = $true
                try {
                    Resolve-RegistrationMode -SidecarLaunchExecutable 'C:\sidecar.exe' `
                        -TransportEndpoint '' -TokenFile '' -PortSupplied:$true | Out-Null
                }
                catch {
                    $accepted = $false
                }
                if ($accepted) { $detail = '-Port was accepted with -SidecarLaunchExecutable' }
            }
            if (-not $detail) {
                $accepted = $true
                try {
                    Resolve-RegistrationMode -SidecarLaunchExecutable 'C:\sidecar.exe' `
                        -TransportEndpoint '' -TokenFile 'C:\token.txt' -PortSupplied:$false | Out-Null
                }
                catch {
                    $accepted = $false
                }
                if ($accepted) { $detail = '-TokenFile was accepted with -SidecarLaunchExecutable' }
            }
            if (-not $detail) {
                $accepted = $true
                try {
                    Resolve-RegistrationMode -SidecarLaunchExecutable '' `
                        -TransportEndpoint '' -TokenFile 'C:\token.txt' -PortSupplied:$false | Out-Null
                }
                catch {
                    $accepted = $false
                }
                if ($accepted) { $detail = '-TokenFile was accepted in local mode' }
            }
            if (-not $detail) {
                $mode = (Resolve-RegistrationMode -SidecarLaunchExecutable 'C:\sidecar.exe' `
                    -TransportEndpoint '' -TokenFile '' -PortSupplied:$false).Mode
                if ($mode -ne 'launch') { $detail = "launch mode resolved as '$mode'" }
            }
            if (-not $detail) {
                $mode = (Resolve-RegistrationMode -SidecarLaunchExecutable '' `
                    -TransportEndpoint '' -TokenFile '' -PortSupplied:$false).Mode
                if ($mode -ne 'local') { $detail = "local mode resolved as '$mode'" }
            }
            if (-not $detail) {
                $mode = (Resolve-RegistrationMode -SidecarLaunchExecutable '' `
                    -TransportEndpoint 'https://127.0.0.1:8443' -TokenFile 'C:\token.txt' -PortSupplied:$false).Mode
                if ($mode -ne 'explicit') { $detail = "explicit mode resolved as '$mode'" }
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'launch-mode-conflicts' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'launch-mode-conflicts' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'launch-mode-conflicts' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $valid = @(
                @{ Text = '10000'; Expected = [uint64]10000 },
                @{ Text = '0'; Expected = [uint64]0 },
                @{ Text = ''; Expected = [uint64]10000 },
                @{ Text = ' 250 '; Expected = [uint64]250 }
            )
            foreach ($case in $valid) {
                if ($detail) { break }
                $actual = ConvertTo-LaunchTimeoutMilliseconds -Text $case.Text `
                    -Property 'SidecarLaunchTimeoutMs' -Default ([uint64]10000)
                if ($actual -ne $case.Expected) { $detail = "'$($case.Text)' parsed as $actual" }
            }
            if (-not $detail) {
                $actual = ConvertTo-LaunchTimeoutMilliseconds -Text '300000' `
                    -Property 'SidecarIdleTimeoutMs' -Default ([uint64]300000)
                if ($actual -ne [uint64]300000) { $detail = "the idle default parsed as $actual" }
            }
            foreach ($bad in @('abc', '-1', '1.5', '0x10', '18446744073709551616')) {
                if ($detail) { break }
                $accepted = $true
                try {
                    ConvertTo-LaunchTimeoutMilliseconds -Text $bad `
                        -Property 'SidecarLaunchTimeoutMs' -Default ([uint64]10000) | Out-Null
                }
                catch {
                    $accepted = $false
                }
                if ($accepted) { $detail = "accepted timeout '$bad'" }
            }
            if (-not $detail) {
                $message = $null
                try {
                    ConvertTo-LaunchTimeoutMilliseconds -Text 'abc' `
                        -Property 'SidecarIdleTimeoutMs' -Default ([uint64]300000) | Out-Null
                }
                catch {
                    $message = $_.Exception.Message
                }
                if (-not $message -or -not $message.Contains('SidecarIdleTimeoutMs')) {
                    $detail = 'the timeout error does not name its property'
                }
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'launch-timeout-parse' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'launch-timeout-parse' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'launch-timeout-parse' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $template = '--tls-cert "{cert}" --tls-key "{key}" --token-file "{token}"'
            $registration = Resolve-Registration -LaunchMode -DriverName 'selftest' -Port 0 `
                -RepoRoot $tempRoot -SampleData $tempRoot -SidecarLaunchExecutable 'C:\sidecar.exe' `
                -SidecarLaunchArgs $template -SidecarLaunchTimeoutMs ([uint64]10000) `
                -SidecarIdleTimeoutMs ([uint64]300000) -NoTrustStore
            if ($registration.SidecarLaunchArgs -ne $template) {
                $detail = "the template changed to '$($registration.SidecarLaunchArgs)'"
            }
            elseif ($registration.SidecarLaunchExecutable -ne 'C:\sidecar.exe') {
                $detail = "the executable changed to '$($registration.SidecarLaunchExecutable)'"
            }
            elseif ($registration.TransportEndpoint -ne '' -or $registration.TokenFile -ne '' -or
                $registration.TlsServerName -ne '') {
                $detail = 'launch mode returned transport values'
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'launch-args-are-verbatim' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'launch-args-are-verbatim' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'launch-args-are-verbatim' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $launchNames = @('SidecarLaunchExecutable', 'SidecarLaunchArgs', 'SidecarLaunchTimeoutMs', 'SidecarIdleTimeoutMs')
            $plainMap = New-DriverValueMap -DriverDll 'flex_odbc.dll' -SetupDll 'flex_odbc_setup.dll' `
                -SetupSchema 'setup-schema.json' -TlsServerName '' -TokenFile 'C:\token.txt' `
                -TransportEndpoint 'https://127.0.0.1:8443' -SidecarLaunchExecutable '' -SidecarLaunchArgs '' `
                -SidecarLaunchTimeoutMs ([uint64]10000) -SidecarIdleTimeoutMs ([uint64]300000)
            foreach ($name in $launchNames) {
                if ($detail) { break }
                if ($plainMap.Contains($name)) { $detail = "the non-launch map contains $name" }
            }
            if (-not $detail -and -not $plainMap.Contains('TransportEndpoint')) {
                $detail = 'the non-launch map lacks TransportEndpoint'
            }
            if (-not $detail -and $plainMap['TransportTokenFile'] -ne 'C:\token.txt') {
                $detail = 'the non-launch map lacks TransportTokenFile'
            }
            if (-not $detail -and $plainMap.Contains('TransportTlsServerName')) {
                $detail = 'the non-launch map writes TransportTlsServerName when it is empty'
            }
            if (-not $detail) {
                $namedMap = New-DriverValueMap -DriverDll 'flex_odbc.dll' -SetupDll 'flex_odbc_setup.dll' `
                    -SetupSchema 'setup-schema.json' -TlsServerName 'sidecar.example' -TokenFile 'C:\token.txt' `
                    -TransportEndpoint 'https://127.0.0.1:8443' -SidecarLaunchExecutable '' -SidecarLaunchArgs '' `
                    -SidecarLaunchTimeoutMs ([uint64]10000) -SidecarIdleTimeoutMs ([uint64]300000)
                if ($namedMap['TransportTlsServerName'] -ne 'sidecar.example') {
                    $detail = 'the non-launch map lacks an explicit TransportTlsServerName'
                }
            }
            if (-not $detail) {
                $removals = @(Get-DriverValueRemovals -LaunchMode:$false)
                foreach ($name in $launchNames) {
                    if ($detail) { break }
                    if ($removals -notcontains $name) { $detail = "the non-launch removals lack $name" }
                }
                if (-not $detail -and $removals -notcontains 'SidecarLaunch') {
                    $detail = 'the non-launch removals lack the retired SidecarLaunch'
                }
            }
            if (-not $detail) {
                $launchMap = New-DriverValueMap -DriverDll 'flex_odbc.dll' -SetupDll 'flex_odbc_setup.dll' `
                    -SetupSchema 'setup-schema.json' -TlsServerName 'localhost' -TokenFile 'C:\token.txt' `
                    -TransportEndpoint '' -SidecarLaunchExecutable 'C:\sidecar.exe' `
                    -SidecarLaunchArgs '--flag' `
                    -SidecarLaunchTimeoutMs ([uint64]0) -SidecarIdleTimeoutMs ([uint64]300000)
                if ($launchMap.Contains('TransportEndpoint')) { $detail = 'the launch map contains TransportEndpoint' }
                elseif ($launchMap.Contains('TransportTokenFile')) { $detail = 'the launch map contains TransportTokenFile' }
                elseif ($launchMap.Contains('TransportTlsServerName')) { $detail = 'the launch map contains TransportTlsServerName' }
                elseif ($launchMap['ProtocolType'] -ne 'protobuf') { $detail = 'the launch map lacks ProtocolType=protobuf' }
                elseif ($launchMap['SidecarLaunchExecutable'] -ne 'C:\sidecar.exe') { $detail = 'the launch map lacks SidecarLaunchExecutable' }
                elseif ($launchMap['SidecarLaunchArgs'] -ne '--flag') { $detail = 'the launch map lacks SidecarLaunchArgs' }
                elseif ($launchMap['SidecarLaunchTimeoutMs'] -ne '0') { $detail = 'the launch timeout is not the decimal text 0' }
                elseif ($launchMap['SidecarIdleTimeoutMs'] -ne '300000') { $detail = 'the idle timeout is not the decimal text 300000' }
            }
            if (-not $detail) {
                $bareMap = New-DriverValueMap -DriverDll 'flex_odbc.dll' -SetupDll 'flex_odbc_setup.dll' `
                    -SetupSchema 'setup-schema.json' -TlsServerName '' -TokenFile '' `
                    -TransportEndpoint '' -SidecarLaunchExecutable 'C:\sidecar.exe' `
                    -SidecarLaunchArgs '' `
                    -SidecarLaunchTimeoutMs ([uint64]10000) -SidecarIdleTimeoutMs ([uint64]300000)
                if ($bareMap.Contains('SidecarLaunchArgs')) {
                    $detail = 'the launch map writes SidecarLaunchArgs when it is empty'
                }
            }
            if (-not $detail) {
                $launchRemovals = @(Get-DriverValueRemovals -LaunchMode:$true)
                foreach ($name in $launchNames) {
                    if ($detail) { break }
                    if ($launchRemovals -contains $name) { $detail = "launch mode removes $name" }
                }
                if (-not $detail -and $launchRemovals -notcontains 'SidecarLaunch') {
                    $detail = 'launch mode does not remove the retired SidecarLaunch'
                }
                if (-not $detail -and $launchRemovals -notcontains 'TransportEndpoint') {
                    $detail = 'launch mode does not remove a stale TransportEndpoint'
                }
                if (-not $detail -and $launchRemovals -notcontains 'TransportTokenFile') {
                    $detail = 'launch mode does not remove a stale TransportTokenFile'
                }
                foreach ($name in @('TransportTlsCert', 'TransportTlsKey', 'TransportIdleTimeoutMs', 'TransportMaxCallMs')) {
                    if ($detail) { break }
                    if ($launchRemovals -notcontains $name) {
                        $detail = "launch mode does not remove a stale $name"
                    }
                }
            }
            if ($detail) {
                Add-SelfTestResult -Results $results -Name 'launch-value-map' -Pass $false -Detail $detail
            }
            else {
                Add-SelfTestResult -Results $results -Name 'launch-value-map' -Pass $true
            }
        }
        catch {
            Add-SelfTestResult -Results $results -Name 'launch-value-map' -Pass $false -Detail $_.Exception.Message
        }
    }
    finally {
        if (Test-Path -LiteralPath $tempRoot) {
            Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    if (Test-Path -LiteralPath $tempRoot) {
        Add-SelfTestResult -Results $results -Name 'selftest-residue' -Pass $false `
            -Detail "the temporary directory $tempRoot survived cleanup"
    }

    try {
        $rootAfter = @(Get-ChildItem -LiteralPath 'Cert:\CurrentUser\Root' -ErrorAction SilentlyContinue).Count
        $odbcAfter = @(Get-ChildItem -LiteralPath 'HKCU:\SOFTWARE\ODBC' -ErrorAction SilentlyContinue |
            ForEach-Object { $_.Name }) -join '|'
        $detail = $null
        if ($rootAfter -ne $rootBefore) {
            $detail = "Cert:\CurrentUser\Root changed from $rootBefore to $rootAfter entries"
        }
        elseif ($odbcAfter -ne $odbcBefore) {
            $detail = 'HKCU:\SOFTWARE\ODBC changed'
        }
        if ($detail) {
            Add-SelfTestResult -Results $results -Name 'no-collateral' -Pass $false -Detail $detail
        }
        else {
            Add-SelfTestResult -Results $results -Name 'no-collateral' -Pass $true
        }
    }
    catch {
        Add-SelfTestResult -Results $results -Name 'no-collateral' -Pass $false -Detail $_.Exception.Message
    }

    return @($results)
}

function Register-Driver {
    param(
        [string]$DriverDll,
        [string]$SetupDll,
        [string]$SetupSchema,
        [string]$TransportEndpoint,
        [string]$TokenFile,
        [string]$TlsServerName = '',
        [string]$DriverName = 'flex-odbc',
        [string]$SampleData = '',
        [string]$DsnName = '',
        [string]$SidecarLaunchExecutable = '',
        [string]$SidecarLaunchArgs = '',
        [uint64]$SidecarLaunchTimeoutMs = 10000,
        [uint64]$SidecarIdleTimeoutMs = 300000,
        [switch]$NoTrustStore
    )

    $launchMode = -not [string]::IsNullOrWhiteSpace($SidecarLaunchExecutable)
    if ([string]::IsNullOrEmpty($DriverDll)) {
        throw "-Register needs the built driver DLL path."
    }
    if ([string]::IsNullOrEmpty($SetupDll)) {
        throw "-Register needs the built setup DLL path."
    }
    if ([string]::IsNullOrEmpty($SetupSchema)) {
        throw "-Register needs the staged setup schema path."
    }
    if (-not (Test-Path -LiteralPath $DriverDll -PathType Leaf)) {
        throw "the driver DLL was not found: $DriverDll"
    }
    if (-not (Test-Path -LiteralPath $SetupDll -PathType Leaf)) {
        throw "the setup DLL was not found: $SetupDll"
    }
    if (-not (Test-Path -LiteralPath $SetupSchema -PathType Leaf)) {
        throw "the setup schema was not found: $SetupSchema"
    }
    if (-not $launchMode) {
        if ([string]::IsNullOrEmpty($TransportEndpoint)) {
            throw "-Register requires -TransportEndpoint <https://host[:port]> for the TLS gRPC sidecar."
        }
        $endpointReason = Test-TransportEndpoint -Endpoint $TransportEndpoint
        if ($endpointReason) {
            throw "-TransportEndpoint '$TransportEndpoint' is invalid: $endpointReason."
        }
        if ([string]::IsNullOrEmpty($TokenFile)) {
            throw "-Register requires -TokenFile <PATH>; the sidecar needs a bearer token or client certificate."
        }
        if (-not (Test-Path -LiteralPath $TokenFile -PathType Leaf)) {
            throw "the token file was not found: $TokenFile"
        }
    }
    $DriverDll = (Resolve-Path -LiteralPath $DriverDll).Path
    $SetupDll = (Resolve-Path -LiteralPath $SetupDll).Path
    $SetupSchema = (Resolve-Path -LiteralPath $SetupSchema).Path
    if (-not $launchMode) {
        $TokenFile = (Resolve-Path -LiteralPath $TokenFile).Path
    }
    else {
        $TokenFile = ''
    }
    $launchExecutable = if ($launchMode) { Assert-LaunchExecutable -Path $SidecarLaunchExecutable } else { '' }

    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identity)
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        $arguments = @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath,
            '-RegisterOnly',
            '-DriverName', $DriverName,
            '-DriverDll', $DriverDll,
            '-SetupDll', $SetupDll,
            '-SetupSchema', $SetupSchema,
            '-TlsServerName', $TlsServerName
        )
        if ($launchMode) {
            # The elevated half receives the resolved executable, the verbatim
            # argument string, and the normalized timeouts. The host mints the
            # token and server certificate, so no material path crosses over.
            $arguments += @(
                '-SidecarLaunchExecutable', $launchExecutable,
                '-SidecarLaunchArgs', $SidecarLaunchArgs,
                '-SidecarLaunchTimeoutMs', [string]$SidecarLaunchTimeoutMs,
                '-SidecarIdleTimeoutMs', [string]$SidecarIdleTimeoutMs
            )
        }
        else {
            $arguments += @('-TransportEndpoint', $TransportEndpoint, '-TokenFile', $TokenFile)
        }
        if ($SampleData) { $arguments += @('-SampleData', $SampleData) }
        if ($DsnName) { $arguments += @('-DsnName', $DsnName) }
        if ($NoTrustStore -and -not $launchMode) { $arguments += '-NoTrustStore' }
        $quoted = $arguments | ForEach-Object {
            if ($_ -match '\s') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
        }
        $process = Start-Process -FilePath (Get-Command pwsh).Source -Verb RunAs `
            -ArgumentList $quoted -Wait -PassThru
        exit $process.ExitCode
    }

    $driverKey = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI\$DriverName"
    if (-not (Test-Path $driverKey)) {
        New-Item -Path $driverKey -Force | Out-Null
    }
    $values = New-DriverValueMap -DriverDll $DriverDll -SetupDll $SetupDll `
        -SetupSchema $SetupSchema -TlsServerName $TlsServerName -TokenFile $TokenFile `
        -TransportEndpoint $TransportEndpoint -SidecarLaunchExecutable $launchExecutable `
        -SidecarLaunchArgs $SidecarLaunchArgs `
        -SidecarLaunchTimeoutMs $SidecarLaunchTimeoutMs `
        -SidecarIdleTimeoutMs $SidecarIdleTimeoutMs
    # Stale pre-gRPC values make the key unusable (IM001) or point at a removed
    # transport. A mode change also removes the other mode's values, including
    # the TLS client identity pair in launch mode, so the key states exactly
    # one mode. Remove before writing so an explicit -TlsServerName survives.
    foreach ($stale in (Get-DriverValueRemovals -LaunchMode:$launchMode)) {
        Remove-ItemProperty -Path $driverKey -Name $stale -ErrorAction SilentlyContinue
    }
    foreach ($name in $values.Keys) {
        New-ItemProperty -Path $driverKey -Name $name -Value $values[$name] `
            -PropertyType String -Force | Out-Null
    }
    # A provider owns its own UI; the built sample has none, so use the schema dialog.
    Remove-ItemProperty -Path $driverKey -Name 'SetupProvider' -ErrorAction SilentlyContinue

    $driverListKey = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers'
    if (-not (Test-Path $driverListKey)) {
        New-Item -Path $driverListKey -Force | Out-Null
    }
    New-ItemProperty -Path $driverListKey -Name $DriverName -Value 'Installed' `
        -PropertyType String -Force | Out-Null

    if ($SampleData) {
        $samplePath = (Resolve-Path -LiteralPath $SampleData).Path
        [Environment]::SetEnvironmentVariable('FLEX_ODBC_SAMPLE_DATA', $samplePath, 'User')
        $env:FLEX_ODBC_SAMPLE_DATA = $samplePath
    }

    if ($DsnName) {
        $dsnKey = "HKCU:\SOFTWARE\ODBC\ODBC.INI\$DsnName"
        if (-not (Test-Path $dsnKey)) {
            New-Item -Path $dsnKey -Force | Out-Null
        }
        New-ItemProperty -Path $dsnKey -Name 'DSN' -Value $DsnName `
            -PropertyType String -Force | Out-Null
        New-ItemProperty -Path $dsnKey -Name 'Driver' -Value $DriverName `
            -PropertyType String -Force | Out-Null
        $sourcesKey = 'HKCU:\SOFTWARE\ODBC\ODBC.INI\ODBC Data Sources'
        if (-not (Test-Path $sourcesKey)) {
            New-Item -Path $sourcesKey -Force | Out-Null
        }
        New-ItemProperty -Path $sourcesKey -Name $DsnName -Value $DriverName `
            -PropertyType String -Force | Out-Null
    }

    Write-Host "Registered $DriverName (64-bit)" -ForegroundColor Green
    Write-Host "  Driver:  $DriverDll"
    Write-Host "  Setup:   $SetupDll"
    Write-Host "  Schema:  $SetupSchema"
    if ($launchMode) {
        Write-Host "  Mode:    launch (the host starts the sidecar at the first environment allocation)"
        Write-Host "  Sidecar: $launchExecutable"
        Write-Host "  Launch args: $SidecarLaunchArgs"
        Write-Host "  Launch timeout: $SidecarLaunchTimeoutMs ms; idle timeout: $SidecarIdleTimeoutMs ms"
    }
    if ($SampleData) {
        Write-Host "  FLEX_ODBC_SAMPLE_DATA=$SampleData (User)"
    }
    if ($DsnName) {
        Write-Host "  User DSN: $DsnName"
    }
}

# A verification script dot-sources this file to call the helpers directly;
# stop before the build/register flow in that case.
if ($MyInvocation.InvocationName -eq '.') { return }

if ($SelfTest) {
    $selfTestResults = @(Invoke-BuildSdkSelfTest)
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

$RepoRoot = Split-Path -Parent $PSScriptRoot
$SidecarLaunchExecutable = $SidecarLaunchExecutable.Trim()
$portSupplied = $PSBoundParameters.ContainsKey('Port')
$registrationMode = $null
$launchConfiguration = $null

# Fail fast on -Register/-RegisterOnly misuse, before any build output.
if ($Register -or $RegisterOnly) {
    Assert-DriverName -DriverName $DriverName
    $registrationMode = (Resolve-RegistrationMode -SidecarLaunchExecutable $SidecarLaunchExecutable `
        -TransportEndpoint $TransportEndpoint -TokenFile $TokenFile `
        -PortSupplied:$portSupplied).Mode
    if ($registrationMode -eq 'launch') {
        $launchConfiguration = Assert-LaunchConfiguration -SidecarLaunchExecutable $SidecarLaunchExecutable `
            -SidecarLaunchArgs $SidecarLaunchArgs `
            -SidecarLaunchTimeoutMs $SidecarLaunchTimeoutMs `
            -SidecarIdleTimeoutMs $SidecarIdleTimeoutMs
        $defaultSidecar = [System.IO.Path]::GetFullPath((Join-Path $RepoRoot 'target\debug\rust-sidecar.exe'))
        if ($SkipSample -and ([System.IO.Path]::GetFullPath($launchConfiguration.Executable) -ieq $defaultSidecar)) {
            Write-Warning "-SkipSample skips rebuilding target\debug\rust-sidecar.exe; the launch executable may be stale."
        }
    }
    elseif ($registrationMode -eq 'local') {
        Assert-LocalPort -Port $Port
        if ($SkipSample) {
            Write-Warning "-SkipSample leaves the local deployment without a built sidecar; the printed target\debug\rust-sidecar.exe may not exist."
        }
    }
    else {
        Assert-ExplicitEndpoint -Endpoint $TransportEndpoint
        if ($portSupplied) {
            throw "-Port is only used in local mode; do not pass -Port with -TransportEndpoint."
        }
        if (-not $TokenFile) {
            throw "-Register with -TransportEndpoint requires -TokenFile <PATH>."
        }
        if (-not (Test-Path -LiteralPath $TokenFile -PathType Leaf)) {
            throw "the token file was not found: $TokenFile"
        }
    }
    if ($SampleData -and -not (Test-Path -LiteralPath $SampleData)) {
        throw "-SampleData was not found: $SampleData"
    }
}

$localMode = $registrationMode -eq 'local'
$launchMode = $registrationMode -eq 'launch'
$registrationArguments = @{
    LocalMode         = $localMode
    LaunchMode        = $launchMode
    DriverName        = $DriverName
    Port              = $Port
    NoTrustStore      = $NoTrustStore
    TransportEndpoint = $TransportEndpoint
    TlsServerName     = $TlsServerName
    TokenFile         = $TokenFile
    RepoRoot          = $RepoRoot
    SampleData        = $SampleData
}
if ($launchMode) {
    $registrationArguments.SidecarLaunchExecutable = $SidecarLaunchExecutable
    $registrationArguments.SidecarLaunchArgs = $SidecarLaunchArgs
    $registrationArguments.SidecarLaunchTimeoutMs = $launchConfiguration.LaunchTimeoutMs
    $registrationArguments.SidecarIdleTimeoutMs = $launchConfiguration.IdleTimeoutMs
}

if ($RegisterOnly) {
    $registration = Resolve-Registration @registrationArguments
    $registerArguments = @{
        DriverDll         = $DriverDll
        SetupDll          = $SetupDll
        SetupSchema       = $SetupSchema
        TransportEndpoint = $registration.TransportEndpoint
        TlsServerName     = $registration.TlsServerName
        TokenFile         = $registration.TokenFile
        DriverName        = $DriverName
        SampleData        = $registration.SampleData
        DsnName           = $DsnName
        NoTrustStore      = $NoTrustStore
    }
    if ($launchMode) {
        $registerArguments.SidecarLaunchExecutable = $registration.SidecarLaunchExecutable
        $registerArguments.SidecarLaunchArgs = $registration.SidecarLaunchArgs
        $registerArguments.SidecarLaunchTimeoutMs = $registration.SidecarLaunchTimeoutMs
        $registerArguments.SidecarIdleTimeoutMs = $registration.SidecarIdleTimeoutMs
    }
    Register-Driver @registerArguments
    exit 0
}

Push-Location $RepoRoot
try {
    cargo build --release -p flex-odbc
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p flex-odbc failed with exit code $LASTEXITCODE"
    }

    if (-not $SkipSample) {
        # Build the Rust sample so the default setup has a sidecar server to run.
        Write-Host "Building the sample sidecar..." -ForegroundColor Cyan
        cargo build -p flex-odbc-rust-sample
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build -p flex-odbc-rust-sample failed with exit code $LASTEXITCODE"
        }
    }

    $Dll = Join-Path $RepoRoot "target\release\flex_odbc.dll"
    if (-not (Test-Path $Dll)) {
        $Dll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc") `
            -Recurse -Filter "flex_odbc.dll" -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $Dll) {
        throw "flex_odbc.dll was not produced by the build."
    }

    Write-Host "Building the setup DLL..." -ForegroundColor Cyan
    cargo build --release -p flex-odbc-setup
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release -p flex-odbc-setup failed with exit code $LASTEXITCODE"
    }

    $SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
    if (-not (Test-Path $SetupDll)) {
        $SetupDll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc-setup") `
            -Recurse -Filter "flex_odbc_setup.dll" -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $SetupDll) {
        throw "flex_odbc_setup.dll was not produced by the build."
    }
    if ((Split-Path -Parent $SetupDll) -ne (Split-Path -Parent $Dll)) {
        Copy-Item -Path $SetupDll `
            -Destination (Join-Path (Split-Path -Parent $Dll) "flex_odbc_setup.dll") -Force
    }
    Write-Host "Built $SetupDll"

    # Stage the setup schema beside the DLL. The driver values themselves live
    # in the registered ODBCINST.INI key, which -Register writes.
    $ConfigDirectory = Join-Path (Split-Path -Parent $Dll) "config"
    New-Item -ItemType Directory -Force -Path $ConfigDirectory | Out-Null
    $SetupSchemaSource = Join-Path $RepoRoot "config\setup-schema.json"
    if (-not (Test-Path $SetupSchemaSource)) {
        throw "config\setup-schema.json was not found."
    }
    $StagedSchema = Join-Path $ConfigDirectory "setup-schema.json"
    Copy-Item -Path $SetupSchemaSource -Destination $StagedSchema -Force

    Write-Host "Built $Dll"
} finally {
    Pop-Location
}

if ($Register) {
    $StagedSetup = Join-Path (Split-Path -Parent $Dll) "flex_odbc_setup.dll"
    $registration = Resolve-Registration @registrationArguments
    $registerArguments = @{
        DriverDll         = $Dll
        SetupDll          = $StagedSetup
        SetupSchema       = $StagedSchema
        TransportEndpoint = $registration.TransportEndpoint
        TlsServerName     = $registration.TlsServerName
        TokenFile         = $registration.TokenFile
        DriverName        = $DriverName
        SampleData        = $registration.SampleData
        DsnName           = $DsnName
        NoTrustStore      = $NoTrustStore
    }
    if ($launchMode) {
        # The launch key carries the verbatim template and the normalized
        # timeouts; the host owns the token and certificate material.
        $registerArguments.SidecarLaunchExecutable = $registration.SidecarLaunchExecutable
        $registerArguments.SidecarLaunchArgs = $registration.SidecarLaunchArgs
        $registerArguments.SidecarLaunchTimeoutMs = $launchConfiguration.LaunchTimeoutMs
        $registerArguments.SidecarIdleTimeoutMs = $launchConfiguration.IdleTimeoutMs
    }
    Register-Driver @registerArguments
}
