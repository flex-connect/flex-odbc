# 0025 — Windows installer for the flex-odbc driver framework

- **Status:** Proposed (2026-12-19, task architect). The project owner directed
  on 2026-12-19 that a Windows installer is the top priority, and that
  developer tools (test harness, test data, sample implementations) ship as a
  separate developer bundle rather than in the MSI. The decisions below are the
  architect's recommended resolution for owner sign-off.
- **Implementation:** implemented — `installer/flex-odbc.wxs`, `scripts/build-dev-bundle.ps1`
- **Date:** 2026-12-19
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0005 (DSN setup dialog), ADR 0007 (gRPC transport and
  registry-only discovery), ADR 0008 (gRPC authentication material), ADR 0014
  (file DSNs and `SAVEFILE`), ADR 0020 (`ConfigDriver` declined), ADR 0021
  (host-launched sidecar), `scripts/build-sdk.ps1`, `docs/grpc-deployment.md`,
  `docs/odbc-support.md`, `docs/test-specs/phase-12/windows-installer.md`
- **Amends:** none. The installer writes the same driver-key values
  `scripts/build-sdk.ps1 -Register` writes; it adds no configuration source.
- **Amended by:** 0044 (removes `TransportMaxCallMs` from the installer and
  registration; a stale value is removed on install).
- **Wire impact:** none. No proto field, capability bit, or
  `PROTOCOL_VERSION` change. The host, setup DLL, and sidecar are unchanged.
- **Grill:** not required — packaging and distribution only; the installer
  writes the existing driver-key values and adds no wire, ABI, or
  security-model change.

## Context

Today the only way to install the driver is to build it from source and run
`scripts/build-sdk.ps1 -Register` from an elevated PowerShell. That script
builds `flex_odbc.dll` and `flex_odbc_setup.dll`, stages
`config/setup-schema.json`, and writes the `HKLM` ODBCINST.INI driver key and
the `ODBC Drivers` entry. There is no downloadable artifact, no uninstaller,
and no upgrade path. A user who wants to try the driver must have the Rust and
MSVC toolchains.

The driver is a framework: the host DLL and setup DLL are generic, and the
database-specific work lives in a sidecar the driver author supplies. The
installer therefore installs the host and setup DLLs and registers the driver
entry; it does not bundle a sidecar, create a DSN, or ship sample data.

Four project facts constrain the design:

1. **The driver key is the only configuration source.** Discovery is the
   resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key (ADR 0007). The
   installer must write the same values `scripts/build-sdk.ps1 -Register`
   writes, including the ODBCINST metadata values (`APILevel`,
   `ConnectFunctions`, `DriverODBCVer`, `FileUsage`, `SQLLevel`), and must not
   invent a second configuration surface.
2. **Two deployment modes share one transport contract.** Remote mode writes
   `TransportEndpoint` and the transport values; launch mode writes
   `SidecarLaunch*` and no transport values (ADR 0021). The key states exactly
   one mode.
3. **The setup DLL exports only `ConfigDSN`/`ConfigDSNW`.** `ConfigDriver` is
   declined (ADR 0020), so the installer does not call the setup DLL to
   register or unregister the driver; it writes the registry directly.
4. **64-bit Windows only.** The host rejects 32-bit at compile time. The
   installer is a 64-bit per-machine MSI; there is no 32-bit package.

## Decision

### 1. Format: MSI built with WiX Toolset v5

The installer is a Windows Installer (`.msi`) package built with WiX Toolset
v5, pinned in a repository-local .NET tool manifest (`.config/dotnet-tools.json`)
so the build is reproducible. MSI is chosen over an Inno Setup or NSIS
executable because it supports silent install and uninstall, per-machine
installation, registry components with clean rollback, major upgrades, and
enterprise deployment (Group Policy, Intune, `msiexec`).

