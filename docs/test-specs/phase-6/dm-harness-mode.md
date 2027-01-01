# DM tier: opt-in provisioning and connect lifecycle (Phase 6)

Task: `6-dm-harness-mode`. Branch: `feat/dm-harness-mode`.

Scope: the first slice of the roadmap's required Driver Manager tier
(`docs/archive/roadmap.md`, "Driver Manager end-to-end testing"): an opt-in
`--dm` mode on `flex-odbc-test-harness` that drives environment/connection
lifecycle through `odbc32.dll`, and the script that provisions or reuses a
registered driver and test DSN. `scripts/test.ps1` stays hermetic and DM-free.

This fixture is host-internal: there is no SQL Server oracle and no new driver
behavior. The architect writes the contract from the roadmap, the ODBC Driver
Manager pages, and the existing DM evidence in `docs/archive/deferred.md`. No capture,
scenario, `REQUIRED_SCENARIOS`, baseline, `PENDING_REPLAY`, mock-sidecar, or
`tools/sqlserver-baseline` change; no task-tester.

Normative sources, in order: the roadmap DM section, the ODBC reference pages
for the lifecycle calls
(https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17),
the existing skip classification in `tools/client-simulator/src/dm.rs`, and the
frozen decisions below.

## Deliverables

- `test-harness/src/dm.rs`: a Windows-only Driver Manager wrapper and the
  connect-lifecycle run. Reusable by `6-dm-harness-query` and
  `6-dm-harness-diagnostics`.
- `test-harness/src/main.rs`: `--dm` and `--dsn <name>` CLI handling and help
  text.
- `scripts/test-dm.ps1`: default non-interactive DM lifecycle run; `-Provision`
  registers the built driver and a test DSN in HKCU first; `-SetupSmoke` keeps
  the existing interactive odbcad32 Test-button smoke; skips with a clear
  message when unprovisioned.
- Hermetic tests: CLI validation and the skip/fail SQLSTATE classification.
- `DEVELOPMENT.md`: the opt-in DM tier commands and its hermetic/CI status.
- `docs/archive/deferred.md`: any DM-only gap the run exposes, and the not-yet-wired CI
  provisioning job.

## Frozen decisions

### Harness mode

- `flex-odbc-test-harness --dm --dsn <name>` runs the DM lifecycle and exits 0
  on pass or skip, 1 on failure. `--dsn` is required with `--dm`.
- `--dm` conflicts with `--library`, `--dll`, `--replay`, `--queries`, and
  `--sidecar`; each conflict is a usage error (exit 1) before any DM load.
  `--dsn` without `--dm` is also a usage error. With `--dm`, the sidecar-command
  requirement is bypassed (the driver discovers its own sidecar).
- Windows-only. On non-Windows the run reports `SKIP` and exits 0.
- Loading `odbc32.dll` is the first DM action; a load failure is `SKIP` with the
  loader error; it is not a driver failure.
- The run sets `FLEX_ODBC_SAMPLE_DATA` to the harness data directory when it is
  unset, exactly as every sidecar spawn does. It never sets or clears
  `FLEX_ODBC_CONFIG`: an explicit value keeps precedence, otherwise the driver
  discovers `config\driver.properties` beside the registered DLL.

### Lifecycle

Exactly this sequence, each call checked:

1. `SQLAllocHandle(SQL_HANDLE_ENV, SQL_NULL_HANDLE, &env)`.
2. `SQLSetEnvAttr(env, SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3, 0)` (required by the
   DM before a connection handle exists).
3. `SQLAllocHandle(SQL_HANDLE_DBC, env, &dbc)`.
4. `SQLConnectW(dbc, dsn, SQL_NTS, null, 0, null, 0)`.
5. `SQLDisconnect(dbc)`.
6. `SQLFreeHandle(SQL_HANDLE_DBC, dbc)`.
7. `SQLFreeHandle(SQL_HANDLE_ENV, env)`.

