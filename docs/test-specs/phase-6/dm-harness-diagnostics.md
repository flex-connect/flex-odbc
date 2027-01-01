# DM tier: diagnostics and disconnect/cleanup coverage (Phase 6)

Task: `6-dm-harness-diagnostics`. Branch: `feat/dm-harness-diagnostics`.

Scope: third and final slice of the roadmap's required Driver Manager tier
(`docs/archive/roadmap.md`, "Driver Manager end-to-end testing"). It completes the
opt-in `flex-odbc-test-harness --dm --dsn <name>` run with diagnostics
(`SQLGetDiagRec`/`SQLGetDiagField`, ANSI and wide) and disconnect/cleanup
sequence coverage through `odbc32.dll`, and records the DM-only gaps the run
exposes. `scripts/test.ps1` stays hermetic and DM-free.

This fixture is host-internal: there is no SQL Server capture and no new driver
behavior. The oracle is the ODBC reference's return-code and SQLSTATE rules for
the diagnostics and disconnect/free calls, the Windows DM's documented `(DM)`
screens, the existing lifecycle and query tiers, and the frozen decisions
below. No scenario, `REQUIRED_SCENARIOS`, baseline, `PENDING_REPLAY`,
mock-sidecar, or `tools/sqlserver-baseline` change; no task-tester.

Normative sources, in order: the roadmap DM section, the reference pages below,
the frozen decisions in `docs/test-specs/phase-6/dm-harness-mode.md` and
`dm-harness-query.md` (this task supersedes only their diagnostics/cleanup
out-of-scope boundaries), and the existing DM evidence in `docs/archive/deferred.md`.

## Reference digest

Verbatim rules from the ODBC 3.5 reference, used as the oracle.

### SQLGetDiagRec

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17

- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_NO_DATA`, or `SQL_INVALID_HANDLE`.
- Does not post diagnostic records for itself.
- `RecNumber` numbers status records from 1.
- `SQL_ERROR`: `RecNumber` is negative or 0; `BufferLength` is less than zero.
- `SQL_NO_DATA`: `RecNumber` is greater than the number of diagnostic records,
  including any positive `RecNumber` when there are no records.
- `SQL_INVALID_HANDLE`: the handle is not valid.
- `SQL_SUCCESS_WITH_INFO`: the `MessageText` buffer was too small; no records
  are generated for the truncation itself.
- `BufferLength` is the length of the `MessageText` buffer in characters;
  truncation keeps `BufferLength` minus the NUL terminator, and `TextLengthPtr`
  reports the total available length.
- `SQLGetDiagRec` cannot return header fields; `RecNumber` must be greater
  than 0.
- Only the most recent diagnostic information is associated with a handle.
  Calling any ODBC function other than `SQLGetDiagRec`, `SQLGetDiagField`, or
  `SQLError` discards the previous records on that handle.

### SQLGetDiagField

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17

- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`, or `SQL_NO_DATA`.
- `RecNumber` is ignored when `DiagIdentifier` names a header field; for a
  record field it must be greater than 0.
- `SQL_ERROR`: `DiagIdentifier` is not valid; `RecNumber` is negative or 0 for
  a record field; the requested value is a character string and `BufferLength`
  is less than zero.
- `SQL_NO_DATA`: `RecNumber` is greater than the number of records, including
  any positive `RecNumber` when there are no records.
- `SQL_INVALID_HANDLE`: the handle is not valid.
- `SQL_SUCCESS_WITH_INFO`: the buffer was too small; `StringLengthPtr` reports
  the full byte length.
- Header fields used here:
  - `SQL_DIAG_NUMBER` (SQLINTEGER): the number of status records.
  - `SQL_DIAG_RETURNCODE` (SQLRETURN): the return code of the function; the
    Driver Manager always implements it, and it is `SQL_SUCCESS` if no function
    has been called on the handle.
