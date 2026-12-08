# DM tier: retest the ODBC 3.x classification and SQLExecDirect fault (Phase 6)

Task: `6-dm-3x-exec-direct-fault`. Branch: `feat/dm-3x-exec-direct-fault`.

Scope: retest the 2026-12-02 deferred item "The DM's 3.x path faults at
SQLExecDirect before the driver is entered" (`docs/deferred.md`) on the
current, 3.x-classified connection that the opt-in
`flex-odbc-test-harness --dm --dsn <name>` run opens through `odbc32.dll`.
PR #194 landed the host-owned pre-connect `SQLGetInfo(SQL_DRIVER_ODBC_VER)`
answer; task `6-driver-odbc-3-5` makes that host value `"03.50"` (the ODBC 3.5
conformance target), so every provisioned run is classified 3.x. This fixture
pins that classification, proves
the 3.x C-type path reaches the driver, and makes a pre-driver `SQLExecDirect`
fault a hard run failure instead of an unrecorded regression.

This is a host-internal DM-tier fixture: there is no SQL Server capture and no
driver or host behavior change. The oracle is the deferred evidence, the
checked-in `customer_types` query baseline
(`test-data/expected/query-baselines.json`), the ODBC reference's return-code
and SQLSTATE rules for the three calls below, and the frozen decisions here.
No scenario, `REQUIRED_SCENARIOS`, baseline, `PENDING_REPLAY`, mock-sidecar,
`tools/sqlserver-baseline`, `sdk/`, `proto/`, `samples/`, `scripts/`, or
`test-data` change; no `odbc-tester` capture.

The Driver Manager's internal classification and ANSI/Unicode thunking are
driver-defined/DM-defined. The reference is silent on them, so this spec does
not invent a reference claim: the oracle is the deferred evidence plus the
DM-tier's captured observations.

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17

## Reference digest
Verbatim from the pages above, restricted to the rows and rules this spec uses.
Do not paraphrase.

### SQLExecDirect

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

#### SQLSTATE (rows this spec uses)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. This error is returned by the Driver Manager if **SQLFetch** or **SQLFetchScroll** has not returned SQL_NO_DATA, and is returned by the driver if **SQLFetch** or **SQLFetchScroll** has returned SQL_NO_DATA. A cursor was open but not positioned on the *StatementHandle*. \**StatementText* contained a positioned update or delete statement, and the cursor was positioned before the start of the result set or after the end of the result set. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLExecDirect** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL_NTS. A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL_NULL_DATA, SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL_C_BINARY or SQL_C_CHAR; and the parameter length value was less than 0 but was not SQL_NTS, SQL_NULL_DATA, SQL_DATA_AT_EXEC, SQL_DEFAULT_PARAM, or less than or equal to SQL_LEN_DATA_AT_EXEC_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL_DATA_AT_EXEC; the SQL type was either SQL_LONGVARCHAR, SQL_LONGVARBINARY, or a long data source-specific data type; and the SQL_NEED_LONG_DATA_LEN information type in **SQLGetInfo** was "Y". |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Argument rules

- *StatementText* [Input] SQL statement to be executed.
- *TextLength* [Input] Length of \**StatementText* in characters.

### SQLBindCol

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (rows this spec uses)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL_C_BOOKMARK or SQL_C_VARBOOKMARK. |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. The argument *ColumnNumber* was 0 and the driver does not support bookmarks. The driver supports only ODBC 2.*x* and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in C Data Types in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |

#### Argument rules

- *TargetType* [Input] The identifier of the C data type of the
  \**TargetValuePtr* buffer. When it is retrieving data from the data source
  with **SQLFetch**, **SQLFetchScroll**, **SQLBulkOperations**, or
  **SQLSetPos**, the driver converts the data to this type; when it sends data
  to the data source with **SQLBulkOperations** or **SQLSetPos**, the driver
  converts the data from this type. For a list of valid C data types and type
  identifiers, see the C Data Types section in Appendix D: Data Types.
- *TargetValuePtr* [Deferred Input/Output] Pointer to the data buffer to bind
  to the column. ... If *TargetValuePtr* is a null pointer, the driver unbinds
  the data buffer for the column.
- *BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. ...
  When the driver returns fixed-length data, such as an integer or a date
  structure, the driver ignores *BufferLength* and assumes the buffer is large
  enough to hold the data.
- *StrLen\_or\_IndPtr* [Deferred Input/Output] Pointer to the length/indicator
  buffer to bind to the column. ... If *StrLen\_or\_IndPtr* is a null pointer,
  no length or indicator value is used. This is an error when fetching data and
  the data is NULL.

### SQLGetInfo

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (rows this spec uses)

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | The buffer \*\*InfoValuePtr\* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \*\*StringLengthPtr\*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL_ODBC_VER can be returned without an open connection. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and \*InfoValuePtr was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