- Each step succeeds on `SQL_SUCCESS` or `SQL_SUCCESS_WITH_INFO`; anything else
  prints `FAIL <step>: <SQLSTATE> <message>` from `SQLGetDiagRec` on the failing
  handle and exits 1. Passed steps print `PASS  <step>`.
- Cleanup is best effort after a failure: disconnect when connected, then free
  the DBC and the ENV in that order, ignoring cleanup return codes.
- No statement handle is allocated; exec/metadata/fetch and diagnostics belong
  to the two follow-up tasks.

### Skip versus fail

The run skips (exit 0, `SKIP: <reason>`) only when the environment is not
provisioned:

- a non-Windows host, or `odbc32.dll` cannot be loaded;
- `SQLConnectW` returns `SQL_ERROR` with the **first** diagnostic record's
  SQLSTATE `IM002` (data source not found) or `IM003` (driver could not be
  loaded).

Every other error is a failure, including `IM004`/`IM005`/`IM006` (the DM found
the driver and the driver or its configuration failed) and any sidecar or
transport error. Record such a gap in `docs/archive/deferred.md`; do not widen the skip
set to hide it.

### Script

`scripts/test-dm.ps1`:

- Default: run the lifecycle against an already-provisioned driver and DSN. It
  checks the staged DLLs/config (`scripts/build-sdk.ps1` output) and the HKCU
  driver/DSN keys first; when anything is missing it prints `SKIP:` with the
  command to provision and exits 0. It then invokes the harness
  (`cargo run -q -p flex-odbc-test-harness -- --dm --dsn <DsnName>`) and
  propagates its exit code.
- `-Provision`: create only the HKCU user-scope keys and values that are absent
  — the driver key (`Driver`, `Setup`), the `ODBC Drivers` list value, the
  `ODBC Data Sources` entry, and the DSN key (`DSN`, `Driver=<DriverName>`).
  Never write HKLM, never modify an existing key it did not create, and remove
  only what this invocation created in `finally`. Registration is opt-in and
  temporary; nothing is left behind.
- `-SetupSmoke`: the existing interactive 64-bit `odbcad32.exe` Test-button
  smoke, unchanged in behavior and cleanup.
- Defaults stay `-DriverName flex-odbc` and `-DsnName "flex-odbc Test"`.

### Hermetic gate

`scripts/test.ps1` does not change and does not invoke the DM. The new tests run
inside `cargo test --workspace`:

- CLI tests run the harness binary with invalid combinations (`--dm` without
  `--dsn`, `--dsn` without `--dm`, `--dm --library`) and assert a nonzero exit
  and a usage message. They never load `odbc32.dll` or touch the registry.
- Unit tests cover the skip/fail SQLSTATE classification.

The real DM pass path is validated by the architect and reviewer with
`scripts/test-dm.ps1 -Provision` and again without `-Provision` (skip path).

## Acceptance

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, and `.\scripts\test.ps1` are green.
- `.\scripts\test-dm.ps1 -Provision` passes the lifecycle through `odbc32.dll`
  against the staged DLL and removes every key/value it created.
- A second `.\scripts\test-dm.ps1` with the provisioned keys removed prints
  `SKIP:` and exits 0.
- Direct `flex-odbc-test-harness --dm --dsn <unregistered>` prints `SKIP:` and
  exits 0.

## Out of scope

- `SQLExecDirect`, metadata, fetch, `SQLGetData`, NULL/truncation — task
  `6-dm-harness-query`.
- `SQLGetDiagRec`/`SQLGetDiagField` coverage and disconnect diagnostics — task
  `6-dm-harness-diagnostics`.
- The required CI job on a provisioned Windows runner; record it in
  `docs/archive/deferred.md` until wired.
- The deferred DM 3.x classification path and the DM-screened HY024/HY092
  conflict already recorded in `docs/archive/deferred.md`; this lifecycle does not
  change them.
