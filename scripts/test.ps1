# Build, test, and verify the export table of the flex-odbc driver.
# Cargo is quiet via -q and the CARGO_TERM_* variables below. Do not merge or
# discard native stderr (2>&1, 2>$null, *>&1): Windows PowerShell 5.1 turns
# redirected stderr into error records, and $ErrorActionPreference Stop would
# then abort a cargo that exited 0. Gate on $LASTEXITCODE instead.
$ErrorActionPreference = "Stop"

function Find-Dumpbin {
    $command = Get-Command dumpbin.exe -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }

    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    if (-not (Test-Path $vswhere)) {
        return $null
    }

    $installation = & $vswhere -latest -products * -property installationPath
    if (-not $installation) {
        return $null
    }

    $tools = Join-Path $installation "VC\Tools\MSVC"
    if (-not (Test-Path $tools)) {
        return $null
    }

    $latest = Get-ChildItem $tools -Directory | Sort-Object Name -Descending | Select-Object -First 1
    $candidate = Join-Path $latest.FullName "bin\Hostx64\x64\dumpbin.exe"
    if (Test-Path $candidate) {
        return $candidate
    }
    return $null
}

function Get-DumpbinExports {
    # Actual export names from `dumpbin /exports`, parsed from the table's
    # ordinal/hint/RVA/name rows. Stdout only: see the note at the top.
    param([string]$Dumpbin, [string]$Dll)
    $names = @()
    foreach ($line in (& $Dumpbin /nologo /exports $Dll)) {
        if ($line -match '^\s+\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(\S+)') {
            $names += $Matches[1]
        }
    }
    return $names
}

function Read-ExportList {
    # First whitespace-delimited token of each non-blank, non-`#` line.
    param([string]$Path)
    $names = @()
    foreach ($line in Get-Content $Path) {
        $trimmed = $line.Trim()
        if ($trimmed -eq '' -or $trimmed.StartsWith('#')) {
            continue
        }
        $names += ($trimmed -split '\s+')[0]
    }
    return $names
}

function Restore-QuietEnv {
    param([hashtable]$Saved)
    foreach ($name in @($Saved.Keys)) {
        $prior = $Saved[$name]
        if ($null -eq $prior) {
            Remove-Item -Path "Env:$name" -ErrorAction SilentlyContinue
        } else {
            Set-Item -Path "Env:$name" -Value $prior
        }
    }
}

$RepoRoot = Split-Path -Parent $PSScriptRoot


$savedEnv = @{
    CARGO_TERM_COLOR = [Environment]::GetEnvironmentVariable("CARGO_TERM_COLOR")
    CARGO_TERM_PROGRESS_WHEN = [Environment]::GetEnvironmentVariable("CARGO_TERM_PROGRESS_WHEN")
    RUST_BACKTRACE = [Environment]::GetEnvironmentVariable("RUST_BACKTRACE")
    FLEX_ODBC_DLL = [Environment]::GetEnvironmentVariable("FLEX_ODBC_DLL")
}
$env:CARGO_TERM_COLOR = "never"
$env:CARGO_TERM_PROGRESS_WHEN = "never"
$env:RUST_BACKTRACE = "0"