#### Argument rules

- *InfoValuePtr* [Output] Pointer to a buffer in which to return the
  information. Depending on the *InfoType* requested, the information returned
  will be one of the following: a null-terminated character string, an
  SQLUSMALLINT value, an SQLUINTEGER bitmask, an SQLUINTEGER flag, a
  SQLUINTEGER binary value, or a SQLULEN value. ... If *InfoValuePtr* is NULL,
  *StringLengthPtr* will still return the total number of bytes (excluding the
  null-termination character for character data) available to return in the
  buffer pointed to by *InfoValuePtr*.
- *BufferLength* [Input] Length of the \*\*InfoValuePtr* buffer. ... The driver
  assumes that the size of \*InfoValuePtr is SQLUSMALLINT or SQLUINTEGER, based
  on the *InfoType*.
- *StringLengthPtr* [Output] Pointer to a buffer in which to return the total
  number of bytes (excluding the null-termination character for character data)
  available to return in **InfoValuePtr**.
- All calls to **SQLGetInfo** require an open connection, except when the
  *InfoType* is SQL_ODBC_VER, which returns the version of the Driver Manager.

#### SQL_DRIVER_ODBC_VER (verbatim)

| SQL_DRIVER_ODBC_VER | 2.0 | A character string with the version of ODBC that the driver supports. The version is of the form ##.##, where the first two digits are the major version and the next two digits are the minor version. SQL_SPEC_MAJOR and SQL_SPEC_MINOR define the major and minor version numbers. For the version of ODBC described in this manual, these are 3 and 0, and the driver should return "03.00". The ODBC Driver Manager will not modify the return value of SQLGetInfo(SQL_DRIVER_ODBC_VER) to maintain backward compatibility for existing applications. The driver specifies which value will be returned. However, a driver that supports C data type extensibility must return 3.8 (or higher) when an application calls **SQLSetEnvAttr** to set SQL_ATTR_ODBC_VERSION to 3.8. For more information, see C Data Types in ODBC. |

## Scenarios
- `get_info_classification` - after the run's connect succeeds, `SQLGetInfo(dbc, SQL_DRIVER_ODBC_VER = 77)` through `odbc32.dll` returns the exact character text `"03.50"`; proves the DM classified flex-odbc as ODBC 3.x and is answering from its cached classification, not calling the driver. (The SQL Server capture's `"03.52"` is that driver's value and is never the host expectation.)
- `bind_col_timestamp` - `SQLBindCol(stmt, 4, SQL_C_TYPE_TIMESTAMP = 93, 16-byte buffer, indicator)` on the `customer_types` query returns `SQL_SUCCESS`, and `SQLFetch` fills an `SQL_TIMESTAMP_STRUCT` matching the baseline `created_at` of the first row; under 2.x the DM rewrote 93 to 11 and the driver returned `HY003` (`"Invalid application buffer type: C type 11"`), so success proves the DM passed 93 through.
- `exec_direct_retest` - the existing ANSI `SQLExecDirect` and `SQLExecDirectW` query cases run on the same connection after `get_info_classification`; if `SQLExecDirect` faulted before the driver as it did on 2026-12-02, the process would die inside `odbc32.dll` and the run would fail.

## Expected outcomes
| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `SQLGetInfo(dbc, SQL_DRIVER_ODBC_VER = 77, BufferLength 12)` | SQL_SUCCESS | none | ANSI text equals `"03.50"` exactly; print a `PASS` line carrying the observed value |
| `SQLBindCol(stmt, 4, SQL_C_TYPE_TIMESTAMP = 93, 16, &indicator)` | SQL_SUCCESS | none | `SQL_SUCCESS`; any `HY003` is a `FAIL` (the 2.x rewrite) |
| `SQLFetch(stmt)` | SQL_SUCCESS | none | `year = 2023`, `month = 1`, `day = 15`, `hour = 10`, `minute = 30`, `second = 0`, `fraction = 0`; indicator `16` |
| ANSI `SQLExecDirect(case)` | SQL_SUCCESS | none | rows equal the case's baseline rows |
| `SQLExecDirectW(case)` | SQL_SUCCESS | none | rows equal the case's baseline rows |

The `customer_types` first row baseline is
`["1","Alice","US","2023-01-15 10:30:00.000","5000.00","1","4.5"]`; column 4 is
`created_at`, so the timestamp struct is the checked value.

## Replay plan
- `DriverApi` methods needed: none. These checks live in the opt-in
  `--dm --dsn <name>` run only; there is no `ScenarioDefinition`, no
  `tools/sqlserver-baseline` change, and no new `function_baseline_replay`
  call.