- Record fields used here:
  - `SQL_DIAG_SQLSTATE` (SQLCHAR*): the five-character SQLSTATE.
  - `SQL_DIAG_NATIVE` (SQLINTEGER): the driver/data-source native error, 0
    when there is none.
  - `SQL_DIAG_MESSAGE_TEXT` (SQLCHAR*): the informational message.
- If `DiagInfoPtr` is an integer type, `BufferLength` is ignored; applications
  should use a `SQLULEN`-sized buffer initialized to 0.
- For character data, `StringLengthPtr` is the total number of bytes excluding
  the NUL terminator; truncation keeps `BufferLength` minus the NUL terminator.
- For `SQLGetDiagFieldW`, a Unicode string's `BufferLength` must be an even
  number; `StringLengthPtr` is a byte count.

### SQLDisconnect

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17

- Returns: `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`,
  `SQL_INVALID_HANDLE`, or `SQL_STILL_EXECUTING`.
- `08003` Connection not open: `(DM)` the connection was not open.
- `HY010` Function sequence error: `(DM)` an asynchronously executing function
  on the connection or one of its statements was still executing.
- After a successful disconnect, the driver frees all statements associated
  with the connection and all descriptors explicitly allocated on it.

### SQLFreeHandle

https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17

- Returns: `SQL_SUCCESS`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`. If
  `SQLFreeHandle` returns `SQL_ERROR`, the handle is still valid.
- `HY010` `(DM)`: `HandleType` is `SQL_HANDLE_ENV` and at least one connection
  is in an allocated or connected state; or `HandleType` is `SQL_HANDLE_DBC`
  and the call is made before `SQLDisconnect` for the connection.
- If `HandleType` is not `SQL_HANDLE_ENV`, `SQL_HANDLE_DBC`, `SQL_HANDLE_STMT`,
  or `SQL_HANDLE_DESC`, returns `SQL_INVALID_HANDLE`.
- An application must not use a handle after it is freed; the Driver Manager
  does not check the validity of a handle in a function call.

## Deliverables

- `test-harness/src/dm.rs`: Driver Manager wrappers for `SQLGetDiagRecW`,
  `SQLGetDiagField`, and `SQLGetDiagFieldW` (`SQLGetDiagRec` already exists),
  and any pure helpers they need.
- `test-harness/src/dm/diagnostics.rs` (a submodule beside `dm/query.rs`): the
  diagnostics coverage and the disconnect/cleanup sequence checks, called from
  `run` between the query coverage and the lifecycle's `SQLDisconnect`.
- `test-harness/src/main.rs`: usage text says `--dm` also covers diagnostics and
  disconnect/cleanup; no new flag and no new conflict.
- Hermetic tests under `test-harness/src/dm/diagnostics.rs` (`#[cfg(test)]`)
  and/or `test-harness/tests/` for the new pure helpers. They must never load
  `odbc32.dll` or touch the registry.
- `DEVELOPMENT.md`: the DM tier now covers diagnostics and the disconnect/
  cleanup sequence.
- `docs/archive/deferred.md`: every DM-only gap the run exposes, and the still-open
  required-CI item.

## Frozen decisions

### One mode, one run

- The flag stays `flex-odbc-test-harness --dm --dsn <name>`. It still exits 0
  on pass or skip and 1 on failure. The CLI conflicts and `--dsn` requirement
  are unchanged, so `test-harness/tests/dm_cli.rs` needs no new case.
- One environment and one connection serve the whole run. The existing
  lifecycle and query-coverage `PASS` lines stay in order; the new checks run
  after the query coverage and before `PASS  SQLDisconnect`.
- Skip versus fail is unchanged: only a non-Windows host, an `odbc32.dll` load
  failure, or `SQLConnectW` failing with `IM002`/`IM003` in the first
  diagnostic record skip. Once connected, every diagnostics or cleanup error is
  `FAIL <step>: <SQLSTATE> <message>` from the first diagnostic on the failing
  handle and exits 1. Never widen the skip set.
- Cleanup after a failure is best effort and unchanged: free any live
  statement, disconnect when connected, free the DBC, free the ENV, ignoring
  return codes.
