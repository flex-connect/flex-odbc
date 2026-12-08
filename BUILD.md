# Building flex-odbc

`flex_odbc.dll` is the ODBC driver host, written in Rust. It spawns one sidecar
process per ODBC environment and talks to it over length-prefixed protobuf
frames on stdin/stdout.

`TransportType` selects the transport: `pipe` (the default when absent) or
`grpc`. A default build compiles the pipe only; a `grpc` configuration
connects `TransportEndpoint` when the `flex-odbc` crate is built with the
`grpc` feature, and otherwise parses and validates but stores `IM001` at
environment allocation (ADR 0007). A `pipe` configuration requires
`SidecarCommand` and `ProtocolType`; configuration comes only from the
`ODBCINST.INI` driver key. `IpcTimeoutMs` (default 30000, `0` =
no deadline) bounds the wait for a response to every request: on expiry the
pipe kills and reaps the sidecar, while gRPC cancels the in-flight RPC and
keeps the session alive (ADR 0007 §3).

## Prerequisites

1. **Rust** — `winget install Rustlang.Rustup`, or <https://rustup.rs>. The exact
   version and components are pinned in `rust-toolchain.toml` (1.100.1, with
   rustfmt and clippy); rustup installs them on first use.
2. **Visual Studio 2022 Build Tools** (or Visual Studio 2022 itself) with the MSVC
   toolset. In the installer this is the "Desktop development with C++" workload;
   it supplies the `link.exe` that Rust's `x86_64-pc-windows-msvc` target uses.

The build needs no machine-level `protoc`: every implementation generates its
protobuf bindings at build time. Rust uses the vendored `protoc` from
`protoc-bin-vendored`.

64-bit Windows is the only supported target; 32-bit builds are rejected at
compile time with a clear error.

## Building

```powershell
cargo build --release -p flex-odbc
# -> target\release\flex_odbc.dll

cargo build --release -p flex-odbc-setup
# -> target\release\flex_odbc_setup.dll (stage beside flex_odbc.dll)
```

or use the helper, which also builds the Rust sample sidecar, builds and stages
the setup DLL beside the driver DLL, and stages a configuration pointing at the
sidecar:

```powershell
.\scripts\build-sdk.ps1
```

`.\scripts\build-sdk.ps1 -Register` additionally registers the built 64-bit
driver and setup DLL in `HKLM\SOFTWARE\ODBC\ODBCINST.INI`, stages
`config\setup-schema.json` beside the driver, and sets the user
`FLEX_ODBC_SAMPLE_DATA` to `test-data`. Registration requires elevation; run the
script from an elevated shell to avoid the prompt. The default build does not
register; the Driver Manager steps at the end of CI's `build-test` job run
`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup`, which provisions
the driver itself. The required `dm-tier` check name is a gate that depends on
`build-test` and only preserves the check name. The registered setup DLL uses the
generic DSN dialog described by the staged schema.

The driver resolves its sidecar configuration at `SQLAllocHandle(SQL_HANDLE_ENV)`
from the resolved registry driver entry, which is the only source:

- `HKLM\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc` (64-bit view). The driver name is
  the fixed constant `flex-odbc`, matching what a setup DLL or installer
  registers. Only `HKLM` is read: `HKCU` is never consulted, because
  `SidecarCommand` names an executable. A test/deployment override,
  `FLEX_ODBC_ODBCINST_ROOT`, names a registry path relative to `HKCU` and is
  used only by the test tiers; production never sets it.
- There is no `FLEX_ODBC_CONFIG`, no `<dll>\config\driver.properties`, no
  `<dll>\driver.properties`, and no property-file parser. The process current
  directory is never searched.

Every value is `REG_SZ` and an empty string counts as absent:

| Value | Meaning |
|---|---|
| `SidecarCommand` | Pipe only; the sidecar command line. Required for pipe, forbidden for grpc. |
| `ProtocolType` | Required for both; `protobuf`. |
| `TransportType` | `pipe` (default when absent) or `grpc`. |
| `TransportEndpoint` | gRPC only; required, and forbidden for pipe. |
| `TransportTlsCa`, `TransportTlsCert`, `TransportTlsKey`, `TransportTlsServerName` | gRPC TLS material; paths are absolute or relative to the DLL directory. |
| `TransportTokenFile` | gRPC bearer token file; the only token source. |
| `IpcTimeoutMs` | Per-request deadline in milliseconds; absent is 30000, `0` disables it. |
| `SetupSchema`, `SetupProvider` | Setup-only; never satisfy the connection configuration. |