- Replay test location and scenario filter: not applicable. The code is
  `test-harness/src/dm.rs` (classification) and `test-harness/src/dm/query.rs`
  (timestamp binding); the hermetic
  `cargo test -p flex-odbc-test-harness -- --test-threads=1` must stay green
  and unchanged.
- `PENDING_REPLAY` entries this spec adds or removes (with reasons): none.
- Assertions: `step_matches` is not involved. The DM run must print
  `PASS  SQLGetInfo(SQL_DRIVER_ODBC_VER) = 03.50` (the exact value),
  `PASS  query (timestamp binding)`, and the existing
  `PASS  query ...` lines. A `FAIL` or a process death inside `odbc32.dll`
  fails the run; `scripts/test-dm.ps1 -RequireRun` also fails a `SKIP` or a run
  with no `PASS` line.
- Outcome for every scenario: all three are DM-tier-only. They are neither
  `flex`/`portable` replay scenarios nor capture-only scenarios, so they add
  no golden or `PENDING_REPLAY` entry; the existing DM query coverage already
  replays green in the provisioned `dm-tier` job.

## What the coder must change

`test-harness/src/dm.rs`:
- Add
  `type GetInfoFn = unsafe extern "system" fn(SQLHANDLE, SQLUSMALLINT, SQLPOINTER, SQLSMALLINT, *mut SQLSMALLINT) -> SQLRETURN;`,
  resolve `SQLGetInfo`, store it on `DriverManager`, and add a
  `pub fn get_info(&self, dbc: SQLHANDLE, info_type: SQLUSMALLINT, buffer: &mut [u8], length: &mut SQLSMALLINT) -> SQLRETURN`
  wrapper.
- In `run`, after `PASS  SQLConnectW` and before `query::run_coverage`, call
  `SQLGetInfo(dbc, SQL_DRIVER_ODBC_VER, 12-byte buffer, &mut length)`. Require
  `SQL_SUCCESS`; decode the ANSI text (`flex_odbc::platform::decode_ansi`),
  trim at the NUL, require the exact value `"03.50"`, and print
  `PASS  SQLGetInfo(SQL_DRIVER_ODBC_VER) = 03.50`. Any other value or a
  non-success return is `FAIL ...` with the DBC diagnostic. Use the existing
  `SQL_DRIVER_ODBC_VER` constant (`flex_odbc::odbc::SQL_DRIVER_ODBC_VER`).
- The run opens with `SQLConnectW` today. The deferred evidence names
  `SQLDriverConnectW` in the scratch demo; the DM's classification comes from
  its pre-connect probe on the allocated DBC, and the provisioned tier has
  been 3.x on this connect path since PR #194, so the check attaches to the
  existing connect and does not change it.

`test-harness/src/dm/query.rs`:
- Add `check_timestamp_binding(manager, dbc, case)` for the `customer_types`
  case and call it from `run_coverage` after `check_mixed_binding`, printing
  `PASS  query (timestamp binding)`.
- It allocates a statement, executes the case's SQL with the ANSI
  `SQLExecDirect`, calls
  `SQLBindCol(handle, 4, SQL_C_TYPE_TIMESTAMP, struct, 16, &mut indicator)`,
  and requires `SQL_SUCCESS`. Then `SQLFetch` must be `SQL_SUCCESS` (a
  `SQL_NO_DATA` first fetch is a `FAIL`), the indicator must be `16`, and the
  decoded `#[repr(C)]` struct must be
  `{ year: i16, month: u16, day: u16, hour: u16, minute: u16, second: u16, fraction: u32 }`
  equal to `(2023, 1, 15, 10, 30, 0, 0)`. Do not disturb the existing
  mixed-binding read of `created_at` through `SQLGetData`.
- Import `SQL_C_TYPE_TIMESTAMP` from `flex_odbc::odbc::convert::types`; the
  SDK's `TimestampStruct` is private, so declare a local `#[repr(C)]` struct.

No new CLI flag, no `test-harness/src/main.rs` change, no provisioning or
`scripts/test-dm.ps1` change, and no scenario, `REQUIRED_SCENARIOS`,
`PENDING_REPLAY`, baseline, mock-sidecar, or `test-data` change.

`scripts/build-sdk.ps1` (coder change, not this fixture): register
`DriverODBCVer "03.50"` on the staged driver key so the installed registration
mirrors the host's `SQL_DRIVER_ODBC_VER` answer.

## Local blocker and confirming run

