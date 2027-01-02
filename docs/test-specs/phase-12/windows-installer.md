# Windows installer (Phase 12)

Task: `12-windows-installer`. Branch: `feat/windows-installer`.
Frozen test contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The oracle is the installer contract below and the tests
named in it. ADR 0025 is the frozen design and is normative over any capture;
there are no captures for this phase. The Microsoft ODBC reference is
normative for the driver-key values the installer writes; the host's
configuration rules in `docs/developer/grpc-deployment.md` are normative for the value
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
| Docs | `BUILD.md`, `docs/developer/grpc-deployment.md`, `docs/developer/odbc-support.md` (install note), `docs/archive/roadmap.md` ledger |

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
- CI032: `-SkipCustomAction` reuses an existing
  `target\installer-custom-action\release\flex_odbc_installer_ca.dll` instead
  of running the custom-action cargo build, and `-SkipToolRestore` skips
  `dotnet tool restore`. Defaults are unchanged; `installer_build` stages the
  DLL built once by `build_release` and passes both switches.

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
| `TransportTokenFile` | `TRANSPORTTOKENFILE` when supplied | absent |
| `TransportTlsCert` | `TRANSPORTTLSCERT` when supplied | absent |
| `TransportTlsKey` | `TRANSPORTTLSKEY` when supplied | absent |
| `SidecarLaunchExecutable` | absent | `SIDECARLAUNCEXECUTABLE` |
| `SidecarLaunchArgs` | absent | `SIDECARLAUNCHARGS` when supplied |
| `SidecarLaunchTimeoutMs` | absent | `SIDECARLAUNCHTIMEOUTMS` when supplied |
| `SidecarIdleTimeoutMs` | absent | `SIDECARIDLETIMEOUTMS` when supplied |

The installer writes no `TransportTlsServerName` (the host verifies the server
certificate against the endpoint host) and no `TransportIdleTimeoutMs` (the
driver default applies).

`HKLM\SOFTWARE\ODBC\ODBCINST.INI\ODBC Drivers\<DRIVERNAME>` = `Installed`.

The installer removes the stale pre-gRPC values (`SidecarCommand`,
`TransportType`, `IpcTimeoutMs`, `TransportTlsCa`), the retired
`SidecarLaunch`, and the other mode's values, matching
`Get-DriverValueRemovals` in `scripts/build-sdk.ps1`. A test asserts the
installer's value map agrees with `New-DriverValueMap` in
`scripts/build-sdk.ps1`.

### Validation

The install aborts before any registry write, with a message naming the
offending property, when:

- both `SIDECARLAUNCEXECUTABLE` and `TRANSPORTENDPOINT` are set;
- neither `SIDECARLAUNCEXECUTABLE` nor `TRANSPORTENDPOINT` is set;
- remote mode: `TRANSPORTENDPOINT` is not `https://host[:port]` (no userinfo,
  path, query, or fragment);
- remote mode: no credential is supplied, or `TRANSPORTTLSCERT` is supplied
  without `TRANSPORTTLSKEY` or vice versa;
- launch mode: `SIDECARLAUNCHARGS` (optional) sets `--bind`/`-bind` or contains
  `{port}`;
- `SIDECARLAUNCEXECUTABLE`, `TRANSPORTTOKENFILE`, `TRANSPORTTLSCERT`, or
  `TRANSPORTTLSKEY` names a file that does not exist after resolving a
  relative path against `INSTALLDIR`;
- `DRIVERNAME` is empty or contains `\ / : * ? " < > |` or control
  characters.

### UI, upgrade, uninstall, signing

- The MSI has a WiX UI with a small logo in the title area: welcome ("This
  wizard installs the flex ODBC driver."), license (Apache-2.0; Next disabled
  until the accept checkbox is checked), destination folder (Next disabled
  when empty; whitespace-padded `INSTALLDIR` shows an error dialog), driver
  configuration, ready-to-install, and finish. The configuration page defaults
  to local mode and switches to remote mode when the checkbox is unchecked;
  the inactive mode's fields are disabled and cleared, and Next is disabled
  until the active mode's required fields are present and syntactically
  valid. Clicking Next runs the same validation as the install-time action
  and shows the error in a dialog. Silent install with `/qn` and the public
  properties runs the same validation.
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
| launch install | `msiexec /i <msi> /qn DRIVERNAME=flex-odbc-test SIDECARLAUNCEXECUTABLE=<exe> SIDECARLAUNCHARGS="-jar \"C:\sidecar.jar\""` | exit 0; launch values present; no `TransportEndpoint`/`TransportTokenFile`/`TransportTlsServerName`/`SidecarLaunch` |
| minimal launch install | `SIDECARLAUNCEXECUTABLE=<exe>` only | exit 0; `SidecarLaunchExecutable` present; optional args and timeouts absent |
| both modes | `SIDECARLAUNCEXECUTABLE` and `TRANSPORTENDPOINT` | nonzero exit; no driver key written |
| neither mode | no mode property | nonzero exit; no driver key written |
| bad endpoint | `TRANSPORTENDPOINT=http://host` or with a path | nonzero exit; no driver key written |
| missing credential | remote mode with no token and no cert/key | nonzero exit; no driver key written |
| half cert pair | `TRANSPORTTLSCERT` without `TRANSPORTTLSKEY` | nonzero exit; no driver key written |
| bind in launch args | launch mode with `SIDECARLAUNCHARGS=--bind 127.0.0.1:8443` or `--bind=127.0.0.1:8443` | nonzero exit; no driver key written |
| `{port}` in launch args | launch mode with `SIDECARLAUNCHARGS=--bind 127.0.0.1:{port}` | nonzero exit; no driver key written |
| missing file | `SIDECARLAUNCEXECUTABLE` or token path absent | nonzero exit; no driver key written |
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