`SidecarCommand` is required for `TransportType` absent/`pipe` and must be
absent for `grpc`; `TransportEndpoint` is required for `grpc` and must be absent
for `pipe`. TLS/token-file values are inapplicable to pipe. A missing driver key
or a key with no connection values is `IM002`; a present-but-unusable key is
`IM001`. Relative `SidecarCommand` programs and TLS/token material paths
resolve against the DLL directory. The process CWD is never used.

The ODBCINST.INI key name follows the driver: `ConfigDSN` uses its
`lpszDriver` argument, and a connection uses the `DRIVER` keyword or the
resolved DSN's `Driver=` value, with `flex-odbc` as the fallback. If that value
is a DLL path, match the ODBCINST.INI entry whose `Driver` value is that path.
The same key carries the setup-only values `SetupSchema` (an absolute path to
the property JSON) and `SetupProvider` (an absolute command line). Setup reads
them from the resolved driver key; they are never read from a DSN or `HKCU`
(except through the test override).

An installer registers the driver entry like this (administrator prompt needed
for `HKLM`):

```powershell
$key = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc'
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name Driver -Value 'C:\path\to\flex_odbc.dll' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name Setup -Value 'C:\path\to\flex_odbc_setup.dll' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name SetupSchema -Value 'C:\path\to\setup-schema.json' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name SidecarCommand -Value 'C:\path\to\sidecar.exe' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name ProtocolType -Value 'protobuf' -PropertyType String -Force | Out-Null
```

## Data-source authentication

The host authenticates the sidecar to the data source (ADR 0009); this is
independent of the transport and of the gRPC host/sidecar authentication in
ADR 0008. Configuration is driven by connection-string and DSN attributes.
There is no `Authentication` selector: the family is inferred from the keys
present, highest precedence first.

| Family | Defining key |
|---|---|
| OAuth2 | any `OAuth2*` key |
| API key | any of `ApiKey`, `ApiKeyFile`, `ApiKeyEnv`, `ApiKeyName`, `ApiKeyLocation` |
| Bearer | any of `BearerToken`, `BearerTokenFile`, `BearerTokenEnv` |
| Basic | `UID` and `PWD` |
| UID-only | `UID` without `PWD` |
| Anonymous | no credential key |

A selected family with a missing or invalid required key is `IM001` and does
not fall through to a lower family; `PWD` without `UID` is `IM001`. Bearer
tokens, API keys, and pre-acquired OAuth2 tokens resolve from `<Prefix>File`
(the first ASCII-trimmed line), then `<Prefix>Env` (the variable it names),
then the literal `<Prefix>` value. Only the selected source is read; a file
path is absolute or relative to the configuration directory, never the process
CWD.

OAuth2 uses `OAuth2Preset` (`oidc`, `authorization_code`,
`client_credentials`) plus the `OAuth2*` endpoint, scope, client, redirect, and
timeout keys; `OAuth2Issuer` enables OpenID Connect discovery. The
authorization-code flow uses PKCE (S256). Only `SQL_DRIVER_PROMPT`,
`SQL_DRIVER_COMPLETE`, and `SQL_DRIVER_COMPLETE_REQUIRED` may open the system
browser; `SQLConnect` and `SQL_DRIVER_NOPROMPT` never prompt and require a
cached token, a silent refresh, client credentials, or a pre-acquired token.
The token cache is in-memory and process-global, reuses a token while it has
more than 60 seconds left, and shares one concurrent acquisition. The OAuth2
HTTP client requires HTTPS and uses the Windows system trust store and system
proxy. The full key reference and SQLSTATE table are in
[docs/adr/0009-data-source-auth.md](docs/adr/0009-data-source-auth.md).

Structured authentication is negotiated in the `hello` handshake. A sidecar
that advertises both `supports_auth_config` and `supports_auth_material`
receives an `auth_config` request after `alloc_connect` and before `connect`,
and may return the accepted families and OAuth2 provider metadata; the same
sidecar then receives `ConnectRequest.auth`. The material bit alone skips the
exchange but still receives `auth`; the config bit alone is ignored. A sidecar
with neither bit keeps the legacy connection-string path, and an inferred
bearer, API-key, or OAuth2 family is `IM001`. A host configuration defect is
`IM001`, a sidecar rejection is `28000`, an auth-config transport failure is
`08001`, a malformed reply or browser-launch failure is `HY000`, and a consent
timeout is `HY008`. Secrets are never logged or echoed unless the application
supplied them.

