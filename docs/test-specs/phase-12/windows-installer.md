# Windows installer (Phase 12)

Task: `12-windows-installer`. Branch: `feat/windows-installer`.
Frozen test contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The oracle is the installer contract below and the tests
named in it. ADR 0025 is the frozen design and is normative over any capture;
there are no captures for this phase. The Microsoft ODBC reference is
normative for the driver-key values the installer writes; the host's
configuration rules in `docs/grpc-deployment.md` are normative for the value
shapes.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, and no export-table change in this task. The host,
setup DLL, proto, mock, and samples are unchanged.

## Scope

| Area | Files |
|---|---|
| Installer project | `installer/flex-odbc.wxs`, UI fragments, custom-action source if any |
| Tool manifest | `.config/dotnet-tools.json` (WiX v5 pinned) |
| Build script | `scripts/build-installer.ps1` |
| Test script | `scripts/test-installer.ps1` |
| CI | `.github/workflows/ci.yml` installer build and test jobs |
| Docs | `BUILD.md`, `docs/grpc-deployment.md`, `docs/odbc-support.md` (install note), `docs/roadmap.md` ledger |

## Contract

### Payload and layout

- Per-machine 64-bit MSI; default `INSTALLDIR` is
  `[ProgramFiles64Folder]flex-odbc`.
- Files: `flex_odbc.dll`, `flex_odbc_setup.dll`,
  `config\setup-schema.json`, `LICENSE`.
- No sidecar, sample data, DSN, or 32-bit binary is installed.
- `scripts/build-installer.ps1` builds the release DLLs (or reuses an existing
  release build with `-SkipBuild`), stages the payload, runs `wix build`, and
  writes `target\installer\flex-odbc-<version>-x64.msi` and
  `target\installer\flex-odbc-<version>-x64.msi.sha256`. The version is the
  workspace `Cargo.toml` version unless `-Version` overrides it.

### Registry values

`HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DRIVERNAME>` (default `flex-odbc`):

| Value | Remote mode | Launch mode |
|---|---|---|
| `Driver` | `[INSTALLDIR]flex_odbc.dll` | same |
| `Setup` | `[INSTALLDIR]flex_odbc_setup.dll` | same |
| `SetupSchema` | `[INSTALLDIR]config\setup-schema.json` | same |
| `APILevel` | `1` | same |
| `ConnectFunctions` | `YYN` | same |
| `DriverODBCVer` | `03.50` | same |
| `FileUsage` | `0` | same |
| `SQLLevel` | `0` | same |
| `ProtocolType` | `protobuf` | same |
| `TransportEndpoint` | `TRANSPORTENDPOINT` | absent |
| `TransportTlsServerName` | `TRANSPORTTLSSERVERNAME` or `localhost` | absent |
| `TransportTokenFile` | `TRANSPORTTOKENFILE` when supplied | absent |
| `TransportTlsCert` | `TRANSPORTTLSCERT` when supplied | absent |
| `TransportTlsKey` | `TRANSPORTTLSKEY` when supplied | absent |
| `TransportIdleTimeoutMs` | `TRANSPORTIDLETIMEOUTMS` when supplied | absent |
| `TransportMaxCallMs` | `TRANSPORTMAXCALLMS` when supplied | absent |
| `SidecarLaunch` | absent | `SIDECARLAUNCH` |
| `SidecarLaunchArgs` | absent | `SIDECARLAUNCHARGS` |
| `SidecarLaunchTimeoutMs` | absent | `SIDECARLAUNCHTIMEOUTMS` when supplied |
| `SidecarIdleTimeoutMs` | absent | `SIDECARIDLETIMEOUTMS` when supplied |

`HKLM\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers\<DRIVERNAME>` = `Installed`.

The installer removes the stale pre-gRPC values (`SidecarCommand`,
`TransportType`, `IpcTimeoutMs`, `TransportTlsCa`) and the other mode's
values, matching `Get-DriverValueRemovals` in `scripts/build-sdk.ps1`. A test
asserts the installer's value map agrees with `New-DriverValueMap` in
`scripts/build-sdk.ps1`.

### Validation

The install aborts before any registry write, with a message naming the
offending property, when:

- both `SIDECARLAUNCH` and `TRANSPORTENDPOINT` are set;
- neither `SIDECARLAUNCH` nor `TRANSPORTENDPOINT` is set;
- remote mode: `TRANSPORTENDPOINT` is not `https://host[:port]` (no userinfo,
  path, query, or fragment);
- remote mode: no credential is supplied, or `TRANSPORTTLSCERT` is supplied
  without `TRANSPORTTLSKEY` or vice versa;
- launch mode: `SIDECARLAUNCHARGS` is missing or does not contain `{port}`;
- `SIDECARLAUNCH`, `TRANSPORTTOKENFILE`, `TRANSPORTTLSCERT`, or
  `TRANSPORTTLSKEY` names a file that does not exist after resolving a
  relative path against `INSTALLDIR`;
- `DRIVERNAME` is empty or contains `\ / : * ? " < > |` or control
  characters.

### UI, upgrade, uninstall, signing

- The MSI has a minimal UI: welcome/license, configuration page (mode and the
  mode's values), install directory, finish. Silent install with `/qn` and
  the public properties runs the same validation.
- A stable `UpgradeCode`; a major upgrade replaces an older installed version.
- Uninstall removes the files, the driver-key values, and the `ODBC Drivers`
  entry.
- `scripts/build-installer.ps1` signs the MSI with `signtool` when a
  certificate thumbprint or PFX is supplied; unsigned otherwise.

## Test matrix

| Case | Setup | Expected |
|---|---|---|
| build | `.\scripts\build-installer.ps1` | MSI and `.sha256` exist; MSI is a valid 64-bit package |
| remote install | `msiexec /i <msi> /qn DRIVERNAME=flex-odbc-test TRANSPORTENDPOINT=https://127.0.0.1:8443 TRANSPORTTOKENFILE=<token>` | exit 0; files present; registry values match the table; `ODBC Drivers` entry present |
| launch install | `msiexec /i <msi> /qn DRIVERNAME=flex-odbc-test SIDECARLAUNCH=<exe> SIDECARLAUNCHARGS="--bind 127.0.0.1:{port}"` | exit 0; launch values present; no `TransportEndpoint`/`TransportTokenFile`/`TransportTlsServerName` |
| both modes | `SIDECARLAUNCH` and `TRANSPORTENDPOINT` | nonzero exit; no driver key written |
| neither mode | no mode property | nonzero exit; no driver key written |
| bad endpoint | `TRANSPORTENDPOINT=http://host` or with a path | nonzero exit; no driver key written |
| missing credential | remote mode with no token and no cert/key | nonzero exit; no driver key written |
| half cert pair | `TRANSPORTTLSCERT` without `TRANSPORTTLSKEY` | nonzero exit; no driver key written |
| missing `{port}` | launch mode with `SIDECARLAUNCHARGS=--bind 127.0.0.1` | nonzero exit; no driver key written |
| missing file | `SIDECARLAUNCH` or token path absent | nonzero exit; no driver key written |
| bad driver name | `DRIVERNAME=a\b` | nonzero exit; no driver key written |
| uninstall | `msiexec /x <msi> /qn` | exit 0; files removed; driver key values and `ODBC Drivers` entry removed |
| upgrade | install v1, then install v2 with the same `UpgradeCode` | v2 files and registry values present; one product entry |
| DM smoke | install remote mode, start the mock sidecar, create a user DSN, connect through `odbc32.dll` | connect succeeds; uninstall removes the driver |
| value-map parity | compare the installer's registry map with `New-DriverValueMap` | identical keys and values for the shared set |

The DM smoke may reuse the provisioning helpers in
`scripts/dm-provisioning.ps1`; it must not modify a pre-existing driver key
and must clean up the DSN and scratch state it creates.

## Verification

```powershell
.\scripts\build-installer.ps1
.\scripts\test-installer.ps1 -Msi target\installer\flex-odbc-<version>-x64.msi
.\scripts\gate.ps1
```

`scripts/test-installer.ps1` requires an elevated shell for the `HKLM`
registration and uninstall assertions; it skips with a clear message when not
elevated, and `-RequireRun` turns the skip into a failure (CI uses
`-RequireRun`).

## Conflicts / pending

- None. The installer adds no ODBC behavior and no capture.
