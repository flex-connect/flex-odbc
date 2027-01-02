# Building flex-odbc

Prerequisites, build commands, and test commands for the `flex_odbc.dll` host
and its sidecars. For what the project is, see [README.md](./README.md); for
configuration values, TLS material, launch mode, and deadlines see
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md).

## Prerequisites

1. **Rust** — `winget install Rustlang.Rustup`, or <https://rustup.rs>. The exact
   version and components are pinned in `rust-toolchain.toml` (1.100.1, with
   rustfmt and clippy); rustup installs them on first use.
2. **Visual Studio 2022 Build Tools** (or Visual Studio 2022 itself) with the MSVC
   toolset. In the installer this is the "Desktop development with C++" workload;
   it supplies the `link.exe` that Rust's `x86_64-pc-windows-msvc` target uses.
3. **PowerShell 7 (`pwsh`)** on Windows — the build, test, and gate scripts run
   under `pwsh`, not Windows PowerShell 5.1 or Git Bash.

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

`setup/build.rs` passes `setup/flex_odbc_setup.def` to the linker so
`flex_odbc_setup.dll` exports exactly `ConfigDSN` and `ConfigDSNW`. Use the
per-crate `-p` builds above when you need the exact PE export tables:
`cargo build --release` (workspace-wide) or `--all-features` unifies the
driver's default `driver-exports` feature into the setup DLL's copy of the
library, so `flex_odbc_setup.dll`'s export table is exact only under
`cargo build --release -p flex-odbc-setup`.

Or use the helper, which also builds the Rust sample sidecar, builds and stages
the setup DLL beside the driver DLL, and stages a configuration pointing at the
sidecar:

```powershell
.\scripts\build-sdk.ps1
```

Pass `-SkipSample` to skip the debug Rust sample sidecar build (CI's
`Build (release)` job uses it because `Build (debug)` already stages
`rust-sidecar.exe`). With `-Register` in local mode the script warns that the
printed `target\debug\rust-sidecar.exe` may then be missing.

`.\scripts\build-sdk.ps1 -Register` registers the built 64-bit driver and setup
DLL in `HKLM\SOFTWARE\ODBC\ODBCINST.INI`, stages `config\setup-schema.json`
beside the driver, and sets the user `FLEX_ODBC_SAMPLE_DATA` to `test-data` (or
`-SampleData`). Registration requires elevation; the local-mode mint and trust
import happen unprivileged before the elevated registry write. The default
build does not register; CI's `abi` job runs `.\scripts\test-dm.ps1 -Provision
-RequireRun -VerifyCleanup`, which provisions the driver itself.
`.\scripts\build-sdk.ps1 -SelfTest` runs an unprivileged helper self-test.

- **Local loopback (default, no `-TransportEndpoint`):** mints (or reuses) a
  self-signed server certificate, its unencrypted PKCS#8 key, and a random
  bearer token under `%LOCALAPPDATA%\flex-odbc\local\<DriverName>\`, imports
  the public certificate into `Cert:\CurrentUser\Root`, and registers
  `ProtocolType=protobuf`, `TransportEndpoint=https://127.0.0.1:<Port>`, and
  `TransportTokenFile`. `-Port` selects the port (default 8443);
  `-TlsServerName` overrides the verification name; `-NoTrustStore` skips the
  import and prints the manual command.
- **Explicit endpoint:** `-TransportEndpoint <https://host[:port]>` with the
  required `-TokenFile` mints nothing, writes no trust store, and registers the
  supplied endpoint, server name, and token file.
- **Client certificate:** write `TransportTlsCert` and `TransportTlsKey` into
  the driver key directly.