No build flag or extra dependency is needed: the OAuth2 HTTP client uses the
`WinHTTP` bindings already compiled into the Windows build.

## Testing

```powershell
.\scripts\test.ps1
```

That script builds the driver and the mock sidecar, runs
`cargo test --workspace -- --test-threads=1`, and verifies with
`dumpbin /exports` that all 23 ODBC entrypoints are exported. It then builds the
Rust, C#, and Java samples and runs the harness tiers against them (the fixed
lifecycle against the Rust sample; `--replay` and `--queries` against all three).

By hand:

```powershell
cargo build -p flex-odbc-test-harness   # builds the CLI and mock sidecar
cargo test --workspace -- --test-threads=1
```

The SDK conformance tests (`test-harness/tests`) create a throwaway
`HKCU\SOFTWARE\FlexOdbcTests\...` driver key pointing at the mock, select it
with `FLEX_ODBC_ODBCINST_ROOT`, and drive connect/disconnect/diagnostics
through the exported functions.
`scripts/test.ps1` builds `rust-sidecar.exe` and runs the harness CLI against it;
the sample crate does not depend on the harness. See
[DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) for what each test tier covers.

The gRPC server SDK (`crates/flex-odbc-server`) and the Rust sample's `--grpc`
mode are feature-gated, so the default workspace build compiles no tonic. Run
their tests and lints with the feature:

```powershell
cargo test -p flex-odbc-server --features grpc -- --test-threads=1
cargo test -p flex-odbc-rust-sample --features grpc -- --test-threads=1
cargo clippy -p flex-odbc-server --features grpc --all-targets -- -D warnings
cargo clippy -p flex-odbc-rust-sample --features grpc --all-targets -- -D warnings
```

`flex-odbc-server` requires TLS and at least one credential (a bearer token or
a client CA), serves one application session per channel, and is the Rust
starting point for a remote sidecar; see `crates/flex-odbc-server/src/lib.rs`.
The sample's `--grpc` flags are documented in
`samples/rust-sample/README.md`.

