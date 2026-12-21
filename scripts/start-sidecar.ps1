#requires -Version 7
<#
.SYNOPSIS
Start a sample sidecar against the registered flex-odbc driver key.

.DESCRIPTION
Reads the registered driver key (`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>`)
for `TransportEndpoint` and `TransportTokenFile`, derives the TLS certificate
and key from the token file's directory, and starts the selected sample sidecar
in the foreground bound to the endpoint's loopback port. Ctrl+C stops it.

The default is the Java H2 sidecar, the full implementation and the only one
that serves the Power BI catalog and arbitrary normalized SQL. The Rust and C#
samples are reduced CSV starters: they serve only `customer_types` and
`longvarchar_200kb` and return
`HYC00` from `SQLTables`/`SQLColumns`, so the script warns when one is selected.

The token directory is searched for the local-registration pair
(`server-cert.pem` + `server-key.pem`) and the demo pair (`server.pem` +
`server-key.pem`). Pass `-Cert` and `-Key` for any other layout. The script
does not mint or register material; run `.\scripts\build-sdk.ps1 -Register`
first. `FLEX_ODBC_SAMPLE_DATA` defaults to the repository's `test-data`
directory and is set for the child process.

.EXAMPLE
.\scripts\start-sidecar.ps1

Start the Java sidecar from the registered local material.

.EXAMPLE
.\scripts\start-sidecar.ps1 -Implementation rust -Build

Build and start the reduced Rust CSV starter.

.EXAMPLE
.\scripts\start-sidecar.ps1 -DryRun

Resolve the registered endpoint and material and print the command without
starting the sidecar.

.EXAMPLE
.\scripts\start-sidecar.ps1 -SelfTest

Run the unprivileged self-test of endpoint and material resolution.

.NOTES
The inherited `FLEX_ODBC_SAMPLE_DATA` is replaced only in this script's process
and its child; the parent shell is unchanged. The registered endpoint must be a
loopback address, because a sidecar started here runs on this machine.
#>
[CmdletBinding()]
param(
    # Sample implementation to start. Java is the full H2-backed implementation.
    [ValidateSet('java', 'rust', 'csharp')]
    [string]$Implementation = 'java',
    # Registered 64-bit driver key to read.
    [string]$DriverName = 'flex-odbc',
    # Bearer token file. Defaults to the registered TransportTokenFile.
    [string]$TokenFile,
    # TLS certificate PEM. Defaults to a pair beside the token file.
    [string]$Cert,
    # TLS private-key PEM. Defaults to a pair beside the token file.
    [string]$Key,
    # Directory holding customers.csv and orders.csv. Defaults to <repo>\test-data.
    [string]$SampleData,
    # Build the selected sample before starting it.
    [switch]$Build,
    # Resolve the registration and print the command without starting the sidecar.
    [switch]$DryRun,
    # Run the unprivileged self-test and exit.
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot

function ConvertTo-BindAddress {
    # The host dials this endpoint, so a sidecar started here must bind its
    # loopback host and port.
    param([Parameter(Mandatory)][string]$Endpoint)

    $uri = $null
    if (-not [Uri]::TryCreate($Endpoint, [UriKind]::Absolute, [ref]$uri)) {
        throw "TransportEndpoint '$Endpoint' is not an absolute URI"
    }
    if ($uri.Scheme -ne 'https') {
        throw "TransportEndpoint '$Endpoint' must use https"
    }
    if (-not $uri.IsLoopback) {
        throw ("TransportEndpoint '$Endpoint' names '$($uri.Host)', which is not a loopback " +
            'address. Start the sidecar on that machine; this script starts only a local one.')
    }
    $hostPart = $uri.DnsSafeHost
    $address = $null
    if (-not [System.Net.IPAddress]::TryParse($hostPart, [ref]$address)) {
        # `localhost` satisfies IsLoopback but is not a bindable literal.
        $hostPart = '127.0.0.1'
    }
    if ($hostPart.Contains(':')) {
        $hostPart = "[$hostPart]"
    }
    return [pscustomobject]@{
        Address = "$($hostPart):$($uri.Port)"
        Port    = $uri.Port
    }
}

function Find-TlsMaterial {
    # Return the first certificate/key pair that exists beside the token file.
    param([Parameter(Mandatory)][string]$TokenPath)

    $directory = Split-Path -Parent $TokenPath
    $pairs = @(
        @{ Cert = 'server-cert.pem'; Key = 'server-key.pem' }
        @{ Cert = 'server.pem'; Key = 'server-key.pem' }
        @{ Cert = 'server.crt'; Key = 'server.key' }
    )
    foreach ($pair in $pairs) {
        $candidateCert = Join-Path $directory $pair.Cert
        $candidateKey = Join-Path $directory $pair.Key
        if ((Test-Path -LiteralPath $candidateCert -PathType Leaf) -and
            (Test-Path -LiteralPath $candidateKey -PathType Leaf)) {
            return [pscustomobject]@{ Cert = $candidateCert; Key = $candidateKey }
        }
    }
    return $null
}

function Read-DriverValue {
    param(
        [Parameter(Mandatory)][string]$KeyPath,
        [Parameter(Mandatory)][string]$Name
    )

    try {
        return [string](Get-ItemPropertyValue -LiteralPath $KeyPath -Name $Name -ErrorAction Stop)
    }
    catch {
        return $null
    }
}

function Assert-Command {
    param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Hint)

    if (-not (Get-Command -Name $Name -CommandType Application -ErrorAction SilentlyContinue)) {
        throw "'$Name' is not on PATH. $Hint"
    }
}