- `FLEX_ODBC_SAMPLE_DATA` is set to the harness data directory when unset,
  exactly as the lifecycle run already does. `FLEX_ODBC_CONFIG` is never
  touched.

### Diagnostics coverage

Trigger: allocate a statement on the connected DBC and call
`SQLExecDirect` with the ANSI statement `select * from FAIL` (`SQL_NTS`). The
mocked backend used by the DM tier rejects a statement containing `FAIL` with
SQLSTATE `HY000` and message `mock execute failure`, so the call returns
`SQL_ERROR` with a driver diagnostic on the statement. Do not depend on the
exact message text: the Driver Manager may prefix or reorder records.

Walk the records instead of assuming the count:

- `SQLGetDiagField(STMT, stmt, 0, SQL_DIAG_NUMBER)` returns `SQL_SUCCESS` and
  a count `n >= 1` (`RecNumber` is ignored for a header field).
- `SQLGetDiagField(STMT, stmt, 0, SQL_DIAG_RETURNCODE)` returns `SQL_SUCCESS`
  and `SQL_ERROR`.
- For `i` in `1..=n`, `SQLGetDiagRec(STMT, stmt, i, ...)` returns
  `SQL_SUCCESS`. At least one of the records is the driver record: SQLSTATE
  `HY000`, native error 0, and a non-empty message. Use the first matching
  record index as `driver_record` (the DM may add its own records). If none
  matches, the check fails with the observed records in the detail.
- `SQLGetDiagRec(STMT, stmt, 0, ...)` returns `SQL_ERROR`.
- `SQLGetDiagRec(STMT, stmt, n + 1, ...)` returns `SQL_NO_DATA`.
- `SQLGetDiagField(STMT, stmt, driver_record, SQL_DIAG_SQLSTATE, ...)` returns
  `SQL_SUCCESS`, the SQLSTATE `HY000`, and `StringLengthPtr` 5.
- `SQLGetDiagField(STMT, stmt, driver_record, SQL_DIAG_NATIVE, ...)` returns
  `SQL_SUCCESS` and native error 0.
- `SQLGetDiagField(STMT, stmt, driver_record, SQL_DIAG_MESSAGE_TEXT, ...)`
  returns `SQL_SUCCESS`, `StringLengthPtr > 0`, and a non-empty message.
- `SQLGetDiagField(STMT, stmt, n + 1, SQL_DIAG_SQLSTATE, ...)` returns
  `SQL_NO_DATA`.
- `SQLGetDiagField(STMT, stmt, driver_record, <unknown identifier 9999>, ...)`
  returns `SQL_ERROR`.
- A negative `BufferLength` on the character `SQL_DIAG_MESSAGE_TEXT` field
  returns `SQL_ERROR` (reference). The Windows Driver Manager may screen it
  before the driver; either way the observable is `SQL_ERROR`. Record the
  observation if the DM substitutes a state.
- Wide: `SQLGetDiagRecW(STMT, stmt, driver_record, ...)` with a
  `SQLWCHAR`-unit `BufferLength` returns `SQL_SUCCESS`, the UTF-16 SQLSTATE
  `HY000`, a non-empty UTF-16 message, and a `TextLengthPtr` equal to the
  returned unit count. `SQLGetDiagFieldW(STMT, stmt, driver_record,
  SQL_DIAG_SQLSTATE, ...)` with an even byte `BufferLength` of 12 returns
  `SQL_SUCCESS`, `HY000`, and a `StringLengthPtr` of 10 bytes.
  `SQLGetDiagFieldW(STMT, stmt, driver_record, SQL_DIAG_MESSAGE_TEXT, ...)`
  with 2048 bytes returns `SQL_SUCCESS`, a non-empty message, and
  `StringLengthPtr > 0`.