The C# and Java samples implement the same server surface natively (Kestrel /
ASP.NET Core gRPC in C#, `NettyServerBuilder` in Java) and expose the same
`--grpc` flags; see `samples/csharp-sample/README.md` and
`samples/java-sample/README.md`. Their gRPC server tests run as part of the
normal sample suites:

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
mvn -B -f samples\java-sample\pom.xml verify
```

The end-to-end gRPC conformance tier runs the harness against an in-process TLS
server with minted PKI and the unchanged `DriverApi` lifecycle and golden tiers.
It also builds the feature-on driver DLL, so the export and DLL-loading paths
are exercised over the remote transport:

```powershell
cargo test -p flex-odbc-test-harness --features grpc --test grpc_conformance -- --test-threads=1
cargo clippy -p flex-odbc-test-harness --features grpc --all-targets -- -D warnings
cargo build -p flex-odbc-test-harness --features grpc
cargo build --release -p flex-odbc --features grpc
target\debug\flex-odbc-test-harness.exe --dll target\release\flex_odbc.dll --grpc --queries
```

`--grpc` requires `--library` or `--dll` and a build with the `grpc` feature;
it cannot be combined with `--sidecar`, `--dm`, or `--dsn`, and it honors
`--replay` and `--queries`. The default build stays tonic-free, and
`cargo test -p flex-odbc-test-harness --test cli_usage` asserts that `--grpc`
fails with a message naming the missing feature rather than falling back to
the pipe.

## Testing a sidecar implementation

`test-harness` is a reusable conformance harness for any sidecar implementation,
not just the samples. Build the driver and run the CLI against your sidecar:

```powershell
cargo build --release -p flex-odbc
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "path\to\your-sidecar.exe --your-flag"
```

- `--library` drives the SDK library linked into the harness instead of the DLL.
- `--sidecar` is repeatable. If omitted, the harness reads newline-separated
  command lines from `FLEX_ODBC_CONFORMANCE_SIDECARS`.
- `--replay` runs the captured function baselines; `--queries` runs the
  execute/fetch/get-data tier against `query-baselines.json`. The harness supplies
  `FLEX_ODBC_SAMPLE_DATA` (the `test-data` directory) to every sidecar
  it spawns, so the CSV-backed samples need no manual environment setup.
- It covers the currently implemented lifecycle: environment and connection
  allocation, connect/disconnect, SQLSTATE diagnostics, reconnect, truncation,
  non-ASCII values, and free/reap. `--replay` also drives the captured
  `SQLPrepare`, `SQLExecute`, `SQLExecDirect`, `SQLFreeStmt`, `SQLCloseCursor`,
  `SQLFetch`, `SQLBindCol`, `SQLGetData`, `SQLNumResultCols`, `SQLDescribeCol`,
  `SQLColAttribute`, and `SQLRowCount` function scenarios (execute re-runs the
  prepared query and restores the prepared metadata when its cursor closes;
  fetch advances the page `SQLExecDirect`/`SQLExecute` returned and writes
  bound-column buffers, get-data reads its cells and reports
  `SQL_NO_DATA` at the end, free-stmt closes the cursor or drops the statement,
  close-cursor reports `24000` when no cursor is open, describe-col/col-attribute
  report descriptor metadata, `01004` truncation, and the state errors, and
  row-count reports the count cached at execute time: `0` for an empty result
  and `-1` otherwise). It does
  not yet cover hung sidecars, cancellation, or idle
  reuse (see #1 and #22).

The repository's cross-implementation check builds the Rust, C#, and Java
samples and runs both modes:

```powershell
$env:FLEX_ODBC_CONFORMANCE_SIDECARS = @(
  "target\debug\rust-sidecar.exe",
  "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll",
  "java -jar samples\java-sample\target\java-sidecar.jar"
) -join "`n"
cargo run -p flex-odbc-test-harness -- --library
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll
```

## Capturing SQL Server baselines

Expected query results and function-level responses are generated from SQL
Server, never hand-written. The `tools/sqlserver-baseline` console app owns
both captures. Prerequisites: Docker, a SQL Server ODBC driver (`ODBC Driver
18/17` or the legacy `SQL Server` driver), and .NET SDK 10.

```powershell
# Create the database and load the fixture CSVs.
dotnet run --project tools\sqlserver-baseline -c Release -- load

# Rewrite test-data/expected/*.csv and query-baselines.json from SQL Server.
dotnet run --project tools\sqlserver-baseline -c Release -- queries

# Write test-data/expected/function-baselines.json.
dotnet run --project tools\sqlserver-baseline -c Release -- functions