function Invoke-Build {
    param([Parameter(Mandatory)][string]$Selected)

    switch ($Selected) {
        'java' {
            Assert-Command 'mvn' 'Install Maven and a JDK.'
            & mvn -B -q -f (Join-Path $repoRoot 'samples/java-sample/pom.xml') package -DskipTests
        }
        'rust' {
            & cargo build -q --manifest-path (Join-Path $repoRoot 'Cargo.toml') -p flex-odbc-rust-sample
        }
        'csharp' {
            Assert-Command 'dotnet' 'Install the .NET 10 SDK.'
            & dotnet build (Join-Path $repoRoot 'samples/csharp-sample/src/Sidecar.csproj') -c Debug --nologo
        }
    }
    if ($LASTEXITCODE -ne 0) {
        throw "building the $Selected sample failed with exit code $LASTEXITCODE"
    }
}

function Resolve-SampleCommand {
    param([Parameter(Mandatory)][string]$Selected)

    switch ($Selected) {
        'java' {
            $jar = Join-Path $repoRoot 'samples/java-sample/target/java-sidecar.jar'
            if (-not (Test-Path -LiteralPath $jar -PathType Leaf)) {
                throw ("the Java sidecar jar is missing at '$jar'. Build it with " +
                    '`mvn -B -f samples\java-sample\pom.xml package -DskipTests` or pass -Build.')
            }
            Assert-Command 'java' 'Install a JDK (21 is the documented version).'
            return [pscustomobject]@{ File = 'java'; Arguments = @('-jar', $jar) }
        }
        'rust' {
            $exe = Join-Path $repoRoot 'target/debug/rust-sidecar.exe'
            if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
                throw ("the Rust sidecar is missing at '$exe'. Build it with " +
                    '`cargo build -p flex-odbc-rust-sample` or pass -Build.')
            }
            return [pscustomobject]@{ File = $exe; Arguments = @() }
        }
        'csharp' {
            $binRoot = Join-Path $repoRoot 'samples/csharp-sample/src/bin/Debug'
            $dll = Get-ChildItem -LiteralPath $binRoot -Filter 'CSharpSidecar.dll' -File -Recurse -ErrorAction SilentlyContinue |
                Sort-Object -Property LastWriteTime -Descending |
                Select-Object -First 1
            if ($null -eq $dll) {
                throw ("the C# sidecar is missing under '$binRoot'. Build it with " +
                    '`dotnet build samples\csharp-sample\src\Sidecar.csproj -c Debug` or pass -Build.')
            }
            Assert-Command 'dotnet' 'Install the .NET 10 SDK.'
            return [pscustomobject]@{ File = 'dotnet'; Arguments = @($dll.FullName) }
        }
    }
}