- Truncation: `SQLGetDiagRec(STMT, stmt, driver_record, ..., message buffer
  4 bytes)` returns `SQL_SUCCESS_WITH_INFO`, `TextLengthPtr > 3`, and a
  NUL-terminated buffer with at most three bytes of text.
  `SQLGetDiagFieldW(STMT, stmt, driver_record, SQL_DIAG_MESSAGE_TEXT, ...,
  buffer 8 bytes)` returns `SQL_SUCCESS_WITH_INFO`, `StringLengthPtr > 6`, and
  a NUL-terminated buffer with at most three `SQLWCHAR` units.
- Cleared by success: free the failing statement. Allocate a second statement,
  call `SQLExecDirect` with the first `query_cases()` SQL (the same rows the
  query tier runs), and expect `SQL_SUCCESS`. Then
  `SQLGetDiagField(STMT, stmt, 0, SQL_DIAG_NUMBER)` returns `SQL_SUCCESS` and
  0, and `SQLGetDiagField(STMT, stmt, 0, SQL_DIAG_RETURNCODE)` returns
  `SQL_SUCCESS`. Close the cursor and free the statement.
- Invalid handle: `SQLGetDiagRec(SQL_HANDLE_DBC, SQL_NULL_HANDLE, 1, ...)` and
  `SQLGetDiagField(SQL_HANDLE_DBC, SQL_NULL_HANDLE, 0, SQL_DIAG_NUMBER, ...)`
  return `SQL_INVALID_HANDLE`. Use only a null handle; never call any function
  on a freed or stale non-null handle (the DM does not validate it, and
  `docs/archive/deferred.md` records access violations on that path).

### Disconnect and cleanup coverage

After the diagnostics coverage, while the DBC is still connected and the ENV
still owns it:

1. `SQLFreeHandle(SQL_HANDLE_ENV, env)` returns `SQL_ERROR`;
   `SQLGetDiagRec(ENV, 1)` is SQLSTATE `HY010`; `SQLGetDiagField(ENV, 0,
   SQL_DIAG_NUMBER)` is at least 1; `SQLGetDiagField(ENV, 0,
   SQL_DIAG_RETURNCODE)` is `SQL_ERROR`. The ENV remains valid: the later
   `SQLFreeHandle(ENV)` succeeds.
2. With no statement allocated, `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` returns
   `SQL_ERROR`; `SQLGetDiagRec(DBC, 1)` is SQLSTATE `HY010`. The DBC remains
   valid. Print `NOTE` beside the step: the reference marks the rule `(DM)`,
   and the direct-ABI host frees a connected DBC that has no live children.
3. Allocate a statement. `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` again returns
   `SQL_ERROR`; `SQLGetDiagRec(DBC, 1)` is SQLSTATE `HY010`. Free the
   statement. The DBC remains valid.
4. `SQLDisconnect(dbc)` succeeds (the existing `PASS  SQLDisconnect`).
5. `SQLDisconnect(dbc)` again returns `SQL_ERROR`; `SQLGetDiagRec(DBC, 1)` is
   SQLSTATE `08003`.
6. `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` succeeds (existing `PASS`).
7. `SQLFreeHandle(SQL_HANDLE_ENV, env)` succeeds (existing `PASS`).

Do not call any function on a statement handle after `SQLDisconnect`: a
successful disconnect frees the connection's statements, and the DM does not
check a freed handle.

### DM-only gaps

- A DM behavior that differs from the direct-ABI host rule is a DM-only gap.
  Print a `NOTE` beside the check, keep the run's exit code honest for genuine
  reference violations, and record the observation in `docs/archive/deferred.md` with
  the call, the observed return code/SQLSTATE, and the direct-ABI rule it
  differs from. Do not hide a gap by relaxing an expectation.
