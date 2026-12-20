# Build the flex-odbc developer bundle: the release test harness and mock
# sidecar, the test-trust-roots driver DLL, the sanitized fixtures, the sample
# sources, the protocol definitions, the sidecar guide, and a README. Builds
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

function Get-BundleRequiredEntries {
    return @(
        'flex-odbc-test-harness.exe',
        'flex-odbc-mock-sidecar.exe',
        'flex_odbc_test.dll',
        'README.md',
        'test-data/customers.csv',
        'test-data/orders.csv',
        'test-data/expected/function-baselines.json',
        'test-data/expected/query-baselines.json',
        'test-data/expected/parameter-baselines.json',
        'test-data/expected/sql-normalization.json',
        'test-data/power-bi/scenarios.json',
        'samples/rust-sample/Cargo.toml',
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
            'flex_odbc_test.dll', 'README.md', 'test-data', 'samples', 'proto', 'docs'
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
        }
        foreach ($file in Get-ChildItem -LiteralPath $rootFull -Recurse -File -Force) {
            $relative = $file.FullName.Substring($rootFull.Length + 1) -replace '\\', '/'
            if ($ForbiddenEntries -contains $file.Name) {
                $problems.Add("forbidden entry present: $relative")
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
        'sidecar sources, the protocol definitions, and the sidecar guide.',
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
        ''
    )
    return ($lines -join "`n")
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
        (Join-Path $RepoRoot 'docs\developer\sidecar-guide.md')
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
                    'test-data/customers.csv', 'test-data/orders.csv',
                    'test-data/expected/function-baselines.json', 'test-data/expected/query-baselines.json',
                    'test-data/expected/parameter-baselines.json', 'test-data/expected/sql-normalization.json',
                    'test-data/power-bi/scenarios.json',
                    'samples/rust-sample/Cargo.toml', 'samples/csharp-sample/src/Sidecar.csproj',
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
                $inputsDir = Join-Path $tempRoot 'inputs-missing-proto'
                New-Item -ItemType Directory -Force -Path $inputsDir | Out-Null
                Set-Content -LiteralPath (Join-Path $inputsDir 'Cargo.toml') -Value 'fake' -Encoding utf8
                New-Item -ItemType Directory -Force -Path (Join-Path $inputsDir 'test-data') | Out-Null
                New-Item -ItemType Directory -Force -Path (Join-Path $inputsDir 'samples') | Out-Null
                $guideDir = Join-Path $inputsDir 'docs\developer'
                New-Item -ItemType Directory -Force -Path $guideDir | Out-Null
                Set-Content -LiteralPath (Join-Path $guideDir 'sidecar-guide.md') -Value 'fake' -Encoding utf8
                $threw = $false
                try { Assert-BundleInputs -RepoRoot $inputsDir } catch { $threw = $true }
                if (-not $threw) {
                    $detail = 'Assert-BundleInputs accepted a root lacking proto/'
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
                    'samples/java-sample/obj/out.txt')) {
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
                    'FLEX_ODBC_TEST_DATA', 'beside the executable', 'JDK 21', 'Maven', '.NET 10')) {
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