function Assert-PortFree {
    param([Parameter(Mandatory)][int]$Port)

    $listeners = @(Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue)
    if ($listeners.Count -eq 0) {
        return
    }
    $owners = $listeners |
        ForEach-Object {
            $process = Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue
            if ($null -eq $process) {
                "$($_.OwningProcess) (unknown)"
            }
            else {
                "$($_.OwningProcess) ($($process.ProcessName))"
            }
        } |
        Sort-Object -Unique
    throw ("port $Port is already in use by PID $($owners -join ', '). Stop that process, " +
        'or re-register the driver with another endpoint.')
}

function Invoke-SelfTest {
    $failures = [System.Collections.Generic.List[string]]::new()
    $scratch = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-start-sidecar-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $scratch | Out-Null
    try {
        $cases = @(
            @{ Endpoint = 'https://127.0.0.1:8443'; Expected = '127.0.0.1:8443' }
            @{ Endpoint = 'https://localhost:8443'; Expected = '127.0.0.1:8443' }
            @{ Endpoint = 'https://[::1]:9443'; Expected = '[::1]:9443' }
        )
        foreach ($case in $cases) {
            $actual = (ConvertTo-BindAddress -Endpoint $case.Endpoint).Address
            if ($actual -ne $case.Expected) {
                $failures.Add("bind address for $($case.Endpoint) was '$actual', expected '$($case.Expected)'")
            }
        }

        foreach ($bad in @('http://127.0.0.1:8443', 'https://example.com:8443', 'not a uri')) {
            try {
                ConvertTo-BindAddress -Endpoint $bad | Out-Null
                $failures.Add("endpoint '$bad' was accepted")
            }
            catch {
                # Expected: non-https, non-loopback, and malformed endpoints are rejected.
            }
        }

        $token = Join-Path $scratch 'token.txt'
        [IO.File]::WriteAllText($token, 'placeholder')
        $material = Find-TlsMaterial -TokenPath $token
        if ($null -ne $material) {
            $failures.Add('material was found with no certificate or key present')
        }

        $localCert = Join-Path $scratch 'server-cert.pem'
        $localKey = Join-Path $scratch 'server-key.pem'
        [IO.File]::WriteAllText($localCert, 'placeholder')
        [IO.File]::WriteAllText($localKey, 'placeholder')
        $material = Find-TlsMaterial -TokenPath $token
        if ($null -eq $material) {
            $failures.Add('the local server-cert.pem/server-key.pem pair was not found')
        }
        elseif ($material.Cert -ne $localCert -or $material.Key -ne $localKey) {
            $failures.Add("the local pair resolved to '$($material.Cert)' and '$($material.Key)'")
        }

        if ($failures.Count -eq 0) {
            Write-Host 'start-sidecar self-test passed'
            return 0
        }
        $failures | ForEach-Object { Write-Host "FAIL: $_" }
        return 1
    }
    finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) {
    exit (Invoke-SelfTest)
}

$keyPath = "HKLM:\SOFTWARE\ODBC\ODBCINST.INI\$DriverName"
if (-not (Test-Path -LiteralPath $keyPath)) {
    throw ("the 64-bit driver key '$keyPath' does not exist. Run " +
        '`.\scripts\build-sdk.ps1 -Register` from an elevated shell first.')
}

