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

        Write-Host "Running tests..." -ForegroundColor Cyan
        # cargo -q already forwards --quiet to libtest. A second -q after --
        # fails with "Option 'quiet' given more than once" on this toolchain.
        cargo test -q --workspace -- --test-threads=1
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test failed with exit code $LASTEXITCODE"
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

        $Dumpbin = Find-Dumpbin
        if (-not $Dumpbin) {
            Write-Warning "dumpbin.exe not found; skipping the export-table check."
        } else {
            $expected = @(
                'SQLAllocHandle', 'SQLFreeHandle',
                'SQLAllocEnv', 'SQLFreeEnv',
                'SQLAllocConnect', 'SQLFreeConnect',
                'SQLSetEnvAttr',
                'SQLConnect', 'SQLConnectW', 'SQLDriverConnect', 'SQLDriverConnectW', 'SQLDisconnect',
                'SQLPrepare', 'SQLPrepareW',
                'SQLExecDirect', 'SQLExecDirectW',
                'SQLExecute',
                'SQLFreeStmt',
                'SQLCloseCursor',
                'SQLCopyDesc',
                'SQLSetCursorName',
                'SQLSetCursorNameW',
                'SQLGetCursorName',
                'SQLGetCursorNameW',
                'SQLNativeSql',
                'SQLNativeSqlW',
                'SQLCancel', 'SQLCancelHandle',
                'SQLFetch',
                'SQLBindCol',
                'SQLBindParameter',
                'SQLGetData',
                'SQLGetDescField',
                'SQLGetDescFieldW',
                'SQLGetDescRec',
                'SQLGetDescRecW',
                'SQLSetDescField',
                'SQLSetDescFieldW',
                'SQLSetDescRec',
                'SQLNumParams',
                'SQLDescribeParam',
                'SQLNumResultCols',
                'SQLDescribeCol',
                'SQLDescribeColW',
                'SQLColAttribute',
                'SQLColAttributeW',
                'SQLRowCount',
                'SQLGetInfo',
                'SQLGetInfoW',
                'SQLGetFunctions',
                'SQLGetTypeInfo',
                'SQLGetTypeInfoW',
                'SQLTables',
                'SQLTablesW',
                'SQLColumns',
                'SQLColumnsW',
                'SQLColumnPrivileges',
                'SQLColumnPrivilegesW',
                'SQLPrimaryKeys',
                'SQLPrimaryKeysW',
                'SQLForeignKeys',
                'SQLForeignKeysW',
                'SQLStatistics',
                'SQLStatisticsW',
                'SQLProcedureColumns',
                'SQLProcedureColumnsW',
                'SQLProcedures',
                'SQLProceduresW',
                'SQLTablePrivileges',
                'SQLTablePrivilegesW',
                'SQLGetDiagRec', 'SQLGetDiagRecW', 'SQLGetDiagField', 'SQLGetDiagFieldW',
                'SQLSetStmtAttr', 'SQLSetStmtAttrW', 'SQLGetStmtAttr', 'SQLGetStmtAttrW',
                'SQLSetConnectAttr', 'SQLSetConnectAttrW', 'SQLGetConnectAttr', 'SQLGetConnectAttrW'
            )
            # Stdout only. Do not add 2>&1: see the note at the top of this file.
            $exports = (& $Dumpbin /nologo /exports $Dll) -join "`n"
            $missing = @($expected | Where-Object { $exports -notmatch "\b$_\b" })
            if ($missing.Count -gt 0) {
                throw "Missing exports: $($missing -join ', ')"
            }
            Write-Host "All $($expected.Count) ODBC exports are present in $Dll." -ForegroundColor Green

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
            $setupExports = (& $Dumpbin /nologo /exports $SetupDll) -join "`n"
            $setupMissing = @($setupExpected | Where-Object { $setupExports -notmatch "\b$_\b" })
            if ($setupMissing.Count -gt 0) {
                throw "Missing setup exports: $($setupMissing -join ', ')"
            }
            Write-Host "ConfigDSN and ConfigDSNW are present in $SetupDll." -ForegroundColor Green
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
        cargo run -q -p flex-odbc-test-harness -- --dll $Dll --sidecar "`"$Sidecar`""
        if ($LASTEXITCODE -ne 0) {
            throw "Harness (DLL) failed with exit code $LASTEXITCODE"
        }

        # Build the other two samples for the function replay and query tiers.
        Write-Host "Building the C# sample sidecar..." -ForegroundColor Cyan
        dotnet build samples\csharp-sample\src\Sidecar.csproj -c Debug --nologo
        if ($LASTEXITCODE -ne 0) {
            throw "dotnet build (C# sample) failed with exit code $LASTEXITCODE"
        }
        Write-Host "Building the Java sample sidecar..." -ForegroundColor Cyan
        mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
        if ($LASTEXITCODE -ne 0) {
            throw "mvn package (Java sample) failed with exit code $LASTEXITCODE"
        }

        $CSharpSidecar = Join-Path $RepoRoot "samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll"
        $JavaJar = Join-Path $RepoRoot "samples\java-sample\target\java-sidecar.jar"
        $SampleCommands = @(
            "`"$Sidecar`"",
            "dotnet `"$CSharpSidecar`"",
            "java -jar `"$JavaJar`""
        )

        Write-Host "Running the function replay and query tier against all samples..." -ForegroundColor Cyan
        foreach ($Sample in $SampleCommands) {
            cargo run -q -p flex-odbc-test-harness -- --library --replay --queries --sidecar $Sample
            if ($LASTEXITCODE -ne 0) {
                throw "Harness replay/query tier failed for $Sample"
            }
        }

        Write-Host "Running the query tier through the DLL against the Rust sample..." -ForegroundColor Cyan
        cargo run -q -p flex-odbc-test-harness -- --dll $Dll --queries --sidecar "`"$Sidecar`""
        if ($LASTEXITCODE -ne 0) {
            throw "Harness (DLL) query tier failed with exit code $LASTEXITCODE"
        }
    } finally {
        if ($pushed) {
            Pop-Location
        }
    }
} finally {
    Restore-QuietEnv $savedEnv
}