This session is medium integrity, so `scripts/test-dm.ps1 -Provision` cannot
write the HKLM driver key; no cdb/procdump is on PATH; and registry reads and
out-of-repo paths are permission-blocked. The permission layer also refused
the unprovisioned run: `.\scripts\test-dm.ps1` returned "This PowerShell
command contains multiple operations. The following part requires approval:
.\scripts\test-dm.ps1", and `pwsh -File ./scripts/test-dm.ps1` returned
"Command spawns a nested PowerShell process which cannot be validated". The
skip contract is therefore verified statically against `scripts/test-dm.ps1`:
`Test-StagedSetup` runs first and prints `SKIP:` / exits 0 when the staged DLLs
are absent; lines 254-268 skip on a missing HKLM driver key, `ODBC Drivers`
value, or HKCU DSN; `-Provision` on a non-elevated shell is `FAIL`; and
`-RequireRun` turns every `SKIP:` and any run without a `PASS` line into
`FAIL`/exit 1. Do not attempt elevation.

The confirming run is the pull request's provisioned `dm-tier` CI job, the
acceptance precedent in `docs/test-specs/phase-6/dm-ci.md`: a GitHub-hosted
elevated `windows-latest` runner runs
`.\scripts\test-dm.ps1 -Provision -RequireRun -VerifyCleanup`. That job is the
only place checks 1-3 execute end to end. The coder's local gate is
`cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`.\scripts\test.ps1` (hermetic, DM-free).

## Conflicts / pending

- Task wording says "after `SQLDriverConnectW` succeeds"; the harness run opens
  with `SQLConnectW` (`test-harness/src/dm.rs:968`). This is not a behavior
  conflict: the DM classifies from the pre-connect
  `SQLGetInfo(SQL_DRIVER_ODBC_VER)` probe, and the provisioned tier has been
  3.x on the `SQLConnectW` path since PR #194. Check 1 attaches to the existing
  connect; switching the run to `SQLDriverConnectW` is a separate connect-path
  change outside this fixture.
- The reference is silent on the DM's classification and thunking. No
  reference claim is made for them; the evidence is the deferred item, PR #194,
  and the `dm-tier` observations. The classification value itself is host-owned:
  the SQL Server capture's `"03.52"` is never the host expectation, and the
  host's ODBC 3.5 answer is `"03.50"`.
- This spec does not assert a cause for the old fault unless a native stack is
  available. The accepted outcomes are: (a) no fault reproduces, the
  classification and the 93 passthrough are pinned by checks 1-2 and
  `SQLExecDirect`/`SQLExecDirectW` complete; or (b) a fault reproduces, the run
  fails with the repro and the process dies inside `odbc32.dll`, in which case
  the task records the blocker and does not relax any reference-faithful rule.
  It never widens the pre-connect `SQLGetInfo` answer or the skip set to make
  the run pass.

### Proposed `docs/deferred.md` resolution (the architect owns the file)

Resolution for the item "The DM's 3.x path faults at SQLExecDirect before the
driver is entered — open". Write it only after the confirming `dm-tier` run,
substituting the PR number, date, and observed result:

```
### 2026-12-02 — The DM's 3.x path faults at SQLExecDirect before the driver is entered — resolved (retested through the provisioned DM tier)
- Resolved (2026-12-<dd>): retested on a 3.x-classified connection in the
  provisioned `dm-tier` run (PR #<n>), the confirming run per
  `docs/test-specs/phase-6/dm-ci.md`. `SQLGetInfo(SQL_DRIVER_ODBC_VER)` through
  `odbc32.dll` reports the exact value `"03.50"`,
  `SQLBindCol(SQL_C_TYPE_TIMESTAMP = 93)`
  reaches the driver unchanged (the 2.x rewrite to 11 and `HY003` no longer
  occur), and the ANSI `SQLExecDirect` and `SQLExecDirectW` query cases complete
  without the pre-driver access violation. The classification is pinned by
  `docs/test-specs/phase-6/dm-3x-classification.md`. No driver behavior or
  reference rule was relaxed: the pre-connect host-owned `SQLGetInfo` answer
  (PR #194) remains the DM-required deviation, and forwarded info still
  requires an open connection.
```

Add to the earlier item "The DM classifies flex-odbc as ODBC 2.x ... —
resolved (pre-connect classification)", replacing its "Needed later: re-run the
DM tier and confirm SQL_C_TYPE_TIMESTAMP reaches the driver as 93" line:

```
- Confirmed by the provisioned `dm-tier` run (PR #<n>): `SQL_C_TYPE_TIMESTAMP`
  reaches the driver as 93; see the resolved 3.x-path item below.
```

If the confirming run instead faults, keep the item open with:

```
- Still open (<date>): the provisioned `dm-tier` run (PR #<n>) faulted at the
  first `SQLExecDirect`; the last `PASS` line and the DM trace boundary
  (`ENTER SQLExecDirect` with no `EXIT`) are recorded, and the native stack
  (cdb or a WER local dump) is still needed to name the missing entrypoint. Do
  not relax any reference rule or widen the pre-connect answer as a workaround.
```
