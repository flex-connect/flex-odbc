# Building flex-odbc

`flex_odbc.dll` is the ODBC driver host, written in Rust. It is a TLS gRPC
client that connects to one sidecar server per ODBC environment and carries the
version-1 `Request`/`Response` protobuf envelope over the unary `Sidecar.Call`
RPC.

The gRPC transport is built unconditionally; there is no feature gate.
Configuration comes only from the `ODBCINST.INI` driver key and requires
`ProtocolType=protobuf` and, outside launch mode,
`TransportEndpoint=https://host[:port]`, plus at least one client credential: a
client certificate pair or a bearer-token file (ADR 0007, ADR 0008). In launch
mode the host starts the sidecar itself, chooses its loopback port, and mints
the token and an ephemeral certificate per spawn, so no endpoint or material
value is configured. Request deadlines come
from the ODBC attributes rather than a transport setting:
`SQL_ATTR_LOGIN_TIMEOUT` for connect and authentication,
`SQL_ATTR_QUERY_TIMEOUT` for query operations, and `SQL_ATTR_CONNECTION_TIMEOUT`
for catalog and information calls, with the environment handshake bounded by a
fixed 30-second host constant. A missed deadline cancels the in-flight RPC and
keeps the session; `08001`/`08S01` are reserved for channel, authentication,
protocol, or malformed-reply failures (ADR 0007 §3).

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

`setup/build.rs` passes `setup/flex_odbc_setup.def` to the linker so
`flex_odbc_setup.dll` exports exactly `ConfigDSN` and `ConfigDSNW`; the build
command is unchanged.

Use the per-crate `-p` builds above when you need the exact PE export tables:
`cargo build --release` (workspace-wide) or `--all-features` unifies the
driver's default `driver-exports` feature into the setup DLL's copy of the
library, so `flex_odbc_setup.dll`'s export table is exact only under
`cargo build --release -p flex-odbc-setup`.

or use the helper, which also builds the Rust sample sidecar, builds and stages
the setup DLL beside the driver DLL, and stages a configuration pointing at the
sidecar:

```powershell
.\scripts\build-sdk.ps1
```

Pass `-SkipSample` to skip the debug Rust sample sidecar build (CI's
`Build (release)` job uses it because `Build (debug)` already stages
`rust-sidecar.exe`). With `-Register` in local mode the script warns that the
printed `target\debug\rust-sidecar.exe` may then be missing.

`.\scripts\build-sdk.ps1 -Register` additionally registers the built 64-bit
driver and setup DLL in `HKLM\SOFTWARE\ODBC\ODBCINST.INI`, stages
`config\setup-schema.json` beside the driver, and sets the user
`FLEX_ODBC_SAMPLE_DATA` to `test-data` (or `-SampleData`).

With no `-TransportEndpoint`, `-Register` provisions a working local loopback
deployment. It mints (or reuses) a self-signed server certificate, its
unencrypted PKCS#8 key, and a random bearer token under
`%LOCALAPPDATA%\flex-odbc\local\<DriverName>\`, imports the public certificate
into `Cert:\CurrentUser\Root` (the Windows store that provides the trust roots
of ADR 0008 decisions 1-2), and registers `ProtocolType=protobuf`,
`TransportEndpoint=https://127.0.0.1:<Port>`, and `TransportTokenFile`. The
host verifies the server certificate against the endpoint host (`127.0.0.1`,
which the minted certificate carries as an IP SAN); `-TlsServerName` overrides
that name only when the endpoint is reached by IP or through an alias.
`-Port` selects
the loopback port (default 8443). `-NoTrustStore` skips the import and prints
the manual command; the sidecar is not trusted until the certificate is
imported. Remove a trusted certificate with
`Get-ChildItem 'Cert:\CurrentUser\Root\<thumbprint>' | Remove-Item`. The script
prints the sample-sidecar command (including `FLEX_ODBC_SAMPLE_DATA`) to run
while connecting. Stale pre-gRPC values (`SidecarCommand`, `TransportType`,
`IpcTimeoutMs`, `TransportTlsCa`) are removed from the driver key.

Passing `-TransportEndpoint <https://host[:port]>` with the required
`-TokenFile` keeps the explicit contract: the script mints nothing, writes no
trust store, and registers the supplied endpoint, server name, and token file.
A client certificate pair is configured by writing `TransportTlsCert` and
`TransportTlsKey` into the driver key directly.

To register **launch mode**, pass `-SidecarLaunchExecutable` (an absolute path
to the sidecar executable) and optionally `-SidecarLaunchArgs`. The host mints
the token and an ephemeral self-signed certificate per spawn, writes them to
the child's stdin, and pins the certificate, so the script mints no material,
imports no certificate into `Cert:\CurrentUser\Root`, and expands no argument
token. It writes `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`
(when non-empty), both timeouts, and no `TransportEndpoint`, no
`TransportTokenFile`, and no `TransportTls*` value; it removes a stale
`TransportEndpoint` and the retired `SidecarLaunch` value. `SidecarLaunchSha256` is an optional driver-key value set directly; `-Register`
does not write it. `-NoTrustStore` has
no effect in launch mode. The host starts the sidecar at the first environment
allocation and chooses a free loopback port at each spawn. It also captures the
child's stderr through a pipe (stdout stays inherited), drains and mirrors it
through a duplicated host-stderr handle, redacts exact contiguous token bytes
and literal PEM blocks, keeps a bounded redacted tail, and emits one failure
diagnostic line when a launch attempt fails; see
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md#host-launched-sidecar).

