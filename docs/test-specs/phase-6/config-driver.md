# ConfigDriver install/uninstall contract (Phase 6, ADR 0020)

Task: `6-config-driver-adr`. Branch: `feat/config-driver-adr`.
Status: **specification skeleton**. This slice is documentation and design
only; the decision to export `ConfigDriver`, the setup-engine request path, the
FFI export, and the gate/ABI updates are deferred. The 2026-12-05
`docs/deferred.md` entry stays open as the implementation tracker.

Scope: whether `flex_odbc_setup.dll` exports `ConfigDriver`, and if so its
request surface (`ODBC_INSTALL_DRIVER`, `ODBC_REMOVE_DRIVER`, the
driver-specific range above `ODBC_CONFIG_DRIVER_MAX`), the
`hwndParent`/`lpszDriver`/`lpszArgs`/`lpszMsg`/`cbMsgMax`/`pcbMsgOut` contract,
the `SQLPostInstallerError` mapping, and the registry effects it may and may
not perform when discovery is `ODBCINST.INI`-only. ADR 0020 is the contract.
It is not an application ODBC entrypoint and does not change `ConfigDSN`.

This fixture is host-internal: there is no SQL Server oracle for a driver
setup entrypoint, so this spec follows the phase-1a–2a/phase-4 convention and
the phase-6 `schema-enumeration.md` convention — no capture, no scenario, no
`REQUIRED_SCENARIOS`, no baseline, no `PENDING_REPLAY`, no mock mode, no
`tools/sqlserver-baseline` change in this slice.

Normative sources, in order: the `ConfigDriver`, `SQLConfigDriver`,
`SQLPostInstallerError`, `SQLInstallDriverEx`, and `SQLRemoveDriver` reference
pages (quoted in ADR 0020 §Reference digest), ADR 0020 (decisions 1–6), and ADR
0005 (the `ConfigDSN` DSN path). The reference decides every return value and
installer error code; the ADR records the project decision where the reference
leaves the driver free (whether to export at all, and what the driver-specific
range does).

## Reference

- ConfigDriver:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/configdriver-function?view=sql-server-ver17
- SQLConfigDriver:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconfigdriver-function?view=sql-server-ver17
- SQLPostInstallerError:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlpostinstallererror-function?view=sql-server-ver17
- SQLInstallDriverEx:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlinstalldriverex-function?view=sql-server-ver17
- SQLRemoveDriver:
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlremovedriver-function?view=sql-server-ver17

The full verbatim digest is ADR 0020 §Reference digest; this spec does not
duplicate it.

## Frozen contract (from ADR 0020)

The conditional contract below applies only if the owner approves the export
in ADR 0020 §1. The recommended v1 decision is no export, in which case the
applicable assertions are C0 and C11 only.

- **Export surface:** one ANSI symbol, `ConfigDriver(HWND, WORD, LPCSTR,
  LPCSTR, LPSTR, WORD, WORD *) -> BOOL`. No `ConfigDriverW`. The setup DLL
  otherwise keeps `ConfigDSN` and `ConfigDSNW`.
- **Requests:** `ODBC_INSTALL_DRIVER` (1) and `ODBC_REMOVE_DRIVER` (2) are
  accepted no-ops returning TRUE. `ODBC_CONFIG_DRIVER` (3) and any other
  request at or below `ODBC_CONFIG_DRIVER_MAX` are rejected with
  `ODBC_ERROR_INVALID_REQUEST_TYPE`; a driver-specific request above
  `ODBC_CONFIG_DRIVER_MAX` (101+) is rejected with
  `ODBC_ERROR_DRIVER_SPECIFIC`. The request namespace is separate from
  `ConfigDSN`'s.
- **Pointers:** a null `hwndParent` is the headless call; a non-null value is
  validated with `IsWindow`. `lpszDriver` is required, bounded ANSI, and must
  name an existing `ODBCINST.INI` key. `lpszArgs` is never parsed.