The installer project lives in `installer/` (`flex-odbc.wxs` and any UI
fragments). `scripts/build-installer.ps1` builds the release DLLs, stages the
payload, runs `wix build`, and writes
`target\installer\flex-odbc-<version>-x64.msi` plus a `.sha256` file. The
version comes from the workspace `Cargo.toml` version unless `-Version`
overrides it.

### 2. Payload and install location

Per-machine install under `%ProgramFiles%\flex-odbc\` (`INSTALLDIR`, a public
directory property):

| File | Source |
|---|---|
| `flex_odbc.dll` | `cargo build --release -p flex-odbc` |
| `flex_odbc_setup.dll` | `cargo build --release -p flex-odbc-setup` |
| `config\setup-schema.json` | `config/setup-schema.json` |
| `LICENSE` | repository `LICENSE` |

The installer does not bundle a sidecar, sample data, a DSN, a 32-bit binary,
the test harness, test data, or the sample implementations (decision 8). DSN
creation stays with the ODBC Data Source Administrator and the setup DLL's
`ConfigDSN` dialog.

### 3. Registry registration

The installer writes the same values as `scripts/build-sdk.ps1 -Register`:

- `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>` (default `flex-odbc`, public
  property `DRIVERNAME`):
  - `Driver` = `[INSTALLDIR]flex_odbc.dll`
  - `Setup` = `[INSTALLDIR]flex_odbc_setup.dll`
  - `SetupSchema` = `[INSTALLDIR]config\setup-schema.json`
  - `APILevel` = `1`, `ConnectFunctions` = `YYN`, `DriverODBCVer` = `03.50`,
    `FileUsage` = `0`, `SQLLevel` = `0`
  - `ProtocolType` = `protobuf`
  - Remote mode: `TransportEndpoint` (required), `TransportTokenFile`
    (optional), `TransportTlsCert` and `TransportTlsKey` (optional pair). The
    host verifies the server certificate
    against the endpoint host, so the installer writes no
    `TransportTlsServerName` and no `TransportIdleTimeoutMs` (the driver
    defaults apply).
  - Launch mode: `SidecarLaunchExecutable` (required), `SidecarLaunchArgs`
    (optional; must not set `--bind`/`-bind` or contain `{port}`),
    `SidecarLaunchTimeoutMs` and `SidecarIdleTimeoutMs` (optional)
- `HKLM\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers\<DriverName>` = `Installed`

The installer removes the stale pre-gRPC values (`SidecarCommand`,
`TransportType`, `IpcTimeoutMs`, `TransportTlsCa`), the retired
`SidecarLaunch` and `TransportMaxCallMs`, and the other mode's values,
matching `Get-DriverValueRemovals` in `scripts/build-sdk.ps1`. Uninstall
removes the values and the `ODBC Drivers` entry the installer created; a
pre-existing driver key with the same name is overwritten by the install and
its values are removed on uninstall.

### 4. Public properties and validation

The MSI exposes public properties for silent install:

| Property | Meaning |
|---|---|
| `DRIVERNAME` | Driver key and `ODBC Drivers` entry name; default `flex-odbc` |
| `INSTALLDIR` | Install directory; default `[ProgramFiles64Folder]flex-odbc` |
| `TRANSPORTENDPOINT` | Remote mode: `https://host[:port]` |
| `TRANSPORTTOKENFILE` | Remote mode: bearer token file |
| `TRANSPORTTLSCERT`, `TRANSPORTTLSKEY` | Remote mode: client certificate and key pair |
| `SIDECARLAUNCEXECUTABLE` | Launch mode: absolute sidecar executable path |
| `SIDECARLAUNCHARGS` | Launch mode: optional verbatim arguments; no `--bind`/`-bind`, no `{port}` |
| `SIDECARLAUNCHTIMEOUTMS`, `SIDECARIDLETIMEOUTMS` | Launch mode: optional decimal milliseconds |

Validation runs before any registry write and aborts the install with a clear
message on failure:

- exactly one mode: `SIDECARLAUNCEXECUTABLE` set selects launch mode; otherwise remote
  mode requires `TRANSPORTENDPOINT`; both set or neither set is an error;