```powershell
.\scripts\build-sdk.ps1 -Register -SidecarLaunchExecutable "$PWD\target\debug\rust-sidecar.exe"
```

The argument string is optional and verbatim. The host appends
`--bind 127.0.0.1:<port>` and `--launch-material-stdin` at each spawn, so the
configured arguments must not set `--bind`/`-bind` or contain `{port}`; both
are rejected. `{cert}`, `{key}`, and `{token}` are not placeholders: a literal
one survives unchanged. The launch values are driver-key only: they are read from
`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` and never from a DSN, a connection
string, or an environment variable.

Registration requires elevation; the mint and CurrentUser trust import for the
local (non-launch) mode happen unprivileged before the elevated registry write,
so run the script from an elevated shell to avoid the prompt.
`.\scripts\build-sdk.ps1 -SelfTest` runs an unprivileged self-test of the mint,
reuse, endpoint, driver-name, launch-input, launch-mode-conflict,
launch-timeout, launch-args-are-verbatim, launch-value-map, and
trust-isolation helpers. The default
build does not register; the Driver Manager steps at the end of CI's `abi` job
run `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup`, which
provisions the driver itself. The registered setup DLL uses the generic DSN
dialog described by the staged schema.

The driver resolves its sidecar configuration at `SQLAllocHandle(SQL_HANDLE_ENV)`
from the resolved registry driver entry, which is the only source:

- `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` (64-bit view). The key name follows
  the driver: `ConfigDSN` uses its `lpszDriver`, and a connection uses the
  `DRIVER` keyword or the resolved DSN's `Driver=`, with `flex-odbc` as the
  fallback (see below). Only `HKLM` is read. A test/deployment override,
  `FLEX_ODBC_ODBCINST_ROOT`, names a registry path relative to `HKCU` and is
  used only by the test tiers; production never sets it.
- There is no `FLEX_ODBC_CONFIG`, no `<dll>\config\driver.properties`, no
  `<dll>\driver.properties`, and no property-file parser. The process current
  directory is never searched.

Every value is a string: `REG_SZ`, or `REG_EXPAND_SZ` with its `%VAR%`
references expanded by the host. An empty string (including one that expands to
empty) counts as absent, and any other registry type makes the configuration
present-but-unusable (`IM001`):

| Value | Meaning |
|---|---|
| `ProtocolType` | Required; `protobuf`, case-insensitive. |
| `TransportEndpoint` | Required outside launch mode; `https://host[:port]`. Not read in launch mode. |
| `TransportTlsCert`, `TransportTlsKey`, `TransportTlsServerName` | TLS client identity and verification name; paths are absolute or relative to the DLL directory. `TransportTlsServerName` is optional and defaults to the endpoint host. Not read in launch mode. |
| `TransportTokenFile` | Bearer token file; the only token source outside launch mode. Not read in launch mode. |
| `SidecarLaunchExecutable` | Optional; absolute path to a sidecar executable the host starts on demand (launch mode). |
| `SidecarLaunchArgs` | Optional in launch mode; one verbatim argument string appended after the executable. It must not set `--bind`/`-bind` or contain `{port}`; the host appends `--bind 127.0.0.1:<port>` and `--launch-material-stdin`. |
| `SidecarLaunchTimeoutMs` | Optional; readiness deadline in ms (default 10000, `0` disables). |
| `SidecarIdleTimeoutMs` | Optional; idle-stop grace in ms (default 300000, `0` disables); read only in launch mode. |
| `SidecarLaunchSha256` | Optional in launch mode; SHA-256 pin of the launch executable: 64 hexadecimal characters (case-insensitive), ASCII-trimmed; absent, empty, or whitespace-only means no pin. A malformed value, a mismatch, or an unreadable file is `IM001`; the check runs at load and again at every spawn. |
| `SetupSchema`, `SetupProvider` | Setup-only; never satisfy the connection configuration. |

Server trust roots come from the Windows system trust store outside launch
mode; there is no `TransportTlsCa` or other trust-root value. A stale
`TransportTlsCa` is an unknown value and is ignored; a server certificate that
does not chain to the system store fails establish with `08001` (ADR 0008
decisions 1-2). Launch mode authenticates the child with a per-child
certificate pin and reads no store root (ADR 0008 decision 12).

Outside launch mode `ProtocolType` and `TransportEndpoint` are both required,
and every endpoint needs at least one client credential: a client certificate
and key pair or a `TransportTokenFile`, or both, for loopback and remote alike.
A missing driver key
or a key with no connection values is `IM002`; a present-but-unusable key
(missing or invalid values, unusable credentials, or an invalid endpoint) is
host-only `IM001` at environment allocation. Unknown values, including a stale
`TransportType`, `SidecarCommand`, or `IpcTimeoutMs`, are ignored and do not
count as configuration. TLS and token material paths resolve against the DLL
directory. The process CWD is never used.

