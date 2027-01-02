# Run compiled test binaries in parallel processes while keeping every binary
# single-threaded (--test-threads=1). CI and the local gate both call this
# script, so the two cannot drift.
#
# Discovery runs `cargo test <selectors> --no-run --message-format=json` and
# parses compiler-artifact entries with profile.test true and a non-null
# executable. Stdout is captured through a temporary file so native stderr
# stays unredirected (see scripts/test.ps1's header). Each binary runs with its
# package root (the parent of the artifact's manifest_path) as the working
# directory, exactly as `cargo test` runs it.
#
# Jobs run in a parallel wave (default throttle 3) and then a serial tail
# (throttle 1). Failure is reported after every job finishes; a timed-out job
# is killed as a process tree and exits 124.
#
# Serial-tail selection rule: binaries with known-flaky timing or tight
# elapsed-time bounds run one at a time after the parallel wave; binaries with
# generous internal waits (60 s) stay parallel. Add new timing-sensitive
# targets to $script:SerialTailTargets; scripts/gate.ps1 checks the full
# required set.
#
# Environment scoping: FLEX_ODBC_DLL, FLEX_ODBC_SETUP_DLL, PROTO_COMPAT_BASE,
# FLEX_ODBC_REAL_TLS, and FLEX_ODBC_OAUTH_CACHE_ROOT are removed from every
# child unless explicitly passed for that job through -Env or -PackageEnv. The
# auth/oauth binaries get a unique temporary FLEX_ODBC_OAUTH_CACHE_ROOT.
#
# -SelfTest runs the hermetic runner self-tests (no build, no network).
param(
    [string[]]$Package = @(),
    [string[]]$Target = @(),
    [hashtable]$Env = @{},
    [hashtable]$PackageEnv = @{},
    [AllowNull()][string[]]$SerialTail = $null,
    [int]$Throttle = 3,
    [int]$PackageTimeoutSeconds = 900,
    [int]$HarnessTimeoutSeconds = 1200,
    [string]$LogRoot = '',
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

$HarnessInvocation = Join-Path $PSScriptRoot 'harness-invocation.ps1'
. $HarnessInvocation

# Targets that run one process at a time after the parallel wave. Keys are
# workspace package names; values are cargo test target names. `flex_odbc` is
# the lib test binary of the `flex-odbc` package (cargo keeps the underscore).
# A listed name must exist among a selected package's discovered binaries, or
# the runner fails instead of silently dropping the target from the tail.
$script:SerialTailTargets = [ordered]@{
    'flex-odbc'              = @('flex_odbc')
    'flex-odbc-abi-tests'    = @(
        'launch', 'timeouts', 'connect', 'catalog_type_info',
        'statement_attributes', 'auth_abi', 'auth_certificate_abi',
        'auth_integrated_abi', 'multi_driver_key'
    )
    'flex-odbc-test-harness' = @(
        'teardown_deadline', 'ipc_deadline', 'cancel', 'grpc_conformance',
        'grpc_idle_reuse', 'transport_runtime', 'oauth_flows', 'auth_wire',
        'server_bounds', 'server_preauth_cap', 'setup_provider',
        'setup_schema_enumeration', 'connection_browse_connect',
        'statement_get_type_info', 'statement_more_results', 'statement_set_pos',
        'stmt_state_conformance', 'async_execution'
    )
    'flex-odbc-rust-sample'  = @('launch_material_channel')
}

# Parallel-wave ordering: the longest binaries start first so the throttle's
# tail stays short. The slowFirst names from scripts/test.ps1:433 stay here;
# names that moved to the serial tail are harmless in this list.
$script:SlowFirstTargets = @(
    'grpc_conformance', 'function_baseline_replay', 'query_baseline_replay',
    'parameter_baseline_replay', 'cancel', 'teardown_deadline', 'ipc_deadline',
    'mock_bench', 'async_worker_pin', 'deferred_queue_cap', 'fixture_path_resolution'
)

# Binaries that create or read the OAuth token store get a per-binary
# FLEX_ODBC_OAUTH_CACHE_ROOT so concurrent processes cannot share state. Keys
# are workspace package names, like $script:SerialTailTargets; a listed name
# must exist among the discovered binaries of a full (unfiltered) package run.
$script:AuthCacheRootTargets = [ordered]@{
    'flex-odbc-abi-tests'    = @('auth_abi', 'auth_certificate_abi', 'auth_integrated_abi', 'oauth_abi')
    'flex-odbc-test-harness' = @(
        'auth_wire', 'oauth_flows', 'oauth_device_code', 'oauth_flight_cancel',
        'auth_certificate', 'auth_integrated', 'mock_default_auth'
    )
}

# Inherited values that must not leak into a child unless explicitly passed.
$script:StrippedEnvironmentNames = @(
    'FLEX_ODBC_DLL', 'FLEX_ODBC_SETUP_DLL', 'PROTO_COMPAT_BASE',
    'FLEX_ODBC_REAL_TLS', 'FLEX_ODBC_OAUTH_CACHE_ROOT'
)

function Invoke-CargoJsonLines {
    # Run cargo with the given arguments from the repository root and return
    # stdout lines. The pipe captures stdout only; native stderr stays
    # unredirected so PowerShell never turns cargo progress into errors.
    param(
        [string[]]$Arguments,
        [string]$RepoRoot,
        [string]$FailureMessage
    )
    $artifactFile = [System.IO.Path]::GetTempFileName()
    try {
        Push-Location -LiteralPath $RepoRoot
        try {
            & cargo @Arguments | Out-File -FilePath $artifactFile -Encoding utf8
            $code = $LASTEXITCODE
        } finally {
            Pop-Location
        }
        if ($code -ne 0) {
            throw "$FailureMessage (exit $code)"
        }
        return @(Get-Content -LiteralPath $artifactFile)
    } finally {
        Remove-Item -LiteralPath $artifactFile -Force -ErrorAction SilentlyContinue
    }
}

function Get-WorkspacePackages {
    param([string]$RepoRoot)
    $lines = @(Invoke-CargoJsonLines -Arguments @('metadata', '--no-deps', '--format-version', '1') `
            -RepoRoot $RepoRoot -FailureMessage 'cargo metadata --no-deps failed')
    $metadata = ($lines -join "`n") | ConvertFrom-Json
    $packages = @()
    foreach ($package in @($metadata.packages)) {
        $manifestPath = [System.IO.Path]::GetFullPath([string]$package.manifest_path)
        $packages += [pscustomobject]@{
            Name         = [string]$package.name
            ManifestPath = $manifestPath
            Root         = Split-Path -Parent $manifestPath
        }
    }
    return $packages
}

function Resolve-PackageNameFromManifest {
    param(
        [string]$ManifestPath,
        [hashtable]$ManifestPackageMap
    )
    if ($ManifestPackageMap -and $ManifestPath -and $ManifestPackageMap.ContainsKey($ManifestPath)) {
        return [string]$ManifestPackageMap[$ManifestPath]
    }
    $name = ''
    if ($ManifestPath -and (Test-Path -LiteralPath $ManifestPath)) {
        $text = Get-Content -Raw -LiteralPath $ManifestPath
        $packageSection = [regex]::Match($text, '(?ms)^\[package\]\s*(.*?)(?=^\[|\z)')
        if ($packageSection.Success) {
            $nameMatch = [regex]::Match($packageSection.Groups[1].Value, '(?m)^name\s*=\s*"([^"]+)"')
            if ($nameMatch.Success) { $name = $nameMatch.Groups[1].Value }
        }
    }
    if (-not $name -and $ManifestPath) {
        $name = Split-Path -Leaf (Split-Path -Parent $ManifestPath)
    }
    return $name
}

function ConvertFrom-CargoArtifactLines {
    # Parse cargo --message-format=json lines into unique test binaries.
    param(
        [AllowEmptyCollection()][string[]]$Lines = @(),
        [hashtable]$ManifestPackageMap = @{}
    )
    $seen = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    $binaries = @()
    foreach ($line in @($Lines)) {
        $trimmed = ([string]$line).Trim()
        if (-not $trimmed) { continue }
        $artifact = $null
        try { $artifact = $trimmed | ConvertFrom-Json } catch { continue }
        if ($artifact.reason -ne 'compiler-artifact') { continue }
        if (-not $artifact.profile.test) { continue }
        if (-not $artifact.executable) { continue }
        $executable = [string]$artifact.executable
        if ($seen.ContainsKey($executable)) { continue }
        $seen[$executable] = $true
        $manifestPath = ''
        if ($artifact.manifest_path) {
            $manifestPath = [System.IO.Path]::GetFullPath([string]$artifact.manifest_path)
        }
        $packageName = Resolve-PackageNameFromManifest -ManifestPath $manifestPath -ManifestPackageMap $ManifestPackageMap
        $workingDirectory = if ($manifestPath) { Split-Path -Parent $manifestPath } else { '' }
        $binaries += [pscustomobject]@{
            Package          = $packageName
            Target           = [string]$artifact.target.name
            Executable       = $executable
            ManifestPath     = $manifestPath
            WorkingDirectory = $workingDirectory
        }
    }
    return $binaries
}

function Get-DiscoveredTestBinaries {
    param(
        [string[]]$Package,
        [string[]]$Target = @(),
        [string]$RepoRoot,
        [hashtable]$ManifestPackageMap = @{}
    )
    $cargoArguments = @('test')
    foreach ($name in $Package) { $cargoArguments += @('-p', $name) }
    foreach ($name in $Target) {
        if ($name) { $cargoArguments += @('--test', $name) }
    }
    $cargoArguments += @('--no-run', '--message-format=json')
    $lines = @(Invoke-CargoJsonLines -Arguments $cargoArguments -RepoRoot $RepoRoot `
            -FailureMessage ("cargo test --no-run failed for: " + ($Package -join ', ')))
    return @(ConvertFrom-CargoArtifactLines -Lines $lines -ManifestPackageMap $ManifestPackageMap)
}

function Get-DocAttributeContent {
    # Decode a #[doc = "..."] / #![doc = "..."] value into logical lines.
    param([string]$Value)
    if (-not $Value) { return @() }
    if ($Value.StartsWith('r')) {
        $index = 1
        $hashes = ''
        while ($index -lt $Value.Length -and $Value[$index] -eq '#') {
            $hashes += '#'
            $index++
        }
        if ($index -lt $Value.Length -and $Value[$index] -eq '"') {
            $openLength = $index + 1
            $suffix = '"' + $hashes
            if ($Value.Length -ge ($openLength + $suffix.Length) -and $Value.EndsWith($suffix)) {
                $raw = $Value.Substring($openLength, $Value.Length - $openLength - $suffix.Length)
                return @($raw -split "`r?`n")
            }
        }
    }
    $stringMatch = [regex]::Match($Value, '^"(?<str>(?:\\.|[^"\\])*)"$')
    if ($stringMatch.Success) {
        $decoded = ''
        try {
            $decoded = [regex]::Unescape($stringMatch.Groups['str'].Value)
        } catch {
            $decoded = $stringMatch.Groups['str'].Value
        }
        return @($decoded -split "`r?`n")
    }
    return @()
}

function Test-DocContentLine {
    param(
        [hashtable]$State,
        [string]$Content,
        [int]$LineNumber,
        [string]$FilePath
    )
    $trimmedContent = $Content.TrimStart()
    if ($State.InFence) {
        $closePattern = '^' + [regex]::Escape([string]$State.FenceChar) + '{' + [int]$State.FenceLength + ',}\s*$'
        if ($trimmedContent -match $closePattern) {
            $State.InFence = $false
            $State.FenceChar = ''
            $State.FenceLength = 0
        }
        $State.PreviousDocBlank = $false
        return
    }
    $fenceMatch = [regex]::Match($trimmedContent, '^(?<fence>`{3,}|~{3,})(?<info>.*)$')
    if ($fenceMatch.Success) {
        $fence = $fenceMatch.Groups['fence'].Value
        $info = $fenceMatch.Groups['info'].Value.Trim()
        $token = ''
        if ($info) { $token = ($info -split '\s+')[0] }
        if ($token -eq '' -or $token -match '^(?i)(rust\b|rust,|no_run\b|ignore\b|should_panic\b|compile_fail\b|edition\d{4}|rs\b|standalone_crate\b|test_harness\b)') {
            [void]$State.Findings.Add([pscustomobject]@{ File = $FilePath; Line = $LineNumber })
        }
        $State.InFence = $true
        $State.FenceChar = $fence.Substring(0, 1)
        $State.FenceLength = $fence.Length
        $State.PreviousDocBlank = $false
        return
    }
    if ($State.PreviousDocBlank -and $Content -match '^ {4,}\S') {
        [void]$State.Findings.Add([pscustomobject]@{ File = $FilePath; Line = $LineNumber })
        $State.PreviousDocBlank = $false
        return
    }
    $State.PreviousDocBlank = ($Content.Trim() -eq '')
}

function Get-DocTestFindings {
    # Cheap doc-test guard: scan package src trees (lib/bin targets and their
    # modules) for rustdoc code blocks (``` or ~~~ fences of any length, or
    # indented blocks) in ///, //!, /** */, /*! */, or #[doc = "..."] comments.
    # Integration tests/, benches/, examples/, and build.rs are skipped because
    # rustdoc does not run doc tests there. This source scan is a heuristic: it
    # does not evaluate cfg or macro-generated documentation.
    param(
        [string]$PackageRoot,
        [string[]]$SkipRoots = @()
    )
    $findings = [System.Collections.ArrayList]::new()
    if (-not $PackageRoot -or -not (Test-Path -LiteralPath $PackageRoot)) { return $findings }
    $rootFull = ([System.IO.Path]::GetFullPath($PackageRoot)).TrimEnd('\')
    $skipFull = @()
    foreach ($skip in $SkipRoots) {
        if (-not $skip) { continue }
        $skipPath = ([System.IO.Path]::GetFullPath($skip)).TrimEnd('\')
        if ($skipPath -eq $rootFull) { continue }
        # A parent package root is in SkipRoots when a nested package is
        # selected alone; never let it skip the selected nested root.
        if ($rootFull.StartsWith($skipPath + '\', [System.StringComparison]::OrdinalIgnoreCase)) { continue }
        $skipFull += ($skipPath + '\')
    }
    $files = @(Get-ChildItem -LiteralPath $rootFull -Recurse -File -Filter '*.rs' -ErrorAction SilentlyContinue)
    foreach ($file in $files) {
        $full = [System.IO.Path]::GetFullPath($file.FullName)
        $relative = $full.Substring($rootFull.Length).TrimStart('\')
        # Match the package's own src tree and a selected nested package's src
        # tree (`nested\src\...`), while tests/, benches/, and examples/ skip.
        if ($relative -notmatch '(^|\\)src(\\|$)') { continue }
        if ($relative -match '(^|\\)(target|\.git|node_modules)(\\|$)') { continue }
        $skip = $false
        foreach ($prefix in $skipFull) {
            if ($full.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) { $skip = $true; break }
        }
        if ($skip) { continue }
        $state = @{
            InFence          = $false
            FenceChar        = ''
            FenceLength      = 0
            PreviousDocBlank = $false
            Findings         = [System.Collections.ArrayList]::new()
        }
        $lineNumber = 0
        $inBlockDoc = $false
        foreach ($line in @(Get-Content -LiteralPath $full)) {
            $lineNumber++
            $trimmed = $line.TrimStart()
            if ($inBlockDoc) {
                $content = $line
                $endIndex = $line.IndexOf('*/')
                if ($endIndex -ge 0) {
                    $content = $line.Substring(0, $endIndex)
                    $inBlockDoc = $false
                }
                $content = $content.TrimStart()
                if ($content.StartsWith('*')) { $content = $content.Substring(1) }
                if ($content.StartsWith(' ')) { $content = $content.Substring(1) }
                Test-DocContentLine -State $state -Content $content -LineNumber $lineNumber -FilePath $full
                continue
            }
            if ($trimmed.StartsWith('/**/') -or $trimmed.StartsWith('/*!*/')) {
                $state.InFence = $false
                $state.FenceChar = ''
                $state.FenceLength = 0
                $state.PreviousDocBlank = $false
                continue
            }
            if ($trimmed.StartsWith('/**') -or $trimmed.StartsWith('/*!')) {
                $body = $trimmed.Substring(3)
                $endIndex = $body.IndexOf('*/')
                if ($endIndex -ge 0) {
                    $content = $body.Substring(0, $endIndex)
                } else {
                    $content = $body
                    $inBlockDoc = $true
                }
                if ($content.StartsWith(' ')) { $content = $content.Substring(1) }
                Test-DocContentLine -State $state -Content $content -LineNumber $lineNumber -FilePath $full
                continue
            }
            if (($trimmed.StartsWith('///') -and -not $trimmed.StartsWith('////')) -or $trimmed.StartsWith('//!')) {
                $content = $trimmed.Substring(3)
                if ($content.StartsWith(' ')) { $content = $content.Substring(1) }
                Test-DocContentLine -State $state -Content $content -LineNumber $lineNumber -FilePath $full
                continue
            }
            $docAttr = [regex]::Match($trimmed, '^#!?\[\s*doc\s*=\s*(?<value>.*)\]\s*$')
            if ($docAttr.Success) {
                $attrLines = @(Get-DocAttributeContent -Value $docAttr.Groups['value'].Value.Trim())
                if ($attrLines.Count -gt 0) {
                    foreach ($attrLine in $attrLines) {
                        Test-DocContentLine -State $state -Content $attrLine -LineNumber $lineNumber -FilePath $full
                    }
                    continue
                }
            }
            $state.InFence = $false
            $state.FenceChar = ''
            $state.FenceLength = 0
            $state.PreviousDocBlank = $false
        }
        foreach ($finding in $state.Findings) { [void]$findings.Add($finding) }
    }
    return $findings
}

function Assert-NoDocTests {
    param(
        [string[]]$PackageRoots,
        [string[]]$SkipRoots = @()
    )
    $normalizedRoots = @()
    foreach ($root in $PackageRoots) {
        if (-not $root) { continue }
        $full = ([System.IO.Path]::GetFullPath($root)).TrimEnd('\')
        if ($normalizedRoots -notcontains $full) { $normalizedRoots += $full }
    }
    # Scan the outermost selected roots only; a selected nested package is
    # already covered by its parent's recursive scan, so dedupe it here.
    $sortedRoots = @($normalizedRoots | Sort-Object { $_.Length })
    $effectiveRoots = @()
    foreach ($root in $sortedRoots) {
        $nested = $false
        foreach ($existing in $effectiveRoots) {
            if ($root -eq $existing -or $root.StartsWith($existing + '\', [System.StringComparison]::OrdinalIgnoreCase)) {
                $nested = $true
                break
            }
        }
        if (-not $nested) { $effectiveRoots += $root }
    }
    $normalizedSkip = @()
    foreach ($skip in $SkipRoots) {
        if (-not $skip) { continue }
        $full = ([System.IO.Path]::GetFullPath($skip)).TrimEnd('\')
        if ($normalizedSkip -notcontains $full) { $normalizedSkip += $full }
    }
    $seen = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    $findings = @()
    foreach ($root in $effectiveRoots) {
        foreach ($finding in @(Get-DocTestFindings -PackageRoot $root -SkipRoots $normalizedSkip)) {
            $key = "$($finding.File):$($finding.Line)"
            if ($seen.ContainsKey($key)) { continue }
            $seen[$key] = $true
            $findings += $finding
        }
    }
    if ($findings.Count -gt 0) {
        $locations = @($findings | ForEach-Object { "$($_.File):$($_.Line)" }) -join ', '
        throw "doc tests are not run by run-test-binaries.ps1; add them to the test plan or remove the doc code block: $locations"
    }
}

function Assert-AuthCacheRootTargets {
    param(
        [array]$Binaries,
        [string[]]$Packages,
        [switch]$AllowSubset
    )
    $selected = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($name in $Packages) { $selected[$name] = $true }
    $byKey = @{}
    foreach ($binary in @($Binaries)) { $byKey["$($binary.Package):$($binary.Target)"] = $binary }
    foreach ($packageName in @($script:AuthCacheRootTargets.Keys)) {
        if (-not $selected.ContainsKey($packageName)) { continue }
        foreach ($targetName in @($script:AuthCacheRootTargets[$packageName])) {
            $key = "$($packageName):$($targetName)"
            if (-not $byKey.ContainsKey($key)) {
                if ($AllowSubset) { continue }
                throw "auth/oauth target '$targetName' for package '$packageName' was not found among the discovered test binaries"
            }
        }
    }
}

function Select-SerialTailBinaries {
    param(
        [array]$Binaries,
        [string[]]$Packages,
        [AllowNull()][string[]]$SerialTailOverride = $null,
        [switch]$AllowSubset
    )
    $selected = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($name in $Packages) { $selected[$name] = $true }
    $entries = @()
    if ($null -eq $SerialTailOverride) {
        foreach ($packageName in @($script:SerialTailTargets.Keys)) {
            if (-not $selected.ContainsKey($packageName)) { continue }
            foreach ($targetName in @($script:SerialTailTargets[$packageName])) {
                $entries += [pscustomobject]@{ Package = $packageName; Target = $targetName }
            }
        }
    } else {
        foreach ($entry in @($SerialTailOverride)) {
            if ($entry -match '^(.*?):(.*)$') {
                $packageName = $Matches[1]
                $targetName = $Matches[2]
                if ($selected.ContainsKey($packageName)) {
                    $entries += [pscustomobject]@{ Package = $packageName; Target = $targetName }
                }
            } else {
                foreach ($packageName in $Packages) {
                    $entries += [pscustomobject]@{ Package = $packageName; Target = $entry }
                }
            }
        }
    }
    $byKey = @{}
    foreach ($binary in @($Binaries)) {
        $byKey["$($binary.Package):$($binary.Target)"] = $binary
    }
    $tail = @()
    $tailKeys = @{}
    foreach ($entry in $entries) {
        $key = "$($entry.Package):$($entry.Target)"
        if (-not $byKey.ContainsKey($key)) {
            if ($AllowSubset) { continue }
            throw "serial-tail target '$($entry.Target)' for package '$($entry.Package)' was not found among the discovered test binaries"
        }
        if ($tailKeys.ContainsKey($key)) { continue }
        $tailKeys[$key] = $true
        $tail += $byKey[$key]
    }
    $parallel = @($Binaries | Where-Object { -not $tailKeys.ContainsKey("$($_.Package):$($_.Target)") })
    return [pscustomobject]@{ Parallel = $parallel; Tail = $tail }
}

function Get-OrderedParallelBinaries {
    param([array]$Binaries)
    $used = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    $ordered = @()
    foreach ($targetName in $script:SlowFirstTargets) {
        foreach ($binary in @($Binaries)) {
            if ($binary.Target -eq $targetName -and -not $used.ContainsKey($binary.Executable)) {
                $ordered += $binary
                $used[$binary.Executable] = $true
            }
        }
    }
    foreach ($binary in @($Binaries)) {
        if (-not $used.ContainsKey($binary.Executable)) {
            $ordered += $binary
            $used[$binary.Executable] = $true
        }
    }
    return $ordered
}

function Get-BinaryJobEnvironment {
    param(
        [hashtable]$GlobalEnv,
        [hashtable]$PackageEnv,
        [string]$Package,
        [string]$Target,
        [string]$OAuthCacheRoot,
        [string]$LogBase
    )
    $environment = @{}
    if ($null -ne $GlobalEnv) {
        foreach ($key in @($GlobalEnv.Keys)) {
            $environment[[string]$key] = [string]$GlobalEnv[$key]
        }
    }
    if ($null -ne $PackageEnv -and $PackageEnv.ContainsKey($Package)) {
        $packageMap = $PackageEnv[$Package]
        if ($null -ne $packageMap) {
            foreach ($key in @($packageMap.Keys)) {
                $environment[[string]$key] = [string]$packageMap[$key]
            }
        }
    }
    if ($script:AuthCacheRootTargets.Contains($Package) -and (@($script:AuthCacheRootTargets[$Package]) -contains $Target)) {
        $cacheRoot = Join-Path $OAuthCacheRoot $LogBase
        New-Item -ItemType Directory -Force -Path $cacheRoot | Out-Null
        $environment['FLEX_ODBC_OAUTH_CACHE_ROOT'] = $cacheRoot
    }
    return $environment
}

function New-BinaryJob {
    param(
        [Parameter(Mandatory)]$Binary,
        [hashtable]$GlobalEnv = @{},
        [hashtable]$PackageEnv = @{},
        [int]$PackageTimeoutSeconds = 900,
        [int]$HarnessTimeoutSeconds = 1200,
        [string]$OAuthCacheRoot = '',
        [string]$LogBase = ''
    )
    $base = if ($LogBase) { $LogBase } else { ("{0}--{1}" -f $Binary.Package, $Binary.Target) -replace '[^A-Za-z0-9_.-]', '_' }
    $timeout = if ($Binary.Package -eq 'flex-odbc-test-harness') { $HarnessTimeoutSeconds } else { $PackageTimeoutSeconds }
    $environment = Get-BinaryJobEnvironment -GlobalEnv $GlobalEnv -PackageEnv $PackageEnv `
        -Package $Binary.Package -Target $Binary.Target -OAuthCacheRoot $OAuthCacheRoot -LogBase $base
    return @{
        Name             = "$($Binary.Package)/$($Binary.Target)"
        Package          = $Binary.Package
        Target           = $Binary.Target
        FilePath         = $Binary.Executable
        Args             = @('--test-threads=1')
        WorkingDirectory = $Binary.WorkingDirectory
        TimeoutSeconds   = $timeout
        Env              = $environment
        LogBase          = $base
    }
}

function Stop-ProcessTreeFromFile {
    param([string]$PidFile)
    if (-not $PidFile -or -not (Test-Path -LiteralPath $PidFile)) { return }
    $childProcessId = 0
    try {
        $raw = (Get-Content -LiteralPath $PidFile -Raw).Trim()
        if (-not [int]::TryParse($raw, [ref]$childProcessId) -or $childProcessId -le 0) { return }
        $process = [System.Diagnostics.Process]::GetProcessById($childProcessId)
        $process.Kill($true)
        $process.WaitForExit()
    } catch {
        # The child exited between the backstop check and the kill.
    }
}

function Add-TimeoutLogLine {
    param(
        [string]$LogFile,
        [string]$Name,
        [int]$TimeoutSeconds
    )
    $line = "[timeout] {0}: killed after {1}s (process tree)" -f $Name, $TimeoutSeconds
    $existing = ''
    if (Test-Path -LiteralPath $LogFile) {
        try { $existing = [System.IO.File]::ReadAllText($LogFile) } catch { $existing = '' }
    }
    if ($existing -match [regex]::Escape($line)) { return }
    if ($existing -and -not $existing.EndsWith("`n")) { $existing += "`r`n" }
    [System.IO.File]::WriteAllText($LogFile, $existing + $line)
}

function Invoke-BinaryWave {
    # Run each job as its own process at most $Throttle at a time. A timed-out
    # job is killed as a process tree by Invoke-Process and reported as 124.
    # Returns every result; the caller decides whether to fail.
    param(
        [AllowEmptyCollection()][array]$Jobs = @(),
        [int]$Throttle = 3,
        [Parameter(Mandatory)][string]$LogRoot,
        [Parameter(Mandatory)][string]$HelperPath,
        [string[]]$StrippedNames = @(),
        [int]$BackstopGraceSeconds = 30,
        [switch]$Quiet
    )
    if ($Throttle -lt 1) { $Throttle = 1 }
    if (@($Jobs).Count -eq 0) { return @() }
    New-Item -ItemType Directory -Force -Path $LogRoot | Out-Null

    $runner = {
        param($Job, $ExitFile, $LogFile, $PidFile, $HelperPath, $StrippedNames)
        . $HelperPath
        foreach ($name in @($StrippedNames)) {
            Remove-Item -Path "Env:$name" -ErrorAction SilentlyContinue
        }
        if ($null -ne $Job.Env) {
            foreach ($name in @($Job.Env.Keys)) {
                Set-Item -Path "Env:$name" -Value ([string]$Job.Env[$name])
            }
        }
        $code = 1
        $timeout = 0
        if ($null -ne $Job.TimeoutSeconds) { $timeout = [int]$Job.TimeoutSeconds }
        try {
            $code = Invoke-Process -FilePath $Job.FilePath -Arguments @($Job.Args) `
                -WorkingDirectory $Job.WorkingDirectory -LogFile $LogFile `
                -TimeoutSeconds $timeout -JobName $Job.Name -PidFile $PidFile
        } catch {
            Set-Content -Path $LogFile -Value $_
        }
        Set-Content -Path $ExitFile -Value $code
        exit $code
    }

    $pending = [System.Collections.Queue]::new()
    foreach ($job in @($Jobs)) { $pending.Enqueue($job) }
    $running = @()
    $results = @()
    $usedLogBases = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    while ($pending.Count -gt 0 -or $running.Count -gt 0) {
        while ($running.Count -lt $Throttle -and $pending.Count -gt 0) {
            $job = $pending.Dequeue()
            $base = if ($job.LogBase) { [string]$job.LogBase } else { (([string]$job.Name) -replace '[^A-Za-z0-9_.-]', '_') }
            $uniqueBase = $base
            $suffix = 1
            while ($usedLogBases.ContainsKey($uniqueBase)) {
                $uniqueBase = "$base-$suffix"
                $suffix++
            }
            $usedLogBases[$uniqueBase] = $true
            $logFile = Join-Path $LogRoot ($uniqueBase + '.log')
            $exitFile = Join-Path $LogRoot ($uniqueBase + '.exit')
            $pidFile = Join-Path $LogRoot ($uniqueBase + '.pid')
            $timeout = 0
            if ($null -ne $job.TimeoutSeconds) { $timeout = [int]$job.TimeoutSeconds }
            $processJob = Start-Job -ScriptBlock $runner -ArgumentList $job, $exitFile, $logFile, $pidFile, $HelperPath, $StrippedNames
            $running += [pscustomobject]@{
                Name    = [string]$job.Name
                Job     = $processJob
                Log     = $logFile
                Exit    = $exitFile
                PidFile = $pidFile
                Start   = [DateTime]::UtcNow
                Timeout = $timeout
            }
        }
        if ($running.Count -eq 0) { break }
        $completed = @(Wait-Job -Job @($running | ForEach-Object { $_.Job }) -Any -Timeout 5)
        foreach ($processJob in $completed) {
            $item = $running | Where-Object { $_.Job.Id -eq $processJob.Id } | Select-Object -First 1
            if (-not $item) { continue }
            $null = Receive-Job -Job $processJob
            Remove-Job -Job $processJob -Force
            $code = if (Test-Path -LiteralPath $item.Exit) {
                [int]((Get-Content -LiteralPath $item.Exit -Raw).Trim())
            } else {
                1
            }
            $seconds = ([DateTime]::UtcNow - $item.Start).TotalSeconds
            $results += [pscustomobject]@{
                Name     = $item.Name
                ExitCode = $code
                Seconds  = $seconds
                Log      = $item.Log
            }
            $running = @($running | Where-Object { $_.Job.Id -ne $processJob.Id })
            if (-not $Quiet) {
                if ($code -eq 0) {
                    Write-Host ("  {0,-44} {1,7:N1}s  pass" -f $item.Name, $seconds) -ForegroundColor DarkGray
                } elseif ($code -eq 124) {
                    Write-Host ("  {0,-44} {1,7:N1}s  TIMEOUT ({2}s)" -f $item.Name, $seconds, $item.Timeout) -ForegroundColor Red
                } else {
                    Write-Host ("  {0,-44} {1,7:N1}s  FAIL ({2})" -f $item.Name, $seconds, $code) -ForegroundColor Red
                }
            }
        }
        # Backstop for a wedged helper: kill the child process tree (recorded
        # in the pid file), stop the helper runspace, append the timeout line,
        # and record 124.
        foreach ($item in @($running)) {
            if ($item.Timeout -le 0) { continue }
            $seconds = ([DateTime]::UtcNow - $item.Start).TotalSeconds
            if ($seconds -lt ($item.Timeout + $BackstopGraceSeconds)) { continue }
            $jobId = $item.Job.Id
            Stop-ProcessTreeFromFile -PidFile $item.PidFile
            Stop-Job -Job $item.Job -ErrorAction SilentlyContinue
            $null = Wait-Job -Job $item.Job -Timeout 5
            Remove-Job -Job $item.Job -Force -ErrorAction SilentlyContinue
            Add-TimeoutLogLine -LogFile $item.Log -Name $item.Name -TimeoutSeconds ([int]$item.Timeout)
            $results += [pscustomobject]@{
                Name     = $item.Name
                ExitCode = 124
                Seconds  = $seconds
                Log      = $item.Log
            }
            if (-not $Quiet) {
                Write-Host ("  {0,-44} {1,7:N1}s  TIMEOUT ({2}s)" -f $item.Name, $seconds, $item.Timeout) -ForegroundColor Red
            }
            $running = @($running | Where-Object { $_.Job.Id -ne $jobId })
        }
    }
    return $results
}

function Invoke-TestBins {
    param(
        [string[]]$Package,
        [string[]]$Target,
        [hashtable]$Env,
        [hashtable]$PackageEnv,
        [AllowNull()][string[]]$SerialTail,
        [int]$Throttle,
        [int]$PackageTimeoutSeconds,
        [int]$HarnessTimeoutSeconds,
        [string]$LogRoot,
        [string]$RepoRoot
    )
    $workspacePackages = @(Get-WorkspacePackages -RepoRoot $RepoRoot)
    $byName = @{}
    $manifestPackageMap = [System.Collections.Hashtable]::new([System.StringComparer]::OrdinalIgnoreCase)
    $allRoots = @()
    foreach ($workspacePackage in $workspacePackages) {
        $byName[$workspacePackage.Name] = $workspacePackage
        $manifestPackageMap[$workspacePackage.ManifestPath] = $workspacePackage.Name
        $allRoots += $workspacePackage.Root
    }
    if (@($Package).Count -eq 0) {
        throw '-Package requires at least one workspace package.'
    }
    $selectedPackages = @()
    $selectedNames = @()
    foreach ($name in $Package) {
        if (-not $byName.ContainsKey($name)) {
            throw "unknown package '$name'; not a workspace member"
        }
        $selectedPackages += $byName[$name]
        $selectedNames += $name
    }
    $selectedRoots = @($selectedPackages | ForEach-Object { $_.Root })
    $skipRoots = @($allRoots | Where-Object { $selectedRoots -notcontains $_ })

    $discovered = @(Get-DiscoveredTestBinaries -Package $selectedNames -Target $Target `
            -RepoRoot $RepoRoot -ManifestPackageMap $manifestPackageMap)
    if ($discovered.Count -eq 0) {
        throw ("no test binaries were discovered for: " + ($selectedNames -join ', '))
    }
    Assert-NoDocTests -PackageRoots $selectedRoots -SkipRoots $skipRoots
    $allowSubset = @($Target).Count -gt 0
    Assert-AuthCacheRootTargets -Binaries $discovered -Packages $selectedNames -AllowSubset:$allowSubset
    $schedule = Select-SerialTailBinaries -Binaries $discovered -Packages $selectedNames `
        -SerialTailOverride $SerialTail -AllowSubset:$allowSubset

    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    if (-not $LogRoot) {
        $LogRoot = Join-Path $RepoRoot ".local\test-fast-logs\$stamp"
    } else {
        $LogRoot = [System.IO.Path]::GetFullPath($LogRoot)
    }
    New-Item -ItemType Directory -Force -Path $LogRoot | Out-Null

    $oauthRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-oauth-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $oauthRoot | Out-Null
    try {
        $common = @{
            GlobalEnv              = $Env
            PackageEnv             = $PackageEnv
            PackageTimeoutSeconds  = $PackageTimeoutSeconds
            HarnessTimeoutSeconds  = $HarnessTimeoutSeconds
            OAuthCacheRoot         = $oauthRoot
        }
        $parallelJobs = @()
        foreach ($binary in @(Get-OrderedParallelBinaries -Binaries $schedule.Parallel)) {
            $parallelJobs += New-BinaryJob -Binary $binary @common
        }
        $tailJobs = @()
        foreach ($binary in @($schedule.Tail)) {
            $tailJobs += New-BinaryJob -Binary $binary @common
        }

        $results = @()
        $results += @(Invoke-BinaryWave -Jobs $parallelJobs -Throttle $Throttle -LogRoot $LogRoot `
                -HelperPath $HarnessInvocation -StrippedNames $script:StrippedEnvironmentNames)
        $results += @(Invoke-BinaryWave -Jobs $tailJobs -Throttle 1 -LogRoot $LogRoot `
                -HelperPath $HarnessInvocation -StrippedNames $script:StrippedEnvironmentNames)

        Write-Host "Logs: $LogRoot" -ForegroundColor DarkGray
        $failed = @($results | Where-Object { $_.ExitCode -ne 0 })
        if ($failed.Count -gt 0) {
            foreach ($failure in $failed) {
                Write-Host ''
                Write-Host "--- $($failure.Name) (exit $($failure.ExitCode); log: $($failure.Log)) ---" -ForegroundColor Red
                if (Test-Path -LiteralPath $failure.Log) {
                    Get-Content -LiteralPath $failure.Log -Tail 80 | ForEach-Object { Write-Host $_ }
                }
            }
            throw ("test binaries failed: {0}" -f (($failed | ForEach-Object { $_.Name }) -join ', '))
        }
        return $results
    } finally {
        Remove-Item -LiteralPath $oauthRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Invoke-RunnerSelfTest {
    function Assert-RunnerCase([string]$Name, [bool]$Condition, [string]$Detail) {
        if (-not $Condition) {
            throw "run-test-binaries self-test '$Name': $Detail"
        }
        Write-Host "PASS $Name"
    }
    function Test-ProcessAlive([int]$ProcessId) {
        try { $null = Get-Process -Id $ProcessId -ErrorAction Stop; return $true } catch { return $false }
    }

    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-runner-selftest-' + [guid]::NewGuid().ToString('N'))
    $tempFull = [System.IO.Path]::GetFullPath($temp)
    New-Item -ItemType Directory -Force -Path $tempFull | Out-Null
    $savedEnvironment = @{}
    foreach ($name in @($script:StrippedEnvironmentNames) + @('FLEX_ODBC_SELFTEST_INHERIT')) {
        $savedEnvironment[$name] = [Environment]::GetEnvironmentVariable($name)
    }
    try {
        # --- JSON discovery and dedupe ---
        $pkgA = Join-Path $tempFull 'pkg-a'
        $pkgB = Join-Path $tempFull 'pkg-b'
        New-Item -ItemType Directory -Force -Path $pkgA, $pkgB | Out-Null
        $manifestA = Join-Path $pkgA 'Cargo.toml'
        $manifestB = Join-Path $pkgB 'Cargo.toml'
        Set-Content -LiteralPath $manifestA -Value "[package]`nname = `"fake-a`"" -Encoding utf8
        Set-Content -LiteralPath $manifestB -Value "[package]`nname = `"fake-b`"" -Encoding utf8
        $exeA = Join-Path $tempFull 'fake-a.exe'
        $exeB = Join-Path $tempFull 'fake-b.exe'
        $artifactLines = @(
            (@{ reason = 'compiler-artifact'; executable = $exeA; manifest_path = $manifestA; profile = @{ test = $true }; target = @{ name = 'alpha' } } | ConvertTo-Json -Compress -Depth 5),
            (@{ reason = 'compiler-artifact'; executable = $exeA; manifest_path = $manifestA; profile = @{ test = $true }; target = @{ name = 'alpha' } } | ConvertTo-Json -Compress -Depth 5),
            (@{ reason = 'compiler-artifact'; executable = $exeB; manifest_path = $manifestB; profile = @{ test = $true }; target = @{ name = 'beta' } } | ConvertTo-Json -Compress -Depth 5),
            (@{ reason = 'compiler-artifact'; executable = (Join-Path $tempFull 'not-test.exe'); manifest_path = $manifestA; profile = @{ test = $false }; target = @{ name = 'gamma' } } | ConvertTo-Json -Compress -Depth 5),
            (@{ reason = 'compiler-artifact'; executable = $null; manifest_path = $manifestA; profile = @{ test = $true }; target = @{ name = 'delta' } } | ConvertTo-Json -Compress -Depth 5),
            (@{ reason = 'build-script-executed'; executable = (Join-Path $tempFull 'build.exe') } | ConvertTo-Json -Compress -Depth 5)
        )
        $discovered = @(ConvertFrom-CargoArtifactLines -Lines $artifactLines -ManifestPackageMap @{})
        Assert-RunnerCase 'discovery-dedupe' (
            $discovered.Count -eq 2 -and
            $discovered[0].Package -eq 'fake-a' -and
            $discovered[0].Target -eq 'alpha' -and
            $discovered[1].Package -eq 'fake-b' -and
            $discovered[1].Target -eq 'beta'
        ) "expected two unique binaries fake-a/alpha and fake-b/beta; got $(($discovered | ForEach-Object { "$($_.Package)/$($_.Target)" }) -join ', ')"

        # --- package-root working directory and --test-threads=1 ---
        $jobA = New-BinaryJob -Binary $discovered[0] -OAuthCacheRoot (Join-Path $tempFull 'oauth')
        Assert-RunnerCase 'package-root-cwd' (
            $jobA.WorkingDirectory -eq $pkgA -and $jobA.WorkingDirectory -ne $tempFull -and
            (@($jobA.Args) -join ' ') -eq '--test-threads=1'
        ) "expected working directory '$pkgA' and args '--test-threads=1'; got '$($jobA.WorkingDirectory)' and '$(@($jobA.Args) -join ' ')'"

        $probeScript = Join-Path $tempFull 'probe.ps1'
        $probeBody = @'
$data = [ordered]@{ cwd = (Get-Location).Path }
foreach ($name in @('FLEX_ODBC_DLL', 'FLEX_ODBC_SETUP_DLL', 'PROTO_COMPAT_BASE', 'FLEX_ODBC_REAL_TLS', 'FLEX_ODBC_OAUTH_CACHE_ROOT', 'FLEX_ODBC_SELFTEST_INHERIT')) {
    $data[$name] = [Environment]::GetEnvironmentVariable($name)
}
$data | ConvertTo-Json | Set-Content -LiteralPath $env:PROBE_OUT
'@
        Set-Content -LiteralPath $probeScript -Value $probeBody -Encoding utf8
        $pwshPath = (Get-Process -Id $PID).Path
        $probeOut = Join-Path $tempFull 'probe-cwd.json'
        $probeJob = @{
            Name             = 'selftest/cwd-probe'
            Package          = 'fake-a'
            Target           = 'alpha'
            FilePath         = $pwshPath
            Args             = @('-NoProfile', '-NonInteractive', '-File', $probeScript)
            WorkingDirectory = $pkgA
            TimeoutSeconds   = 20
            Env              = @{ PROBE_OUT = $probeOut }
            LogBase          = 'selftest--cwd-probe'
        }
        $probeResults = @(Invoke-BinaryWave -Jobs @($probeJob) -Throttle 1 -LogRoot (Join-Path $tempFull 'logs') `
                -HelperPath $HarnessInvocation -StrippedNames $script:StrippedEnvironmentNames -Quiet)
        $probeData = if (Test-Path -LiteralPath $probeOut) { Get-Content -LiteralPath $probeOut -Raw | ConvertFrom-Json } else { $null }
        Assert-RunnerCase 'cwd-probe' (
            $probeResults.Count -eq 1 -and $probeResults[0].ExitCode -eq 0 -and $null -ne $probeData -and
            $probeData.cwd -eq $pkgA
        ) "the child did not report package-root cwd '$pkgA'"

        # --- serial-tail membership ---
        $tailBinaries = @()
        $tailPackages = @($script:SerialTailTargets.Keys)
        foreach ($packageName in $tailPackages) {
            foreach ($targetName in @($script:SerialTailTargets[$packageName])) {
                $tailBinaries += [pscustomobject]@{
                    Package = $packageName; Target = $targetName
                    Executable = "C:\fake\$packageName-$targetName.exe"
                    ManifestPath = "C:\fake\$packageName\Cargo.toml"
                    WorkingDirectory = "C:\fake\$packageName"
                }
            }
        }
        $tailBinaries += @(
            [pscustomobject]@{ Package = 'flex-odbc-abi-tests'; Target = 'export_table'; Executable = 'C:\fake\abi-export_table.exe'; ManifestPath = 'C:\fake\abi\Cargo.toml'; WorkingDirectory = 'C:\fake\abi' },
            [pscustomobject]@{ Package = 'flex-odbc-test-harness'; Target = 'function_baseline_replay'; Executable = 'C:\fake\harness-replay.exe'; ManifestPath = 'C:\fake\harness\Cargo.toml'; WorkingDirectory = 'C:\fake\harness' },
            [pscustomobject]@{ Package = 'flex-odbc-test-harness'; Target = 'query_baseline_replay'; Executable = 'C:\fake\harness-query.exe'; ManifestPath = 'C:\fake\harness\Cargo.toml'; WorkingDirectory = 'C:\fake\harness' },
            [pscustomobject]@{ Package = 'flex-odbc-test-harness'; Target = 'async_worker_pin'; Executable = 'C:\fake\harness-async.exe'; ManifestPath = 'C:\fake\harness\Cargo.toml'; WorkingDirectory = 'C:\fake\harness' }
        )
        $tailSchedule = Select-SerialTailBinaries -Binaries $tailBinaries -Packages $tailPackages -SerialTailOverride $null
        $expectedTailCount = 0
        foreach ($packageName in @($script:SerialTailTargets.Keys)) { $expectedTailCount += @($script:SerialTailTargets[$packageName]).Count }
        $tailNames = @($tailSchedule.Tail | ForEach-Object { "$($_.Package)/$($_.Target)" })
        $parallelNames = @($tailSchedule.Parallel | ForEach-Object { "$($_.Package)/$($_.Target)" })
        Assert-RunnerCase 'serial-tail-membership' (
            $tailSchedule.Tail.Count -eq $expectedTailCount -and
            $tailNames -contains 'flex-odbc/flex_odbc' -and
            $tailNames -contains 'flex-odbc-abi-tests/multi_driver_key' -and
            $tailNames -contains 'flex-odbc-test-harness/teardown_deadline' -and
            $tailNames -contains 'flex-odbc-rust-sample/launch_material_channel' -and
            $parallelNames -contains 'flex-odbc-abi-tests/export_table' -and
            $parallelNames -contains 'flex-odbc-test-harness/function_baseline_replay' -and
            $parallelNames -contains 'flex-odbc-test-harness/async_worker_pin'
        ) "tail=$($tailNames -join ', '); parallel=$($parallelNames -join ', ')"
        $missingTail = @($tailBinaries | Where-Object { $_.Package -ne 'flex-odbc-rust-sample' -or $_.Target -ne 'launch_material_channel' })
        $missingThrew = $false
        try {
            $null = Select-SerialTailBinaries -Binaries $missingTail -Packages $tailPackages -SerialTailOverride $null
        } catch {
            $missingThrew = ([string]$_.Exception.Message).Contains('launch_material_channel')
        }
        Assert-RunnerCase 'serial-tail-missing-target-throws' $missingThrew 'a renamed or missing serial-tail target must fail'
        $subsetSchedule = Select-SerialTailBinaries -Binaries $missingTail -Packages $tailPackages `
            -SerialTailOverride $null -AllowSubset
        Assert-RunnerCase 'serial-tail-target-subset' (
            $subsetSchedule.Tail.Count -eq ($expectedTailCount - 1)
        ) "expected $($expectedTailCount - 1) tail targets with one filtered out; got $($subsetSchedule.Tail.Count)"

        # --- env scoping and per-binary OAuth cache roots ---
        $authJobs = @()
        $authPairs = @()
        foreach ($packageName in @($script:AuthCacheRootTargets.Keys)) {
            foreach ($targetName in @($script:AuthCacheRootTargets[$packageName])) {
                $authPairs += [pscustomobject]@{ Package = $packageName; Target = $targetName }
                $authJob = New-BinaryJob -Binary ([pscustomobject]@{
                        Package = $packageName; Target = $targetName; Executable = "C:\fake\$targetName.exe"
                        ManifestPath = "C:\fake\$packageName\Cargo.toml"; WorkingDirectory = "C:\fake\$packageName"
                    }) -GlobalEnv @{ FLEX_ODBC_DLL = 'explicit.dll' } `
                    -PackageEnv @{ 'flex-odbc-abi-tests' = @{ FLEX_ODBC_SETUP_DLL = 'explicit-setup.dll' } } `
                    -OAuthCacheRoot (Join-Path $tempFull 'oauth-jobs')
                $authJobs += $authJob
            }
        }
        $allAuthTargets = @($authPairs | ForEach-Object { $_.Target })
        $cacheRoots = @($authJobs | ForEach-Object { $_.Env['FLEX_ODBC_OAUTH_CACHE_ROOT'] })
        $uniqueRoots = @($cacheRoots | Sort-Object -Unique)
        $allRootsSet = (@($cacheRoots | Where-Object { $_ -and (Test-Path -LiteralPath $_) }).Count -eq $allAuthTargets.Count)
        $nonAuthJob = New-BinaryJob -Binary ([pscustomobject]@{
                Package = 'flex-odbc-abi-tests'; Target = 'connect'; Executable = 'C:\fake\connect.exe'
                ManifestPath = 'C:\fake\flex-odbc-abi-tests\Cargo.toml'; WorkingDirectory = 'C:\fake\flex-odbc-abi-tests'
            }) -GlobalEnv @{ FLEX_ODBC_DLL = 'explicit.dll' } `
            -PackageEnv @{ 'flex-odbc-abi-tests' = @{ FLEX_ODBC_SETUP_DLL = 'explicit-setup.dll' } } `
            -OAuthCacheRoot (Join-Path $tempFull 'oauth-jobs')
        $abiAuthJob = $authJobs | Where-Object { $_.Target -eq 'oauth_abi' } | Select-Object -First 1
        $harnessAuthJob = $authJobs | Where-Object { $_.Target -eq 'auth_wire' } | Select-Object -First 1
        Assert-RunnerCase 'auth-cache-uniqueness' (
            $allAuthTargets.Count -eq $cacheRoots.Count -and
            $allRootsSet -and
            $uniqueRoots.Count -eq $allAuthTargets.Count -and
            $abiAuthJob.Env['FLEX_ODBC_DLL'] -eq 'explicit.dll' -and
            $abiAuthJob.Env['FLEX_ODBC_SETUP_DLL'] -eq 'explicit-setup.dll' -and
            $harnessAuthJob.Env['FLEX_ODBC_DLL'] -eq 'explicit.dll' -and
            -not $harnessAuthJob.Env.ContainsKey('FLEX_ODBC_SETUP_DLL') -and
            -not $nonAuthJob.Env.ContainsKey('FLEX_ODBC_OAUTH_CACHE_ROOT')
        ) "auth cache roots set=$allRootsSet unique=$($uniqueRoots.Count)/$($allAuthTargets.Count)"

        $authBinaries = @($authPairs | ForEach-Object {
                [pscustomobject]@{
                    Package = $_.Package; Target = $_.Target; Executable = "C:\fake\$($_.Target).exe"
                    ManifestPath = "C:\fake\$($_.Package)\Cargo.toml"; WorkingDirectory = "C:\fake\$($_.Package)"
                }
            })
        $missingAuth = @($authBinaries | Where-Object { $_.Target -ne 'mock_default_auth' })
        $missingAuthThrew = $false
        try {
            Assert-AuthCacheRootTargets -Binaries $missingAuth -Packages @('flex-odbc-test-harness')
        } catch {
            $missingAuthThrew = ([string]$_.Exception.Message).Contains('mock_default_auth')
        }
        $subsetAuthThrew = $false
        try {
            Assert-AuthCacheRootTargets -Binaries $missingAuth -Packages @('flex-odbc-test-harness') -AllowSubset
        } catch {
            $subsetAuthThrew = $true
        }
        Assert-RunnerCase 'auth-cache-membership' ($missingAuthThrew -and -not $subsetAuthThrew) `
            "missing auth target threw=$missingAuthThrew; subset threw=$subsetAuthThrew"

        $env:FLEX_ODBC_DLL = 'parent-dll.dll'
        $env:FLEX_ODBC_SETUP_DLL = 'parent-setup.dll'
        $env:PROTO_COMPAT_BASE = 'parent-base'
        $env:FLEX_ODBC_REAL_TLS = '1'
        $env:FLEX_ODBC_OAUTH_CACHE_ROOT = 'parent-cache'
        $env:FLEX_ODBC_SELFTEST_INHERIT = 'parent-value'
        $stripOut = Join-Path $tempFull 'probe-scope.json'
        $explicitOut = Join-Path $tempFull 'probe-explicit.json'
        $stripJob = @{
            Name = 'selftest/strip'; Package = 'fake-a'; Target = 'alpha'
            FilePath = $pwshPath; Args = @('-NoProfile', '-NonInteractive', '-File', $probeScript)
            WorkingDirectory = $pkgA; TimeoutSeconds = 20
            Env = @{ PROBE_OUT = $stripOut }; LogBase = 'selftest--strip'
        }
        $explicitJob = @{
            Name = 'selftest/explicit'; Package = 'flex-odbc-abi-tests'; Target = 'oauth_abi'
            FilePath = $pwshPath; Args = @('-NoProfile', '-NonInteractive', '-File', $probeScript)
            WorkingDirectory = $pkgA; TimeoutSeconds = 20
            Env = @{ PROBE_OUT = $explicitOut; FLEX_ODBC_DLL = 'explicit-dll.dll'; FLEX_ODBC_OAUTH_CACHE_ROOT = (Join-Path $tempFull 'explicit-cache') }
            LogBase = 'selftest--explicit'
        }
        $scopeResults = @(Invoke-BinaryWave -Jobs @($stripJob, $explicitJob) -Throttle 2 -LogRoot (Join-Path $tempFull 'logs') `
                -HelperPath $HarnessInvocation -StrippedNames $script:StrippedEnvironmentNames -Quiet)
        $stripData = if (Test-Path -LiteralPath $stripOut) { Get-Content -LiteralPath $stripOut -Raw | ConvertFrom-Json } else { $null }
        $explicitData = if (Test-Path -LiteralPath $explicitOut) { Get-Content -LiteralPath $explicitOut -Raw | ConvertFrom-Json } else { $null }
        Assert-RunnerCase 'env-scoping' (
            $scopeResults.Count -eq 2 -and
            $null -ne $stripData -and
            [string]::IsNullOrEmpty([string]$stripData.FLEX_ODBC_DLL) -and
            [string]::IsNullOrEmpty([string]$stripData.FLEX_ODBC_SETUP_DLL) -and
            [string]::IsNullOrEmpty([string]$stripData.PROTO_COMPAT_BASE) -and
            [string]::IsNullOrEmpty([string]$stripData.FLEX_ODBC_REAL_TLS) -and
            [string]::IsNullOrEmpty([string]$stripData.FLEX_ODBC_OAUTH_CACHE_ROOT) -and
            $stripData.FLEX_ODBC_SELFTEST_INHERIT -eq 'parent-value' -and
            $null -ne $explicitData -and
            $explicitData.FLEX_ODBC_DLL -eq 'explicit-dll.dll' -and
            $explicitData.FLEX_ODBC_OAUTH_CACHE_ROOT -eq (Join-Path $tempFull 'explicit-cache') -and
            [string]::IsNullOrEmpty([string]$explicitData.PROTO_COMPAT_BASE)
        ) "strip=$($stripData | ConvertTo-Json -Compress); explicit=$($explicitData | ConvertTo-Json -Compress)"

        # --- timeout and exit handling, failure collection after all jobs ---
        $exitScript = Join-Path $tempFull 'exit7.ps1'
        Set-Content -LiteralPath $exitScript -Value 'exit 7' -Encoding utf8
        $sleepScript = Join-Path $tempFull 'sleep.ps1'
        $sleepBody = @'
Set-Content -LiteralPath $env:SLEEP_PID_FILE -Value $PID
Start-Sleep -Seconds 30
'@
        Set-Content -LiteralPath $sleepScript -Value $sleepBody -Encoding utf8
        $sleepPidFile = Join-Path $tempFull 'sleep.pid'
        $timeoutLogs = Join-Path $tempFull 'timeout-logs'
        $timeoutJobs = @(
            @{
                Name = 'selftest/exit7'; Package = 'fake-a'; Target = 'alpha'
                FilePath = $pwshPath; Args = @('-NoProfile', '-NonInteractive', '-File', $exitScript)
                WorkingDirectory = $pkgA; TimeoutSeconds = 20; Env = @{}; LogBase = 'selftest--exit7'
            },
            @{
                Name = 'selftest/timeout'; Package = 'fake-a'; Target = 'beta'
                FilePath = $pwshPath; Args = @('-NoProfile', '-NonInteractive', '-File', $sleepScript)
                WorkingDirectory = $pkgA; TimeoutSeconds = 2; Env = @{ SLEEP_PID_FILE = $sleepPidFile }; LogBase = 'selftest--timeout'
            }
        )
        $timeoutResults = @(Invoke-BinaryWave -Jobs $timeoutJobs -Throttle 1 -LogRoot $timeoutLogs `
                -HelperPath $HarnessInvocation -StrippedNames $script:StrippedEnvironmentNames -Quiet)
        $exitResult = $timeoutResults | Where-Object { $_.Name -eq 'selftest/exit7' } | Select-Object -First 1
        $timeoutResult = $timeoutResults | Where-Object { $_.Name -eq 'selftest/timeout' } | Select-Object -First 1
        $timeoutLog = if ($timeoutResult) { Get-Content -LiteralPath $timeoutResult.Log -Raw } else { '' }
        $sleepChildAlive = $false
        if (Test-Path -LiteralPath $sleepPidFile) {
            $sleepPid = [int]((Get-Content -LiteralPath $sleepPidFile -Raw).Trim())
            $sleepChildAlive = Test-ProcessAlive $sleepPid
        }
        Assert-RunnerCase 'timeout-exit' (
            $timeoutResults.Count -eq 2 -and
            $null -ne $exitResult -and $exitResult.ExitCode -eq 7 -and
            $null -ne $timeoutResult -and $timeoutResult.ExitCode -eq 124 -and
            $timeoutLog.Contains('[timeout] selftest/timeout: killed after 2s (process tree)') -and
            -not $sleepChildAlive
        ) "results=$($timeoutResults | ForEach-Object { "$($_.Name)=$($_.ExitCode)" } | Join-String -Separator ', '); logHasTimeout=$($timeoutLog.Contains('[timeout] selftest/timeout'))"

        # --- backstop: kill child tree and log timeout when helper wedges ---
        $fakeHelper = Join-Path $tempFull 'wedged-helper.ps1'
        $fakeHelperBody = @'
function Invoke-Process {
    param(
        [Parameter(Mandatory)][string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$WorkingDirectory,
        [Parameter(Mandatory)][string]$LogFile,
        [int]$TimeoutSeconds = 0,
        [string]$JobName,
        [string]$PidFile = ''
    )
    $child = Start-Process -FilePath $FilePath -ArgumentList ($Arguments -join ' ') -PassThru -WindowStyle Hidden
    if ($PidFile) { Set-Content -LiteralPath $PidFile -Value $child.Id }
    Start-Sleep -Seconds 30
    return 0
}
'@
        Set-Content -LiteralPath $fakeHelper -Value $fakeHelperBody -Encoding utf8
        $backstopChildPidFile = Join-Path $tempFull 'backstop-child.pid'
        $backstopJob = @{
            Name = 'selftest/backstop'; Package = 'fake-a'; Target = 'alpha'
            FilePath = $pwshPath; Args = @('-NoProfile', '-NonInteractive', '-File', $sleepScript)
            WorkingDirectory = $pkgA; TimeoutSeconds = 1
            Env = @{ SLEEP_PID_FILE = $backstopChildPidFile }; LogBase = 'selftest--backstop'
        }
        $backstopResults = @(Invoke-BinaryWave -Jobs @($backstopJob) -Throttle 1 `
                -LogRoot (Join-Path $tempFull 'backstop-logs') -HelperPath $fakeHelper `
                -StrippedNames $script:StrippedEnvironmentNames -BackstopGraceSeconds 1 -Quiet)
        $backstopResult = $backstopResults | Select-Object -First 1
        $backstopLog = if ($backstopResult -and (Test-Path -LiteralPath $backstopResult.Log)) {
            Get-Content -LiteralPath $backstopResult.Log -Raw
        } else { '' }
        $backstopChildAlive = $false
        if (Test-Path -LiteralPath $backstopChildPidFile) {
            $backstopChildPid = [int]((Get-Content -LiteralPath $backstopChildPidFile -Raw).Trim())
            $backstopChildAlive = Test-ProcessAlive $backstopChildPid
            if ($backstopChildAlive) {
                try { Stop-Process -Id $backstopChildPid -Force } catch { }
            }
        }
        Assert-RunnerCase 'backstop-kills-tree' (
            $backstopResults.Count -eq 1 -and
            $null -ne $backstopResult -and $backstopResult.ExitCode -eq 124 -and
            $backstopLog.Contains('[timeout] selftest/backstop: killed after 1s (process tree)') -and
            -not $backstopChildAlive
        ) "results=$($backstopResults | ForEach-Object { "$($_.Name)=$($_.ExitCode)" } | Join-String -Separator ', '); childAlive=$backstopChildAlive; logHasTimeout=$($backstopLog.Contains('[timeout] selftest/backstop'))"

        # --- PidFile write failure must kill the started child ---
        $pidFailScript = Join-Path $tempFull 'pidfail-sleep.ps1'
        Set-Content -LiteralPath $pidFailScript -Value 'Start-Sleep -Seconds 30' -Encoding utf8
        $badPidPath = Join-Path $tempFull 'pid-path-is-directory'
        New-Item -ItemType Directory -Force -Path $badPidPath | Out-Null
        $pidFailLog = Join-Path $tempFull 'pidfail.log'
        $pidFailThrew = $false
        try {
            $null = Invoke-Process -FilePath $pwshPath `
                -Arguments @('-NoProfile', '-NonInteractive', '-File', $pidFailScript) `
                -WorkingDirectory $pkgA -LogFile $pidFailLog -TimeoutSeconds 20 `
                -JobName 'selftest/pidfail' -PidFile $badPidPath
        } catch {
            $pidFailThrew = $true
        }
        $pwshProcessName = [System.IO.Path]::GetFileName($pwshPath).Replace("'", "''")
        $leakedPidFail = @(Get-CimInstance Win32_Process -Filter "Name = '$pwshProcessName'" -ErrorAction SilentlyContinue |
                Where-Object { $_.CommandLine -and $_.CommandLine.Contains($pidFailScript) })
        foreach ($leaked in $leakedPidFail) {
            try { Stop-Process -Id $leaked.ProcessId -Force } catch { }
        }
        Assert-RunnerCase 'pidfile-write-failure-kills-child' (
            $pidFailThrew -and $leakedPidFail.Count -eq 0
        ) "throw=$pidFailThrew leaked=$($leakedPidFail.Count)"

        # --- doc-test guard ---
        $cleanRoot = Join-Path $tempFull 'doc-clean'
        New-Item -ItemType Directory -Force -Path (Join-Path $cleanRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $cleanRoot 'src\lib.rs') -Value @'
//! Clean crate.
/// Normal text with two backticks and prose: ``not a fence``.
pub fn x() {}
'@ -Encoding utf8
        $cleanThrew = $false
        try { Assert-NoDocTests -PackageRoots @($cleanRoot) } catch { $cleanThrew = $true }
        $fenceRoot = Join-Path $tempFull 'doc-fence'
        New-Item -ItemType Directory -Force -Path (Join-Path $fenceRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $fenceRoot 'src\lib.rs') -Value @'
/// Example:
/// ```
/// let x = 1;
/// ```
pub fn x() {}
'@ -Encoding utf8
        $fenceMessage = ''
        try { Assert-NoDocTests -PackageRoots @($fenceRoot) } catch { $fenceMessage = [string]$_.Exception.Message }
        $jsonRoot = Join-Path $tempFull 'doc-json'
        New-Item -ItemType Directory -Force -Path (Join-Path $jsonRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $jsonRoot 'src\lib.rs') -Value @'
/// Example:
/// ```json
/// {"a": 1}
/// ```
pub fn x() {}
'@ -Encoding utf8
        $jsonThrew = $false
        try { Assert-NoDocTests -PackageRoots @($jsonRoot) } catch { $jsonThrew = $true }
        $indentedRoot = Join-Path $tempFull 'doc-indented'
        New-Item -ItemType Directory -Force -Path (Join-Path $indentedRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $indentedRoot 'src\lib.rs') -Value @'
/// Example:
///
///     let x = 1;
pub fn x() {}
'@ -Encoding utf8
        $indentedThrew = $false
        try { Assert-NoDocTests -PackageRoots @($indentedRoot) } catch { $indentedThrew = $true }

        $attrRoot = Join-Path $tempFull 'doc-attr'
        New-Item -ItemType Directory -Force -Path (Join-Path $attrRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $attrRoot 'src\lib.rs') -Value @'
#[doc = "Example:\n```\nlet x = 1;\n```"]
pub fn x() {}
'@ -Encoding utf8
        Set-Content -LiteralPath (Join-Path $attrRoot 'src\raw.rs') -Value @'
#![doc = r#"~~~"#]
'@ -Encoding utf8
        $attrMessage = ''
        try { Assert-NoDocTests -PackageRoots @($attrRoot) } catch { $attrMessage = [string]$_.Exception.Message }
        $innerBlockRoot = Join-Path $tempFull 'doc-inner-block'
        New-Item -ItemType Directory -Force -Path (Join-Path $innerBlockRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $innerBlockRoot 'src\lib.rs') -Value @'
/*!
~~~rust
let x = 1;
~~~
*/
pub fn x() {}
'@ -Encoding utf8
        $innerBlockThrew = $false
        try { Assert-NoDocTests -PackageRoots @($innerBlockRoot) } catch { $innerBlockThrew = $true }
        $fourRoot = Join-Path $tempFull 'doc-four'
        New-Item -ItemType Directory -Force -Path (Join-Path $fourRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $fourRoot 'src\lib.rs') -Value @'
/// ````
/// let x = 1;
/// ````
pub fn x() {}
'@ -Encoding utf8
        $fourThrew = $false
        try { Assert-NoDocTests -PackageRoots @($fourRoot) } catch { $fourThrew = $true }
        $testsRoot = Join-Path $tempFull 'doc-tests-dir'
        New-Item -ItemType Directory -Force -Path (Join-Path $testsRoot 'tests') | Out-Null
        Set-Content -LiteralPath (Join-Path $testsRoot 'tests\integration.rs') -Value @'
/// ```
/// let x = 1;
/// ```
pub fn x() {}
'@ -Encoding utf8
        $testsIgnoredThrew = $false
        try { Assert-NoDocTests -PackageRoots @($testsRoot) } catch { $testsIgnoredThrew = $true }
        Assert-RunnerCase 'doc-test-guard' (
            -not $cleanThrew -and
            $fenceMessage.Contains('doc test') -and $fenceMessage.Contains('lib.rs') -and
            -not $jsonThrew -and
            $indentedThrew -and
            $attrMessage.Contains('lib.rs') -and $attrMessage.Contains('raw.rs') -and
            $innerBlockThrew -and
            $fourThrew -and
            -not $testsIgnoredThrew
        ) "clean=$cleanThrew fence='$fenceMessage' json=$jsonThrew indented=$indentedThrew attr='$attrMessage' innerBlock=$innerBlockThrew four=$fourThrew testsDir=$testsIgnoredThrew"

        $rustdocAttrsRoot = Join-Path $tempFull 'doc-rustdoc-attrs'
        New-Item -ItemType Directory -Force -Path (Join-Path $rustdocAttrsRoot 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $rustdocAttrsRoot 'src\standalone.rs') -Value @'
/// ```standalone_crate
/// let x = 1;
/// ```
pub fn x() {}
'@ -Encoding utf8
        Set-Content -LiteralPath (Join-Path $rustdocAttrsRoot 'src\harness.rs') -Value @'
/// ```test_harness
/// let x = 1;
/// ```
pub fn x() {}
'@ -Encoding utf8
        $rustdocAttrsMessage = ''
        try { Assert-NoDocTests -PackageRoots @($rustdocAttrsRoot) } catch { $rustdocAttrsMessage = [string]$_.Exception.Message }
        Assert-RunnerCase 'doc-test-rustdoc-attrs' (
            $rustdocAttrsMessage.Contains('standalone.rs') -and
            $rustdocAttrsMessage.Contains('harness.rs')
        ) "rustdoc attribute fences: '$rustdocAttrsMessage'"

        $nestedRoot = Join-Path $tempFull 'doc-nested\sdk'
        $nestedChild = Join-Path $nestedRoot 'abi-tests'
        New-Item -ItemType Directory -Force -Path (Join-Path $nestedRoot 'src'), (Join-Path $nestedChild 'src') | Out-Null
        Set-Content -LiteralPath (Join-Path $nestedRoot 'src\lib.rs') -Value '/// Clean parent.' -Encoding utf8
        Set-Content -LiteralPath (Join-Path $nestedChild 'src\lib.rs') -Value @'
/// ```
/// let x = 1;
/// ```
pub fn x() {}
'@ -Encoding utf8
        $nestedChildMessage = ''
        try {
            Assert-NoDocTests -PackageRoots @($nestedChild) -SkipRoots @($nestedRoot)
        } catch {
            $nestedChildMessage = [string]$_.Exception.Message
        }
        $nestedSkipThrew = $false
        try {
            Assert-NoDocTests -PackageRoots @($nestedRoot) -SkipRoots @($nestedChild)
        } catch {
            $nestedSkipThrew = $true
        }
        $nestedBothMessage = ''
        try {
            Assert-NoDocTests -PackageRoots @($nestedRoot, $nestedChild) -SkipRoots @()
        } catch {
            $nestedBothMessage = [string]$_.Exception.Message
        }
        $nestedOccurrences = ([regex]::Matches($nestedBothMessage, [regex]::Escape($nestedChild + '\src\lib.rs:'))).Count
        Assert-RunnerCase 'doc-test-nested-roots' (
            $nestedChildMessage.Contains('abi-tests') -and
            -not $nestedSkipThrew -and
            $nestedOccurrences -eq 1
        ) "childSelected='$nestedChildMessage' parentSkipChildThrew=$nestedSkipThrew occurrences=$nestedOccurrences message='$nestedBothMessage'"
    } finally {
        foreach ($name in @($savedEnvironment.Keys)) {
            $prior = $savedEnvironment[$name]
            if ($null -eq $prior) {
                Remove-Item -Path "Env:$name" -ErrorAction SilentlyContinue
            } else {
                Set-Item -Path "Env:$name" -Value $prior
            }
        }
        Remove-Item -LiteralPath $tempFull -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($SelfTest) {
    try {
        Invoke-RunnerSelfTest
        Write-Host 'run-test-binaries self-test passed'
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

try {
    $null = Invoke-TestBins -Package $Package -Target $Target -Env $Env -PackageEnv $PackageEnv `
        -SerialTail $SerialTail -Throttle $Throttle `
        -PackageTimeoutSeconds $PackageTimeoutSeconds -HarnessTimeoutSeconds $HarnessTimeoutSeconds `
        -LogRoot $LogRoot -RepoRoot $RepoRoot
    exit 0
} catch {
    Write-Host $_.Exception.Message
    exit 1
}
