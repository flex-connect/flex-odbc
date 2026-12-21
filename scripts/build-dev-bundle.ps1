# Build the flex-odbc developer bundle: the release test harness and mock
# sidecar, the test-trust-roots driver DLL, the sanitized fixtures, the sample
# sources, the protocol definitions, the sidecar guide, the workspace manifest
# and crates the Rust sample builds from, and a README. Builds
# the binaries unless -SkipBuild is passed, stages the payload under
# target\dev-bundle\staging\, and writes
# target\dev-bundle\flex-odbc-<version>-dev-x64.zip plus a .sha256 file.
# -Version overrides the workspace Cargo.toml version. -SelfTest runs the pure
# helper self-test and exits before any build or staging.
[CmdletBinding(PositionalBinding = $false)]
param(
    # Reuse existing target\release\flex-odbc-test-harness.exe,
    # target\release\flex-odbc-mock-sidecar.exe, and
    # target\test-dll\debug\flex_odbc.dll; do not run cargo.
    [switch]$SkipBuild,
    # Override the workspace Cargo.toml version (numeric x.y.z or x.y.z.w).
    [string]$Version = '',
    # Run the pure-helper self-test and exit before any build or staging.
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'

function Get-WorkspaceVersion {
    param([string]$RepoRoot)
    $cargoToml = Join-Path $RepoRoot 'Cargo.toml'
    if (-not (Test-Path -LiteralPath $cargoToml -PathType Leaf)) {
        throw "Cargo.toml was not found at $cargoToml."
    }
    $inWorkspacePackage = $false
    foreach ($line in Get-Content -LiteralPath $cargoToml) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') {
            $inWorkspacePackage = $Matches[1] -eq 'workspace.package'
            continue
        }
        if ($inWorkspacePackage -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw 'The workspace.package version was not found in Cargo.toml.'
}

function Assert-BundleVersion {
    param([string]$Value)
    if ($Value -notmatch '^\d+\.\d+\.\d+(\.\d+)?$') {
        throw "-Version must be numeric x.y.z or x.y.z.w; got '$Value'."
    }
}

function Get-BundleWorkspaceManifest {
    param([string]$RootManifestText)
    if ($null -eq $RootManifestText) {
        throw 'the root Cargo.toml text is required.'
    }
    $sections = New-Object System.Collections.Generic.List[object]
    $current = $null
    foreach ($line in @($RootManifestText -split "`r?`n")) {
        if ($line -match '^\s*\[(.+?)\]\s*$') {
            $name = $Matches[1].Trim()
            $current = [pscustomobject]@{
                Name = $name
                Lines = [System.Collections.Generic.List[string]]::new()
            }
            $sections.Add($current)
            continue
        }
        if ($null -ne $current) {
            $current.Lines.Add($line.TrimEnd())
        }
    }
    $output = New-Object System.Collections.Generic.List[string]
    $output.Add('[workspace]')
    $output.Add('resolver = "3"')
    $output.Add('members = ["crates/flex-odbc-proto", "crates/flex-odbc-server", "samples/rust-sample"]')
    foreach ($section in $sections) {
        $keep = ($section.Name -eq 'workspace.package') -or
            ($section.Name -eq 'workspace.dependencies') -or
            ($section.Name -like 'workspace.lints.*') -or
            ($section.Name -like 'profile.*')
        if (-not $keep) {
            continue
        }
        $body = @($section.Lines)
        $last = $body.Count - 1
        while ($last -ge 0 -and $body[$last] -eq '') {
            $last--
        }
        $output.Add('')
        $output.Add("[$($section.Name)]")
        for ($index = 0; $index -le $last; $index++) {
            $output.Add($body[$index])
        }
    }
    return ($output -join "`n")
}

function Get-BundleRequiredEntries {
    return @(
        'flex-odbc-test-harness.exe',
        'flex-odbc-mock-sidecar.exe',
        'flex_odbc_test.dll',
        'README.md',
        'Cargo.toml',
        'crates/flex-odbc-proto/Cargo.toml',
        'crates/flex-odbc-proto/build.rs',
        'crates/flex-odbc-server/Cargo.toml',
        'test-data/customers.csv',
        'test-data/orders.csv',
        'test-data/expected/function-baselines.json',
        'test-data/expected/query-baselines.json',
        'test-data/expected/parameter-baselines.json',
        'test-data/expected/sql-normalization.json',
        'samples/rust-sample/Cargo.toml',
        'samples/rust-sample/src/main.rs',
        'samples/rust-sample/src/lib.rs',
        'samples/csharp-sample/src/Sidecar.csproj',
        'samples/java-sample/pom.xml',
        'proto/auth.proto',
        'proto/connection.proto',
        'proto/diagnostic.proto',
        'proto/driver.proto',
        'proto/env.proto',
        'proto/page.proto',
        'proto/result.proto',
        'proto/row.proto',
        'proto/service.proto',
        'proto/statement.proto',
        'docs/developer/sidecar-guide.md'
    )
}

function Get-BundleForbiddenEntries {
    return @('flex_odbc.dll', 'flex_odbc_setup.dll', 'setup-schema.json')
}

function Test-BundleForbiddenPath {
    param([string]$RelativePath)
    $normalized = $RelativePath -replace '\\', '/'
    $leaf = ($normalized -split '/')[-1]
    if ((Get-BundleForbiddenEntries) -contains $leaf) {
        return $true
    }
    if ($normalized -match '^samples/(.*/)?(target|bin|obj)(/|$)') {
        return $true
    }
    if ($normalized -match '^crates/(.*/)?target(/|$)') {
        return $true
    }
    if ($normalized -match '^crates/[^/]+$') {
        return $true
    }
    if ($normalized -match '^crates/([^/]+)(/|$)') {
        if (@('flex-odbc-proto', 'flex-odbc-server') -notcontains $Matches[1]) {
            return $true
        }
    }
    return $false
}

function Test-BundleManifest {
    param(
        [string]$Root,
        [string[]]$RequiredEntries = @(),
        [string[]]$ForbiddenEntries = @()
    )
    if ($RequiredEntries.Count -eq 0) {
        $RequiredEntries = @(Get-BundleRequiredEntries)
    }
    if ($ForbiddenEntries.Count -eq 0) {
        $ForbiddenEntries = @(Get-BundleForbiddenEntries)
    }
    $problems = New-Object System.Collections.Generic.List[string]
    foreach ($entry in $RequiredEntries) {
        $full = Join-Path $Root ($entry -replace '/', '\')
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
            $problems.Add("missing required entry: $entry")
        }
    }
    if (Test-Path -LiteralPath $Root -PathType Container) {
        $rootFull = [IO.Path]::GetFullPath($Root).TrimEnd('\', '/')
        $allowedTop = @(
            'flex-odbc-test-harness.exe', 'flex-odbc-mock-sidecar.exe',
            'flex_odbc_test.dll', 'README.md', 'Cargo.toml', 'crates',
            'test-data', 'samples', 'proto', 'docs'
        )
        foreach ($item in Get-ChildItem -LiteralPath $rootFull -Force) {
            if ($allowedTop -notcontains $item.Name) {
                $problems.Add("unexpected top-level entry (wrapper directory?): $($item.Name)")
            }
        }
        foreach ($directory in Get-ChildItem -LiteralPath $rootFull -Recurse -Directory -Force) {
            $relative = $directory.FullName.Substring($rootFull.Length + 1) -replace '\\', '/'
            if ($relative -match '^samples/(.*/)?(target|bin|obj)(/|$)') {
                $problems.Add("forbidden sample build output present: $relative")
            }
            elseif ($relative -match '^crates/(.*/)?target(/|$)') {
                $problems.Add("forbidden crate build output present: $relative")
            }
            elseif ($relative -match '^crates/([^/]+)(/|$)') {
                if (@('flex-odbc-proto', 'flex-odbc-server') -notcontains $Matches[1]) {
                    $problems.Add("forbidden crate directory present: $relative")
                }
            }
        }
        foreach ($file in Get-ChildItem -LiteralPath $rootFull -Recurse -File -Force) {
            $relative = $file.FullName.Substring($rootFull.Length + 1) -replace '\\', '/'
            if ($ForbiddenEntries -contains $file.Name) {
                $problems.Add("forbidden entry present: $relative")
            }
            elseif ($relative -match '^crates/[^/]+$') {
                $problems.Add("forbidden file directly under crates/: $relative")
            }
            elseif ($relative -match '^crates/(.*/)?target(/|$)') {
                $problems.Add("forbidden crate build output present: $relative")
            }
            elseif ($relative -match '^crates/([^/]+)(/|$)') {
                if (@('flex-odbc-proto', 'flex-odbc-server') -notcontains $Matches[1]) {
                    $problems.Add("forbidden crate entry present: $relative")
                }
            }
        }
    }
    return @($problems)
}

function New-BundleZip {
    param(
        [string]$StagingDir,
        [string]$ZipPath
    )
    if (Test-Path -LiteralPath $ZipPath) {
        Remove-Item -LiteralPath $ZipPath -Force
    }
    $parent = Split-Path -Parent $ZipPath
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    $stagingFull = [IO.Path]::GetFullPath($StagingDir).TrimEnd('\', '/')
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::Open($ZipPath, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in Get-ChildItem -LiteralPath $stagingFull -Recurse -File -Force | Sort-Object FullName) {
            $relative = $file.FullName.Substring($stagingFull.Length + 1) -replace '\\', '/'
            if (Test-BundleForbiddenPath -RelativePath $relative) {
                continue
            }
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, $file.FullName, $relative, [System.IO.Compression.CompressionLevel]::Optimal)
        }
    }
    finally {
        $archive.Dispose()
    }
}

function Write-BundleSha256 {
    param([string]$Path)
    $hash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
    $shaPath = "$Path.sha256"
    Set-Content -LiteralPath $shaPath -Value "$hash  $(Split-Path -Leaf $Path)" -Encoding ascii
    return $shaPath
}

function Get-BundleReadme {
    param([string]$Version)
    $lines = @(
        "# flex-odbc developer bundle $Version",
        '',
        'This bundle contains the prebuilt conformance harness, the mock sidecar,',
        'the test-trust-roots driver DLL, the sanitized fixtures, the sample',
        'sidecar sources, the protocol definitions, the sidecar guide, and the',
        'workspace manifest and crates the Rust sample builds from.',
        '',
        '## Run the harness',
        '',
        'From the extracted directory:',
        '',
        '    flex-odbc-test-harness.exe --dll flex_odbc_test.dll --sidecar "<command>"',
        '',
        'For example, against the bundled mock sidecar:',
        '',
        '    flex-odbc-test-harness.exe --dll flex_odbc_test.dll --sidecar "flex-odbc-mock-sidecar.exe"',
        '',
        'Why `flex_odbc_test.dll`: the release `flex_odbc.dll` installed by the MSI',
        'fails on the `--dll` + `--sidecar` path with `test trust seam absent`. The',
        'harness injects the minted CA through the `test-trust-roots` seam, which',
        'the release DLL does not export. The MSI-installed release driver is for',
        '`--dm` runs (Driver Manager against a registered driver and DSN).',
        '',
        '## Fixtures',
        '',
        '`test-data/` resolves beside the executable (or via `FLEX_ODBC_TEST_DATA`).',
        'The harness sets `FLEX_ODBC_SAMPLE_DATA` for every sidecar it starts.',
        '',
        '## Toolchains',
        '',
        'The harness and mock sidecar are prebuilt; no Rust toolchain is needed to',
        'run them. The Java and C# samples ship source and still need JDK 21 +',
        'Maven and .NET 10 respectively; the Rust sample needs a Rust toolchain.',
        '',
        '## Rust sample',
        '',
        'The bundle root carries a workspace `Cargo.toml` and the crates',
        '`crates/flex-odbc-proto/` and `crates/flex-odbc-server/`, so the Rust',
        'sample builds standalone from the extracted root:',
        '',
        '    cargo build -p flex-odbc-rust-sample',
        '    # -> target\debug\rust-sidecar.exe',
        '',
        'This needs a Rust toolchain and fetches crates from crates.io.',
        ''
    )
    return ($lines -join "`n")
}

function Test-RustSampleLayout {
    param([string]$Root)
    $problems = New-Object System.Collections.Generic.List[string]
    $rootFull = [IO.Path]::GetFullPath($Root).TrimEnd('\', '/')
    $manifestPath = Join-Path $rootFull 'Cargo.toml'
    if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
        $problems.Add('missing root Cargo.toml')
    }
    else {
        $manifestText = Get-Content -LiteralPath $manifestPath -Raw
        $workspaceSection = ''
        if ($manifestText -match '(?s)\[workspace\][ \t]*\r?\n(.*?)(?=\r?\n\[|\z)') {
            $workspaceSection = $Matches[1]
        }
        if (-not $workspaceSection) {
            $problems.Add('root Cargo.toml has no [workspace] section')
        }
        else {
            if ($workspaceSection -notmatch '(?m)^[ \t]*resolver[ \t]*=[ \t]*"3"[ \t]*$') {
                $problems.Add('root Cargo.toml workspace does not set resolver = "3"')
            }
            $members = @()
            if ($workspaceSection -match '(?s)\bmembers\s*=\s*\[(.*?)\]') {
                foreach ($match in [regex]::Matches($Matches[1], '"([^"]+)"')) {
                    $members += $match.Groups[1].Value
                }
            }
            if ($members.Count -eq 0) {
                $problems.Add('root Cargo.toml workspace has no members')
            }
            foreach ($member in @('crates/flex-odbc-proto', 'crates/flex-odbc-server', 'samples/rust-sample')) {
                if ($members -notcontains $member) {
                    $problems.Add("root Cargo.toml workspace members lack $member")
                }
            }
        }
    }
    foreach ($manifestRelative in @('samples/rust-sample/Cargo.toml', 'crates/flex-odbc-server/Cargo.toml')) {
        $manifestFull = Join-Path $rootFull ($manifestRelative -replace '/', '\')
        if (-not (Test-Path -LiteralPath $manifestFull -PathType Leaf)) {
            $problems.Add("missing $manifestRelative")
            continue
        }
        $manifestDir = Split-Path -Parent $manifestFull
        $inDependencySection = $false
        foreach ($line in Get-Content -LiteralPath $manifestFull) {
            $trimmed = $line.Trim()
            if ($trimmed -match '^\[\[?([^\]]+?)\]\]?$') {
                $sectionName = $Matches[1].Trim()
                $inDependencySection = $sectionName -match '^(dev-|build-)?dependencies(\.|$)'
                continue
            }
            if (-not $inDependencySection) {
                continue
            }
            if ($trimmed -notmatch 'path\s*=\s*"([^"]+)"') {
                continue
            }
            $relative = $Matches[1]
            $resolved = [IO.Path]::GetFullPath((Join-Path $manifestDir ($relative -replace '/', '\'))).TrimEnd('\', '/')
            $inside = ($resolved -eq $rootFull) -or
                $resolved.StartsWith($rootFull + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)
            if (-not $inside) {
                $problems.Add("$manifestRelative path dependency '$relative' resolves outside the root")
                continue
            }
            $dependencyManifest = Join-Path $resolved 'Cargo.toml'
            if (-not (Test-Path -LiteralPath $dependencyManifest -PathType Leaf)) {
                $problems.Add("$manifestRelative path dependency '$relative' has no Cargo.toml at $resolved")
            }
        }
    }
    $buildScript = Join-Path $rootFull 'crates\flex-odbc-proto\build.rs'
    if (-not (Test-Path -LiteralPath $buildScript -PathType Leaf)) {
        $problems.Add('missing crates/flex-odbc-proto/build.rs')
    }
    $protoDir = Join-Path $rootFull 'proto'
    if (-not (Test-Path -LiteralPath $protoDir -PathType Container)) {
        $problems.Add('missing proto/ for crates/flex-odbc-proto/build.rs ../../proto')
    }
    elseif (-not (Test-Path -LiteralPath (Join-Path $protoDir 'driver.proto') -PathType Leaf)) {
        $problems.Add('missing proto/driver.proto for crates/flex-odbc-proto/build.rs ../../proto')
    }
    if (-not (Test-Path -LiteralPath (Join-Path $rootFull 'test-data') -PathType Container)) {
        $problems.Add('missing test-data/ for the Rust sample ../../test-data test paths')
    }
    return @($problems)
}

function Get-MissingBuildOutputs {
    param([string]$RepoRoot)
    $outputs = @(
        (Join-Path $RepoRoot 'target\release\flex-odbc-test-harness.exe'),
        (Join-Path $RepoRoot 'target\release\flex-odbc-mock-sidecar.exe'),
        (Join-Path $RepoRoot 'target\test-dll\debug\flex_odbc.dll')
    )
    $missing = New-Object System.Collections.Generic.List[string]
    foreach ($path in $outputs) {
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
            $missing.Add($path)
        }
    }
    return @($missing)
}

function Assert-BundleInputs {
    param([string]$RepoRoot)
    $inputs = @(
        (Join-Path $RepoRoot 'Cargo.toml'),
        (Join-Path $RepoRoot 'test-data'),
        (Join-Path $RepoRoot 'samples'),
        (Join-Path $RepoRoot 'proto'),
        (Join-Path $RepoRoot 'docs\developer\sidecar-guide.md'),
        (Join-Path $RepoRoot 'crates'),
        (Join-Path $RepoRoot 'crates\flex-odbc-proto\Cargo.toml'),
        (Join-Path $RepoRoot 'crates\flex-odbc-server\Cargo.toml')
    )
    foreach ($path in $inputs) {
        if (-not (Test-Path -LiteralPath $path)) {
            throw "required bundle input was not found: $path"
        }
    }
}

function Copy-BundleInputs {
    param(
        [string]$RepoRoot,
        [string]$StagingDir,
        [string]$Version
    )
    if (Test-Path -LiteralPath $StagingDir) {
        Remove-Item -LiteralPath $StagingDir -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $StagingDir | Out-Null

    $binaries = @(
        @{ Source = (Join-Path $RepoRoot 'target\release\flex-odbc-test-harness.exe'); Destination = 'flex-odbc-test-harness.exe' },
        @{ Source = (Join-Path $RepoRoot 'target\release\flex-odbc-mock-sidecar.exe'); Destination = 'flex-odbc-mock-sidecar.exe' },
        @{ Source = (Join-Path $RepoRoot 'target\test-dll\debug\flex_odbc.dll'); Destination = 'flex_odbc_test.dll' }
    )
    foreach ($binary in $binaries) {
        Copy-Item -LiteralPath $binary.Source -Destination (Join-Path $StagingDir $binary.Destination) -Force
    }

    $readmePath = Join-Path $StagingDir 'README.md'
    Set-Content -LiteralPath $readmePath -Value (Get-BundleReadme -Version $Version) -Encoding utf8 -NoNewline

    $rootManifestText = Get-Content -LiteralPath (Join-Path $RepoRoot 'Cargo.toml') -Raw
    $bundleManifest = Get-BundleWorkspaceManifest -RootManifestText $rootManifestText
    Set-Content -LiteralPath (Join-Path $StagingDir 'Cargo.toml') -Value $bundleManifest -Encoding utf8

    Copy-Item -LiteralPath (Join-Path $RepoRoot 'test-data') -Destination (Join-Path $StagingDir 'test-data') -Recurse -Force

    $samplesSource = Join-Path $RepoRoot 'samples'
    $samplesDestination = Join-Path $StagingDir 'samples'
    New-Item -ItemType Directory -Force -Path $samplesDestination | Out-Null
    $samplesFull = [IO.Path]::GetFullPath($samplesSource).TrimEnd('\', '/')
    foreach ($file in Get-ChildItem -LiteralPath $samplesFull -Recurse -File -Force) {
        $relative = $file.FullName.Substring($samplesFull.Length + 1)
        $normalized = $relative -replace '\\', '/'
        if ($normalized -match '(^|/)(target|bin|obj)(/|$)') {
            continue
        }
        if (Test-BundleForbiddenPath -RelativePath ('samples/' + $normalized)) {
            continue
        }
        $destination = Join-Path $samplesDestination $relative
        $parent = Split-Path -Parent $destination
        if ($parent -and -not (Test-Path -LiteralPath $parent)) {
            New-Item -ItemType Directory -Force -Path $parent | Out-Null
        }
        Copy-Item -LiteralPath $file.FullName -Destination $destination -Force
    }

    Copy-Item -LiteralPath (Join-Path $RepoRoot 'proto') -Destination (Join-Path $StagingDir 'proto') -Recurse -Force

    foreach ($crate in @('flex-odbc-proto', 'flex-odbc-server')) {
        $crateSource = Join-Path $RepoRoot "crates\$crate"
        $crateDestination = Join-Path $StagingDir "crates\$crate"
        New-Item -ItemType Directory -Force -Path $crateDestination | Out-Null
        $crateFull = [IO.Path]::GetFullPath($crateSource).TrimEnd('\', '/')
        foreach ($file in Get-ChildItem -LiteralPath $crateFull -Recurse -File -Force) {
            $relative = $file.FullName.Substring($crateFull.Length + 1)
            $normalized = $relative -replace '\\', '/'
            if ($normalized -match '(^|/)target(/|$)') {
                continue
            }
            if (Test-BundleForbiddenPath -RelativePath "crates/$crate/$normalized") {
                continue
            }
            $destination = Join-Path $crateDestination $relative
            $parent = Split-Path -Parent $destination
            if ($parent -and -not (Test-Path -LiteralPath $parent)) {
                New-Item -ItemType Directory -Force -Path $parent | Out-Null
            }
            Copy-Item -LiteralPath $file.FullName -Destination $destination -Force
        }
    }

    $guideSource = Join-Path $RepoRoot 'docs\developer\sidecar-guide.md'
    $guideDestination = Join-Path $StagingDir 'docs\developer\sidecar-guide.md'
    $guideParent = Split-Path -Parent $guideDestination
    New-Item -ItemType Directory -Force -Path $guideParent | Out-Null
    Copy-Item -LiteralPath $guideSource -Destination $guideDestination -Force
}

function Get-BundleDirectorySignature {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return '<absent>'
    }
    $full = [IO.Path]::GetFullPath($Path).TrimEnd('\', '/')
    $items = @(Get-ChildItem -LiteralPath $full -Recurse -Force | Sort-Object FullName | ForEach-Object {
            $relative = $_.FullName.Substring($full.Length + 1)
            if ($_.PSIsContainer) {
                "D:$relative"
            }
            else {
                "F:${relative}:$($_.Length):$($_.LastWriteTimeUtc.Ticks)"
            }
        })
    return ($items -join '|')
}

function Add-BundleSelfTestResult {
    param($Results, [string]$Name, [bool]$Pass, [string]$Detail = '')
    $status = if ($Pass) { 'pass' } else { 'fail' }
    $Results.Add([pscustomobject]@{ Name = $Name; Status = $status; Detail = $Detail })
}

function New-FakeBundleTree {
    param([string]$Root, [string[]]$Entries)
    foreach ($entry in $Entries) {
        $full = Join-Path $Root ($entry -replace '/', '\')
        $parent = Split-Path -Parent $full
        if ($parent -and -not (Test-Path -LiteralPath $parent)) {
            New-Item -ItemType Directory -Force -Path $parent | Out-Null
        }
        Set-Content -LiteralPath $full -Value 'fake' -Encoding utf8
    }
}

function Invoke-BundleSelfTest {
    param([string]$RepoRoot)
    $results = [System.Collections.Generic.List[object]]::new()
    $bundleDir = Join-Path $RepoRoot 'target\dev-bundle'
    $bundleBefore = Get-BundleDirectorySignature -Path $bundleDir
    $tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("flex-odbc-dev-bundle-selftest-" + [guid]::NewGuid().ToString('N'))
    try {
        try {
            $detail = $null
            $versionDir = Join-Path $tempRoot 'version'
            New-Item -ItemType Directory -Force -Path $versionDir | Out-Null
            Set-Content -LiteralPath (Join-Path $versionDir 'Cargo.toml') `
                -Value "[workspace.package]`nversion = `"1.2.3`"`n" -Encoding utf8
            $parsed = Get-WorkspaceVersion -RepoRoot $versionDir
            if ($parsed -ne '1.2.3') {
                $detail = "parsed '$parsed'"
            }
            if (-not $detail) {
                $missingDir = Join-Path $tempRoot 'version-missing'
                New-Item -ItemType Directory -Force -Path $missingDir | Out-Null
                $threw = $false
                try { Get-WorkspaceVersion -RepoRoot $missingDir | Out-Null } catch { $threw = $true }
                if (-not $threw) { $detail = 'missing Cargo.toml was accepted' }
            }
            if (-not $detail) {
                $noSectionDir = Join-Path $tempRoot 'version-nosection'
                New-Item -ItemType Directory -Force -Path $noSectionDir | Out-Null
                Set-Content -LiteralPath (Join-Path $noSectionDir 'Cargo.toml') `
                    -Value "[package]`nname = `"x`"`nversion = `"1.2.3`"`n" -Encoding utf8
                $threw = $false
                try { Get-WorkspaceVersion -RepoRoot $noSectionDir | Out-Null } catch { $threw = $true }
                if (-not $threw) { $detail = 'missing [workspace.package] was accepted' }
            }
            if (-not $detail) {
                $noVersionDir = Join-Path $tempRoot 'version-noversion'
                New-Item -ItemType Directory -Force -Path $noVersionDir | Out-Null
                Set-Content -LiteralPath (Join-Path $noVersionDir 'Cargo.toml') `
                    -Value "[workspace.package]`nmembers = []`n" -Encoding utf8
                $threw = $false
                try { Get-WorkspaceVersion -RepoRoot $noVersionDir | Out-Null } catch { $threw = $true }
                if (-not $threw) { $detail = 'missing version was accepted' }
            }
            foreach ($good in @('0.1.0', '1.2.3.4')) {
                if ($detail) { break }
                try { Assert-BundleVersion -Value $good } catch { $detail = "rejected '$good'" }
            }
            foreach ($bad in @('', '1.2', '1.2.3.4.5', 'v1.2.3', '1.2.3-beta')) {
                if ($detail) { break }
                $accepted = $true
                try { Assert-BundleVersion -Value $bad } catch { $accepted = $false }
                if ($accepted) { $detail = "accepted '$bad'" }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'version-parse' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'version-parse' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'version-parse' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $required = @(Get-BundleRequiredEntries)
            $forbidden = @(Get-BundleForbiddenEntries)
            foreach ($entry in @(
                    'flex-odbc-test-harness.exe', 'flex-odbc-mock-sidecar.exe', 'flex_odbc_test.dll', 'README.md',
                    'Cargo.toml',
                    'crates/flex-odbc-proto/Cargo.toml', 'crates/flex-odbc-proto/build.rs',
                    'crates/flex-odbc-server/Cargo.toml',
                    'test-data/customers.csv', 'test-data/orders.csv',
                    'test-data/expected/function-baselines.json', 'test-data/expected/query-baselines.json',
                    'test-data/expected/parameter-baselines.json', 'test-data/expected/sql-normalization.json',
                    'samples/rust-sample/Cargo.toml', 'samples/rust-sample/src/main.rs',
                    'samples/rust-sample/src/lib.rs', 'samples/csharp-sample/src/Sidecar.csproj',
                    'samples/java-sample/pom.xml', 'proto/driver.proto', 'docs/developer/sidecar-guide.md')) {
                if ($detail) { break }
                if ($required -notcontains $entry) { $detail = "required list lacks $entry" }
            }
            foreach ($entry in @('flex_odbc.dll', 'flex_odbc_setup.dll', 'setup-schema.json')) {
                if ($detail) { break }
                if ($forbidden -notcontains $entry) { $detail = "forbidden list lacks $entry" }
            }
            if (-not $detail) {
                $manifestDir = Join-Path $tempRoot 'manifest'
                New-FakeBundleTree -Root $manifestDir -Entries $required
                $problems = @(Test-BundleManifest -Root $manifestDir)
                if ($problems.Count -gt 0) {
                    $detail = "a complete tree was rejected: $($problems -join '; ')"
                }
            }
            if (-not $detail) {
                $manifestDir = Join-Path $tempRoot 'manifest'
                Remove-Item -LiteralPath (Join-Path $manifestDir 'README.md') -Force
                $problems = @(Test-BundleManifest -Root $manifestDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree missing README.md was accepted'
                }
                Set-Content -LiteralPath (Join-Path $manifestDir 'README.md') -Value 'fake' -Encoding utf8
            }
            if (-not $detail) {
                $manifestDir = Join-Path $tempRoot 'manifest'
                Set-Content -LiteralPath (Join-Path $manifestDir 'flex_odbc.dll') -Value 'fake' -Encoding utf8
                $problems = @(Test-BundleManifest -Root $manifestDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree containing flex_odbc.dll was accepted'
                }
            }
            if (-not $detail) {
                $wrapperDir = Join-Path $tempRoot 'manifest-wrapper'
                New-FakeBundleTree -Root $wrapperDir -Entries $required
                New-Item -ItemType Directory -Force -Path (Join-Path $wrapperDir 'flex-odbc-1.2.3-dev-x64') | Out-Null
                $problems = @(Test-BundleManifest -Root $wrapperDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree with a wrapper directory was accepted'
                }
            }
            if (-not $detail) {
                $targetDir = Join-Path $tempRoot 'manifest-target'
                New-FakeBundleTree -Root $targetDir -Entries $required
                New-Item -ItemType Directory -Force -Path (Join-Path $targetDir 'samples\rust-sample\target') | Out-Null
                $problems = @(Test-BundleManifest -Root $targetDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree with samples/rust-sample/target was accepted'
                }
            }
            if (-not $detail) {
                $extraCrateDir = Join-Path $tempRoot 'manifest-extra-crate'
                New-FakeBundleTree -Root $extraCrateDir -Entries $required
                New-FakeBundleTree -Root $extraCrateDir -Entries @('crates/flex-odbc-test-support/Cargo.toml')
                $problems = @(Test-BundleManifest -Root $extraCrateDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree with crates/flex-odbc-test-support was accepted'
                }
            }
            if (-not $detail) {
                $crateFileDir = Join-Path $tempRoot 'manifest-crates-file'
                New-FakeBundleTree -Root $crateFileDir -Entries $required
                New-FakeBundleTree -Root $crateFileDir -Entries @('crates/stray.txt')
                $problems = @(Test-BundleManifest -Root $crateFileDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree with a file directly under crates/ was accepted'
                }
            }
            if (-not $detail) {
                $crateTargetDir = Join-Path $tempRoot 'manifest-crate-target'
                New-FakeBundleTree -Root $crateTargetDir -Entries $required
                New-FakeBundleTree -Root $crateTargetDir -Entries @('crates/flex-odbc-proto/target/out.txt')
                $problems = @(Test-BundleManifest -Root $crateTargetDir)
                if ($problems.Count -eq 0) {
                    $detail = 'a tree with crates/flex-odbc-proto/target was accepted'
                }
            }
            if (-not $detail) {
                $inputsMake = {
                    param([string]$Root, [string[]]$Skip = @())
                    New-Item -ItemType Directory -Force -Path $Root | Out-Null
                    foreach ($dir in @('test-data', 'samples', 'proto', 'crates')) {
                        if ($Skip -contains $dir) { continue }
                        New-Item -ItemType Directory -Force -Path (Join-Path $Root $dir) | Out-Null
                    }
                    foreach ($file in @(
                            'Cargo.toml',
                            'docs/developer/sidecar-guide.md',
                            'crates/flex-odbc-proto/Cargo.toml',
                            'crates/flex-odbc-server/Cargo.toml')) {
                        if ($Skip -contains $file) { continue }
                        if ($file -like 'crates/*' -and $Skip -contains 'crates') { continue }
                        New-FakeBundleTree -Root $Root -Entries @($file)
                    }
                }
                $inputsOk = Join-Path $tempRoot 'inputs-complete'
                & $inputsMake -Root $inputsOk
                $accepted = $true
                try { Assert-BundleInputs -RepoRoot $inputsOk }
                catch {
                    $accepted = $false
                    $detail = "a complete inputs tree was rejected: $($_.Exception.Message)"
                }
                foreach ($skipCase in @(
                        @{ Name = 'proto'; Skip = @('proto'); Label = 'proto/' },
                        @{ Name = 'crates'; Skip = @('crates'); Label = 'crates/' },
                        @{ Name = 'proto-manifest'; Skip = @('crates/flex-odbc-proto/Cargo.toml'); Label = 'crates/flex-odbc-proto/Cargo.toml' },
                        @{ Name = 'server-manifest'; Skip = @('crates/flex-odbc-server/Cargo.toml'); Label = 'crates/flex-odbc-server/Cargo.toml' })) {
                    if ($detail -or -not $accepted) { break }
                    $caseRoot = Join-Path $tempRoot ("inputs-missing-" + $skipCase.Name)
                    & $inputsMake -Root $caseRoot -Skip $skipCase.Skip
                    $threw = $false
                    try { Assert-BundleInputs -RepoRoot $caseRoot } catch { $threw = $true }
                    if (-not $threw) {
                        $detail = "Assert-BundleInputs accepted a root lacking $($skipCase.Label)"
                    }
                }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'bundle-manifest' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'bundle-manifest' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'bundle-manifest' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $stagingDir = Join-Path $tempRoot 'zip-staging'
            $required = @(Get-BundleRequiredEntries)
            $forbidden = @(Get-BundleForbiddenEntries)
            New-FakeBundleTree -Root $stagingDir -Entries $required
            foreach ($extra in @(
                    'flex_odbc.dll', 'flex_odbc_setup.dll', 'config/setup-schema.json',
                    'samples/rust-sample/target/out.txt', 'samples/csharp-sample/bin/out.txt',
                    'samples/java-sample/obj/out.txt',
                    'crates/flex-odbc-test-support/Cargo.toml', 'crates/other-crate/Cargo.toml',
                    'crates/stray.txt', 'crates/flex-odbc-proto/target/out.txt')) {
                $full = Join-Path $stagingDir ($extra -replace '/', '\')
                $parent = Split-Path -Parent $full
                if ($parent -and -not (Test-Path -LiteralPath $parent)) {
                    New-Item -ItemType Directory -Force -Path $parent | Out-Null
                }
                Set-Content -LiteralPath $full -Value 'fake' -Encoding utf8
            }
            $zipPath = Join-Path $tempRoot 'bundle.zip'
            New-BundleZip -StagingDir $stagingDir -ZipPath $zipPath
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $archive = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
            try {
                $names = @($archive.Entries | ForEach-Object { $_.FullName })
            }
            finally {
                $archive.Dispose()
            }
            foreach ($name in $names) {
                if ($detail) { break }
                if ($name -match '\\') { $detail = "entry uses a backslash: $name" }
                elseif ($name -match '^flex-odbc-[^/]+-dev-x64/') { $detail = "entry has a wrapper directory: $name" }
            }
            foreach ($entry in $required) {
                if ($detail) { break }
                if ($names -notcontains $entry) { $detail = "zip lacks required entry $entry" }
            }
            foreach ($name in $names) {
                if ($detail) { break }
                $leaf = ($name -split '/')[-1]
                if ($forbidden -contains $leaf) { $detail = "zip contains forbidden entry $name" }
                elseif ($name -match '^samples/(.*/)?(target|bin|obj)(/|$)') {
                    $detail = "zip contains sample build output $name"
                }
                elseif ($name -match '^crates/(.*/)?target(/|$)') {
                    $detail = "zip contains crate build output $name"
                }
                elseif ($name -match '^crates/[^/]+$') {
                    $detail = "zip contains a file directly under crates/: $name"
                }
                elseif ($name -match '^crates/([^/]+)(/|$)') {
                    if (@('flex-odbc-proto', 'flex-odbc-server') -notcontains $Matches[1]) {
                        $detail = "zip contains forbidden crate entry $name"
                    }
                }
            }
            foreach ($excluded in @(
                    'crates/flex-odbc-test-support/Cargo.toml', 'crates/other-crate/Cargo.toml',
                    'crates/stray.txt', 'crates/flex-odbc-proto/target/out.txt')) {
                if ($detail) { break }
                if ($names -contains $excluded) { $detail = "zip contains forbidden entry $excluded" }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'zip-staging' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'zip-staging' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'zip-staging' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $readme = Get-BundleReadme -Version '0.1.0'
            foreach ($needle in @(
                    '--dll flex_odbc_test.dll', '--sidecar', '--dm', 'test trust seam absent',
                    'FLEX_ODBC_TEST_DATA', 'beside the executable', 'JDK 21', 'Maven', '.NET 10',
                    'Cargo.toml', 'crates/flex-odbc-proto', 'crates/flex-odbc-server',
                    'cargo build -p flex-odbc-rust-sample', 'target\debug\rust-sidecar.exe')) {
                if ($detail) { break }
                if (-not $readme.Contains($needle)) { $detail = "README lacks '$needle'" }
            }
            if (-not $detail -and $readme.Contains('--dll "C:\Program Files\flex-odbc\flex_odbc.dll"')) {
                $detail = 'README still shows the installed release DLL as the example'
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'readme-content' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'readme-content' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'readme-content' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $hashDir = Join-Path $tempRoot 'sha256'
            New-Item -ItemType Directory -Force -Path $hashDir | Out-Null
            $file = Join-Path $hashDir 'bundle.bin'
            Set-Content -LiteralPath $file -Value 'bundle' -Encoding utf8
            $shaPath = Write-BundleSha256 -Path $file
            if (-not (Test-Path -LiteralPath $shaPath -PathType Leaf)) {
                $detail = 'the .sha256 file was not written'
            }
            else {
                $bytes = [IO.File]::ReadAllBytes($shaPath)
                foreach ($byte in $bytes) {
                    if ($byte -gt 127) { $detail = 'the .sha256 file is not ASCII'; break }
                }
                $text = [IO.File]::ReadAllText($shaPath).TrimEnd("`r", "`n")
                $expectedHash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
                $expectedLine = "$expectedHash  $(Split-Path -Leaf $file)"
                if (-not $detail -and $text -ne $expectedLine) {
                    $detail = "sha256 line was '$text'"
                }
                if (-not $detail -and $text -notmatch '^[0-9a-f]{64}  [^\\/]+$') {
                    $detail = 'sha256 line is not <64 lowercase hex>  <leaf filename>'
                }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'sha256-format' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'sha256-format' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'sha256-format' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $skipDir = Join-Path $tempRoot 'skipbuild'
            New-Item -ItemType Directory -Force -Path $skipDir | Out-Null
            $expected = @(
                (Join-Path $skipDir 'target\release\flex-odbc-test-harness.exe'),
                (Join-Path $skipDir 'target\release\flex-odbc-mock-sidecar.exe'),
                (Join-Path $skipDir 'target\test-dll\debug\flex_odbc.dll')
            )
            $missing = @(Get-MissingBuildOutputs -RepoRoot $skipDir)
            if ($missing.Count -ne $expected.Count) {
                $detail = "reported $($missing.Count) missing outputs, expected $($expected.Count)"
            }
            foreach ($path in $expected) {
                if ($detail) { break }
                if ($missing -notcontains $path) { $detail = "missing output not reported: $path" }
            }
            if (-not $detail) {
                foreach ($path in $expected) {
                    $parent = Split-Path -Parent $path
                    New-Item -ItemType Directory -Force -Path $parent | Out-Null
                    Set-Content -LiteralPath $path -Value 'fake' -Encoding utf8
                }
                $missing = @(Get-MissingBuildOutputs -RepoRoot $skipDir)
                if ($missing.Count -ne 0) {
                    $detail = "reported missing outputs when all exist: $($missing -join ', ')"
                }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'skipbuild-inputs' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'skipbuild-inputs' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'skipbuild-inputs' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $rootLines = @(
                '[workspace]',
                'resolver = "3"',
                'members = [',
                '    "sdk",',
                '    "crates/flex-odbc-proto",',
                '    "crates/flex-odbc-test-support",',
                '    "crates/flex-odbc-server",',
                '    "samples/rust-sample",',
                '    "sdk/abi-tests",',
                '    "setup",',
                '    "test-harness",',
                '    "tools/client-simulator",',
                '    "tools/perf",',
                ']',
                'exclude = ["fuzz"]',
                '',
                '[workspace.package]',
                'version = "0.1.0"',
                'edition = "2024"',
                'rust-version = "1.100.1"',
                'license = "Apache-2.0"',
                '',
                '[workspace.lints.rust]',
                'unsafe_op_in_unsafe_fn = "deny"',
                '',
                '[workspace.lints.clippy]',
                'unwrap_used = "warn"',
                '',
                '[workspace.dependencies]',
                'prost = "0.14"',
                'zeroize = "1"',
                'serde_json = "1"',
                'tokio = "1.54"',
                '',
                '[profile.release]',
                'panic = "unwind"',
                'lto = "thin"'
            )
            $manifest = Get-BundleWorkspaceManifest -RootManifestText ($rootLines -join "`n")
            if ($manifest -notmatch '(?m)^\[workspace\]$') {
                $detail = 'the bundle manifest has no [workspace] section'
            }
            $workspaceSection = ''
            if (-not $detail -and $manifest -match '(?s)\[workspace\]\r?\n(.*?)(?=\r?\n\[|\z)') {
                $workspaceSection = $Matches[1]
            }
            if (-not $detail -and -not $workspaceSection) {
                $detail = 'the bundle manifest workspace section is empty'
            }
            if (-not $detail -and $workspaceSection -notmatch '(?m)^[ \t]*resolver[ \t]*=[ \t]*"3"[ \t]*$') {
                $detail = 'the bundle manifest does not set resolver = "3"'
            }
            $expectedMembers = 'members = ["crates/flex-odbc-proto", "crates/flex-odbc-server", "samples/rust-sample"]'
            if (-not $detail -and -not $workspaceSection.Contains($expectedMembers)) {
                $detail = 'the bundle manifest members line is not the shipped member list'
            }
            if (-not $detail -and $workspaceSection -match '(?m)^[ \t]*exclude[ \t]*=') {
                $detail = 'the bundle manifest keeps an exclude key'
            }
            foreach ($repoOnly in @(
                    '"sdk"', '"setup"', '"test-harness"', '"tools/client-simulator"',
                    '"tools/perf"', '"sdk/abi-tests"', '"crates/flex-odbc-test-support"')) {
                if ($detail) { break }
                if ($workspaceSection.Contains($repoOnly)) {
                    $detail = "the bundle manifest keeps repo-only member $repoOnly"
                }
            }
            foreach ($needle in @(
                    '[workspace.package]', 'version = "0.1.0"', 'edition = "2024"',
                    'rust-version = "1.100.1"', 'license = "Apache-2.0"',
                    '[workspace.lints.rust]', 'unsafe_op_in_unsafe_fn = "deny"',
                    '[workspace.lints.clippy]', 'unwrap_used = "warn"',
                    '[workspace.dependencies]', 'prost = "0.14"', 'zeroize = "1"',
                    'serde_json = "1"', 'tokio = "1.54"',
                    '[profile.release]', 'panic = "unwind"', 'lto = "thin"')) {
                if ($detail) { break }
                if (-not $manifest.Contains($needle)) {
                    $detail = "the bundle manifest lacks '$needle'"
                }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'workspace-manifest' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'workspace-manifest' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'workspace-manifest' -Pass $false -Detail $_.Exception.Message
        }

        try {
            $detail = $null
            $makeLayout = {
                param([string]$Root, [string[]]$Members = @('crates/flex-odbc-proto', 'crates/flex-odbc-server', 'samples/rust-sample'))
                New-Item -ItemType Directory -Force -Path $Root | Out-Null
                $memberLines = ($Members | ForEach-Object { "    `"$_`"," }) -join "`n"
                $rootManifest = "[workspace]`nresolver = `"3`"`nmembers = [`n$memberLines`n]`n"
                Set-Content -LiteralPath (Join-Path $Root 'Cargo.toml') -Value $rootManifest -Encoding utf8
                New-FakeBundleTree -Root $Root -Entries @(
                    'crates/flex-odbc-proto/Cargo.toml',
                    'crates/flex-odbc-proto/build.rs',
                    'crates/flex-odbc-server/Cargo.toml',
                    'proto/driver.proto',
                    'samples/rust-sample/Cargo.toml',
                    'test-data/customers.csv'
                )
                Set-Content -LiteralPath (Join-Path $Root 'crates\flex-odbc-server\Cargo.toml') `
                    -Value "[dependencies]`nflex-odbc-proto = { path = `"../flex-odbc-proto`" }`n" -Encoding utf8
                Set-Content -LiteralPath (Join-Path $Root 'samples\rust-sample\Cargo.toml') `
                    -Value "[dependencies]`nflex-odbc-proto = { path = `"../../crates/flex-odbc-proto`" }`nflex-odbc-server = { path = `"../../crates/flex-odbc-server`" }`n" -Encoding utf8
            }
            $layout = Join-Path $tempRoot 'layout-ok'
            & $makeLayout -Root $layout
            $problems = @(Test-RustSampleLayout -Root $layout)
            if ($problems.Count -gt 0) {
                $detail = "a complete layout was rejected: $($problems -join '; ')"
            }
            if (-not $detail) {
                $bad = Join-Path $tempRoot 'layout-missing-crate'
                & $makeLayout -Root $bad
                Remove-Item -LiteralPath (Join-Path $bad 'crates\flex-odbc-server') -Recurse -Force
                if (@(Test-RustSampleLayout -Root $bad).Count -eq 0) {
                    $detail = 'a missing crate path dependency target was accepted'
                }
            }
            if (-not $detail) {
                $bad = Join-Path $tempRoot 'layout-missing-root-manifest'
                & $makeLayout -Root $bad
                Remove-Item -LiteralPath (Join-Path $bad 'Cargo.toml') -Force
                if (@(Test-RustSampleLayout -Root $bad).Count -eq 0) {
                    $detail = 'a missing root Cargo.toml was accepted'
                }
            }
            foreach ($omitted in @('crates/flex-odbc-proto', 'crates/flex-odbc-server', 'samples/rust-sample')) {
                if ($detail) { break }
                $bad = Join-Path $tempRoot ('layout-omit-' + ($omitted -replace '[^a-zA-Z0-9]', '-'))
                $members = @('crates/flex-odbc-proto', 'crates/flex-odbc-server', 'samples/rust-sample') |
                    Where-Object { $_ -ne $omitted }
                & $makeLayout -Root $bad -Members @($members)
                if (@(Test-RustSampleLayout -Root $bad).Count -eq 0) {
                    $detail = "an omitted workspace member $omitted was accepted"
                }
            }
            if (-not $detail) {
                $bad = Join-Path $tempRoot 'layout-missing-proto'
                & $makeLayout -Root $bad
                Remove-Item -LiteralPath (Join-Path $bad 'proto') -Recurse -Force
                if (@(Test-RustSampleLayout -Root $bad).Count -eq 0) {
                    $detail = 'a missing build.rs ../../proto target was accepted'
                }
            }
            if (-not $detail) {
                $bad = Join-Path $tempRoot 'layout-missing-test-data'
                & $makeLayout -Root $bad
                Remove-Item -LiteralPath (Join-Path $bad 'test-data') -Recurse -Force
                if (@(Test-RustSampleLayout -Root $bad).Count -eq 0) {
                    $detail = 'a missing test-data directory was accepted'
                }
            }
            if ($detail) {
                Add-BundleSelfTestResult -Results $results -Name 'rust-sample-layout' -Pass $false -Detail $detail
            }
            else {
                Add-BundleSelfTestResult -Results $results -Name 'rust-sample-layout' -Pass $true
            }
        }
        catch {
            Add-BundleSelfTestResult -Results $results -Name 'rust-sample-layout' -Pass $false -Detail $_.Exception.Message
        }
    }
    finally {
        if (Test-Path -LiteralPath $tempRoot) {
            Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    if (Test-Path -LiteralPath $tempRoot) {
        Add-BundleSelfTestResult -Results $results -Name 'selftest-residue' -Pass $false `
            -Detail "the temporary directory $tempRoot survived cleanup"
    }
    else {
        Add-BundleSelfTestResult -Results $results -Name 'selftest-residue' -Pass $true
    }

    $bundleAfter = Get-BundleDirectorySignature -Path $bundleDir
    if ($bundleAfter -ne $bundleBefore) {
        Add-BundleSelfTestResult -Results $results -Name 'no-collateral' -Pass $false `
            -Detail 'target\dev-bundle changed during the self-test'
    }
    else {
        Add-BundleSelfTestResult -Results $results -Name 'no-collateral' -Pass $true
    }

    return @($results)
}

# A verification script dot-sources this file to call the helpers directly;
# stop before the build/staging flow in that case.
if ($MyInvocation.InvocationName -eq '.') { return }

$RepoRoot = Split-Path -Parent $PSScriptRoot

if ($SelfTest) {
    $selfTestResults = @(Invoke-BundleSelfTest -RepoRoot $RepoRoot)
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

if (-not $Version) {
    $Version = Get-WorkspaceVersion -RepoRoot $RepoRoot
}
Assert-BundleVersion -Value $Version
Assert-BundleInputs -RepoRoot $RepoRoot

Push-Location $RepoRoot
try {
    if (-not $SkipBuild) {
        Write-Host 'Building the release test harness and mock sidecar...' -ForegroundColor Cyan
        & cargo build --release -p flex-odbc-test-harness
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p flex-odbc-test-harness failed with exit code $LASTEXITCODE."
        }
        Write-Host 'Building the test-trust-roots driver DLL...' -ForegroundColor Cyan
        & cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll failed with exit code $LASTEXITCODE."
        }
    }

    $missing = @(Get-MissingBuildOutputs -RepoRoot $RepoRoot)
    if ($missing.Count -gt 0) {
        if ($SkipBuild) {
            throw "build output was not found at $($missing[0]); run without -SkipBuild."
        }
        throw "the build did not produce $($missing[0])."
    }

    $outputDir = Join-Path $RepoRoot 'target\dev-bundle'
    $stagingDir = Join-Path $outputDir 'staging'
    $zipPath = Join-Path $outputDir "flex-odbc-$Version-dev-x64.zip"
    Copy-BundleInputs -RepoRoot $RepoRoot -StagingDir $stagingDir -Version $Version
    $problems = @(Test-BundleManifest -Root $stagingDir)
    if ($problems.Count -gt 0) {
        throw "the staged bundle is invalid: $($problems -join '; ')"
    }
    New-BundleZip -StagingDir $stagingDir -ZipPath $zipPath
    $shaPath = Write-BundleSha256 -Path $zipPath
    Write-Host "Built $zipPath"
    Write-Host "Wrote $shaPath"
}
finally {
    Pop-Location
}