$endpointValue = Read-DriverValue -KeyPath $keyPath -Name 'TransportEndpoint'
if ([string]::IsNullOrWhiteSpace($endpointValue)) {
    throw ("the driver key '$keyPath' has no TransportEndpoint. Re-run " +
        '`.\scripts\build-sdk.ps1 -Register`.')
}
$endpoint = $endpointValue.Trim()
$bind = ConvertTo-BindAddress -Endpoint $endpoint

if ($PSBoundParameters.ContainsKey('TokenFile')) {
    $tokenPath = (Resolve-Path -LiteralPath $TokenFile -ErrorAction Stop).Path
}
else {
    $registeredToken = Read-DriverValue -KeyPath $keyPath -Name 'TransportTokenFile'
    if ([string]::IsNullOrWhiteSpace($registeredToken)) {
        throw ("the driver key '$keyPath' has no TransportTokenFile; pass -TokenFile.")
    }
    $tokenPath = $registeredToken.Trim()
    if (-not (Test-Path -LiteralPath $tokenPath -PathType Leaf)) {
        throw ("the registered TransportTokenFile '$tokenPath' does not exist. Re-run " +
            '`.\scripts\build-sdk.ps1 -Register`.')
    }
}

if ([bool]$Cert -ne [bool]$Key) {
    throw 'pass both -Cert and -Key, or neither to use the pair beside the token file.'
}
if ($Cert) {
    $certPath = (Resolve-Path -LiteralPath $Cert -ErrorAction Stop).Path
    $keyFile = (Resolve-Path -LiteralPath $Key -ErrorAction Stop).Path
}
else {
    $material = Find-TlsMaterial -TokenPath $tokenPath
    if ($null -eq $material) {
        throw ("no certificate/key pair found beside '$tokenPath'. Expected " +
            'server-cert.pem + server-key.pem or server.pem + server-key.pem; pass -Cert and -Key for another layout.')
    }
    $certPath = $material.Cert
    $keyFile = $material.Key
}

if ($SampleData) {
    $sampleDataPath = (Resolve-Path -LiteralPath $SampleData -ErrorAction Stop).Path
}
else {
    $sampleDataPath = Join-Path $repoRoot 'test-data'
    if (-not (Test-Path -LiteralPath $sampleDataPath -PathType Container)) {
        throw "the default sample data directory '$sampleDataPath' does not exist; pass -SampleData."
    }
}

if ($Build) {
    Invoke-Build -Selected $Implementation
}
$sample = Resolve-SampleCommand -Selected $Implementation

if ($Implementation -in @('rust', 'csharp')) {
    Write-Warning ('The Rust and C# samples are reduced CSV starters: they serve only customer_types and longvarchar_200kb, ' +
        'and SQLTables/SQLColumns return HYC00, so Power BI Navigator will not work. Use the default ' +
        'Java implementation for the full demo.')
}

$sidecarArguments = @(
    '--tls-cert', $certPath
    '--tls-key', $keyFile
    '--token-file', $tokenPath
    '--bind', $bind.Address
)

$env:FLEX_ODBC_SAMPLE_DATA = $sampleDataPath
if ($Implementation -eq 'java') {
    $env:FLEX_ODBC_SAMPLE_BACKEND = 'h2'
}

Write-Host "Registered driver: $DriverName"
Write-Host "Implementation:    $Implementation"
Write-Host "Endpoint:          $endpoint (bind $($bind.Address))"
Write-Host "TLS certificate:   $certPath"
Write-Host "TLS key:           $keyFile"
Write-Host "Token file:        $tokenPath"
Write-Host "Sample data:       $sampleDataPath"
Write-Host "Press Ctrl+C to stop."
Write-Host ''

if ($DryRun) {
    try {
        Assert-PortFree -Port $bind.Port
    }
    catch {
        Write-Warning $_.Exception.Message
    }
    Write-Host "Would run: $($sample.File) $((@($sample.Arguments) + $sidecarArguments) -join ' ')"
    exit 0
}

Assert-PortFree -Port $bind.Port

& $sample.File @($sample.Arguments + $sidecarArguments)
exit $LASTEXITCODE