# Both captures after one load.
dotnet run --project tools\sqlserver-baseline -c Release -- all
```

The tool uses the `sql_server_dev` container by default (`--start-container`
creates or starts it) and reads the SA password from `MSSQL_SA_PASSWORD` or the
container's environment. `queries` and `functions` load the database first;
pass `--no-load` to reuse existing data. CI does not run SQL Server; the
checked-in files are the baselines it validates and uses.

## Protobuf contract

`proto/*.proto` is the contract: `driver.proto` holds the versioned envelope,
`service.proto` the unary gRPC `Sidecar.Call` binding over that envelope, and
the other files hold domain messages (env, connection, statement, result, page,
row).
Bindings are generated at build time and are never checked in:

- Rust — `crates/flex-odbc-proto/build.rs`, using the vendored `protoc`. The
  gRPC service binding is generated only with the `flex-odbc-proto` `grpc`
  feature (`tonic-prost-build`), so a default build does not compile tonic.
- C# — `samples/csharp-sample/src/Sidecar.csproj`, using `Grpc.Tools`, which
  bundles a matching `protoc`. Messages use `GrpcServices="None"`;
  `service.proto` uses `GrpcServices="Both"`.
- Java — `samples/java-sample/pom.xml`, using `protobuf-maven-plugin`, which
  downloads a matching `protoc`; a `compile-custom` execution with
  `protoc-gen-grpc-java` generates the service stubs.

To build your own sidecar, add the same `Protobuf` item or Maven plugin to your
project and include `proto/*.proto` (for C#, a glob such as
`<Protobuf Include="...\proto\*.proto" ProtoRoot="...\proto" GrpcServices="None" />`);
every file must be passed to codegen, not just `driver.proto`.

## Samples

- `samples/rust-sample` — a working Rust sidecar and the best starting point.
  It reads the fixture CSVs from `FLEX_ODBC_SAMPLE_DATA`. The crate is a library
  (`src/lib.rs`) with a thin `src/main.rs`.
- `samples/csharp-sample` — a working C# sidecar (requires .NET 10); the
  default backend is CSV-backed and `--odbc` selects `System.Data.Odbc`.
  `src/Program.cs` is the entry point. `--grpc` serves the same backend over
  TLS with `Server/Grpc*.cs`.
- `samples/java-sample` — a working Java sidecar with a CSV-backed backend
  (requires JDK 21 and Maven). `dev.flexconnect.odbc.Main` is the shaded jar's
  entry point. `--grpc` serves the same backend over TLS with
  `server/Grpc*.java`.

All three sample sources share one layout: `model` (protobuf-free domain and
query evaluation), `data` (CSV loading), `view` (protobuf projection and
response construction), `backend` (the implementer surface and CSV backend),
`controller` (request routing and handlers), `transport` (framing), and
`server` (the loop). Each language's entry point only wires these together.

`mvn package` produces an executable `samples\java-sample\target\java-sidecar.jar`.
Example `SidecarCommand` values (set as a `REG_SZ` under the driver key):

```text
# Rust
SidecarCommand = ..\target\debug\rust-sidecar.exe
# C# (CSV-backed backend; --odbc selects OdbcBackend, which needs a real DSN)
SidecarCommand = dotnet ..\samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll
# Java
SidecarCommand = java -jar ..\samples\java-sample\target\java-sidecar.jar
```

The C# sample defaults to the CSV-backed backend; `--odbc` selects
`OdbcBackend`, which opens the connection string through `System.Data.Odbc` and
needs a real DSN. The CSV-backed samples require `FLEX_ODBC_SAMPLE_DATA` to name
the fixture directory; the harness sets it for every sidecar it launches.

### Sample tests

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
mvn -B -f samples\java-sample\pom.xml verify
```

Both suites include the gRPC server tests: a TLS loopback listener with
generated client stubs, per-channel session and cleanup, auth before dispatch,
cancel/`HY008`, configuration validation and redaction, and flag parsing. TLS
material is minted at test time; no private key is checked in.

## Registering the driver

Register the driver through its setup DLL: `ODBCINST.INI` `Setup=` points at
`flex_odbc_setup.dll`, which exports `ConfigDSN`/`ConfigDSNW`. The 64-bit Data
Source Administrator loads it for Add, Configure, and Remove. System DSNs need
an elevated Administrator. `SetupSchema` names the property JSON and
`SetupProvider` optionally replaces the generic dialog. Tests still load
`flex_odbc.dll` directly; `scripts/test.ps1` stays hermetic and DM-free.

## Local cleanup

`scripts\cleanup-local.ps1` removes leftover local state from the primary
checkout: the `.worktrees\configdsn-add` and `.worktrees\build-register`
worktrees, `target\local-setup`, `target\arch-review-snapshot`, superseded queue
task files, and any `target\register-*` artifacts. Only `-Register` and
`-RegisterOnly` re-point registration at the primary `target\release`: a plain
cleanup refuses (`-Force` warns instead) while the installed `Setup` or
`SetupSchema` still points into a worktree it would remove, so pass `-Register`
to re-point first.

```powershell
.\scripts\cleanup-local.ps1 -WhatIf        # preview even when the gate would refuse; warnings state what a real run needs
.\scripts\cleanup-local.ps1 -Register      # re-register from the primary root, then clean up
.\scripts\cleanup-local.ps1 -RegisterOnly  # re-register only
.\scripts\cleanup-local.ps1 -PruneBranch feat/name  # also delete that merged, unchecked-out branch
```

The script resolves the primary worktree from `git worktree list` and refuses to
act unless it is on `main` with a clean `git status`, and unless no queue runner
or live claimed task is active; `-Force` downgrades a refusal to a warning. A
hard-coded keep list always protects the active lane worktree,
`target\queue\tasks.json` and its lock, the queue logs, and the architect
checkpoints. Branches are never deleted by default: `-PruneBranch` names them,
and a branch is deleted with `git branch -D` only after `gh` confirms a merged PR
(or, without `gh`, `origin/main` ancestry) and no worktree has it checked out.
Finally the script reports `Get-OdbcDriver`, `Get-OdbcDsn`, and the installed
`Setup`/`SetupSchema` values, flagging any that do not point under the primary
`target\release`.