- Known candidates to record:
  - `SQLFreeHandle(DBC)` while connected is `HY010` through the DM (the
    reference marks it `(DM)`), while the direct host frees a connected DBC
    that has no live children. The childless step (step 2) now isolates this
    rule: the DBC is connected with no statement allocated when the free is
    attempted, so it prints the `NOTE`. The live-statement step (step 3)
    repeats the `HY010` expectation with a live child; the direct host also
    returns `HY010` for a parent with live children, so that step is not a
    DM-only gap and prints no `NOTE`. This is the DM's per-handle sequence
    rule; the host is unchanged.
  - A DM-added or reordered record on the driver-error handle (if observed).
  - The config-failure diagnostic path stays open: the standard provisioned run
    points at a healthy driver config, so it cannot exercise a driver whose
    `driver.properties` is missing. Leave the existing `docs/archive/deferred.md` item
    open and say so in the tier documentation.
  - The wide-entrypoint gap is covered here by the `SQLGetDiagRecW`/
    `SQLGetDiagFieldW` checks; record that when it was previously open.

### Hermetic tests

- Unit tests cover the new pure helpers without `odbc32.dll` or the registry:
  selecting the driver record (`HY000`, native 0, non-empty message) from a
  record list, the ANSI and wide truncation assertions, and the cleanup
  expectation table. Keep them deterministic and free of process-global state.
- The existing `dm_cli.rs` cases stay unchanged; add one only if the coder
  changes the CLI, which this task does not require.

### Documentation

- `DEVELOPMENT.md`: the DM tier paragraph says the run also covers
  `SQLGetDiagRec`/`SQLGetDiagField` (record walking, header and record fields,
  ANSI and wide, truncation) and the disconnect/cleanup sequence (free ENV with
  a live DBC `HY010`, free a childless connected DBC `HY010`, free the DBC with
  a live statement `HY010`, second disconnect `08003`); CI still does not run
  the tier.
- `docs/archive/deferred.md`: the DM-only gaps observed, and the still-open
  required-CI item.

## Acceptance

- `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1` are green. `scripts/test.ps1` does not invoke the DM.
- `.\scripts\test-dm.ps1 -Provision` passes the lifecycle, query coverage,
  diagnostics, and disconnect/cleanup checks through `odbc32.dll` against the
  staged mock sidecar, and removes every registry key and value it
  created.
- A second `.\scripts\test-dm.ps1` with those keys removed prints `SKIP:` and
  exits 0; so does `flex-odbc-test-harness --dm --dsn <unregistered>`.
- Hermetic unit/CLI tests run without `odbc32.dll` or the registry.
- If the local permission layer blocks `test-dm.ps1 -Provision`, verify the
  skip path and the hermetic tests, statically review the DM expectations
  against this spec, and record the blocked validation in `docs/archive/deferred.md`
  (the precedent from `6-dm-harness-mode` and `6-dm-harness-query`).

## Out of scope

- The DM 3.x classification path and the 2.x timestamp C-type remap
  (`docs/archive/deferred.md`).
- Catalog functions (`SQLTables`/`SQLColumns`/`SQLGetTypeInfo`/`SQLGetInfo`)
  through the DM; the other tiers cover them.
- Row-wise/array binding, `SQLMoreResults`, prepared `SQLExecute`/parameter
  binding, and unixODBC.
- The required CI job on a provisioned Windows runner; task `6-dm-ci`, and the
  deferred item stays open.
- Using freed or stale handles; the DM does not validate them.

## Observation status (2026-12-11)

Task `7-dm-wide-diagnostics-provisioned-run` owns the confirming run. The
queue architect session still cannot execute `scripts/test-dm.ps1`: it is
medium-integrity with no HKLM driver key, and script and registry execution
are approval-blocked. A documentation-only pull request reports
`docs_only=true`, so its own `ABI tests` job and the `dm-tier` gate are
skipped and print no checks. The authoritative run is the most recent
code-bearing `ABI tests` job (PR #459,
https://github.com/flex-connect/flex-odbc/actions/runs/48890256568/job/150356942006),
which runs `.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup` on
`windows-latest`; it prints one `PASS` line per diagnostics and cleanup check,
plus the childless connected-DBC `NOTE` with its observed SQLSTATE. The
2026-12-07 `docs/archive/deferred.md` entry carries the run link and stays open until
those lines are copied from the job log. Until then the expectations below
remain reference-derived recorded output, not observations.