- **Launch mode:** `-SidecarLaunchExecutable` (absolute path) and optional
  `-SidecarLaunchArgs`. The host mints the token and an ephemeral self-signed
  certificate per spawn, writes them to the child's stdin, and pins the
  certificate; the script mints no material, imports no certificate, and
  expands no argument token.
  - Writes `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs` (when
    non-empty), and both timeouts.
  - Removes a stale `TransportEndpoint` and the retired `SidecarLaunch` value;
    writes no `TransportEndpoint`, `TransportTokenFile`, or `TransportTls*`.
  - `SidecarLaunchSha256` is set directly, not by `-Register`; `-NoTrustStore`
    has no effect.
  - Configured arguments must not set `--bind`/`-bind` or contain `{port}`;
    `{cert}`, `{key}`, and `{token}` are literal. Launch values are driver-key
    only, never from a DSN, connection string, or environment variable.
  - See
    [docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md#host-launched-sidecar).

```powershell
.\scripts\build-sdk.ps1 -Register -SidecarLaunchExecutable "$PWD\target\debug\rust-sidecar.exe"
```

The registered setup DLL uses the generic DSN dialog described by the staged
schema: `ODBCINST.INI` `Setup=` points at `flex_odbc_setup.dll`, which exports
`ConfigDSN`/`ConfigDSNW`. The 64-bit Data Source Administrator loads it for Add,
Configure, and Remove; system DSNs need an elevated Administrator.
`SetupSchema` names the property JSON and `SetupProvider` optionally replaces
the generic dialog. Tests still load `flex_odbc.dll` directly;
`scripts/test.ps1` stays hermetic and DM-free.

The driver resolves its sidecar configuration only from
`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` (64-bit view); there is no
`FLEX_ODBC_CONFIG`, `driver.properties`, or current-directory search.
`FLEX_ODBC_ODBCINST_ROOT` overrides the registry root relative to `HKCU` for
tests. The default `flex-odbc` key is snapshotted at
`SQLAllocHandle(SQL_HANDLE_ENV)`; any other resolved driver key is resolved at
connect. Full value table, trust-root, launch-mode, and failure SQLSTATE rules:
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md#configuration).

The gRPC TLS tiers need the fixture's minted CA to be trusted. The release
driver is system-store-only (ADR 0008 decision 2), so build the feature-enabled
test DLL once and reuse it in the tiers below:

```powershell
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
```

The `test-trust-roots` feature adds a process-global root injection and two
non-ODBC test exports (`FlexOdbcTestSetTrustRoots` / `FlexOdbcTestClearTrustRoots`).
It is off in the release build, so `target\release\flex_odbc.dll` and its
export table are unchanged; the gate asserts the release DLL exports no
`FlexOdbcTest*` symbol. A release DLL is never used for a TLS conformance run:
without the seam, TLS cases fail with an explicit "test trust seam absent"
error instead of silently using the system store.

### Windows installer

`installer/flex-odbc.wxs` is the WiX Toolset v5 MSI project. WiX 5.0.2 is
pinned in `.config/dotnet-tools.json`; the build needs the .NET SDK 10 and
`dotnet tool restore`. The MSI is per-machine 64-bit and installs
`flex_odbc.dll`, `flex_odbc_setup.dll`, `config\setup-schema.json`, and
`LICENSE` under `%ProgramFiles%\flex-odbc` (default `INSTALLDIR`). It installs
no sidecar, sample data, DSN, or 32-bit binary.

```powershell
.\scripts\build-installer.ps1
# -> target\installer\flex-odbc-<version>-x64.msi
# -> target\installer\flex-odbc-<version>-x64.msi.sha256
```

The script builds the release driver and setup DLLs unless `-SkipBuild` is
passed, stages the payload, builds the Rust validation custom action in
`installer/custom-action` unless `-SkipCustomAction` is passed (which requires
`target\installer-custom-action\release\flex_odbc_installer_ca.dll` to exist),
runs `dotnet tool restore` unless `-SkipToolRestore` is passed, runs
`wix build`, and writes the MSI and its SHA-256 file. The version is the
workspace `Cargo.toml` version unless `-Version` overrides it.
`-SignThumbprint <thumbprint>` or `-SignPfx <pfx>` signs the MSI with
`signtool`; `-SignPfx` accepts only an unprotected PFX (a password on the
command line would be visible to other processes).

The installer writes the same driver key as `.\scripts\build-sdk.ps1 -Register`
under `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DRIVERNAME>` (default `flex-odbc`) and
the `ODBC Drivers` entry:

- Remote mode uses `TRANSPORTENDPOINT`, `TRANSPORTTOKENFILE`,
  `TRANSPORTTLSCERT`, and `TRANSPORTTLSKEY`; launch mode uses
  `SIDECARLAUNCEXECUTABLE`, optional `SIDECARLAUNCHARGS`,
  `SIDECARLAUNCHTIMEOUTMS`, and `SIDECARIDLETIMEOUTMS`.
- It removes stale pre-gRPC values (`SidecarCommand`, `TransportType`,
  `IpcTimeoutMs`, `TransportTlsCa`), the retired `SidecarLaunch` and
  `TransportMaxCallMs`, and the other mode's values, matching
  `Get-DriverValueRemovals` in `scripts/build-sdk.ps1`.
- Validation runs before any registry write and aborts naming the offending
  property when the mode is missing or ambiguous, the endpoint is invalid, a
  credential is missing or half a certificate pair, launch arguments set
  `--bind`/`-bind` or contain `{port}`, a named file does not exist, or
  `DRIVERNAME` is invalid.

```powershell
msiexec /i target\installer\flex-odbc-<version>-x64.msi /qn `
  DRIVERNAME=flex-odbc TRANSPORTENDPOINT=https://127.0.0.1:8443 `
  TRANSPORTTOKENFILE=C:\path\to\token.txt
```

The MSI has a WiX UI (welcome, license, destination folder, driver
configuration, ready-to-install, finish) with the logo from
`installer/assets/flex-connect-icon.png`. It has a stable `UpgradeCode`; a major
upgrade replaces an older installed version, and uninstall removes the files,
driver-key values, and `ODBC Drivers` entry. `.\scripts\test-installer.ps1
-Msi <msi>` requires an elevated 64-bit PowerShell for the HKLM registration
and uninstall assertions (it skips with a clear message otherwise; `-RequireRun`
turns the skip into a failure) and checks the build artifact, value-map parity
with `scripts/build-sdk.ps1`, remote and launch installs, validation failures,
uninstall, major upgrade, and a Driver Manager smoke through `odbc32.dll`.

### Developer bundle

`.\scripts\build-dev-bundle.ps1` builds a prebuilt, no-MSI bundle for sidecar
implementers and ODBC client developers: debug host/setup DLLs, the debug test
harness and mock sidecar, the Driver Manager call tracer, the setup schema,
sanitized fixtures, protocol definitions, guides, and sample reference source.
No release driver/setup DLLs, registration scripts, crates, or workspace
manifest are bundled.

```powershell
.\scripts\build-dev-bundle.ps1
# -> target\dev-bundle\flex-odbc-<version>-dev-x64.zip
# -> target\dev-bundle\flex-odbc-<version>-dev-x64.zip.sha256
```

Unless `-SkipBuild` is passed, the script builds:

- the test harness (`cargo build -p flex-odbc-test-harness`),
- the test-trust-roots host (`cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`),
- the setup DLL (`cargo build -p flex-odbc-setup`), and
- the dm-proxy (`cargo build --release --manifest-path tools\dm-proxy\Cargo.toml`).

`-Version` overrides the workspace version. It stages under
`target\dev-bundle\staging\` and writes the zip with every entry at the zip
root plus a `.sha256` file in `<lowercase sha256>  <filename>` form.
`-SelfTest` runs the pure-helper self-test (9 cases) and exits before any
build or staging.

The zip contains `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
`flex_odbc_debug.dll`, `flex_odbc_setup_debug.dll`, `flex_odbc_dm_proxy.dll`,
`config/setup-schema.json`, `README.md`, `test-data/`, `proto/`, `samples/`
source and READMEs, `docs/developer/sidecar-guide.md`, and
`docs/developer/dm-proxy.md` (copied from `tools/dm-proxy/README.md`). It
excludes release DLLs, registration scripts, manifests, and build outputs.

The no-install test path uses `FLEX_ODBC_ODBCINST_ROOT` (a registry path
relative to HKCU) with host-launched mode (`SidecarLaunchExecutable` /
`SidecarLaunchArgs`); it needs no MSI install or HKLM write:

```text
flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar "<command>"
```

- The release `flex_odbc.dll` fails on the `--dll` + `--sidecar` path with
  `test trust seam absent`: the harness injects the minted CA through the
  `test-trust-roots` seam, which the release DLL does not export. The bundle
  therefore ships `flex_odbc_debug.dll`; the release DLL is for Driver Manager
  (`--dm`) runs and real ODBC applications.
- `flex_odbc_dm_proxy.dll` is the Driver Manager call tracer; its environment
  variables are `FLEX_ODBC_DM_PROXY_TARGET_DLL`, `FLEX_ODBC_DM_PROXY_LOG`, and
  `FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS`; usage is in `tools/dm-proxy/README.md`
  (copied into the bundle as `docs/developer/dm-proxy.md`).
- `.\scripts\test-dev-bundle.ps1` unpacks the newest
  `target\dev-bundle\flex-odbc-*-dev-x64.zip` (or `-Zip <path>`) into a scratch
  directory, asserts the extracted layout, and runs the extracted harness with
  `--dll flex_odbc_debug.dll --sidecar "<extracted>\flex-odbc-mock-sidecar.exe"`
  from the extracted root with `FLEX_ODBC_TEST_DATA` and
  `FLEX_ODBC_CONFORMANCE_SIDECARS` cleared; it requires exit 0 and the four
  `SUMMARY` lines with `failed=0`. `-RequireRun` turns a missing zip into a
  failure; `-SelfTest` runs the pure-output self-test (3 cases).
- CI's `Build developer bundle` job (`dev_bundle`) runs `build-dev-bundle.ps1
  -SkipBuild` and `test-dev-bundle.ps1 -RequireRun` and uploads the
  `flex-odbc-dev-bundle` artifact.

### Release

The release workflow `.github/workflows/release.yml` (`Release`) publishes the
Windows installer (MSI) and the developer bundle from a `v<version>` tag.

1. Bump the workspace version in `Cargo.toml` (`[workspace.package] version`),
   refresh `Cargo.lock` so every workspace package entry carries the new
   version (for example `cargo check --workspace`), and commit both files.
2. Tag the commit `v<version>` and push the tag:
   `git push origin v<version>`. The tag must equal the `Cargo.toml` version.

Tag/version rule: `v<version>` maps to `<version>`, which must be numeric
`x.y.z` or `x.y.z.w` and must equal the `Cargo.toml` version. A mismatch or a
non-matching tag fails the workflow.

The workflow builds the release DLLs, the MSI via
`scripts/build-installer.ps1`, and the developer bundle via
`scripts/build-dev-bundle.ps1` from the same tag, runs
`scripts/test-dev-bundle.ps1 -RequireRun` and
`scripts/test-installer.ps1 -RequireRun`, and creates a GitHub release with
four assets: `flex-odbc-<version>-x64.msi`, its `.sha256`, the
`flex-odbc-<version>-dev-x64.zip`, and its `.sha256`. Each `.sha256` file is
one ASCII line `<lowercase sha256>  <filename>`; verify with
`Get-FileHash -Algorithm SHA256` (or `certutil -hashfile`).

Dry run: run the `Release` workflow manually (`workflow_dispatch`). It derives
the version from `Cargo.toml`, builds and tests the same artifacts, uploads the
`flex-odbc-release` artifact, and skips GitHub release creation.

Signing: optional. The workflow signs the MSI when the repository secret
`SIGNING_PFX_BASE64` (base64-encoded PFX) is configured, with optional
`SIGNING_PFX_PASSWORD` for a password-protected PFX; when the PFX secret is
absent the MSI is unsigned and the workflow succeeds. Signing material is
operator-owned and never committed; the workflow removes temporary signing
material. The developer bundle is not signed. The default timestamp URL is
`http://timestamp.digicert.com`.

### `SQLGetInfo` overrides

The driver key may override host-answered values with one string value per
InfoType named `SqlGetInfo.<InfoTypeName>` (for example
`SqlGetInfo.SQL_GROUP_BY`); prefix and name match ASCII case-insensitively.
Only host-owned InfoTypes are overridable; an unknown name, numeric id, or
forwarded/cursor value such as `SQL_DBMS_NAME` is ignored. The payload is
decoded at the InfoType's output format: `Y`/`N` for Y/N character, literal
text for other character, ASCII decimal digits for `SQLUSMALLINT`/`SQLUINTEGER`.

- Precedence, highest first: per-driver ODBCINST override, environment-scoped
  hello advertisement (`HelloResponse.supports_get_info_advertisement`/
  `get_info_values`, ADR 0028), host built-in default, connector-side
  `SQLGetInfo` override outside this repository.
- An override that cannot be applied is ignored and the built-in default is
  reported, with no SQLSTATE, diagnostic, or connection failure.
- It never relaxes the connection, buffer-length, or `HY096`/`HYC00` rules,
  and a key whose only values are `SqlGetInfo.*` is still `IM002`.
- Host-owned set: [docs/developer/odbc-support.md](docs/developer/odbc-support.md);
  driver key: [docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md#configuration).

```powershell
$key = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc'
New-ItemProperty -Path $key -Name 'SqlGetInfo.SQL_GROUP_BY' -Value '1' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name 'SqlGetInfo.SQL_CATALOG_TERM' -Value 'katalog' -PropertyType String -Force | Out-Null
```

Driver-key resolution (connection `DRIVER=` keyword, DSN `Driver=` value, or
`flex-odbc`; DLL-path matching) and the full value table are in
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md#configuration).

## Data-source authentication

The host authenticates the sidecar to the data source (ADR 0009), independent
of transport and gRPC host/sidecar authentication (ADR 0008). Configuration is
connection-string and DSN attributes; there is no `Authentication` selector.

- The family is inferred from the keys present, highest precedence first:
  Certificate (`CertificateStore`, `CertificateThumbprint`, `CertificateFile`,
  `CertificateKeyFile`, `CertificatePassword`), Integrated
  (`Trusted_Connection`, `Integrated Security`), OAuth2 (any remaining
  host-side `OAuth2*` key), API key (`ApiKey`, `ApiKeyName`), Bearer
  (`AccessToken`), Basic (`UID` and `PWD`), UID-only (`UID` without `PWD`), or
  Anonymous (no credential key).
- Both Certificate and Integrated present is `IM001` (v1 carries one family). A
  selected family with a missing or invalid required key is `IM001` and does
  not fall through; `PWD` without `UID` is `IM001`.
- The host carries bare per-connection values only and never reads credential
  files or environment variables; a removed key (`ApiKeyFile`, `ApiKeyEnv`,
  `ApiKeyLocation`, `BearerToken`, `BearerTokenFile`, `BearerTokenEnv`,
  `OAuth2AccessTokenFile`, `OAuth2AccessTokenEnv`, `OAuth2RefreshTokenFile`,
  `OAuth2RefreshTokenEnv`, `OAuth2CaFile`, `OAuth2CaCert`) is `IM001` naming
  the replacement.
- OAuth2 provider and client configuration is sidecar-owned: the 13 provider
  keys (`OAuth2Preset`, `OAuth2Flow`, `OAuth2ClientId`, `OAuth2ClientAuth`,
  `OAuth2DiscoveryUrl`, `OAuth2Issuer`, `OAuth2AuthorizationEndpoint`,
  `OAuth2TokenEndpoint`, `OAuth2DeviceAuthorizationEndpoint`, `OAuth2Scope`,
  `OAuth2RedirectUri`, `OAuth2HttpTimeoutMs`, `OAuth2InteractiveTimeoutMs`)
  are `IM001` by presence, with no override or fallback.
- The host-side OAuth2 keys are `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, and `OAuth2Proxy` (plus `UID`). Structured
  authentication is negotiated in the `hello` handshake
  (`supports_auth_config`, `supports_auth_material`).
- Full key reference, SQLSTATE table, and negotiation rules:
  [docs/adr/0009-data-source-auth.md](docs/adr/0009-data-source-auth.md),
  [docs/developer/odbc-support.md](docs/developer/odbc-support.md), and
  [docs/developer/sidecar-guide.md](docs/developer/sidecar-guide.md#5-capability-negotiation-and-authentication-material).

## Testing

```powershell
.\scripts\test.ps1
```

That script builds the release driver, the mock sidecar, and the samples, runs
the workspace tests in the default sequential mode
(`cargo test --workspace --exclude flex-odbc-perf -- --test-threads=1`), and
verifies with `dumpbin /exports` that all 96 ODBC entrypoints listed in
`sdk/abi-tests/exported-symbols.txt` are exported. It then runs the harness
golden tiers: the lifecycle plus `--queries --case customer_types --case
longvarchar_20kb` against the Rust and C# starters, and the strict tiers
against Java.

The gRPC TLS tiers load the feature-enabled test DLL built in
[Building](#building) (`target\test-dll\debug\flex_odbc.dll`); a release DLL is
never used for a TLS conformance run.

`-Parallel` runs the package and harness test binaries through
`scripts/run-test-binaries.ps1` (the same runner CI uses) and then the harness
matrix as separate processes, at most `-Throttle` (default 3; use 2 when lane
runners share the machine) at a time. The runner builds one discovery pass, runs
one wave, then retries each failed binary once, serially; a timeout (exit `124`)
is reported immediately and not retried. Every job gets its own temporary
`FLEX_ODBC_OAUTH_CACHE_ROOT`. Every job has a wall-clock bound: package
jobs 900 s and harness tiers 1200 s; `-JobTimeoutSeconds <n>` overrides both
(`0` disables). A job past its bound is killed as a process tree and fails with
exit `124`; final failures are reported after all jobs and retries finish. The
runner itself has `-SelfTest` and rejects any doc test found in a selected
package (the binary runner does not run doc tests).

`-BuildOnly` builds the harness, mock sidecar, and `target\debug\rust-sidecar.exe`
and exits before the suite; `-SkipBuild` reuses existing artifacts and requires
`target\debug\rust-sidecar.exe` to exist.

By hand:

```powershell
cargo build -p flex-odbc-test-harness   # builds the CLI and mock sidecar
cargo test --workspace --exclude flex-odbc-perf -- --test-threads=1
```

Other tiers (sample tests are in [Sample tests](#sample-tests)):

```powershell
.\scripts\replay-scenarios.ps1 -Parallel                          # E2E replay (CI-only)
.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup       # Driver Manager (CI-only)
.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup -ClientSimulator  # DM-backed E2E replay
# -SkipBuild reuses staged target\debug binaries (client-simulator.exe, flex-odbc-mock-sidecar.exe,
# flex-odbc-test-harness.exe) instead of running cargo; CI's E2E job stages the debug artifact.
.\scripts\run-test-binaries.ps1 -Package flex-odbc-test-harness   # conformance binaries in processes
cargo test -p client-simulator -- --test-threads=1                # client simulator crate
cargo test -p flex-odbc-test-harness                              # baseline JSON validation
```

The SDK conformance tests (`test-harness/tests`) create a throwaway
`HKCU\SOFTWARE\FlexOdbcTests\...` driver key pointing at the mock, select it
with `FLEX_ODBC_ODBCINST_ROOT`, and drive connect/disconnect/diagnostics
through the exported functions. `scripts/test.ps1` builds `rust-sidecar.exe`
and runs the harness CLI against it; the sample crate does not depend on the
harness. See [DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) for tier coverage.

### Persistent Driver Manager provisioning

The CI Driver Manager tier provisions ephemerally. For a local non-elevated
lane, build the test DLL from [Building](#building), then provision once per
worktree from an elevated shell:

```powershell
cargo build -p flex-odbc-test-harness
.\scripts\build-sdk.ps1
.\scripts\test-dm.ps1 -Persist
```

`-Persist` mints a ~365-day self-signed `localhost`/`127.0.0.1` certificate, its
key, and a token into `%LOCALAPPDATA%\flex-odbc-dm\<DriverName>\`, records them
with a free loopback port in `provisioning.json`, and writes the same HKLM
driver values and HKCU user DSN as `-Provision`. The lane then runs without
elevation and without `-Provision`:

```powershell
.\scripts\test-dm.ps1 -RequireRun
```

It reads the registration as read-only input, starts the mock sidecar on the
recorded port with the persisted material, and injects the persisted certificate
through the `test-trust-roots` seam as `-Provision` does. State is per worktree
because recorded DLL paths point into that worktree; the HKLM key is global per
`-DriverName`, so concurrent worktrees must pass distinct
`-DriverName`/`-DsnName` values. Rotate before the certificate expires (the lane
fails inside one day) with `-Unpersist` then `-Persist`; `-Unpersist` (elevated)
removes exactly what `-Persist` recorded. `-SetupSmoke` is unavailable while
persistent provisioning exists because `odbcad32.exe` cannot trust the persisted
self-signed certificate.

The gRPC server SDK (`crates/flex-odbc-server`) is built unconditionally, as is
the Rust sample's gRPC server:

- **Rust SDK:** `flex-odbc-server` requires TLS and at least one credential (a
  bearer token or a client CA), serves one application session per channel, and
  is the Rust starting point for a sidecar
  (`crates/flex-odbc-server/src/lib.rs`). The sample's gRPC server flags are in
  `samples/rust-sample/README.md`.
- **C# and Java:** the samples implement the same server surface natively
  (Kestrel / ASP.NET Core gRPC in C#, `NettyServerBuilder` in Java).
- **Sample tests:** their gRPC server tests run as part of the normal sample
  suites (see [Samples](#samples)).

The end-to-end gRPC conformance tier runs the harness against an in-process TLS
server with minted PKI and the unchanged `DriverApi` lifecycle and golden tiers.
Without a `--sidecar` command, the `--library` and `--dll` runs use that server.
The ABI query tier is `scripts\abi-query-tier.ps1`: it owns the
`--dll <dll> --queries --case customer_types --case longvarchar_20kb` argument
list, and both CI's `abi_test` job and `scripts/test.ps1` invoke it, so the two
cannot drift:

```powershell
cargo test -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
cargo build -p flex-odbc-test-harness
.\scripts\abi-query-tier.ps1 -Harness target\debug\flex-odbc-test-harness.exe -Dll target\test-dll\debug\flex_odbc.dll
```

### Performance benchmark

`tools/perf` (package `flex-odbc-perf`, ADR 0016) is a workspace member.
`scripts/gate.ps1` lints it with the workspace, `scripts/test.ps1` excludes it
from its local runs, and CI's `Rust tests` (`unit_test`) job runs its test
binaries through `scripts/run-test-binaries.ps1`. Build and run it explicitly:

```powershell
cargo run -q -p flex-odbc-perf -- --local
.\scripts\perf.ps1
.\scripts\perf.ps1 -Compare <baseline.json> -Enforce
```

`--local` sets up its all-types page in-process and times only host-local
calls. `scripts/perf.ps1` is report-only by default (it writes
`.local\perf\local.json`); `-Compare`/`-Enforce` add the machine-tagged p95
comparison. The CI `perf` job is the authoritative gate; local numbers never
tune a checked-in baseline.

### Security scanning and fuzzing

Dependency and supply-chain scanning uses `cargo-deny` with the checked-in
`deny.toml`; it runs in the CI `Dependency scan` job on pull requests and pushes
that change more than documentation, plus a weekly schedule. The same job scans
the detached `fuzz/` crate with
`cargo deny --manifest-path fuzz/Cargo.toml --config deny.toml check advisories licenses sources`:

```powershell
cargo install cargo-deny --locked --version 0.22.3   # once per machine
cargo deny check
.\scripts\gate.ps1 -Security                          # gate + cargo deny
```

The `fuzz/` crate is outside the workspace and builds with `cargo-fuzz` on
nightly Rust; CI runs a bounded sweep weekly and on manual dispatch, never on a
pull request. The Linux runner builds only the `protobuf` target; `config` and
`sql_normalize` need the `sdk` feature and a platform-neutral parser crate:

```powershell
cargo +nightly fuzz run protobuf
cargo +nightly fuzz run config --features sdk
cargo check --manifest-path fuzz/Cargo.toml          # stable syntax check
```

The reviewer checklist, license/advisory policy, CodeQL coverage, and alert
triage are in
[docs/developer/security-review.md](docs/developer/security-review.md).
`scripts/codeql-alerts.ps1` prints the open code scanning alerts grouped by
rule and path:

```powershell
.\scripts\codeql-alerts.ps1
.\scripts\codeql-alerts.ps1 -Format Json -OutFile target\codeql-alerts.json
```

## Testing a sidecar implementation

`test-harness` is a reusable conformance harness for any sidecar implementation,
not just the samples. The implementer-facing walkthrough is
[docs/developer/sidecar-guide.md](docs/developer/sidecar-guide.md). Use the
feature-enabled test DLL built in [Building](#building):

```powershell
cargo run -p flex-odbc-test-harness -- --dll target\test-dll\debug\flex_odbc.dll `
  --sidecar "path\to\your-sidecar.exe --your-flag"
```

- `--library` drives the SDK library linked into the harness instead of the DLL.
- `--sidecar` is a gRPC server command line, repeatable; each command starts
  once with freshly minted PKI and a token. If omitted, the harness reads
  newline-separated command lines from `FLEX_ODBC_CONFORMANCE_SIDECARS`; with
  neither, it runs an in-process CSV server.
- With no tier flag the harness runs the unified suite in order: lifecycle,
  captured function baselines, the execute/fetch/get-data query tier against
  `query-baselines.json`, and the bound-value parameter tier. Deprecated
  `--replay`/`--queries`/`--parameters` aliases select one tier each and are
  hidden from `--help`; `--scenario` and `--case` filter the replay and query
  tiers. The harness supplies `FLEX_ODBC_SAMPLE_DATA` (`test-data`) to every
  sidecar it starts.
- It covers the lifecycle, the captured function scenarios (prepare, execute,
  fetch, bind, get-data, describe, row-count), capability-negotiated
  cancellation, and the attribute-derived deadlines, including an unresponsive
  server.

The repository's cross-implementation check builds the Rust, C#, and Java
samples and runs both modes; each `FLEX_ODBC_CONFORMANCE_SIDECARS` entry is a
gRPC server command the harness starts with minted PKI and a token:

```powershell
$env:FLEX_ODBC_CONFORMANCE_SIDECARS = @(
  "target\debug\rust-sidecar.exe",
  "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll",
  "java -jar samples\java-sample\target\java-sidecar.jar"
) -join "`n"
cargo run -p flex-odbc-test-harness -- --library
cargo run -p flex-odbc-test-harness -- --dll target\test-dll\debug\flex_odbc.dll
```

## Capturing SQL Server baselines

Expected query results and function-level responses are generated from SQL
Server, never hand-written. The `tools/sqlserver-baseline` console app owns
both captures. Prerequisites: Docker, a SQL Server ODBC driver (`ODBC Driver
18/17` or the legacy `SQL Server` driver), and .NET SDK 10.

```powershell
dotnet run --project tools\sqlserver-baseline -c Release -- load       # create DB, load fixture CSVs
dotnet run --project tools\sqlserver-baseline -c Release -- queries    # rewrite test-data/expected/*.csv and query-baselines.json
dotnet run --project tools\sqlserver-baseline -c Release -- functions  # write test-data/expected/function-baselines.json
dotnet run --project tools\sqlserver-baseline -c Release -- all        # both captures after one load
```

The tool uses the `sql_server_dev` container by default (`--start-container`
creates or starts it) and reads the SA password from `MSSQL_SA_PASSWORD` or the
container's environment. `queries` and `functions` load the database first;
pass `--no-load` to reuse existing data. CI does not run SQL Server.

## Protobuf contract

`proto/*.proto` is the contract: `driver.proto` holds the versioned envelope,
`service.proto` the unary gRPC `Sidecar.Call` binding over that envelope, and
the other files hold domain messages (env, connection, statement, result, page,
row, auth, diagnostic). Bindings are generated at build time and are never
checked in:

- Rust — `crates/flex-odbc-proto/build.rs`, using the vendored `protoc`; the
  gRPC service binding is always generated with `tonic-prost-build`.
- C# — `samples/csharp-sample/src/Sidecar.csproj`, using `Grpc.Tools` (bundled
  `protoc`); messages use `GrpcServices="None"`, `service.proto` uses
  `GrpcServices="Both"`.
- Java — `samples/java-sample/pom.xml`, using `protobuf-maven-plugin` (downloads
  `protoc`); a `compile-custom` execution with `protoc-gen-grpc-java` generates
  the service stubs.

To build your own sidecar, add the same `Protobuf` item or Maven plugin and
include `proto/*.proto` (for C#, a glob such as
`<Protobuf Include="...\proto\*.proto" ProtoRoot="...\proto" GrpcServices="None" />`);
every file must be passed to codegen, not just `driver.proto`.

## Samples

- `samples/rust-sample` — a working Rust sidecar and the best starting point.
  It reads the fixture CSVs from `FLEX_ODBC_SAMPLE_DATA`; the crate is a library
  (`src/lib.rs`) with a thin `src/main.rs`.
- `samples/csharp-sample` — a working C# sidecar (.NET 10), the reduced CSV
  starter: two fixture queries (`customer_types`, `longvarchar_20kb`) and
  `HYC00` elsewhere. `src/Program.cs` is the entry point; `Server/Grpc*.cs` is
  the gRPC server.
- `samples/java-sample` — a working Java sidecar (JDK 21, Maven) whose default
  backend is H2 seeded from the CSV fixture (CSV remains selectable).
  `dev.flexconnect.odbc.Main` is the shaded jar's entry point;
  `server/Grpc*.java` is the gRPC server.

All three share the `model`, `data`, `view`, and `backend` layers; the C# and
Java samples add `controller` and `server`, while the Rust sample uses the
`flex-odbc-server` SDK `Router` and `grpc.rs`. Each sample serves gRPC over
TLS. `mvn package` produces `samples\java-sample\target\java-sidecar.jar`. The
C# sample is CSV-only (no `OdbcBackend`, no `--odbc` flag); CSV-backed samples
require `FLEX_ODBC_SAMPLE_DATA`, which the harness sets for every sidecar it
starts.

### Sample tests

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
mvn -B -f samples\java-sample\pom.xml verify
```

Both suites include the gRPC server tests: a TLS loopback listener with
generated client stubs, per-channel session and cleanup, auth before dispatch,
cancel/`HY008`, configuration validation and redaction, and flag parsing. TLS
material is minted at test time; no private key is checked in.