- remote mode: `TRANSPORTENDPOINT` matches `https://host[:port]` with no
  userinfo, path, query, or fragment; at least one credential is present
  (`TRANSPORTTOKENFILE`, or both `TRANSPORTTLSCERT` and `TRANSPORTTLSKEY`);
  a certificate without a key or a key without a certificate is an error;
- launch mode: `SIDECARLAUNCHARGS`, if present, does not set `--bind`/`-bind`
  and does not contain `{port}`;
- the launch executable and any supplied credential file exist after resolving
  relative paths against `INSTALLDIR` (the host's path rule);
- `DRIVERNAME` is a single safe registry key name (no `\ / : * ? " < > |` or
  control characters).

The validation is a custom action in the MSI; the host's own configuration
validation at connect remains the final authority.

### 5. UI

The MSI carries a WiX UI with a small transparent logo in the title area of
every page: a welcome page that says "This wizard installs the flex ODBC
driver.", a license page (Apache-2.0) whose Next button stays disabled until
the user checks "I accept the terms in the License Agreement", a destination
folder page that rejects an empty or whitespace-padded `INSTALLDIR`, a driver
configuration page, a ready-to-install page, and a finish page. The
configuration page defaults to local mode (checked: "Local mode: automatically
start a local sidecar") and switches to remote mode when unchecked ("connect
to a remote sidecar"); the inactive mode's fields are disabled and cleared,
and Next stays disabled until the active mode's required fields are present
and syntactically valid. Clicking Next runs the same validation as the
install-time action and shows the error in a dialog, keeping the page open.
Silent install (`msiexec /i ... /qn` with the public properties) skips the UI
and runs the same validation.

### 6. Upgrade, uninstall, and signing

- A stable `UpgradeCode` and a major upgrade replace an older installed
  version; the product version is the workspace version.
- Uninstall (`msiexec /x` or Apps & Features) removes the files, the driver
  key values, and the `ODBC Drivers` entry.
- Signing is optional: `scripts/build-installer.ps1` accepts a certificate
  thumbprint or PFX path and signs the MSI with `signtool` when supplied;
  unsigned builds are allowed for local and CI use. Release signing material
  is operator-owned and never committed.

**Amendment (2026-12-20).** The release workflow is
`.github/workflows/release.yml`. Release signing uses the optional repository
secrets `SIGNING_PFX_BASE64` (base64-encoded PFX) and `SIGNING_PFX_PASSWORD`
(optional password for a password-protected PFX); an absent or empty
`SIGNING_PFX_BASE64` produces an unsigned MSI with no failure. When the PFX
secret is set, the workflow imports the PFX into the runner's
`Cert:\CurrentUser\My` store and signs the MSI with `-SignThumbprint`, removes
the temporary PFX and the imported certificate in cleanup steps, and never
commits or echoes signing material. The decision is unchanged.

### 7. CI and tests

A new CI job builds the MSI and uploads it as an artifact. A second job (or a
step in the same job) runs `scripts/test-installer.ps1` on a clean
`windows-latest` runner: silent install in remote mode and launch mode,
registry and file assertions, validation-failure cases, uninstall cleanup,
and a Driver Manager connect smoke against the installed driver and the mock
sidecar. The test script is also runnable locally from an elevated shell.

### 8. Developer tools: separate bundle, not the MSI

The test harness (`test-harness/`), the sanitized fixtures (`test-data/`), and
the sample sidecar implementations (`samples/`) are for sidecar implementers
and contributors, not end users. They are not part of the MSI payload
(decision 2). A Java or C# implementer without a Rust toolchain still needs to
run the conformance harness, so the release build produces a separate
developer bundle alongside the MSI, from the same tag:

- Artifact: `flex-odbc-<version>-dev-x64.zip`, attached to the same GitHub
  release as the MSI.
- Contents: prebuilt `flex-odbc-test-harness.exe`,
  `flex-odbc-mock-sidecar.exe`, and `flex_odbc_test.dll`; `test-data/` (the
  whole directory: the `expected/*.json` oracles, the CSV views, and the CSVs
  the samples read); `samples/` source (Rust, C#, Java; no build outputs);
  `proto/`; `docs/developer/sidecar-guide.md`; and a short README showing
  `flex-odbc-test-harness.exe --dll flex_odbc_test.dll --sidecar "<command>"`.
- The bundle does not duplicate the release `flex_odbc.dll` or
  `flex_odbc_setup.dll`; the MSI installs those. The release `flex_odbc.dll`
  fails on the `--dll` + `--sidecar` path with `test trust seam absent`: the
  harness injects the minted CA through the `test-trust-roots` seam, which the
  release DLL does not export. The bundle therefore ships `flex_odbc_test.dll`
  and the README points `--dll` at it. The MSI-installed release driver is for
  `--dm` runs (Driver Manager against a registered driver and DSN). The Java
  and C# samples still require their own toolchains (JDK 21 and Maven, .NET
  10); the Rust sample needs a Rust toolchain.
- Prerequisite: the harness currently resolves fixtures through the
  compile-time `env!("CARGO_MANIFEST_DIR")` (`test-harness/src/lib.rs`,
  `query_baselines.rs`, `function_baselines.rs`), which bakes the build
  machine's path into a prebuilt binary. Fixture resolution must become
  runtime: the `FLEX_ODBC_TEST_DATA` environment variable, then a `test-data`
  directory next to the executable or one level above it, then the manifest
  directory for in-repo development. The harness sets `FLEX_ODBC_SAMPLE_DATA`
  from the same resolved directory.
- Building and publishing the bundle is a follow-up task; the installer task
  (`12-windows-installer`) does not build it.

**Amendment (2026-12-20).** The fixture-resolution prerequisite is satisfied
(runtime resolution landed in #828), and the bundle is built by
`scripts/build-dev-bundle.ps1` and verified by `scripts/test-dev-bundle.ps1`
in the `Developer bundle build` CI job (job id `dev_bundle`). The README
example now uses the bundled
`flex_odbc_test.dll` because the release `flex_odbc.dll` fails on the `--dll`
+ `--sidecar` path with `test trust seam absent` (the harness injects the
minted CA through the `test-trust-roots` seam, which the release DLL does not
export); the MSI-installed release driver is for `--dm` runs. The contents
list is updated to `flex-odbc-mock-sidecar.exe`, `flex_odbc_test.dll`,
`docs/developer/sidecar-guide.md`, the whole `test-data/` directory, `samples/`
source, `proto/`, and the README. The decision is unchanged.

**Amendment (2026-12-21).** The bundle also ships a generated workspace
`Cargo.toml` at the zip root (derived from the repository-root manifest with
only the shipped members `crates/flex-odbc-proto`, `crates/flex-odbc-server`,
and `samples/rust-sample`, no `exclude`, and the root's
`[workspace.package]`, `[workspace.lints.*]`, `[workspace.dependencies]`, and
`[profile.*]` sections preserved) and the two crates
`crates/flex-odbc-proto/` and `crates/flex-odbc-server/`, so the Rust sample
builds standalone from the extracted root with
`cargo build -p flex-odbc-rust-sample`. No other crate ships. The decision is
unchanged.

**Amendment (2026-12-22).** The bundle is a prebuilt, no-MSI runtime
environment for sidecar implementers and ODBC client developers in any
language. It now ships the release `flex_odbc.dll` and `flex_odbc_setup.dll`,
`config/setup-schema.json`, `flex_odbc_dm_proxy.dll` (the renamed
`flex-odbc-dm-proxy` Driver Manager call tracer), and `register.ps1` /
`unregister.ps1`. The scripts register the same `flex-odbc` driver name as the
MSI under `HKLM\SOFTWARE\ODBC\ODBCINST.INI` and create a sample user DSN
`flex-odbc-dev` under `HKCU\SOFTWARE\ODBC\ODBC.INI`; the default transport is
launch mode pointing at the bundled `flex-odbc-mock-sidecar.exe`, so no
system-store certificate is needed. Endpoint mode uses the release driver,
which trusts only the Windows system store. The bundle ships `samples/` source
files and READMEs as seed code, but no `Cargo.toml`, `crates/`, `pom.xml`,
`*.csproj`, `checkstyle.xml`, `.editorconfig`, or build outputs. The decision
to keep the developer bundle separate from the MSI is unchanged.

**Amendment (2026-12-23).** The bundle contents are
`flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
`flex_odbc_debug.dll` (the `test-trust-roots` build, renamed from
`flex_odbc_test.dll`), `flex_odbc_setup_debug.dll` (the debug setup build),
`config/setup-schema.json`, `flex_odbc_dm_proxy.dll`, `README.md`,
`test-data/`, `proto/`, `docs/developer/sidecar-guide.md`,
`docs/developer/dm-proxy.md`, and `samples/` reference source. Dropped from
the bundle: release `flex_odbc.dll`, release `flex_odbc_setup.dll`, root
`setup-schema.json`, `flex_odbc_test.dll`, and `register.ps1` /
`unregister.ps1` (the repository scripts remain but are not bundled). No
`crates/` and no bundle-root/workspace `Cargo.toml` ship (the 2026-12-21
amendment is superseded on those points), and no project/build files or build
outputs ship. The no-install test path is `FLEX_ODBC_ODBCINST_ROOT` (a
registry path relative to `HKCU`) with host-launched mode
(`SidecarLaunchExecutable` / `SidecarLaunchArgs`); no MSI install or HKLM
write is needed. The release MSI still installs `flex_odbc.dll` and
`flex_odbc_setup.dll`. The decision to keep the developer bundle separate
from the MSI is unchanged.

**Amendment (2026-12-20).** The release workflow
`.github/workflows/release.yml` builds the MSI and the developer bundle from
the same `v<version>` tag and attaches both artifacts and their `.sha256`
files to the GitHub release. A `workflow_dispatch` dry run uploads the
`flex-odbc-release` artifact and skips release creation. The decision is
unchanged.

## Consequences

- Users get a double-clickable, silent-installable MSI and a clean uninstall;
  no Rust or MSVC toolchain is needed to install the driver.
- The installer duplicates the driver-key value map from
  `scripts/build-sdk.ps1`. A test asserts the two agree so a new value cannot
  drift.
- The installer is per-machine and 64-bit only; per-user installs, 32-bit,
  sidecar bundling, and DSN creation remain out of scope.
- The MSI is unsigned unless the operator supplies signing material; Windows
  SmartScreen may warn on unsigned downloads.
- Developer tools ship as a separate `flex-odbc-<version>-dev-x64.zip` release
  artifact (decision 8), not in the MSI; the harness must resolve fixtures at
  runtime before a prebuilt binary can be published.

## Alternatives considered

- **Inno Setup / NSIS executable.** Simpler to author, but not an MSI; no
  native major-upgrade or Group Policy deployment, and registry rollback is
  manual. Rejected.
- **Extend `scripts/build-sdk.ps1 -Register` only.** No downloadable artifact
  and still requires the toolchain. Rejected as the user-facing path; the
  script stays the developer path.
- **Bundle a sample sidecar and create a DSN.** Turns the framework installer
  into a product installer and couples it to one sample. Rejected for v1.
- **Call `ConfigDriver` from the installer.** The setup DLL does not export it
  (ADR 0020). Rejected.
- **Bundle the test harness, fixtures, and samples in the MSI.** A Java or C#
  implementer without Rust needs a prebuilt harness, but `%ProgramFiles%` is
  read-only for editing samples, every end-user install would carry the
  fixtures and dev binaries, and the copy would go stale against the driver.
  Rejected; the separate developer bundle (decision 8) covers the need.