- **Message buffer:** `lpszMsg` is ANSI, NUL-terminated when `cbMsgMax >= 1`,
  truncated to `cbMsgMax - 1`; `pcbMsgOut` gets the full byte count excluding
  the terminator and may be null; truncation does not change the BOOL.
- **Errors:** exactly one `SQLPostInstallerError` per FALSE, using the mapping
  in ADR 0020 §3; no post on TRUE.
- **Registry:** read-only presence check of the resolved driver key. No write
  to the driver key, `[ODBC Drivers]`, `UsageCount`, an `ODBC.INI` DSN, a file,
  or an environment variable.
- **No side effects:** no dialog, no sidecar, no `ConfigDSN` call, no file
  copy, no usage-count change.

## Scenarios

| Id | Scenario | Proves |
|---|---|---|
| C0 | Absence (recommended v1) | `flex_odbc_setup.dll` exports exactly `ConfigDSN`/`ConfigDSNW`; `SQLConfigDriver` is tolerated as unavailable |
| C1 | `ODBC_INSTALL_DRIVER` accepted | `TRUE`, no message, no installer error |
| C2 | `ODBC_REMOVE_DRIVER` accepted | `TRUE`, no message, no installer error; repeated call is idempotent |
| C3 | Driver not registered | null/unterminated/empty/unregistered `lpszDriver` → `FALSE` + `ODBC_ERROR_INVALID_NAME` |
| C4 | Invalid request type | 0, 3, and 99 → `FALSE` + `ODBC_ERROR_INVALID_REQUEST_TYPE`; 101+ → `FALSE` + `ODBC_ERROR_DRIVER_SPECIFIC` (retried once as general if rejected) |
| C5 | Invalid parent handle | non-null non-window `hwndParent` → `FALSE` + `ODBC_ERROR_INVALID_HWND`; null is accepted |
| C6 | Message buffer | exact fit, truncation to `cbMsgMax - 1`, null `pcbMsgOut`, null `lpszMsg`, `cbMsgMax = 0` |
| C7 | Driver-key read failure | key exists but cannot be read → `FALSE` + `ODBC_ERROR_REQUEST_FAILED`; no write attempted |
| C8 | Panic containment | a panic returns `FALSE`, posts one error (driver-specific, retried once as general), never unwinds |
| C9 | No registry mutation | full `ODBCINST.INI` and `ODBC.INI` snapshot unchanged across install, remove, and failure paths |
| C10 | `ConfigDSN` unchanged | add/configure/remove still work; `ConfigDriver` is not a DSN path and does not call `ConfigDSN` |
| C11 | Export-table gate | `scripts/test.ps1` and `sdk/abi-tests/tests/setup_exports.rs` match the accepted decision |
| C12 | Installer flow (opt-in DM tier) | `SQLInstallDriverEx` → `SQLConfigDriver(ODBC_INSTALL_DRIVER)` → `SQLRemoveDriver` drives the setup DLL through `odbccp32` |

## Expected outcomes