$pushed = $false
try {
    Push-Location $RepoRoot
    $pushed = $true
    try {
        Write-Host "Building the driver..." -ForegroundColor Cyan
        cargo build -q --release -p flex-odbc
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p flex-odbc failed with exit code $LASTEXITCODE"
        }

        Write-Host "Building the setup DLL..." -ForegroundColor Cyan
        cargo build -q --release -p flex-odbc-setup
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p flex-odbc-setup failed with exit code $LASTEXITCODE"
        }

        # Build the harness CLI and the mock-sidecar binary. The ABI tests locate
        # the mock in the target directory rather than through Cargo.
        Write-Host "Building the harness and mock sidecar..." -ForegroundColor Cyan
        cargo build -q -p flex-odbc-test-harness
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build -p flex-odbc-test-harness failed with exit code $LASTEXITCODE"
        }

        Write-Host "Checking the default transport..." -ForegroundColor Cyan
        $dependencyTree = cargo tree -p flex-odbc --edges normal
        if ($LASTEXITCODE -ne 0) {
            throw "cargo tree -p flex-odbc failed with exit code $LASTEXITCODE"
        }
        if (-not ($dependencyTree -match 'tonic v')) {
            throw "the default flex-odbc build must include tonic"
        }
        $featureManifests = @(
            "sdk\Cargo.toml",
            "crates\flex-odbc-proto\Cargo.toml",
            "crates\flex-odbc-server\Cargo.toml",
            "crates\flex-odbc-test-support\Cargo.toml",
            "test-harness\Cargo.toml",
            "sdk\abi-tests\Cargo.toml",
            "samples\rust-sample\Cargo.toml"
        )
        foreach ($Manifest in $featureManifests) {
            $path = Join-Path $RepoRoot $Manifest
            if (Select-String -Path $path -Pattern '^\s*grpc\s*=' -Quiet) {
                throw "$Manifest must not define a grpc feature"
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

        Write-Host "Running tests..." -ForegroundColor Cyan
        # Pin the ABI suite to the release DLL this gate just built.
        $env:FLEX_ODBC_DLL = $Dll
        # cargo -q already forwards --quiet to libtest. A second -q after --
        # fails with "Option 'quiet' given more than once" on this toolchain.
        cargo test -q --workspace -- --test-threads=1
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test failed with exit code $LASTEXITCODE"
        }

        Write-Host "Checking docs against the export surface..." -ForegroundColor Cyan
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "check-docs-export-surface.ps1")
        if ($LASTEXITCODE -ne 0) {
            throw "docs/export-surface check failed with exit code $LASTEXITCODE"
        }

        $Dumpbin = Find-Dumpbin
        if (-not $Dumpbin) {
            Write-Warning "dumpbin.exe not found; skipping the export-table check."
        } else {
            $expected = @(Read-ExportList (Join-Path $RepoRoot "sdk\abi-tests\exported-symbols.txt"))
            $actual = @(Get-DumpbinExports $Dumpbin $Dll | Where-Object { $_ -like 'SQL*' })
            $missing = @($expected | Where-Object { $actual -notcontains $_ })
            $unexpected = @($actual | Where-Object { $expected -notcontains $_ })
            if ($missing.Count -gt 0) {
                throw "Missing exports: $($missing -join ', ')"
            }
            if ($unexpected.Count -gt 0) {
                throw "Unexpected exports: $($unexpected -join ', ')"
            }
            Write-Host "All $($expected.Count) ODBC exports match $Dll." -ForegroundColor Green

            $SetupDll = Join-Path $RepoRoot "target\release\flex_odbc_setup.dll"
            if (-not (Test-Path $SetupDll)) {
                $SetupDll = Get-ChildItem (Join-Path $RepoRoot "target\release\build\flex-odbc-setup") `
                    -Recurse -Filter "flex_odbc_setup.dll" -ErrorAction SilentlyContinue |
                    Select-Object -First 1 -ExpandProperty FullName
            }
            if (-not $SetupDll) {
                throw "flex_odbc_setup.dll was not produced by the build."
            }
            $setupExpected = @('ConfigDSN', 'ConfigDSNW')
            $setupActual = @(Get-DumpbinExports $Dumpbin $SetupDll | Where-Object { $_ -like 'ConfigDSN*' })
            $setupMissing = @($setupExpected | Where-Object { $setupActual -notcontains $_ })
            $setupUnexpected = @($setupActual | Where-Object { $setupExpected -notcontains $_ })
            if ($setupMissing.Count -gt 0) {
                throw "Missing setup exports: $($setupMissing -join ', ')"
            }
            if ($setupUnexpected.Count -gt 0) {
                throw "Unexpected setup exports: $($setupUnexpected -join ', ')"
            }
            Write-Host "ConfigDSN and ConfigDSNW match $SetupDll." -ForegroundColor Green
        }

        # The sample is compiled first and driven as an external process: the
        # sample crate must not depend on the harness.
        Write-Host "Building the Rust sample sidecar..." -ForegroundColor Cyan
        cargo build -q -p flex-odbc-rust-sample
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build -p flex-odbc-rust-sample failed with exit code $LASTEXITCODE"
        }
        $Sidecar = Join-Path $RepoRoot "target\debug\rust-sidecar.exe"
        if (-not (Test-Path $Sidecar)) {
            throw "rust-sidecar.exe was not produced by the build."
        }

        Write-Host "Running the harness against the Rust sample..." -ForegroundColor Cyan
        cargo run -q -p flex-odbc-test-harness -- --library --sidecar "`"$Sidecar`""
        if ($LASTEXITCODE -ne 0) {
            throw "Harness (library) failed with exit code $LASTEXITCODE"
        }

        # Build the other two samples for the function replay and query tiers.
        Write-Host "Building the C# sample sidecar..." -ForegroundColor Cyan
        dotnet build samples\csharp-sample\src\Sidecar.csproj -c Release --nologo
        if ($LASTEXITCODE -ne 0) {
            throw "dotnet build (C# sample) failed with exit code $LASTEXITCODE"
        }
        Write-Host "Building the Java sample sidecar..." -ForegroundColor Cyan
        mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
        if ($LASTEXITCODE -ne 0) {
            throw "mvn package (Java sample) failed with exit code $LASTEXITCODE"
        }

        $CSharpSidecar = Join-Path $RepoRoot "samples\csharp-sample\src\bin\Release\net10.0\CSharpSidecar.dll"
        $JavaJar = Join-Path $RepoRoot "samples\java-sample\target\java-sidecar.jar"
        $SampleCommands = @(
            "`"$Sidecar`"",
            "dotnet `"$CSharpSidecar`"",
            "java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar `"$JavaJar`""
        )
        foreach ($Sample in $SampleCommands) {
            if ($Sample -match '^"[^"]*"\s*\S') {
                throw "sidecar command must not be wrapped in outer quotes: $Sample"
            }
        }

        Write-Host "Running the cross-language host lifecycle through the DLL against all samples..." -ForegroundColor Cyan
        foreach ($Sample in $SampleCommands) {
            cargo run -q -p flex-odbc-test-harness -- --dll $Dll --sidecar $Sample
            if ($LASTEXITCODE -ne 0) {
                throw "Harness DLL lifecycle failed for $Sample"
            }
        }

        Write-Host "Running the function replay and query tier against all samples..." -ForegroundColor Cyan
        foreach ($Sample in $SampleCommands) {
            cargo run -q -p flex-odbc-test-harness -- --library --replay --queries --sidecar $Sample
            if ($LASTEXITCODE -ne 0) {
                throw "Harness replay/query tier failed for $Sample"
            }
        }

        Write-Host "Running the replay and query tier through the DLL against the Rust sample..." -ForegroundColor Cyan
        cargo run -q -p flex-odbc-test-harness -- --dll $Dll --replay --queries --sidecar "`"$Sidecar`""
        if ($LASTEXITCODE -ne 0) {
            throw "Harness (DLL) query tier failed with exit code $LASTEXITCODE"
        }

        Write-Host "Running the in-process waves..." -ForegroundColor Cyan
        cargo run -q -p flex-odbc-test-harness -- --library
        if ($LASTEXITCODE -ne 0) {
            throw "In-process lifecycle failed with exit code $LASTEXITCODE"
        }
        cargo run -q -p flex-odbc-test-harness -- --library --replay --queries
        if ($LASTEXITCODE -ne 0) {
            throw "In-process replay/query tier failed with exit code $LASTEXITCODE"
        }
    } finally {
        if ($pushed) {
            Pop-Location
        }
    }
} finally {
    Restore-QuietEnv $savedEnv
}