To enable **launch mode**, add `SidecarLaunchExecutable` (an absolute, existing
executable); `SidecarLaunchArgs` is optional. The host then
starts the sidecar at the first environment allocation instead of requiring an
operator-started server; `SidecarLaunchArgs` carries the server flags verbatim,
and `SidecarLaunchTimeoutMs`/`SidecarIdleTimeoutMs` bound startup and the idle
stop. Launch mode is loopback-only and provisions no credential: the host mints
the token and an ephemeral certificate per spawn, writes them to the child's
stdin, and pins the certificate. No `TransportEndpoint` is needed: the host
chooses a free loopback port at each spawn, appends `--bind 127.0.0.1:<port>`
and `--launch-material-stdin` to the arguments, and dials
`https://127.0.0.1:<port>`; a configured `TransportEndpoint` is ignored, so an
operator cannot pin a port. A relative/missing executable, arguments that set
`--bind`/`-bind` or contain `{port}`, or an unparseable timeout is `IM001`.
`SidecarLaunchSha256` optionally pins the executable's SHA-256: absent or
empty means no pin; otherwise it must be 64 hexadecimal characters
(case-insensitive), and a malformed value, a mismatch, or an unreadable file
is `IM001` before any process is created. The check runs at configuration
load and again at every spawn. An older sidecar built before #739 rejects the
appended `--launch-material-stdin` at argument parsing with a non-zero exit
(the Java and Rust samples print `--launch-material-stdin requires a value`;
the C# sample prints `unknown flag: --launch-material-stdin`); the host
captures that stderr and surfaces it in the launch failure diagnostic. Rebuild
the sidecar. See
[docs/developer/grpc-deployment.md](docs/developer/grpc-deployment.md#host-launched-sidecar).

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
`installer/custom-action`, runs `wix build`, and writes the MSI and its SHA-256
file. The version is the workspace `Cargo.toml` version unless `-Version`
overrides it. `-SignThumbprint <thumbprint>` or `-SignPfx <pfx>` signs the MSI
with `signtool`; the MSI is unsigned otherwise. A password-protected PFX should
be imported into the certificate store and signed with `-SignThumbprint`; a
password on the `signtool` command line would be visible to other processes, so
`-SignPfx` accepts only an unprotected PFX.

The installer writes the same driver key as `.\scripts\build-sdk.ps1 -Register`
under `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DRIVERNAME>` (default `flex-odbc`) and
the `ODBC Drivers` entry. Remote mode uses `TRANSPORTENDPOINT`,
`TRANSPORTTOKENFILE`, `TRANSPORTTLSCERT`, and `TRANSPORTTLSKEY`; the host
verifies the server certificate against the
endpoint host, so the installer writes no `TransportTlsServerName` and no
`TransportIdleTimeoutMs` (the driver defaults apply). Launch mode uses
`SIDECARLAUNCEXECUTABLE`, optional `SIDECARLAUNCHARGS`,
`SIDECARLAUNCHTIMEOUTMS`, and `SIDECARIDLETIMEOUTMS`. The installer removes the
stale pre-gRPC values (`SidecarCommand`, `TransportType`, `IpcTimeoutMs`,
`TransportTlsCa`), the retired `SidecarLaunch` and `TransportMaxCallMs`, and
the other mode's values,
matching `Get-DriverValueRemovals` in `scripts/build-sdk.ps1`. Validation runs
before any registry write and aborts with a message naming the offending
property when the mode is missing or ambiguous, the endpoint is invalid, a
credential is missing or half a certificate pair, launch arguments set
`--bind`/`-bind` or contain `{port}`, a named file does not exist, or
`DRIVERNAME` is invalid.

```powershell
msiexec /i target\installer\flex-odbc-<version>-x64.msi /qn `
  DRIVERNAME=flex-odbc TRANSPORTENDPOINT=https://127.0.0.1:8443 `
  TRANSPORTTOKENFILE=C:\path\to\token.txt
```

The MSI has a WiX UI with a small logo in the title area: welcome ("This
wizard installs the flex ODBC driver."), license (Apache-2.0; Next disabled
until the accept checkbox is checked), destination folder (validated), driver
configuration (local mode by default, remote mode when the checkbox is
unchecked; inactive fields disabled and cleared; Next disabled until the
active mode's required fields are valid), ready-to-install, and finish. The
logo icon is `installer/assets/flex-connect-icon.png` (derived from
`installer/assets/flex-connect.png`). The MSI has a stable `UpgradeCode`; a
major upgrade replaces an older installed version, and uninstall removes the
files, driver-key values, and `ODBC Drivers` entry. `.\scripts\test-installer.ps1 -Msi <msi>` requires an elevated 64-bit
PowerShell for the HKLM registration and uninstall assertions; it skips with a
clear message when not elevated, and `-RequireRun` turns the skip into a
failure. It checks the build artifact, value-map parity with
`scripts/build-sdk.ps1`, remote and launch installs, validation failures,
uninstall, major upgrade, and a Driver Manager smoke through `odbc32.dll`.

### Developer bundle

`.\scripts\build-dev-bundle.ps1` builds the developer bundle for sidecar
implementers and ODBC client developers: a prebuilt, no-MSI environment with
the debug `test-trust-roots` host DLL (`flex_odbc_debug.dll`), the debug setup
DLL (`flex_odbc_setup_debug.dll`), the debug test harness and mock sidecar,
the Driver Manager call tracer (`flex_odbc_dm_proxy.dll`), the setup schema,
the sanitized fixtures, the protocol definitions, the sidecar and dm-proxy
guides, and sample reference source. No release driver/setup DLLs, no
registration scripts, and no crates or workspace manifest are bundled;
project/build files are not shipped.

```powershell
.\scripts\build-dev-bundle.ps1
# -> target\dev-bundle\flex-odbc-<version>-dev-x64.zip
# -> target\dev-bundle\flex-odbc-<version>-dev-x64.zip.sha256
```

The script builds the four commands that produce the five build outputs:
`cargo build --release -p flex-odbc-test-harness`,
`cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll`,
`cargo build -p flex-odbc-setup`, and
`cargo build --release --manifest-path tools\dm-proxy\Cargo.toml`, unless
`-SkipBuild` is passed; `-Version` overrides the workspace `Cargo.toml`
version. With `-SkipBuild`, a missing build output throws naming the path.
It stages the payload under `target\dev-bundle\staging\` and writes the zip
with every entry at the zip root (no wrapper directory) plus a `.sha256` file
in `<lowercase sha256>  <filename>` form. `-SelfTest` runs the pure-helper
self-test (9 cases) and exits before any build or staging.

The zip contains `flex-odbc-test-harness.exe`, `flex-odbc-mock-sidecar.exe`,
`flex_odbc_debug.dll` (the debug `test-trust-roots` host build renamed),
`flex_odbc_setup_debug.dll` (the debug setup build renamed),
`flex_odbc_dm_proxy.dll` (the Driver Manager call tracer),
`config/setup-schema.json`, `README.md`, the whole `test-data/` directory,
`proto/`, `samples/` source files and READMEs (reference source),
`docs/developer/sidecar-guide.md`, and `docs/developer/dm-proxy.md`. It does
not contain release `flex_odbc.dll`, release `flex_odbc_setup.dll`,
`flex_odbc_test.dll`, a root `setup-schema.json`, `register.ps1`,
`unregister.ps1`, `Cargo.toml`, `crates/`, `pom.xml`, `*.csproj`,
`checkstyle.xml`, `.editorconfig`, or build outputs.

The no-install test path uses `FLEX_ODBC_ODBCINST_ROOT` (a registry path
relative to HKCU) with host-launched mode (`SidecarLaunchExecutable` /
`SidecarLaunchArgs`); it needs no MSI install or HKLM write.

The README example is:

```text
flex-odbc-test-harness.exe --dll flex_odbc_debug.dll --sidecar "<command>"
```

The release `flex_odbc.dll` fails on the `--dll` + `--sidecar` path with
`test trust seam absent`: the harness injects the minted CA through the
`test-trust-roots` seam, which the release DLL does not export. The bundle
therefore ships `flex_odbc_debug.dll` and points `--dll` at it. The release
`flex_odbc.dll` is for Driver Manager (`--dm`) runs and real ODBC
applications; the release MSI installs it and `flex_odbc_setup.dll`.

`flex_odbc_dm_proxy.dll` is the Driver Manager call tracer; its environment
variables are `FLEX_ODBC_DM_PROXY_TARGET_DLL`, `FLEX_ODBC_DM_PROXY_LOG`, and
`FLEX_ODBC_DM_PROXY_SHIM_DIAG_FIELDS`, and its usage is in
`docs/developer/dm-proxy.md`.

`.\scripts\test-dev-bundle.ps1` unpacks the newest
`target\dev-bundle\flex-odbc-*-dev-x64.zip` (or `-Zip <path>`) into a scratch
directory, asserts the extracted layout (required entries present; forbidden
entries and a wrapper directory absent; no register-script checks), and runs
the extracted harness with
`--dll flex_odbc_debug.dll --sidecar "<extracted>\flex-odbc-mock-sidecar.exe"`
from the extracted root with `FLEX_ODBC_TEST_DATA` and
`FLEX_ODBC_CONFORMANCE_SIDECARS` cleared; it requires exit 0 and the four
`SUMMARY` lines with `failed=0`. `-RequireRun` turns a missing zip into a
failure; `-SelfTest` runs the pure-output self-test (3 cases). CI's
`Build developer bundle` job (`dev_bundle`) needs `Build (debug)`, downloads
its artifact, stages the debug harness/mock, test DLL, debug setup DLL, and
dm-proxy, runs `build-dev-bundle.ps1 -SkipBuild` and
`test-dev-bundle.ps1 -RequireRun`, and uploads the bundle as the
`flex-odbc-dev-bundle` artifact.

### Release

The release workflow `.github/workflows/release.yml` (`Release`) publishes the
Windows installer (MSI) and the developer bundle from a `v<version>` tag.

Procedure:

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
four assets:

- `flex-odbc-<version>-x64.msi`
- `flex-odbc-<version>-x64.msi.sha256`
- `flex-odbc-<version>-dev-x64.zip`
- `flex-odbc-<version>-dev-x64.zip.sha256`

Dry run: run the `Release` workflow manually (`workflow_dispatch`). It derives
the version from `Cargo.toml`, builds and tests the same artifacts, uploads the
`flex-odbc-release` artifact, and skips GitHub release creation.

Verification: each `.sha256` file is one ASCII line
`<lowercase sha256>  <filename>`; verify with
`Get-FileHash -Algorithm SHA256` (or `certutil -hashfile`) against the
downloaded asset.

Signing: optional. The workflow signs the MSI when the repository secret
`SIGNING_PFX_BASE64` (base64-encoded PFX) is configured, with optional
`SIGNING_PFX_PASSWORD` for a password-protected PFX; when the PFX secret is
absent the MSI is unsigned and the workflow succeeds. Signing material is
operator-owned and never committed; the workflow removes temporary signing
material. The developer bundle is not signed. The default timestamp URL is
`http://timestamp.digicert.com`.

### `SQLGetInfo` overrides

The same driver key may override the values the host answers itself by adding
one string value per InfoType named `SqlGetInfo.<InfoTypeName>` (for example
`SqlGetInfo.SQL_GROUP_BY`). The `SqlGetInfo.` prefix and the InfoType name match
ASCII case-insensitively. Only the host-owned InfoTypes are overridable - the
driver identity values, `SQL_MAX_CONCURRENT_ACTIVITIES` /
`SQL_ACTIVE_STATEMENTS`, `SQL_GETDATA_EXTENSIONS`, and the capability group,
including their ODBC 2.0 alias spellings (`SQL_QUALIFIER_TERM`,
`SQL_QUALIFIER_LOCATION`, `SQL_QUALIFIER_NAME_SEPARATOR`,
`SQL_QUALIFIER_USAGE`). A name outside that set (an unknown name, a numeric id,
or a defined but forwarded/cursor value such as `SQL_DBMS_NAME`) is ignored.

The payload is decoded at the InfoType's output format:

| Format | Accepted text |
|---|---|
| Y/N character | exactly `Y` or `N` |
| other character | the literal text |
| `SQLUSMALLINT` | ASCII decimal digits, `0`-`65535` |
| `SQLUINTEGER` | ASCII decimal digits, `0`-`4294967295` |

Leading zeros are accepted; a sign, surrounding whitespace, `0x`, a letter, or
an out-of-range value is malformed.

Precedence is one chain, highest first: the per-driver ODBCINST override (this
section), the host built-in default, and finally a connector-side `SQLGetInfo`
override outside this repository. An override that cannot be applied is
ignored and the built-in default is reported, with no SQLSTATE, diagnostic, or
connection failure. That covers an unknown or non-host-owned name, a malformed
payload, an empty value, a non-string registry type, and two alias spellings of
one InfoType that disagree (all spellings must parse and agree). The override
never relaxes the connection, buffer-length, or `HY096`/`HYC00` rules, and a key
whose only values are `SqlGetInfo.*` is still `IM002`.

```powershell
New-ItemProperty -Path $key -Name 'SqlGetInfo.SQL_GROUP_BY' -Value '1' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name 'SqlGetInfo.SQL_CATALOG_TERM' -Value 'katalog' -PropertyType String -Force | Out-Null
```

The ODBCINST.INI key name follows the driver: `ConfigDSN` uses its
`lpszDriver` argument, and a connection uses the `DRIVER` keyword or the
resolved DSN's `Driver=` value, with `flex-odbc` as the fallback. If that value
is a DLL path, match the ODBCINST.INI entry whose `Driver` value is that path.
Matching is case-insensitive against the canonical registry subkey name. The
same key carries the transport configuration, the `SqlGetInfo.*` overrides
(above), `SqlDialect`, and the setup-only values `SetupSchema` (an absolute path
to the property JSON) and `SetupProvider` (an absolute command line). Setup
reads them from the resolved driver key; they are never read from a DSN or
`HKCU` (except through the test override). `SQL_DRIVER_NAME` stays
`"flex_odbc.dll"` unless overridden in that key.

An installer registers the driver entry like this (administrator prompt needed
for `HKLM`):

```powershell
$key = 'HKLM:\SOFTWARE\ODBC\ODBCINST.INI\flex-odbc'
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name Driver -Value 'C:\path\to\flex_odbc.dll' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name Setup -Value 'C:\path\to\flex_odbc_setup.dll' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name SetupSchema -Value 'C:\path\to\setup-schema.json' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name ProtocolType -Value 'protobuf' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name TransportEndpoint -Value 'https://sidecar.example.internal:443' -PropertyType String -Force | Out-Null
# Server trust comes from the Windows system store; there is no TransportTlsCa value.
New-ItemProperty -Path $key -Name TransportTlsCert -Value 'C:\path\to\client.pem' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name TransportTlsKey -Value 'C:\path\to\client-key.pem' -PropertyType String -Force | Out-Null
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
| API key | any of `ApiKey`, `ApiKeyName` |
| Bearer | `AccessToken` |
| Basic | `UID` and `PWD` |
| UID-only | `UID` without `PWD` |
| Anonymous | no credential key |

A selected family with a missing or invalid required key is `IM001` and does
not fall through to a lower family; `PWD` without `UID` is `IM001`. The host
carries bare per-connection values: `ApiKey` is the API-key secret and
`ApiKeyName` is an optional parameter/header name (the sidecar applies it, or
its configured default, and owns header/query placement); `AccessToken` is the
bearer token; `OAuth2AccessToken` and `OAuth2RefreshToken` are literal
pre-acquired tokens. The host does not read credential files or environment
variables. A connection string that still sets a removed key (`ApiKeyFile`,
`ApiKeyEnv`, `ApiKeyLocation`, `BearerToken`, `BearerTokenFile`,
`BearerTokenEnv`, or an OAuth2 access/refresh File/Env key) is `IM001` naming
the replacement.

OAuth2 uses `OAuth2Preset` (`oidc`, `authorization_code`,
`client_credentials`, `device_code`) plus the `OAuth2*` endpoint, scope,
client, redirect, and timeout keys; `OAuth2Issuer` or an explicit
`OAuth2DiscoveryUrl` enables OpenID Connect discovery, and the sidecar may
supply either discovery point. The authorization-code flow uses PKCE (S256)
and a loopback redirect; the device authorization flow displays a user code
through the Win32 presenter.
Only `SQL_DRIVER_PROMPT`, `SQL_DRIVER_COMPLETE`, and
`SQL_DRIVER_COMPLETE_REQUIRED` may open the system browser or display a device
code; `SQLConnect` and `SQL_DRIVER_NOPROMPT` never prompt and require a
cached token, a silent refresh, client credentials, or a pre-acquired token.
The token cache is process-global and has two tiers: an in-memory tier that
reuses a token while it has more than 60 seconds left and shares one
concurrent acquisition, and a DPAPI-protected per-user file tier that
persists refresh-token-bearing authorization-code and device-code entries. A
token rejected mid-session triggers one non-interactive refresh and retry.
Discovery metadata is cached per issuer for five minutes. The OAuth2 HTTP
client requires HTTPS and validates provider certificates against the Windows
system trust store only; there is no external PEM trust-root key, and a
connection string that sets `OAuth2CaFile` or `OAuth2CaCert` is `IM001`.
`OAuth2Proxy` selects `system` (the default), `none`, or an explicit
`http://host:port` proxy; an `https://` proxy is `IM001`. The full key
reference and SQLSTATE table are in
[docs/adr/0009-data-source-auth.md](docs/adr/0009-data-source-auth.md).

Structured authentication is negotiated in the `hello` handshake. A sidecar
that advertises both `supports_auth_config` and `supports_auth_material`
receives an `auth_config` request after `alloc_connect` and before `connect`,
and may return the accepted families and OAuth2 provider metadata; the same
sidecar then receives `ConnectRequest.auth`. The material bit alone skips the
exchange but still receives `auth`; the config bit alone is ignored. A sidecar
with neither bit keeps the legacy connection-string path, and an inferred
bearer, API-key, or OAuth2 family is `IM001`. A host configuration defect is
`IM001`, a sidecar rejection is `28000`, an auth-config exchange transport
failure is `08001` (a missed login deadline is `HYT00`), a malformed reply or
browser-launch failure is `HY000`, and a consent timeout is `HY008`. Secrets
are never logged or echoed unless the application
supplied them.

No build flag or extra dependency is needed: the OAuth2 HTTP client uses the
`WinHTTP` bindings already compiled into the Windows build.

## Testing

```powershell
.\scripts\test.ps1
```

That script builds the release driver, the mock sidecar, and the samples, runs
`cargo test --workspace --exclude flex-odbc-perf -- --test-threads=1`, and
verifies with
`dumpbin /exports` that all 92 ODBC entrypoints listed in
`sdk/abi-tests/exported-symbols.txt` are exported. It then runs the harness
golden tiers: the lifecycle plus `--queries --case customer_types --case
longvarchar_20kb` against the Rust starter, and the strict tiers against Java.

The gRPC TLS tiers need the fixture's minted CA to be trusted. The release
driver is system-store-only (ADR 0008 decision 2), so the gate builds a
**feature-enabled test DLL** that the ABI and `--dll` tiers load explicitly:

```powershell
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
```

The `test-trust-roots` feature adds a process-global root injection and two
non-ODBC test exports (`FlexOdbcTestSetTrustRoots` / `FlexOdbcTestClearTrustRoots`).
It is off in the release build, so `target\release\flex_odbc.dll` and its
export table are unchanged; the gate also asserts that the release DLL exports
no `FlexOdbcTest*` symbol. A release DLL is never used for a TLS conformance
run: a DLL without the seam fails the TLS cases with an explicit "test trust
seam absent" error instead of silently using the system store. The tiers load
that test DLL.

By hand:

```powershell
cargo build -p flex-odbc-test-harness   # builds the CLI and mock sidecar
cargo test --workspace --exclude flex-odbc-perf -- --test-threads=1
```

The SDK conformance tests (`test-harness/tests`) create a throwaway
`HKCU\SOFTWARE\FlexOdbcTests\...` driver key pointing at the mock, select it
with `FLEX_ODBC_ODBCINST_ROOT`, and drive connect/disconnect/diagnostics
through the exported functions.
`scripts/test.ps1` builds `rust-sidecar.exe` and runs the harness CLI against it;
the sample crate does not depend on the harness. See
[DEVELOPMENT.md](./DEVELOPMENT.md#test-strategy) for what each test tier covers.

### Persistent Driver Manager provisioning

The CI Driver Manager tier provisions ephemerally. For a local non-elevated
lane, provision once per worktree from an elevated shell:

```powershell
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
cargo build -p flex-odbc-test-harness
.\scripts\build-sdk.ps1
.\scripts\test-dm.ps1 -Persist
```

`-Persist` mints a ~365-day self-signed `localhost`/`127.0.0.1` certificate, its
key, and a token into `%LOCALAPPDATA%\flex-odbc-dm\<DriverName>\`, records them
with a free loopback port in `provisioning.json` in that directory, and writes
the same HKLM driver values and HKCU user DSN as `-Provision`. It writes no
system trust store entry and starts no server. The lane then runs without
elevation and without `-Provision`:

```powershell
.\scripts\test-dm.ps1 -RequireRun
```

It reads the registration as read-only input, starts the mock sidecar on the
recorded port with the persisted material, and injects the persisted certificate
through the `test-trust-roots` seam exactly as `-Provision` does. The state is
per worktree because the recorded DLL paths point into that worktree; the HKLM
key is global per `-DriverName`, so concurrent worktrees must pass distinct
`-DriverName`/`-DsnName` values. Rotate before the certificate expires (the lane
fails inside one day) with `-Unpersist` then `-Persist`, which also picks a new
port and token. `-Unpersist` (elevated) removes exactly what `-Persist`
recorded. Because `odbcad32.exe` cannot trust the persisted self-signed
certificate, `-SetupSmoke` is unavailable while persistent provisioning exists.

The gRPC server SDK (`crates/flex-odbc-server`) is built unconditionally, as is
the Rust sample's gRPC server. `flex-odbc-server` requires TLS and at least one
credential (a bearer token or a client CA), serves one application session per
channel, and is the Rust starting point for a sidecar; see
`crates/flex-odbc-server/src/lib.rs`. The sample's gRPC server flags are
documented in `samples/rust-sample/README.md`.

The C# and Java samples implement the same server surface natively (Kestrel /
ASP.NET Core gRPC in C#, `NettyServerBuilder` in Java). Their gRPC server tests
run as part of the normal sample suites:

```powershell
dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj --nologo
mvn -B -f samples\java-sample\pom.xml verify
```

The end-to-end gRPC conformance tier runs the harness against an in-process TLS
server with minted PKI and the unchanged `DriverApi` lifecycle and golden tiers.
Without a `--sidecar` command, the `--library` and `--dll` runs use that server.
The ABI query tier is `scripts\abi-query-tier.ps1`: it owns the
`--dll <dll> --queries --case customer_types --case longvarchar_20kb` argument
list, and both CI's
`abi_test` job and `scripts/test.ps1` invoke it, so the two cannot drift:

```powershell
cargo test -p flex-odbc-test-harness --test grpc_conformance -- --test-threads=1
cargo build -p flex-odbc-test-harness
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
.\scripts\abi-query-tier.ps1 -Harness target\debug\flex-odbc-test-harness.exe -Dll target\test-dll\debug\flex_odbc.dll
```

### Performance benchmark

`tools/perf` (package `flex-odbc-perf`, ADR 0016) is a workspace member.
`scripts/gate.ps1` lints it with the workspace, `scripts/test.ps1` still
excludes it from its `cargo test --workspace` runs, and CI's `Perf tests` job
runs its tests. Build and run it explicitly:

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
`deny.toml`; it reads `Cargo.lock`, needs no Windows build, and runs in the CI
`Dependency scan` job on every pull request and push that changes more than
documentation, plus a weekly schedule:

```powershell
cargo install cargo-deny --locked --version 0.22.3   # once per machine
cargo deny check
cargo deny check advisories licenses sources          # the CI job's subset
.\scripts\gate.ps1 -Security                          # gate + cargo deny
```

The check is an allow list: only the licenses present in the tree are accepted,
so a new copyleft license fails it. A yanked or vulnerable crate is updated; an
unavoidable advisory is recorded in `docs/tracking/items/<YYYY-MM>/<id>.md`. The default gate stays
offline and unchanged; `-Security` is opt-in.

The `fuzz/` crate is outside the workspace and builds with `cargo-fuzz` on
nightly Rust. Its targets decode the version-1 protobuf `Request` and
`Response` from arbitrary bytes and run the pure `ODBCINST.INI`-free config
parsers (connection string, transport endpoint, setup schema). Seeds are
committed under `fuzz/corpus/`; `fuzz/artifacts/` and `fuzz/coverage/` are
ignored. CI runs a bounded sweep weekly and on manual dispatch, never on a pull
request. The Linux runner builds only the `protobuf` target: the `config` and
`sql_normalize` targets depend on the Windows-only host crate, and cargo-fuzz
runs only on Unix-like systems, so they need the `sdk` feature and a
platform-neutral parser crate before CI can run them:

```powershell
cargo +nightly fuzz run protobuf
cargo +nightly fuzz run config --features sdk
cargo check --manifest-path fuzz/Cargo.toml          # stable syntax check
```

The reviewer checklist for authentication, TLS, token, and parser changes is
[docs/developer/security-review.md](docs/developer/security-review.md). The CodeQL workflow
analyzes Rust (`build-mode: none`) and GitHub Actions workflows (buildless) on
pull requests and pushes to `main` that change more than documentation, and
weekly, and uploads its SARIF to code scanning; it is not a required check.
Markdown, `docs/`, and `test-data/` changes skip it. The coverage decision is
in [docs/developer/static-analysis.md](docs/developer/static-analysis.md).

`scripts/codeql-alerts.ps1` pulls the open code scanning alerts through
`gh api` and prints a report grouped by rule and path; it is read-only. The
`codeql-triage` skill uses it to triage an alert list before any fix or
dismissal:

```powershell
.\scripts\codeql-alerts.ps1
.\scripts\codeql-alerts.ps1 -Format Json -OutFile target\codeql-alerts.json
```

## Testing a sidecar implementation

`test-harness` is a reusable conformance harness for any sidecar implementation,
not just the samples. The implementer-facing walkthrough of the protocol,
server lifecycle, paging, SQLSTATE ownership, and testing is
[docs/developer/sidecar-guide.md](docs/developer/sidecar-guide.md). The
feature-enabled test driver is built with:

```powershell
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
cargo run -p flex-odbc-test-harness -- --dll target\test-dll\debug\flex_odbc.dll `
  --sidecar "path\to\your-sidecar.exe --your-flag"
```

- `--library` drives the SDK library linked into the harness instead of the DLL.
- `--sidecar` is a gRPC server command line, repeatable. Each command is
  started once with freshly minted PKI and a token. If omitted, the harness
  reads newline-separated command lines from `FLEX_ODBC_CONFORMANCE_SIDECARS`;
  with neither, it runs an in-process CSV server.
- With no tier flag the harness runs the unified suite in order: the lifecycle,
  the captured function baselines, the execute/fetch/get-data query tier against
  `query-baselines.json`, and the bound-value parameter tier. The deprecated
  `--replay`/`--queries`/`--parameters` aliases still select one tier each and
  are hidden from `--help`; `--scenario` and `--case` filter the replay and
  query tiers. The harness supplies `FLEX_ODBC_SAMPLE_DATA` (the `test-data`
  directory) to every sidecar it starts, so the CSV-backed samples need no
  manual environment setup.
- It covers the currently implemented lifecycle: environment and connection
  allocation, connect/disconnect, SQLSTATE diagnostics, reconnect, truncation,
  non-ASCII values, and free. The replay tier also drives the captured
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
  and `-1` otherwise). Capability-negotiated cancellation and the
  attribute-derived deadlines, including an unresponsive server, are covered;
  idle channel reuse (see #22) is not.

The repository's cross-implementation check builds the Rust, C#, and Java
samples and runs both modes. Each `FLEX_ODBC_CONFORMANCE_SIDECARS` entry is a
gRPC server command; the harness starts it with minted PKI and a token:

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
  gRPC service binding is always generated with `tonic-prost-build`; there is
  no feature gate.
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
- `samples/csharp-sample` — a working C# sidecar (requires .NET 10). It is the
  reduced CSV starter: two fixture queries (`customer_types`, `longvarchar_20kb`)
  and `HYC00` elsewhere.
  `src/Program.cs` is the entry point, and `Server/Grpc*.cs` is the gRPC server.
- `samples/java-sample` — a working Java sidecar whose default backend is H2
  seeded from the CSV fixture (CSV remains selectable; requires JDK 21 and
  Maven). `dev.flexconnect.odbc.Main` is the shaded jar's
  entry point, and `server/Grpc*.java` is the gRPC server.

All three sample sources share one layout: `model` (protobuf-free domain and
query evaluation), `data` (CSV loading), `view` (protobuf projection and
response construction), `backend` (the implementer surface, seam, and CSV/H2
backends),
`controller` (request routing and handlers), and `server` (the gRPC service).
Each language's entry point only wires these together, and each sample serves
gRPC over TLS. The harness starts each sample as a gRPC server with minted PKI;
see the sample READMEs for the server flags.

`mvn package` produces an executable `samples\java-sample\target\java-sidecar.jar`.
The C# sample is a CSV-only starter (no `OdbcBackend` and no `--odbc` flag); the
CSV-backed samples require `FLEX_ODBC_SAMPLE_DATA` to name the fixture
directory; the harness sets it for every sidecar it starts.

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

`scripts\cleanup-local.ps1` removes leftover local state and frees disk space:

- Worktrees and paths: the `.worktrees\configdsn-add` and
  `.worktrees\build-register` worktrees, `target\local-setup`,
  `target\arch-review-snapshot`, and any `target\register-*` artifacts.
- `.local\`: `.local\scratch`, and all but the newest `-KeepLogStamps` (default
  1) `.local\test-fast-logs` stamp directories. `.local\queue` is protected by
  the keep list.
- Targets: across every worktree (or the ones named by `-Worktree`), stale
  cargo build-unit directories under `target\<profile>\build\<package>\<hash>`
  (keeping the newest `-KeepGenerations`, default 1, per package and unit key),
  `target\<profile>\incremental` (unless `-KeepIncremental`), and stray
  top-level `target\` entries cargo does not own. `target\queue` is removed only
  once `.local\queue\tasks.json` exists. `-CleanTarget` removes the whole
  target directory instead (the equivalent of `cargo clean`). Target cleanup
  refuses while cargo or rustc is running and skips a worktree whose target is
  in use; `-SkipTargets` skips it.
- Branches: every local `feat/*` and `fix/*` branch that is not checked out and
  is confirmed merged (a merged PR, or `origin/main` ancestry) is deleted with
  `git branch -D`. `-PruneBranch` limits pruning to the named branches;
  `-NoPruneBranches` skips it.

Only `-Register` and `-RegisterOnly` re-point registration at the primary
`target\release`: a plain cleanup refuses (`-Force` warns instead) while the
installed `Setup` or `SetupSchema` still points into a worktree it would
remove, so pass `-Register` to re-point first.

```powershell
.\scripts\cleanup-local.ps1 -WhatIf        # preview even when the gate would refuse; warnings state what a real run needs
.\scripts\cleanup-local.ps1                # clean up, prune targets, and delete merged branches
.\scripts\cleanup-local.ps1 -CleanTarget   # remove whole target directories instead of pruning
.\scripts\cleanup-local.ps1 -Register      # re-register from the primary root, then clean up
.\scripts\cleanup-local.ps1 -RegisterOnly  # re-register only
.\scripts\cleanup-local.ps1 -PruneBranch feat/name  # limit branch pruning to that merged, unchecked-out branch
.\scripts\cleanup-local.ps1 -SelfTest      # run the target-selection self-test against temporary directories
```

The script resolves the primary worktree from `git worktree list` and refuses to
act unless it is on `main` with a clean `git status`; `-Force` downgrades a
refusal to a warning. A live queue runner or claimed task is reported but does
not block cleanup of unrelated worktrees, paths, targets, and branches; it
refuses only `-Register`/`-RegisterOnly`, because re-pointing the machine-wide
registration can disrupt a lane's tests. A hard-coded keep list always protects
the active lane worktrees and `.local\queue`. Finally the script reports
`Get-OdbcDriver`, `Get-OdbcDsn`, and the installed `Setup`/`SetupSchema` values,
flagging any that do not point under the primary `target\release`.