| Call | Return | Installer error | Registry |
|---|---|---|---|
| `ConfigDriver(null, ODBC_INSTALL_DRIVER, registered, ...)` | `TRUE` | none | unchanged |
| `ConfigDriver(null, ODBC_REMOVE_DRIVER, registered, ...)` | `TRUE` | none | unchanged |
| `ConfigDriver(null, ODBC_REMOVE_DRIVER, registered, ...)` again | `TRUE` | none | unchanged |
| `ConfigDriver(null, <0/3/99>, ...)` | `FALSE` | `ODBC_ERROR_INVALID_REQUEST_TYPE` (5) | unchanged |
| `ConfigDriver(null, <101+>, ...)` | `FALSE` | `ODBC_ERROR_DRIVER_SPECIFIC` (24), retried once as `ODBC_ERROR_GENERAL_ERR` (1) if rejected | unchanged |
| `ConfigDriver(null, install/remove, null)` | `FALSE` | `ODBC_ERROR_INVALID_NAME` (7) | unchanged |
| `ConfigDriver(null, install/remove, "Not Registered")` | `FALSE` | `ODBC_ERROR_INVALID_NAME` (7) | unchanged |
| `ConfigDriver((HWND)0x1, install, registered, ...)` on a non-window | `FALSE` | `ODBC_ERROR_INVALID_HWND` (3) | unchanged |
| key present but unreadable | `FALSE` | `ODBC_ERROR_REQUEST_FAILED` (11) | unchanged |
| panic in the request path | `FALSE` | `ODBC_ERROR_DRIVER_SPECIFIC` (24), retried once as `ODBC_ERROR_GENERAL_ERR` (1) | unchanged |
| message longer than `cbMsgMax - 1` | `TRUE`/`FALSE` unchanged | per the failure row | text truncated, `pcbMsgOut` full count |

## Installer-error expectations

- The error queue holds exactly one record per failing call; this driver posts
  once and never posts on success.
- Codes are the `odbcinst.h` values cited in ADR 0020: 3, 5, 7, and 11 for the
  defined failures, plus the non-header 24 for an unimplemented driver-specific
  request and for the panic fallback, with the existing one-shot general
  retry.
- The message text is ANSI, secret-free, and never echoes a registry value.
- A failing call posts exactly one record, so `SQLInstallerError(1, ...)`
  retrieves it. The reference flushes the installer error queue on the next
  installer-function call, so each test reads immediately after the call and
  never relies on a record from an earlier call.
- The installer-side codes (`ODBC_ERROR_LOAD_LIBRARY_FAILED`,
  `ODBC_ERROR_INVALID_BUFF_LEN`) are posted by `odbccp32`, not by this driver,
  and are not asserted as driver output.

## Replay plan

- Not applicable. There is no capture and no application ODBC entrypoint.
- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: the implementation is covered by setup unit tests, the setup
  ABI test, and the opt-in installer tier (reference-based, not
  baseline-based).

## Anticipated implementation surface (deferred)

- `setup/src/config_driver.rs`: the request path, bounded pointer scans, and
  the error mapping.
- `setup/src/ffi.rs`: the `ConfigDriver` export and the shared `finish`
  panic/posting pattern.
- `setup/src/lib.rs`: the export-table doc comment.
- `scripts/test.ps1`: the `setupExpected` list.
- `sdk/abi-tests/tests/setup_exports.rs`: symbol resolution, request mapping,
  and message-buffer assertions.
- `scripts/test-dm.ps1`: the opt-in `odbccp32` install/remove flow.
- `docs/test-specs/phase-6/config-driver.md`: promoted from skeleton to
  implementation coverage.

## No-change list (this slice)

- No export and no setup-engine/FFI implementation; the recommended decision
  is no export and the conditional contract is not built.
- No `proto/` change; no mock-sidecar, sample, `flex_odbc.dll` export-table,
  or wire change.
- No `function-baselines.json`, `query-baselines.json`, `test-data/expected/*`,
  `REQUIRED_SCENARIOS`, `PENDING_REPLAY`, or `tools/sqlserver-baseline` change.
- No `.claude/` edit and no `docs/deferred.md` edit; lane 1 owns that file
  while its current tasks are pending.

## Conflicts / pending

- ADR 0020 §1 (export or not) is an open owner decision. The recommended
  resolution is no export; C0 and C11 are the only assertions that apply in
  that case, and the rest of this spec waits for an owner decision.
- If the export is approved, the register-name check depends on the resolved
  `ODBCINST.INI` root, so the tests use `FLEX_ODBC_ODBCINST_ROOT` like the
  existing setup conformance suite.
- No reference/capture conflict: the reference defines the returns and the
  installer codes; the ADR only chooses the conforming absence or the no-op
  implementation.
