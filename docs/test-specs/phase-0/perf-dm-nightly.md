# Driver Manager perf nightly: `--dm`, `--dsn`, the machine-tagged DM report, and the nightly CI job (Phase 0)

This spec covers queued task `0-perf-dm`. It extends `tools/perf`
(`flex-odbc-perf`, built by `0-perf-core` / `perf-local.md`, extended by
`0-perf-mock` / `perf-mock.md` and `java-sidecar-perf-target`) with the Driver
Manager transport: load `odbc32.dll` in the tool's own process, drive the same
workload through the DM, and publish a machine-tagged report carrying the DM
version and driver registration. It also adds the nightly, non-required CI job
that runs the mock target and the Java/H2 sidecar target over the DM and
uploads the reports.

`perf-mock-phases` (2026-12-24) revised the living contract references in this
spec: the mock target now has 28 phases (renamed scan page phases, new
steady-state, block-cursor, and P9 phases) and the `Transport` trait carries
`set_stmt_attr`, `fetch_scroll`, and `bind_parameter`. The checked-in DM
baselines `tools/perf/baselines/mock-dm.json` (28 phases) and
`tools/perf/baselines/java-h2-dm.json` (12 phases) were refreshed from the
2026-12-24 nightly artifact (`perf-dm-baseline-refresh`), so
`report::dm_baselines_are_valid` requires the exact `mock::PHASES` /
`sidecar::PHASES` order and the nightly DM compare compares every phase.

This is a **tooling fixture**, not an ODBC function capture. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
`test-data/expected/` baseline, and no `PENDING_REPLAY` work. The tester
artifacts are exactly this spec, the ADR 0016 amendment, and one
`docs/archive/deferred.md` entry. The coder implements the crate, `scripts/perf.ps1`,
and `.github/workflows/perf-benchmark.yml`. Nothing under `sdk/`, `proto/`,
`test-harness/`, `samples/`, `test-data/`, or `tools/sqlserver-baseline/`
changes, and no existing required check name changes.

## Scope

In scope:

- `--dm` as a third transport alongside `--library` and `--dll PATH`, valid
  with `--target mock` and `--target sidecar`;
- the new `--dsn NAME` flag (required with `--dm`, forbidden otherwise) and the
  `DSN=<dsn>;` connection text;
- the in-process Driver Manager transport in the tool: `libloading` against
  `odbc32.dll`, resolving the same ODBC entrypoint subset the workload drives;
  the `Transport` trait, the 28 mock phases (as revised by `perf-mock-phases`,
  including `set_stmt_attr`, `fetch_scroll`, and `bind_parameter`), and the 12
  sidecar phases are unchanged;
- the test-trust seam: mint the fixture certificate and install it into the
  DLL named by `FLEX_ODBC_DLL` through
  `flex_odbc_test_support::DllTrustRootsGuard::for_environment`, while the
  driver configuration keeps using `DriverConfigFixture`;
- the report additions: top-level `transport: "dm"` and the machine-tag members
  `transport`, `dm_version`, and `driver_registered`;
- the comparison-fence extension for the DM tag;
- the `scripts/perf.ps1` additions `-Target mock`, `-Dm`, `-Dll`, `-Dsn`,
  `-DriverName`, `-Provision`, and `-VerifyCleanup`, with DM driver and DSN
  provisioning in the shared `scripts/dm-provisioning.ps1`;
- the nightly CI job `Performance benchmark (nightly)` in
  `.github/workflows/perf-benchmark.yml`;
- the tests and acceptance commands below.

Out of scope: any change to the SDK, the proto, the mock sidecar, the harness,
the samples, or the SQL Server baseline tooling; a checked-in DM performance
baseline and `-Enforce`/gating of DM numbers (added by the 2026-12-16 addendum);
any branch-protection or required check change; any new crate or native
dependency; any ODBC entrypoint or SQLSTATE behavior; Linux/unixODBC.

## Normative sources

- The architect's settled contract for this task (the CLI, transport, trust
  seam, machine tag, fence, script, and CI decisions reproduced below).
- `docs/adr/0016-performance-benchmarking.md` as amended by this task: §1
  (targets and transports are orthogonal), §2 (the `--dm` transport), §4 (the
  machine tag records the DM version and registration; a mismatch is a report),
  §5 (the nightly row is now built; the job is non-required and report-only
  until promoted), §6 (no new dependency; the crate stays outside the default
  gate), §7 (provisioning and the `libloading` Driver Manager).
- `docs/test-specs/phase-0/perf-local.md`: the crate, CLI, report schema,
  machine tag, percentiles, comparison, and exit-code conventions. Where this
  spec is silent, `perf-local.md` governs.
- `docs/test-specs/phase-0/perf-mock.md`: the mock target, the `Transport`
  trait, the `DriverConfigFixture` and `DllTrustRootsGuard` seams, the 28
  phases, and the report additions this task extends.
- `docs/test-specs/phase-0/java-sidecar-perf-target.md`: the sidecar target,
  the reference-digest reuse pattern, and the per-scenario replay-plan shape.
- `scripts/test-dm.ps1`: the HKLM/HKCU provisioning model (driver subkey,
  `ODBC Drivers` value, `ODBC Data Sources` value, user DSN key, and removal of
  exactly what the invocation created).
- `.github/workflows/ci.yml` and `.github/workflows/perf-benchmark.yml`: the
  existing schedule, the `changes` output, the build/test/cmake conventions,
  the admin assertion, and the DM tier's provisioning pattern.
- `crates/flex-odbc-test-support/src/test_trust.rs` (`DllTrustRootsGuard`,
  `DLL_ENV = "FLEX_ODBC_DLL"`) and `.../driver_config.rs`
  (`DriverConfigFixture`, `FLEX_ODBC_ODBCINST_ROOT`,
  `FLEX_ODBC_ODBCINI_ROOT`).
- `.claude/rules/odbc-behavior.md`: the host-local behavior of every entrypoint
  the benchmark drives.

This task adds no ODBC entrypoint, return code, or SQLSTATE. The reference
digests below are reused verbatim from `perf-mock.md` (the timed calls are the
same) so the coder does not fetch them; they decide the timed calls'
happy-path returns. Every timed call is `SQL_SUCCESS`; the benchmark never
times an error path. There is no SQL Server capture.

## Reference digests

Reused verbatim from `docs/test-specs/phase-0/perf-mock.md`; fetched once there.
Do not paraphrase.

URLs:

- [SQLGetData Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
- [SQLExecDirect Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17) (the reference defines no separate `SQLExecDirectW` page; the wide form shares this Returns/SQLSTATE)
- [SQLFetch Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
- [SQLBindCol Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
- [SQLGetInfo Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17) (the reference defines no separate `SQLGetInfoW` page; the wide form shares this Returns/SQLSTATE and adds the `BufferLength` even rule below)
- [SQLTables Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17)

### SQLGetData

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (the rows this benchmark relies on)

When **SQLGetData** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. |
| 24000 | Invalid cursor state | The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. |
| HY003 | Program type out of range | The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. |

#### Argument rules

*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.
*TargetValuePtr* cannot be NULL.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. The
driver uses *BufferLength* to avoid writing past the end of the
\**TargetValuePtr* buffer when returning variable-length data. When the driver
returns fixed-length data, such as an integer or a date structure, the driver
ignores *BufferLength* and assumes the buffer is large enough to hold the data.

*StrLen_or_IndPtr* [Output] Pointer to the buffer in which to return the length
or indicator value. If this is a null pointer, no length or indicator value is
returned. This returns an error when the data being fetched is NULL.

### SQLExecDirect / SQLExecDirectW

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

#### SQLSTATE (compact: the success-path rows the benchmark's setup relies on)

When **SQLExecDirect** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for an input/output or output parameter resulted in the truncation of nonblank character or non-NULL binary data. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL_NTS. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL statement to be executed.

*TextLength* [Input] Length of \**StatementText* in characters.

The wide form (`SQLExecDirectW`) shares the Returns and SQLSTATE behavior; its
*StatementText* is UTF-16LE and *TextLength* counts `SQLWCHAR` units. The
benchmark passes ASCII SQL, so no wide result matrix is involved.

### SQLFetch

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLFetch** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

### SQLBindCol

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success-path rows relied on)

When **SQLBindCol** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*ColumnNumber* [Input] Number of the result set column to bind. Columns are
numbered in increasing column order starting at 0, where column 0 is the
bookmark column. If bookmarks are not used - that is, the
SQL_ATTR_USE_BOOKMARKS statement attribute is set to SQL_UB_OFF - then column
numbers start at 1.

*TargetValuePtr* [Deferred Input/Output] Pointer to the data buffer to bind to
the column. If *TargetValuePtr* is a null pointer, the driver unbinds the data
buffer for the column.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. When
the driver returns fixed-length data, such as an integer or a date structure,
the driver ignores *BufferLength* and assumes the buffer is large enough to
hold the data.

*StrLen_or_IndPtr* [Deferred Input/Output] Pointer to the length/indicator
buffer to bind to the column.

### SQLGetInfo / SQLGetInfoW

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success-path and Unicode-even rows relied on)

When **SQLGetInfo** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_DBC and a *Handle* of *ConnectionHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | The buffer \**InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \**StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and *\*InfoValuePtr* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*InfoValuePtr* [Output] Pointer to a buffer in which to return the information.
If *InfoValuePtr* is NULL, *StringLengthPtr* will still return the total number
of bytes (excluding the null-termination character for character data)
available to return in the buffer pointed to by *InfoValuePtr*.

*BufferLength* [Input] Length of the \**InfoValuePtr* buffer. If
\*InfoValuePtr* is a Unicode string (when calling **SQLGetInfoW**), the
*BufferLength* argument must be an even number; if not, SQLSTATE HY090 (Invalid
string or buffer length) is returned.

*StringLengthPtr* [Output] Pointer to a buffer in which to return the total
number of bytes (excluding the null-termination character for character data)
available to return in \**InfoValuePtr*.

### SQLTables

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLTables** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| HY090 | Invalid string or buffer length | (DM) The value of one of the length arguments was less than 0 but not equal to SQL_NTS. |
| HYC00 | Optional feature not implemented | A catalog was specified, and the driver or data source does not support catalogs. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |

#### Argument rules

*CatalogName* [Input] Catalog name. A null pointer is unconstrained (the
length is ignored); this host forwards a null filter as unconstrained.

*NameLength1* [Input] Length in characters of \**CatalogName*.

*SchemaName* [Input] String search pattern for schema names.

*NameLength2* [Input] Length in characters of \**SchemaName*.

*TableName* [Input] String search pattern for table names.

*NameLength3* [Input] Length in characters of \**TableName*.

*TableType* [Input] List of table types to match, comma-separated.

*NameLength4* [Input] Length in characters of \**TableType*.

The benchmark passes all four filters as null pointers with `SQL_NTS`, so the
reply is the unconstrained catalog.

The `--dm` setup's `SQLDriverConnect` is not a timed call; its happy path is
`SQL_SUCCESS` (as in `perf-mock.md`'s setup contract) and a DM error aborts the
run (exit 1, no report) before any sample. No separate reference digest is
needed for it.

## Crate and dependency contract

`tools/perf` stays a workspace member excluded from the default gate
(`scripts/gate.ps1` and both `cargo test --workspace` invocations in
`scripts/test.ps1` already pass `--exclude flex-odbc-perf`; the coder does not
edit the gate scripts). `cargo fmt --all -- --check` still checks the crate, and
the crate is built and tested explicitly.

No new crate and no native dependency. `odbc32.dll` is loaded through the
existing `libloading` dependency, not an `odbc32` crate, and the SDK never
imports the Driver Manager. `tools/perf/Cargo.toml` changes only the
`windows-sys` feature list; the three existing features stay and two are added:

```toml
[target.'cfg(windows)'.dependencies]
libloading.workspace = true
windows-sys = { workspace = true, features = [
    "Win32_Foundation",
    "Win32_System_LibraryLoader",
    "Win32_System_SystemInformation",
    "Win32_System_Registry",          # dm_version + driver_registered
    "Win32_Storage_FileSystem",       # GetFileVersionInfoSizeW/GetFileVersionInfoW/VerQueryValueW
] }
```

Suggested (not mandated) module layout: `src/dm/mod.rs` (the run, mirroring
`src/mock/mod.rs`), `src/dm/client.rs` (the `Dm` `Transport` implementation and
the `odbc32.dll` entrypoint resolution), and `src/dm/registry.rs` (`dm_version`
and `driver_registered`). The existing `src/mock/client.rs` `Transport` trait is
reused (extended by `perf-mock-phases` with `set_stmt_attr`, `fetch_scroll`,
and `bind_parameter`); the workload's one `driver_connect` setup helper takes
the connection text so the 28/12 phase sequences stay transport-agnostic.

## CLI contract

```text
flex-odbc-perf --local [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce] [--require-match]

flex-odbc-perf --target mock (--library | --dll PATH | --dm --dsn NAME)
               [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce] [--require-match]
               [--scan-rows N] [--environments N]

flex-odbc-perf --target sidecar --sidecar "<COMMAND>"
               (--library | --dll PATH | --dm --dsn NAME)
               [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce] [--require-match]
               [--environments N]
```

- `--dm` is a transport choice alongside `--library` and `--dll PATH`. Exactly
  one transport is required with `--target mock` or `--target sidecar`;
  neither, or more than one (including `--dm` plus either other), is a usage
  error naming the transport flags.
- `--dm` is valid with `--target mock` and `--target sidecar`; with `--local`
  it is a usage error naming `--dm`.
- `--dsn NAME` is required with `--dm` and forbidden with `--local`,
  `--library`, and `--dll PATH` (a usage error naming `--dsn`). A duplicate
  `--dsn`, a missing value, or an empty/whitespace-only value is a usage error
  naming `--dsn`. Any `--dsn` supplied without `--dm` is a usage error naming
  `--dsn`.
- `--dm` counts as the one transport; `--dsn` does not.
- Validation order is deterministic: the `--local` gate checks `--target`,
  `--library`, `--dll`, `--dm`, `--dsn`, `--sidecar`, `--scan-rows`, and
  `--environments` in that order, then the force/compare rule; the
  mock/sidecar path checks `--dsn` (requires `--dm`), the target-specific
  `--sidecar`/`--scan-rows` rules, and then the exactly-one-transport rule.
- The mock/sidecar usage errors of `perf-mock.md` and
  `java-sidecar-perf-target.md` are unchanged: `--sidecar` is required with
  `--target sidecar` and forbidden with `--local`/`--target mock`;
  `--scan-rows` is mock-only; `--environments` is mock/sidecar-only;
  `--target` accepts only `mock` and `sidecar`.
- Defaults are unchanged: `--iterations 30`, `--warmup 5`,
  `--scan-rows 1000000`, `--environments 4`, `--out` absent means stdout.
- `--out`, `--compare`, and `--enforce` behave exactly as in `perf-local.md`;
  `--require-match` (requires `--compare`) turns a machine-tag mismatch into
  exit `4`; exit codes are `0` success (including a report-only regression and
  a machine-tag mismatch without `--require-match`), `2` usage error, `3` an
  enforced regression, `4` a machine-tag mismatch under `--require-match`, `1`
  any other runtime failure.
- `--help`/`-h` exits 0, prints the two benchmark forms including
  `--dm --dsn NAME`, and omits `--serve`.
- A usage error writes a message naming the flag and the reason to stderr,
  writes nothing to stdout, writes no report, and exits 2.
- Parsed options gain the optional DSN; the report's transport name for `--dm`
  is `"dm"`.

## Transport contract

`--dm` loads `odbc32.dll` with `libloading` in the tool's own process and
resolves the same entrypoint subset the `Transport` trait drives:
`SQLAllocHandle`, `SQLFreeHandle`, `SQLSetEnvAttr`, `SQLDriverConnect`,
`SQLDisconnect`, `SQLPrepare`, `SQLExecute`, `SQLExecDirect`,
`SQLExecDirectW`, `SQLFetch`, `SQLGetData`, `SQLBindCol`, `SQLTables`,
`SQLGetInfo`, `SQLGetInfoW`, `SQLFreeStmt`, `SQLSetStmtAttr`, `SQLFetchScroll`,
and `SQLBindParameter`. Each `Transport` method
forwards to the DM export with the same C ABI; a missing export is a runtime
error (exit 1, no report).

The trait (as extended by `perf-mock-phases` with `set_stmt_attr`,
`fetch_scroll`, and `bind_parameter`), the 28 mock phases, the 12 sidecar
phases, their reset sequences,
and the `--environments` parallel phase are unchanged; the sidecar target's
`Transport` implementation may return a runtime error for the three new
methods because no sidecar phase calls them, and the `Dll` export table
resolves them by name; the host-side calibrator
phase makes no driver call, so it is transport-agnostic. The only per-transport
difference is the connection text: `DSN=<dsn>;` for `--dm`, `DSN=mock;` for
`--library`/`--dll`, both with `SQL_DRIVER_NOPROMPT`. The sidecar target still
spawns its own `--sidecar` command with `GrpcCommandServer`; the DM only
delivers the connection to the in-process driver.

The DM's version is read from the loaded `odbc32.dll` file (see the report
schema). The DM needs a real driver registration and DSN in
`HKLM\SOFTWARE\ODBC\ODBCINST.INI` and `HKCU\SOFTWARE\ODBC\ODBC.INI`; those are
the script's `-Provision` responsibility, never the tool's. A missing
registration or DSN is the DM's `SQLDriverConnect` error, which aborts the run
with a stderr message and exit 1.

## Test trust seam

With `--dm`, before starting the sidecar child the tool requires
`FLEX_ODBC_DLL` to be set and non-empty; an unset or empty value exits 1 with a
stderr message naming `FLEX_ODBC_DLL`, writes no report, and spawns no sidecar.
After `GrpcCommandServer` mints the certificate and before any phase, the tool
installs it into the DLL named by `FLEX_ODBC_DLL` with
`DllTrustRootsGuard::for_environment(&certificate)` and holds the guard for the
run. The registered driver DLL must be the `test-trust-roots` build; a DLL
without the ADR 0008 decision 11 seam fails with `test trust seam absent`
(exit 1, no report). The script sets `FLEX_ODBC_DLL` and writes the same
absolute DLL path as the registered `Driver` value, so the DM loads the module
whose roots the guard set.

Driver configuration keeps using `DriverConfigFixture`, unchanged:

- `DriverConfigFixture::new()`, then `set("ProtocolType", "protobuf")`,
  `set("TransportEndpoint", server.endpoint())`,
  `set("TransportTlsServerName", "localhost")`, and
  `set("TransportTokenFile", server.token_path())`;
- the fixture points `FLEX_ODBC_ODBCINST_ROOT` at its throwaway HKCU base with
  a `flex-odbc` subkey and `FLEX_ODBC_ODBCINI_ROOT` at a fresh empty root. The
  in-process DM-loaded driver honors both overrides: its DSN lookup finds no
  entry in the empty INI root and falls back to the `flex-odbc` subkey under
  the ODBCINST override, so the real driver name (default `flex-odbc-perf`)
  may differ from the fixture's configuration subkey.

The real DM registration is separate: the DM resolves `DSN=<dsn>` and the DSN's
driver name through the real HKCU/HKLM ODBC keys and loads the DLL path the
script registered. The `driver_registered` machine-tag field reads those real
keys, not the fixture override.

## Driver Manager provisioning (`scripts/perf.ps1 -Provision`)

The shared `scripts/dm-provisioning.ps1` helper (also used by
`scripts/test-dm.ps1`) owns the registration. The script's defaults avoid the DM
tier's `flex-odbc` driver and `flex-odbc Test` DSN so the two never collide.

- `-Provision` requires `-Dm` (otherwise usage error, exit 2), an elevated
  64-bit PowerShell (otherwise exit 1 naming elevation), a non-empty
  `-DriverName` and `-Dsn` that are valid as a driver/DSN name (otherwise
  usage error, exit 2), and an existing `-Dll` file resolved to an absolute
  path (otherwise exit 1 naming the path).
- It refuses (exit 1, no modification) when it did not create the resources:
  the `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>` key exists, the
  `ODBC Drivers` value `<DriverName>` exists, the
  `HKCU\SOFTWARE\ODBC\ODBC.INI\<Dsn>` key exists, or the
  `ODBC Data Sources` value `<Dsn>` exists.
- It writes, only when missing: the HKLM driver key
  `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>` with `Driver` = the absolute
  `-Dll` path (REG_SZ); the HKLM `ODBCINST.INI\ODBC Drivers` value
  `<DriverName>` = `Installed`; the HKCU
  `ODBC.INI\ODBC Data Sources` value `<Dsn>` = `<DriverName>`; and the HKCU
  `ODBC.INI\<Dsn>` key with `DSN` = `<Dsn>` and `Driver` = `<DriverName>`.
  It writes no endpoint, token, TLS, `Setup`, or `SetupSchema` values; the
  in-process driver reads those from `DriverConfigFixture`.
- It tracks every key and value it created, removes exactly those in `finally`
  (deepest first, and a parent key only when this run created it and it is now
  empty), and never removes a resource that existed before the run.
- `-VerifyCleanup` requires `-Dm` (otherwise usage error, exit 2) and, after
  the removal, asserts that none of the tracked resources remains (exit 1 with
  a message naming the survivor). Without `-Provision` it is a no-op because
  the invocation created nothing.
- The run's exit code (including an enforced `3` or a runtime `1`) propagates;
  cleanup does not mask it.

## Report schema

`perf-local.md`'s schema is extended; `schema` stays `1` and the per-phase shape
is unchanged (`name`, `samples`, `p50_ns`, `p95_ns`, `p99_ns`,
`throughput_per_sec`). A `--dm` run keeps the target's `mode` (`"mock"` or
`"sidecar"`), `target`, `sidecar` (sidecar target only), and `phases` shape.

Top level (all required): `schema` (integer, `1`), `mode` (`"mock"` or
`"sidecar"`), `target` (`"mock"` or `"sidecar"`), `transport` (`"dm"` for this
task; `"library"`/`"dll"` unchanged), `generated_at` (RFC3339 UTC),
`iterations` (integer), `warmup` (integer), `cargo_profile`, `machine_tag`
(object), `phases` (array). Only a sidecar target carries `sidecar`. With
`--compare` only: `comparison` and, when a comparison re-ran regressed phases,
the optional `retry` object (`perf-local.md`).

`machine_tag` keeps the eight `perf-local.md` keys, the `target`/`transport`
members, and the `sidecar` member for a sidecar target, and adds two optional
members serialized only when present:

| Key | Type | DM source |
| --- | --- | --- |
| `transport` | string | `"dm"` |
| `dm_version` | string | the loaded `odbc32.dll` file version as `a.b.c.d` (for example `10.0.19041.1`); the literal `unknown` when unavailable |
| `driver_registered` | boolean | true when the HKCU DSN key resolves through the HKLM ODBCINST.INI keys to a driver DLL |

- `dm_version` is read from the loaded `odbc32.dll` module (its
  `GetModuleFileNameW` path) through `GetFileVersionInfoSizeW`,
  `GetFileVersionInfoW`, and `VerQueryValueW`; the fixed file info
  `dwFileVersionMS`/`dwFileVersionLS` format as `major.minor.build.revision`.
  A missing file, an absent `VS_FIXEDFILEINFO`, or a bad signature yields
  `unknown`.
- `driver_registered` resolves `HKCU\SOFTWARE\ODBC\ODBC.INI\<dsn>`: a
  `Driver` value that is an existing `.dll` path is true; otherwise the value
  names a driver key under `HKLM\SOFTWARE\ODBC\ODBCINST.INI` whose `Driver`
  value is an existing `.dll` path (true). An absent DSN key, an absent
  `Driver` value, an unregistered driver name, and a missing DLL file are
  false. This reads the real ODBC keys, not the `DriverConfigFixture`
  overrides.
- `--local` and `--library`/`--dll` reports are unchanged: no `dm_version`, no
  `driver_registered`, and `transport` is absent (local) or
  `"library"`/`"dll"`.

Full example (`--target mock --dm --dsn "flex-odbc-perf Test" --iterations 3
--warmup 1`; values illustrative, the full 28-phase list is `perf-mock.md`'s):

```json
{
  "schema": 1,
  "mode": "mock",
  "target": "mock",
  "transport": "dm",
  "generated_at": "2026-12-13T14:05:09Z",
  "iterations": 3,
  "warmup": 1,
  "cargo_profile": "debug",
  "machine_tag": {
    "os": "windows",
    "os_build": "22631",
    "arch": "x86_64",
    "cpu": "Intel64 Family 6 Model 154 Stepping 3, GenuineIntel",
    "logical_cores": 20,
    "ram_bytes": 34359738368,
    "rustc": "rustc 1.100.1 (f9d1c9b0f 2025-11-14)",
    "cargo_profile": "debug",
    "target": "mock",
    "transport": "dm",
    "dm_version": "10.0.19041.1",
    "driver_registered": true
  },
  "phases": [
    { "name": "mock.env.handshake", "samples": 3, "p50_ns": 2410000.0, "p95_ns": 3100000.0, "p99_ns": 3200000.0, "throughput_per_sec": 414937.8 },
    { "name": "mock.connect", "samples": 3, "p50_ns": 840000.0, "p95_ns": 900000.0, "p99_ns": 910000.0, "throughput_per_sec": 1190476.2 }
  ]
}
```

`phases` is ordered exactly as the target's phase table (28 mock / 12
sidecar), `samples == iterations` for every iteration-counted phase (22 of the
28 mock phases: all but the four scan phases and the two LOB phases), and every
recorded sample is kept.
Write the report with a trailing newline.

### Machine-tag matching and `comparison`

`perf-local.md`'s matching rules apply with the extended fence: `matched` is
true only when every key the baseline `machine_tag` records equals the current
tag's value **and** every optional key the current tag records is present and
equal in the baseline tag. The required optional-key list becomes
`["target", "transport", "sidecar", "dm_version", "driver_registered"]`. The
four provenance keys — `commit`, `cpu`, `dll_sha256`, and `jar_sha256`
(`ALWAYS_UNMATCHED_TAG_KEYS = ["commit", "cpu", "dll_sha256", "jar_sha256"]`)
— are the exceptions: they are recorded for provenance only and ignored in
**every** comparison (absolute and normalized), regardless of value, presence,
or absence. There is no separate normalized ignore set:
`NORMALIZED_UNMATCHED_TAG_KEYS` and the `normalized` matching parameter are
removed, so an absolute `--local` comparison and a normalized mock or sidecar
comparison use the same tag rule and match every other key symmetrically.

Consequences:

- a DM run matches only a DM baseline whose `target`, `transport`, `dm_version`,
  and `driver_registered` are all equal (and whose `sidecar` command is equal
  for a sidecar target);
- a mock/library, mock/dll, local, or sidecar/library baseline never matches a
  DM run, and a DM baseline never matches those runs;
- a DM baseline with a different `dm_version` or `driver_registered` is a
  mismatch;
- a baseline captured on another CPU model, commit, DLL digest, or JAR digest
  still matches, absolute or normalized;
- a mismatch produces no `comparison.phases` entries and exits 0 even with
  `--enforce`; it is a gate failure only under `--require-match` (exit 4),
  which the nightly job passes (see the addendum).

For `--target mock` and `--target sidecar`, `compare` takes a calibrator
preference list: mock passes `["mock.calibrate.cpu", "mock.env.parallel"]` and
sidecar passes `["sidecar.calibrate.cpu", "sidecar.env.parallel"]`. It picks
the first name present in both the run and the baseline, records it as
`comparison.calibrator`, and divides every compared phase's p95 by `scale`, the
run's calibrator p95 over the baseline's. The chosen calibrator is the scale
and is not itself a compared phase. If no candidate is present in both, it is
an invalid-baseline runtime failure (exit 1), never a gate failure. On a
machine-tag mismatch, `comparison.calibrator` is the first candidate (or absent
for `--local`) and no phases are compared. `--local` passes no calibrator and
stays absolute. `comparison` gains `calibrator` (the chosen phase name, absent
for `--local`) and `scale` (1.0 when absolute).
`commit`, `cpu`, `dll_sha256`, and `jar_sha256` are ignored in every
comparison (`ALWAYS_UNMATCHED_TAG_KEYS`, absolute and normalized alike), so a
baseline captured on another CPU model or against another `commit`,
`dll_sha256`, or `jar_sha256` still matches (a missing or different provenance
key on either side matches); an absolute `--local` comparison uses the same
rule and matches every key outside `ALWAYS_UNMATCHED_TAG_KEYS`.

The new host-side calibration phases are `mock.calibrate.cpu` and
`sidecar.calibrate.cpu`, inserted immediately after `mock.env.parallel` /
`sidecar.env.parallel` in the phase order. Each runs fixed CPU work in the
benchmark process with no driver call, no I/O, and no allocation; it is
deterministic, uses `std::hint::black_box` so the optimizer cannot elide it,
and is measured with the existing `measure()` helper (warmup unrecorded, then
`iterations` recorded samples). Its p95 is in the millisecond range (comparable
to `env.parallel`) so the scale is stable. It is report-only: the chosen
calibrator is excluded from compared phases. The refreshed checked-in DM
baselines carry the new calibrator (`mock.calibrate.cpu` /
`sidecar.calibrate.cpu`), so the nightly normalizes by it; the preference-list
fallback to `env.parallel` remains for a legacy baseline that lacks it.

Each `comparison.phases` entry carries `name`, `baseline_p95_ns`,
`current_p95_ns`, `delta_percent`, `tolerance_percent`, `gated`, and
`regressed`. `gated` is false when the baseline p95 is below the 100 µs gate
floor (`report::GATE_FLOOR_NS`); such a phase is reported but can never set
`regressed`, because at that scale the p95 measures timer granularity and
syscall jitter rather than driver work. With the refreshed DM baselines the
gated set is the mock `connect`, `prepare`, `execute`, `execute.param`,
`fetch.page`, `getdata.small.steady`, `bindcol.small.steady`, `catalog.tables`,
`catalog.tables1000`, `wide.exec_direct`, `columns200.fetch`, `env.parallel`,
`convert.query`, `convert.page`, `scan.getdata.page100`,
`scan.bindcol.page100`, `block.fetch`, `block.fetch_scroll`,
`lob.getdata.page`, and `lob.getdata.call` phases, and the sidecar `connect`,
`prepare`, `execute`, `getdata.row`, `catalog.tables`, `wide.exec_direct`, and
`env.parallel` phases; the handshake, single-row `getdata`/`bindcol`,
`info.dbms`, `wide.info`, per-call scan, and the chosen calibrator phase are
report-only. `env.parallel` is compared and gated (its baseline p95 is above
the floor) and the calibrator phase (`mock.calibrate.cpu` /
`sidecar.calibrate.cpu`) is report-only. The P9, steady-state, and block
phases added by `perf-mock-phases` are now recorded in the refreshed
`mock-dm.json` and gated when their baseline p95 is at or above the floor.

All other comparison behavior (per-phase `delta_percent`, strict `>` tolerance,
zero-or-negative baseline p95 → delta 0, `--enforce` exit 3, `--require-match`
exit 4, the baseline `tolerance_percent` default 200.0 with per-phase
override) is unchanged.

Single-phase retry on regression is `perf-local.md`'s and applies to both DM
targets: when the comparison is matched and a phase regressed, only the
regressed phases are re-run (each on a fresh environment/DBC/connection, up to
`MAX_RETRIES = 3` rounds, 1 s cooldown before each retry unless the test-only
`FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` overrides it, `RETRY_BUDGET = 120s`
total), their samples are replaced, and the comparison is recomputed. The
chosen calibrator (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`, or the
legacy `env.parallel`) is never re-run, so `comparison.scale` stays the
recorded run's. The report carries `retry: { attempts, phases }` when a retry
ran, and stderr prints `flex-odbc-perf: retried N phase(s) in M attempt(s):
<names>`.

## `scripts/perf.ps1`

PowerShell 7, strict mode. The parameter block gains the Driver Manager
parameters, the mock scan bound, and the environment count; the `-Target`
`ValidateSet` is replaced by an explicit value check so an invalid target is a
usage error (exit 2) rather than a parameter-binding error:

```powershell
param(
    [string]$Compare,
    [switch]$Enforce,
    [switch]$RequireMatch,
    [string]$Out,
    [int]$Iterations = 30,
    [int]$Warmup = 5,
    [int]$ScanRows,
    [int]$Environments,
    [switch]$SkipLob,
    [string]$Target = "local",
    [string]$Sidecar = "java -jar samples/java-sample/target/java-sidecar.jar",
    [string]$SampleData,
    [switch]$Dm,
    [string]$Dll,
    [string]$Dsn = "flex-odbc-perf Test",
    [string]$DriverName = "flex-odbc-perf",
    [switch]$Provision,
    [switch]$VerifyCleanup
)
```

- `-Target` accepts `local`, `java/h2`, and `mock`; any other value is a usage
  error naming `-Target`.
- `-Out` default, resolved when not bound:
  `target/perf/local.json` (`local`), `target/perf/java-h2.json`
  (`java/h2`), `target/perf/mock.json` (`mock`); with `-Dm`,
  `target/perf/mock-dm.json` and `target/perf/java-h2-dm.json`. There is no
  DM local form.
- `-SampleData` default `<RepoRoot>/test-data`, exported as
  `$env:FLEX_ODBC_SAMPLE_DATA` only for `-Target java/h2`, including the
  `-Dm` form.
- `-ScanRows` is valid only with `-Target mock` and must be at least 1; either
  misuse is a usage error naming `-ScanRows`. When bound it is passed through
  as `--scan-rows`, bounding the mock scan instead of the tool's 1000000-row
  default.
- `-Environments` is valid only with `-Target mock` or `-Target java/h2` (not
  `local`) and must be at least 1; either misuse is a usage error naming
  `-Environments`. When bound it is passed through as `--environments <N>`;
  otherwise the tool default (4) applies.
- `-SkipLob` is valid only with `-Target mock`; without `-Target mock`, it is a
  usage error naming `-SkipLob`. When bound it is passed through as
  `--skip-lob`, omitting the mock LOB phases.
- `-Dll` with `-Dm` defaults to `target\test-dll\debug\flex_odbc.dll` resolved
  against `$RepoRoot`. It is resolved to an absolute path, assigned to
  `$env:FLEX_ODBC_DLL`, and written as the registered `Driver` value.
- `-Dll` with `-Target mock` without `-Dm` selects the direct-DLL transport:
  the path is resolved against `$RepoRoot` when not rooted and normalized with
  `GetFullPath`, must name an existing file (a missing file is a runtime
  failure, exit 1, naming the resolved path, with no report), is assigned to
  `$env:FLEX_ODBC_DLL`, and is passed as `--dll <path>` instead of `--library`.
- `-Dll` without `-Dm` and without `-Target mock` (i.e. `-Target local` or
  `-Target java/h2`) is a usage error naming `-Dll`. `-Dsn`, `-DriverName`,
  `-Provision`, and `-VerifyCleanup` remain valid only with `-Dm`; each without
  `-Dm` is a usage error naming the parameter.
- Invocations from `$RepoRoot`:
  - `-Target local`: `--local --iterations <N> --warmup <N> --out <Out>`.
  - `-Target mock` without `-Dm`: `--target mock --library ...` when `-Dll` is
    not bound, or `--target mock --dll <Dll> ...` when `-Dll` is bound (with
    `FLEX_ODBC_DLL` exported); plus `--scan-rows <N>` when `-ScanRows` is bound,
    `--environments <N>` when `-Environments` is bound, and `--skip-lob` when
    `-SkipLob` is bound.
  - `-Target mock -Dm`: set `FLEX_ODBC_DLL`; `--target mock --dm --dsn <Dsn>
    ...`; plus `--scan-rows <N>` when `-ScanRows` is bound,
    `--environments <N>` when `-Environments` is bound, and `--skip-lob` when
    `-SkipLob` is bound.
  - `-Target java/h2` without `-Dm`: export sample data;
    `--target sidecar --sidecar "<Sidecar>" --library ...`; plus
    `--environments <N>` when `-Environments` is bound.
  - `-Target java/h2 -Dm`: export sample data; set `FLEX_ODBC_DLL`;
    `--target sidecar --sidecar "<Sidecar>" --dm --dsn <Dsn> ...`; plus
    `--environments <N>` when `-Environments` is bound.
  - `--compare <Compare>` and `--enforce` are appended when supplied;
    `--require-match` is appended with `-RequireMatch`.
  - The cargo fallback is `cargo run --locked -q -p flex-odbc-perf --
    <toolArguments>`; the prebuilt `CARGO_BIN_EXE_flex-odbc-perf` path runs
    that binary directly and fails fast (exit 1 naming the path) when the
    variable is set to a missing file (CI speedup step 1).
- Usage errors (exit 2, stdout empty, stderr names the parameter):
  `-Enforce` without `-Compare`; `-RequireMatch` without `-Compare`;
  `-Iterations < 1`; `-Warmup < 0`;
  `-ScanRows < 1` or `-ScanRows` without `-Target mock`;
  `-Environments < 1` or `-Environments` with `-Target local`;
  `-SkipLob` without `-Target mock`;
  `-Target java/h2` with an empty/whitespace-only `-Sidecar`; `-Dm` with
  `-Target local`; explicitly supplied `-Dll` without `-Dm` and without
  `-Target mock`; explicitly supplied `-Dsn`, `-DriverName`, `-Provision`, or
  `-VerifyCleanup` without `-Dm`; `-Dm` with an empty `-Dsn` or `-DriverName`;
  and an invalid `-Target`.
- Runtime failures (exit 1, stdout empty): a missing `-Dll` file (naming the
  resolved path, with no report); `-Provision` without elevation; `-Provision`
  refusing a pre-existing registration; `-VerifyCleanup` finding a survivor;
  any tool failure.
- Report-only by default; `-Enforce` and `-RequireMatch` stay opt-in. Propagate
  the tool's exit code unchanged (0/3/4/1); a cleanup failure is exit 1.

## CI contract

`.github/workflows/perf-benchmark.yml` holds one new non-required job; no
existing job is renamed, no required check name changes, and branch
protection is untouched. `.github/workflows/ci.yml` keeps its weekly
dependency-scan schedule and its `dependency_scan` guard.

- `perf-benchmark.yml` schedules `- cron: "47 3 * * *"` and offers
  `workflow_dispatch` with the `perf_compare` input.
- `dependency_scan` keeps its `docs_only` guard and additionally runs only on
  push/pull-request or the weekly cron:
  `if: needs.changes.outputs.docs_only != 'true' && (github.event_name != 'schedule' || github.event.schedule == '17 4 * * 1')`.
- New job:

```yaml
  perf_dm_nightly:
    name: Performance benchmark (nightly)
    runs-on: windows-latest
    timeout-minutes: 45
```

  Steps, in order: checkout; install Rust 1.100.1; assert the runner is
  elevated (`WindowsPrincipal.IsInRole(Administrator)`, throwing otherwise,
  mirroring the ABI job); `cargo build -p flex-odbc --features test-trust-roots
  --target-dir target\test-dll`; `cargo build -p flex-odbc-perf`; install Java
  21 (`actions/setup-java`, temurin, maven cache); `mvn -B -q -f
  samples/java-sample/pom.xml package -DskipTests`; run
  `.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup -Iterations
  200 -Out target\perf\mock-dm.json`; run `.\scripts\perf.ps1 -Target java/h2
  -Dm -Provision -VerifyCleanup -Iterations 200 -Out
  target\perf\java-h2-dm.json`. Each perf step redirects the tool's stderr into
  a `target\perf\*-dm.log` (and echoes it into the job log) so the summary is
  captured. 200 iterations put the gated p95 on 190 of 200 samples instead of
  the second-highest of 30; the scan phases ignore `--iterations`.
- An `if: always()` upload step publishes `target/perf/mock-dm.json`,
  `target/perf/java-h2-dm.json`, and `target/perf/*-dm.log` as the
  `perf-dm-reports` artifact (a missing file warns, it does not fail the
  upload).
- The `workflow_dispatch` trigger takes `perf_compare` (enforce); the nightly
  cron always enforces. When enforcing, each perf step
  appends `-Compare tools\perf\baselines\<target>-dm.json -Enforce
  -RequireMatch` and turns exit `3` (regression) or `4` (the runner's machine
  tag does not match) into a named failure, so the scheduled run is red and
  GitHub notifies the user who last modified the cron lines. A matched
  regression re-runs only the regressed phases (up to 3 retries, 1 s cooldown
  unless `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` overrides it, 120 s budget,
  calibrator never re-run) before exit 3. Without
  `perf_compare`, the same job captures a fresh report for a baseline refresh.
- The checked-in baselines `tools/perf/baselines/mock-dm.json` and
  `java-h2-dm.json` carry the machine tag and the tolerance; the four
  provenance keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) are recorded
  but never matched in any comparison, and the comparison is
  normalized by the target's calibrator preference list (`mock.calibrate.cpu`
  then `mock.env.parallel`; `sidecar.calibrate.cpu` then
  `sidecar.env.parallel`). The refreshed DM baselines carry the new calibrator
  (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`), so the nightly normalizes
  by it; the fallback to `env.parallel` remains for a legacy baseline that
  lacks it. `mock-dm.json` carries the 28 mock phases in `mock::PHASES` order
  and `java-h2-dm.json` the 12 sidecar phases in `sidecar::PHASES` order;
  `dm_baselines_are_valid` requires the exact order, and a phase missing from
  either side is a hard failure (exit 1), never a silent skip.
  Promotion to a required check under the ADR 0016 §5 evidence rule stays an
  owner decision.
- The job name is new and non-required; `Driver Manager tier`, `Build`,
  `Unit tests`, `ABI tests`, and every other existing check keep their names.

## Expected outcomes

Every timed call and every setup call returns `SQL_SUCCESS` (a warning's
`SQL_SUCCESS_WITH_INFO` is accepted only if one appears, and none is expected);
any other return aborts the run with a stderr message naming the failure,
writes no report, and exits 1. The benchmark asserts only these happy paths;
the DM's error path is the run abortion above, not a timed sample.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `SQLAllocHandle(ENV)` / `SQLFreeHandle(ENV)` (DM) | `SQL_SUCCESS` | none | n/a (tooling) |
| `SQLAllocHandle(DBC)` / `SQLDriverConnect("DSN=<dsn>;", SQL_DRIVER_NOPROMPT)` / `SQLDisconnect` / `SQLFreeHandle(DBC)` (DM) | `SQL_SUCCESS` | none | n/a |
| `SQLPrepare` (mock `select n from perf_small`, `select n from perf_small where n = ?`, `select n from perf_scan`, `select * from perf_columns200`; sidecar `ROW`) | `SQL_SUCCESS` | none | n/a |
| `SQLExecute` | `SQL_SUCCESS` | none | n/a |
| `SQLBindParameter` (mock `mock.execute.param`: `SQL_PARAM_INPUT`, `SQL_C_SLONG` → `SQL_INTEGER`) | `SQL_SUCCESS` | none | n/a |
| `SQLFetch` (row / page / scan / 200-column row / steady / block) | `SQL_SUCCESS` | none | n/a |
| `SQLFetchScroll(SQL_FETCH_NEXT)` (mock `mock.block.fetch_scroll`) | `SQL_SUCCESS` | none | n/a |
| `SQLGetData` (the target's C targets / 200 columns / steady) | `SQL_SUCCESS` | none | n/a |
| `SQLBindCol` (the target's C targets / array mode / catalog) | `SQL_SUCCESS` | none | n/a |
| `SQLSetStmtAttr` (`SQL_ATTR_ROW_ARRAY_SIZE` 10, `SQL_ATTR_ROW_STATUS_PTR`, `SQL_ATTR_ROWS_FETCHED_PTR`) | `SQL_SUCCESS` | none | n/a |
| `SQLTables` (all null filters) + `SQLFetch` | `SQL_SUCCESS` | none | n/a |
| `SQLTables` (mock `SchemaName = "perf_bulk"`) + 1,000 bound `SQLFetch` | `SQL_SUCCESS` | none | n/a |
| `SQLGetInfo`/`SQLGetInfoW` (`SQL_DBMS_NAME`) | `SQL_SUCCESS` | none | n/a |
| `SQLExecDirectW` | `SQL_SUCCESS` | none | n/a |

## Tests the coder must write

This is a tooling fixture, so the tests are the fixture's executable form. The
coder writes them red-first in the implementation commit and reports the
red→green evidence. Unit tests live in `tools/perf/src/**`; integration tests
spawn `env!("CARGO_BIN_EXE_flex-odbc-perf")`; the script matrix runs the
PowerShell script as a child process. All of these are unprivileged and need no
driver registration or DSN.

| Test | Kind | Assertion |
| --- | --- | --- |
| `cli_dm_matrix` | integration | `--local --dm --dsn x` → exit 2 naming `--dm`; `--target mock --dm` (no `--dsn`) → exit 2 naming `--dsn`; `--target mock --dm --dsn x --dsn y` → exit 2 naming `--dsn`; `--target mock --dm --dsn ""` → exit 2 naming `--dsn`; `--target mock --dm --dsn x --library` and `... --dll p` → exit 2 naming the transport flags; `--target mock --library --dsn x` and `--target mock --dll p --dsn x` → exit 2 naming `--dsn`; `--target mock --dsn x` (no transport) → exit 2 naming `--dsn`; `--target sidecar --sidecar "x" --library --dsn x` → exit 2; `parse_args` returns `Parsed::Run` for `--target mock --dm --dsn x --scan-rows 5` and `--target sidecar --sidecar "x" --dm --dsn x`; `--help` exits 0, prints `--dm` and `--dsn`, and omits `--serve`; every usage error writes nothing to stdout |
| `dm_transport_loads_odbc32` | unit | `Dm::load()` succeeds on Windows and resolves every entrypoint the `Transport` trait drives, including `SQLSetStmtAttr`, `SQLFetchScroll`, and `SQLBindParameter`; `TransportChoice::Dm.name() == "dm"`; loading needs no registration or DSN |
| `dm_connection_text` | unit | the workload's connection text is `DSN=<dsn>;` for `--dm` and `DSN=mock;` for `--library`/`--dll`, both NUL-terminated and passed with `SQL_DRIVER_NOPROMPT`; the phase tables and reset sequences are unchanged apart from the host-side calibrator and the `perf-mock-phases` additions: `mock::workload::PHASES` is 18 names, `mock::PHASES` is 28, and `sidecar::PHASES` is 12 |
| `dm_version_parser` | unit | `format_file_version` renders a synthetic `VS_FIXEDFILEINFO` (signature `0xFEEF04BD`, `dwFileVersionMS = 0x0001_0002`, `dwFileVersionLS = 0x0003_0004`) as `1.2.3.4`; an absent/short buffer or a wrong signature yields `unknown`; `dm_version()` returns a non-empty string (a `a.b.c.d` version or `unknown`) without panicking |
| `driver_registered_lookup` | unit | against a throwaway `HKCU\SOFTWARE\FlexOdbcPerfTests\<pid>` ini/installer root pair: a DSN `Driver` naming a driver key whose `Driver` value is an existing temp `.dll` → true; a DSN `Driver` that is itself an existing temp `.dll` path → true; an absent DSN key, an unregistered driver name, and a `Driver` naming a missing file → false |
| `dm_report_round_trip` | unit | a mock DM report (`mode "mock"`, `target "mock"`, `transport "dm"`, machine tag `target`/`transport "dm"`/`dm_version`/`driver_registered`) serializes and deserializes; the JSON has exactly the required top-level keys plus optional `comparison`; a sidecar DM report adds `sidecar` and its tag member; a library/dll report has neither `dm_version` nor `driver_registered`; a local report has no `transport` |
| `comparison_dm_fence` | unit | a DM mock current tag matches only an equal DM mock baseline; it mismatches a mock/`library` baseline, a local baseline, a sidecar DM baseline, a DM baseline with a different `dm_version`, and a DM baseline with `driver_registered` false; every mismatch has empty `phases` and `enforced_exit(..., true) == 0` |
| `dm_missing_dll_env_is_an_error` | integration | spawning `--target mock --dm --dsn "flex-odbc-perf Test" --iterations 1 --warmup 0 --out <temp>` with `FLEX_ODBC_DLL` removed (and again empty) exits 1, the `--out` file does not exist, and stderr contains `FLEX_ODBC_DLL`; no sidecar child is started |
| `perf_script_validation` | script | each misuse exits 2, writes nothing to stdout, and names the parameter on stderr: `-Provision` without `-Dm`; `-VerifyCleanup` without `-Dm`; `-Dm -Target local`; `-Dm` with an empty `-Dsn`; explicitly supplied `-Dsn x` without `-Dm`; `-Dll p` without `-Dm` and without `-Target mock`; `-DriverName x` without `-Dm`; `-Enforce` without `-Compare`; `-RequireMatch` without `-Compare`; `-Iterations 0`; `-Warmup -1`; `-ScanRows 5` without `-Target mock`; `-Target mock -ScanRows 0`; `-SkipLob` without `-Target mock` (both bare `-SkipLob` and `-Target local -SkipLob`); `-Target bogus`; `-Target java/h2 -Sidecar ''`; a valid `-Target mock` (no `-Dm`) with `-Out <temp>`, `-ScanRows 200`, and `-SkipLob` exits 0, writes the report with `transport "library"`, 26 non-LOB phases, and both scan page phases report two page samples (200 rows at a 100-row page) |
| `perf_script_require_match` | script | a mock run compared with `-RequireMatch` against the checked-in Java/H2 baseline (a different machine tag) exits 4, the report's `comparison.matched` is false with no compared phases and `comparison.calibrator == "mock.calibrate.cpu"`, and stderr names the file with no matching entry; a mock run compared with `-RequireMatch` against a baseline recorded on this machine exits 0 with `matched` true |
| `perf_script_dll_mode` | script | `-Target mock -Dll <missing>` (an absolute missing path under the temp directory) exits 1, stdout empty, stderr names the resolved path, and no report is written; `-Target mock -Dll <existing non-seam DLL>` (an absolute path such as `C:\Windows\System32\kernel32.dll`) exits 1, stdout empty, stderr contains `test trust seam absent`, and no report is written (proves `--dll` was passed instead of `--library`); `-Target java/h2 -Dll p` (without `-Dm`) exits 2, stdout empty, and stderr names `-Dll` |
| `perf_script_environments` | script | `-Target mock -Environments 0`, `-Environments 0`, and `-Target local -Environments 2` each exit 2, stdout empty, and stderr names `-Environments`; `-Target mock -Iterations 2 -Warmup 0 -ScanRows 200 -Environments 2 -SkipLob -Out <temp>` exits 0 and the report's `mock.env.parallel` and `mock.calibrate.cpu` phases each have `samples == 2` (each phase records one sample per iteration; a stub `cargo` on `PATH` with `CARGO_BIN_EXE_flex-odbc-perf` unset records `--environments 2` on the tool command line) |
| `perf_script_cargo_locked` | script | the script's cargo fallback is `cargo run --locked -q -p flex-odbc-perf -- ...` (a static check of the script text, or a stub `cargo` on `PATH` with `CARGO_BIN_EXE_flex-odbc-perf` unset records the arguments); the prebuilt `CARGO_BIN_EXE_flex-odbc-perf` branch is unchanged |
| `comparison_normalizes_by_the_calibrator` | unit | with a calibrator preference list, the first candidate present in both the run and the baseline is chosen and recorded as `calibrator` with `scale`; a machine 1.6x slower with the same ratios reports every phase at a 0% delta and no regression; a phase 40% slower relative to the calibrator reports a 40% delta and exits 3 under `--enforce`; the chosen calibrator is not a compared phase and a sub-floor phase stays ungated; a legacy baseline lacking the new calibrator falls back to the next candidate (`env.parallel`); when no candidate is present in both, it is a runtime error (exit 1) naming the side; on a machine-tag mismatch, `calibrator` is the first candidate and no phases are compared; a different CPU model, `commit`, `dll_sha256`, or `jar_sha256` still matches in normalized and absolute comparisons (`ALWAYS_UNMATCHED_TAG_KEYS` holds all four, ignored in every comparison), while a changed non-provenance key mismatches in either |
| `dm_baselines_are_valid` | unit | both checked-in DM baselines parse; each carries tolerance 200.0, the target's exact phase count and order (`mock-dm.json` has the 28 `mock::PHASES` names including `mock.calibrate.cpu`, `mock.convert.query`, `mock.convert.page`, `mock.lob.getdata.page`, and `mock.lob.getdata.call`; `java-h2-dm.json` has the 12 `sidecar::PHASES` names including `sidecar.calibrate.cpu`; a baseline whose names are not the exact target list is rejected), the target's calibrator phase (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`), at least one phase at or above the gate floor, `target`/`transport "dm"`/`driver_registered true`/a non-empty `dm_version`; the DM baselines are operator-refreshed and the preference-list normalizes by the new calibrator |
| `dm_mock_run_covers_phases` (operator/nightly only) | operator | `.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup -Out target\perf\mock-dm.json` (elevated) exits 0; the file parses with `mode "mock"`, `target "mock"`, `transport "dm"`, the 28 phase names in order (including `mock.calibrate.cpu`, the renamed `mock.scan.getdata.page100`/`mock.scan.bindcol.page100`, the steady-state, block, and P9 phases), `samples == iterations` for the 22 iteration-counted phases; the machine tag has a non-empty `dm_version` and `driver_registered == true`; `-VerifyCleanup` confirms the driver key, `ODBC Drivers` value, DSN key, and `ODBC Data Sources` value are gone; the stderr summary is captured |
| `dm_java_h2_run_covers_phases` (operator/nightly only) | operator | `.\scripts\perf.ps1 -Target java/h2 -Dm -Provision -VerifyCleanup -Out target\perf\java-h2-dm.json` (elevated, jar built) exits 0; the file parses with `mode "sidecar"`, `target "sidecar"`, `transport "dm"`, the `--Sidecar` string, the 12 phase names in order (including `sidecar.calibrate.cpu`), `samples == iterations`; the machine tag has the DM fields with `driver_registered == true`; cleanup verified |

The two operator rows are never part of `cargo test -p flex-odbc-perf`: they
are the nightly CI job's two `perf.ps1 -Dm` invocations (the unprivileged
per-push job stays green and needs no registration). The coder may implement
them as `#[ignore]` tests that require an externally provisioned DSN, but they
must not gate the plain test run.

## Acceptance commands

Red before implementation (the crate rejects `--dm` as "not implemented" and
the script has no `-Dm`):

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --target mock --dm --dsn "flex-odbc-perf Test"
```

After implementation, from the repository root (unprivileged):

```powershell
cargo build -p flex-odbc-perf
cargo test -p flex-odbc-perf
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
cargo fmt --all -- --check

# The gate exclusion stays green (ADR 0016 decision 6).
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q --workspace --exclude flex-odbc-perf --no-run
```

Operator/nightly (elevated; the CI job runs exactly these):

```powershell
cargo build -p flex-odbc --features test-trust-roots --target-dir target\test-dll
cargo build -p flex-odbc-perf
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup -Out target\perf\mock-dm.json
.\scripts\perf.ps1 -Target java/h2 -Dm -Provision -VerifyCleanup -Out target\perf\java-h2-dm.json
```

Acceptance matrix:

| Command | Expected |
| --- | --- |
| `cargo test -p flex-odbc-perf` | all non-operator tests green, unprivileged, no DSN or driver key needed |
| `cargo clippy -p flex-odbc-perf --all-targets -- -D warnings`, `cargo fmt --all -- --check` | green |
| gate exclusion commands | green; the workspace clippy/test invocations still exclude `flex-odbc-perf` |
| `--local --dm --dsn x`, `--target mock --dm` (no DSN), `... --dsn x --library`, `--target mock --library --dsn x` | exit 2; stderr names the flag; stdout and report empty |
| `--target mock --dm --dsn x` with `FLEX_ODBC_DLL` unset | exit 1; no report; stderr names `FLEX_ODBC_DLL`; no child |
| `.\scripts\perf.ps1 -Target mock` | exit 0; `target/perf/mock.json` parses with `transport "library"`, no DM tag fields |
| `.\scripts\perf.ps1 -Target mock -Dm -Provision -VerifyCleanup` (elevated) | exit 0; `target/perf/mock-dm.json` with `transport "dm"`, `dm_version`, `driver_registered true`, 28 phases (22 iteration-counted); registration removed |
| `.\scripts\perf.ps1 -Target java/h2 -Dm -Provision -VerifyCleanup` (elevated, jar built) | exit 0; `target/perf/java-h2-dm.json` with `transport "dm"`, 12 phases; registration removed |
| `.\scripts\perf.ps1 -Dm -Target local`, `-Provision` without `-Dm`, `-Dsn` without `-Dm` | exit 2; stderr names the parameter; stdout empty |
| `.\scripts\perf.ps1 -Target mock -Dll <path>` (test-trust-roots DLL) | exit 0; report parses with `transport "dll"`, 28 phases; `FLEX_ODBC_DLL` exported; `--dll <path>` passed instead of `--library` |
| `.\scripts\perf.ps1 -Target mock -Dll <missing>` | exit 1; stderr names the resolved path; no report |
| `.\scripts\perf.ps1 -Target mock -Dll <non-seam DLL>` | exit 1; stderr contains `test trust seam absent`; no report |
| `.\scripts\perf.ps1 -Target mock -Iterations 2 -Environments 2` | exit 0; report's `mock.env.parallel` and `mock.calibrate.cpu` each have `samples == 2` |
| `.\scripts\perf.ps1 -Environments 0`, `.\scripts\perf.ps1 -Target local -Environments 2`, `.\scripts\perf.ps1 -Target java/h2 -Dll p` | exit 2; stderr names the parameter; stdout empty |
| `cargo run -q -p flex-odbc-perf -- --target mock --dm --dsn "<dsn>" --compare <mock-dm baseline>` with a mismatch | exit 0; `comparison.matched` false; no gate |
| the same run with `--require-match` | exit 4; `comparison.matched` false; stderr names the baseline |
| nightly CI job `Performance benchmark (nightly)` | starts on `47 3 * * *` and on `workflow_dispatch`; builds the test DLL, the crate, and the jar; runs both targets, enforcing the checked-in baselines on the schedule; uploads both JSON reports and logs; no required check name changes |
| `dependency_scan` | runs on push/PR and the weekly cron |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no
  `test-data/` baseline, no `PENDING_REPLAY` entry, and no capture: there is no
  captured ODBC behavior in this task.
- Classification: every test and phase is host-only tooling
  (`replay: none`, `portability: host`). The two DM end-to-end runs are
  operator/nightly-only and are not part of `cargo test`. All non-operator
  tests run green unprivileged after implementation; none requires a driver
  registration, a DSN, or elevation.
- The reference digests above are complete for the happy paths asserted; the
  DM's `dm_version` and `driver_registered` are OS/registration facts the
  reference does not define, so there is no deviation to record.
- Regression is frozen by `cargo test -p flex-odbc-perf`, clippy, fmt, and the
  gate exclusion, all of which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `cli_dm_matrix` | host-only tooling | red: `--dm` exits 2 "not implemented"; `--dsn` is unknown | **green** |
| `dm_transport_loads_odbc32` | host-only tooling | red: no `Dm` transport | **green** |
| `dm_connection_text` | host-only tooling | red: the workload hardcodes `DSN=mock;` | **green** |
| `dm_version_parser` | host-only tooling | red: no `dm_version` | **green** |
| `driver_registered_lookup` | host-only tooling | red: no `driver_registered` | **green** |
| `dm_report_round_trip` | host-only tooling | red: the report has no `transport "dm"` or DM tag fields | **green** |
| `comparison_dm_fence` | host-only tooling | red: the fence ignores `dm_version`/`driver_registered` | **green** |
| `comparison_normalizes_by_the_calibrator` | host-only tooling | red: `compare` takes a single calibrator name, not a preference list | **green** |
| `dm_baselines_are_valid` | host-only tooling | red: the test still expects 16/11 phases with `env.parallel` while the refreshed baselines carry 21/12 with `mock.calibrate.cpu` / `sidecar.calibrate.cpu` | **green** (21/12, `mock.calibrate.cpu` / `sidecar.calibrate.cpu`; the preference-list normalizes by the new calibrator; `perf-mock-phases` accepts the 21-phase mock DM baseline as a prefix of `mock::PHASES` until the deferred refresh `DEF-2026-12-24-perf-mock-dm-baseline-stale`) |
| `dm_missing_dll_env_is_an_error` | host-only tooling | red: `--dm` is a usage error (exit 2) | **green** |
| `perf_script_validation` | host-only tooling | red: `-Dm`, `-Dsn`, `-Dll`, `-Provision`, `-VerifyCleanup` are unknown parameters | **green** |
| `perf_script_dll_mode` | host-only tooling | red: `-Dll` without `-Dm` is a usage error and the mock target always passes `--library` | **green** |
| `perf_script_environments` | host-only tooling | red: `-Environments` is an unknown parameter | **green** |
| `perf_script_cargo_locked` | host-only tooling | red: the cargo fallback has no `--locked` | **green** |
| `.\scripts\perf.ps1 -Target mock` | host-only tooling | red: `-Target mock` is rejected | **green** (mock library, unchanged shape) |
| `dm_mock_run_covers_phases` | host-only tooling, operator | red/not run: no transport, script, or job | **green** in the nightly CI (elevated) |
| `dm_java_h2_run_covers_phases` | host-only tooling, operator | red/not run: no transport, script, or job | **green** in the nightly CI (elevated) |
| nightly `Performance benchmark (nightly)` job | host-only tooling, operator | red: no job, no cron | **green** on the nightly schedule |
| `dependency_scan` weekly guard | host-only tooling | red: no nightly cron to guard | **green** |

## Conflicts / pending

- **`-Target` validation exit code.** The current script uses
  `[ValidateSet]`, so an invalid `-Target` is a parameter-binding error
  (process exit 1, not 2). The contract requires usage errors to exit 2, so the
  spec replaces `ValidateSet` with an explicit check. This is a behavior change
  for an invalid `-Target` only; it is reported for the architect.
- **Script refinements beyond the brief.** `-Dsn` empty/whitespace-only,
  `-Dll` without `-Dm` and without `-Target mock`, `-Dsn`/`-DriverName`
  without `-Dm`, and `-VerifyCleanup` without
  `-Dm` are usage errors; `-VerifyCleanup` without `-Provision` is a no-op;
  a missing `-Dll` file, missing elevation, a pre-existing registration, and a
  cleanup survivor are runtime failures (exit 1), not usage errors. These keep
  the exit-code rule mechanical and are reported for the architect.
- **`mock.env.parallel` sample count and the `-Dll` path.** The report's
  `samples` is the iteration count, not the environment count (`measure`
  records one sample per iteration), so the `perf_script_environments` test
  runs `-Iterations 2 -Environments 2` to assert `samples == 2` and uses a stub
  `cargo` to assert `--environments 2` is passed through. The non-seam `-Dll`
  test passes an absolute path (e.g. `C:\Windows\System32\kernel32.dll`); a
  bare `kernel32.dll` would resolve against `$RepoRoot` and fail as a missing
  file instead of reaching the trust-seam check.
- **`FLEX_ODBC_DLL` is checked before the sidecar spawn.** The contract says
  "before any phase"; the spec hoists the unset/empty check ahead of
  `GrpcCommandServer` so the test starts no child and needs no certificate.
  The install itself still uses the minted certificate before the phases.
- **Two registry views.** The DM resolves the *real* HKCU DSN and HKLM
  ODBCINST.INI keys (the script's `-Provision`), while the driver's own
  configuration reads the `DriverConfigFixture` overrides
  (`FLEX_ODBC_ODBCINST_ROOT`/`FLEX_ODBC_ODBCINI_ROOT`). The driver's fallback to
  the `flex-odbc` subkey under the ODBCINST override makes this work when the
  real driver name is `flex-odbc-perf`. `driver_registered` deliberately reads
  the real keys, not the fixture.
- **`dm_version` is machine-dependent.** `odbc32.dll`'s version follows the
  `windows-latest` image; a runner image change alters `dm_version` and makes a
  DM baseline a mismatch (a report, never a gate failure). This is why no DM
  baseline is checked in and the job starts report-only; the deferred entry
  records the later owner decision.
- **No DM baseline or enforcement.** This task checks in no
  `tools/perf/baselines/<target>-dm.json`, passes no `-Compare`/`-Enforce`, and
  does not promote the nightly job. The deferred entry records it.
- **`machine.rs` comment.** `dm_version`/`driver_registered` are documented as
  "reserved for the later Driver Manager transport"; the coder updates that
  comment to describe the implemented behavior. No behavior conflict.
- **No new dependency.** `odbc32` is loaded by path through the existing
  `libloading`; only two `windows-sys` features are added. The SDK never
  imports the Driver Manager.
- **Names do not collide with the DM tier.** The perf script defaults to driver
  `flex-odbc-perf` and DSN `flex-odbc-perf Test`; `scripts/test-dm.ps1` and the
  CI `Driver Manager tier` keep `flex-odbc`/`flex-odbc Test`.
- **Calibrator preference list and refreshed DM baselines.** `report::compare`
  takes a calibrator preference list (`mock`: `["mock.calibrate.cpu",
  "mock.env.parallel"]`; `sidecar`: `["sidecar.calibrate.cpu",
  "sidecar.env.parallel"]`; `--local`: none). The checked-in DM baselines
  (`mock-dm.json`, `java-h2-dm.json`) are runner-tagged and operator-refreshed;
  the refreshed baselines carry 28/12 phases with `mock.calibrate.cpu` /
  `sidecar.calibrate.cpu`, so the nightly normalizes by the new calibrator and
  `env.parallel` is compared and gated. The fallback to `env.parallel` remains
  for a legacy baseline that lacks the new calibrator. `dm_baselines_are_valid`
  requires the exact `mock::PHASES` / `sidecar::PHASES` order, and a phase
  missing from either side is a hard failure (exit 1), never a silent skip.
  `tools/perf/baselines/java-h2.json` is regenerated on this machine with 12
  phases and `sidecar.calibrate.cpu`. When no candidate is present in both the
  run and the baseline, the runtime error names the side lacking a candidate;
  if each side has a different candidate, it names both.
- **No reference fetch.** The digests are reused verbatim from
  `perf-mock.md`; the timed calls are unchanged, and the DM's setup
  `SQLDriverConnect` is not a timed call. There is no capture question to
  escalate.

## Addendum (2026-12-16): the nightly gate

Owner decision, recorded in ADR 0016 decision 9. It replaces the "no DM
baseline, report-only" outcome above; everything else in this spec still holds.

- **Enforcement.** The nightly job passes `-Compare
  tools\perf\baselines\<target>-dm.json -Enforce -RequireMatch` for both
  targets. A phase whose normalized p95 exceeds the baseline's by more than
  `tolerance_percent` exits `3`; a machine tag that does not match exits `4`.
  The step turns either into a named `throw`, so the run is red.
- **No silent pass.** Before `--require-match`, a mismatch exited `0` with an
  empty comparison, so a runner-image or toolchain change would have disabled
  the gate without a signal. The nightly now fails instead, and the response
  is a baseline refresh.
- **Tag matching keeps every field except the four provenance keys.**
  A baseline entry records OS build, CPU model, core count, RAM, rustc version,
  cargo profile, the DM fields, and the artifact identity (`commit`, optional
  `dll_sha256`/`jar_sha256`). The four provenance keys — `commit`, `cpu`,
  `dll_sha256`, and `jar_sha256` (`ALWAYS_UNMATCHED_TAG_KEYS`) — are ignored
  in every comparison (absolute and normalized): the git HEAD changes on every
  push, the hosted runner pool mixes CPU models, and the artifact digests
  identify a build without pinning it, so all four are provenance recorded in
  the report, not comparison inputs. There is no separate normalized ignore
  set: `NORMALIZED_UNMATCHED_TAG_KEYS` and the `normalized` matching parameter
  are removed, so a normalized comparison (the mock and sidecar targets, which
  pass a non-empty calibrator preference list) and an absolute comparison
  (`--local`, no calibrator) use the same tag rule and require every other key
  on either side to be present and equal. Matching on OS/rustc/RAM alone would compare numbers
  produced by different toolchains or Driver Manager versions; a change in any
  matched field is a change of measurement environment, and the run asks for a
  refresh rather than comparing across it.
- **The comparison is machine-normalized.** The hosted `windows-latest` pool
  mixes CPU models: the 2026-12-16 captures found Intel Family 6, AMD
  Family 25, and AMD Family 26 runners with identical OS build, core count,
  RAM, rustc version, and DM version. Two AMD runners differed by 1.4–1.7x on
  every gated phase, so neither an absolute gate nor a per-CPU baseline set
  can work — the pool's model changes every run. Dividing each phase's p95 by
  the run's calibrator phase over the baseline's (the host-side
  `*.calibrate.cpu` phase when both sides have it, else the legacy
  `*.env.parallel` phase) collapses that 1.7x machine difference to within
  ±10% on the gated phases, so one baseline per target serves every runner and
  the CPU model is not matched. The calibrator itself is the scale, not a
  compared phase.
- **Ratio-gate blind spot (resolved).** A slowdown that scales the calibrator
  too — one confined to the parallel path, or one that slows every phase
  uniformly — leaves the ratios unchanged and is not gated. The host-side
  calibration phase (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`) fixes
  this: it runs fixed CPU work in the benchmark process with no driver call,
  so a driver-wide slowdown raises every ratio. The comparison prefers the new
  calibrator and falls back to `env.parallel` for a baseline that lacks it;
  the refreshed checked-in DM baselines carry the new calibrator
  (`mock.calibrate.cpu` / `sidecar.calibrate.cpu`). The absolute per-phase
  deltas remain in the report. The
  `DEF-2026-12-16-the-nightly-ratio-gate-is-blind-to-a-mac` deferred entry is
  resolved; `DEF-2026-12-16-the-checked-in-mock-driver-manager-basel` is
  resolved (it covered both DM baselines and the new calibrator phase).
- **Gate floor.** A phase whose baseline p95 is below 100 µs is compared and
  reported with `gated: false`, and can never fail the run. At 2–99 µs the p95
  is dominated by timer granularity and syscall jitter — the 2026-12-16
  captures showed `mock.scan.bindcol.call` with an 18.7 µs p95 and a 2.3 ms
  p99 on one runner. The gated set is the RPC and page-level phases at and
  above the floor; the handshake, single-row `getdata`/`bindcol`, and per-call
  scan phases stay report-only.
- **Tolerance and sample count.** The tolerance lives in the baseline file and
  follows the shared contract in `perf-local.md`: a 200% default with an
  optional per-phase `tolerance_percent` override (the effective tolerance is
  the phase override when present, else the baseline top-level value, default
  200.0 when absent). The 2026-12-16 validation run landed on the baseline's
  own CPU model yet ran 15–25% faster (scale 0.85 mock, 0.75 sidecar), and its
  largest gated normalized delta was 17.7%; the 200% default leaves headroom
  without silencing real regressions. The refreshed DM baselines carry 200.0.
  Each nightly run uses `-Iterations 200`, so the gated p95 is the 190th of 200 samples
  rather than the second-highest of 30; the scan phases keep their page-level
  samples and ignore `--iterations`. It is adjusted as an owner decision when
  matched runs show the spread; a false alert is a tolerance change, never a
  silenced comparison.
- **Capture and refresh.** Both targets run in one job, so one dispatch
  produces both candidate reports:

  1. `gh workflow run perf-benchmark.yml --ref <branch> -f perf_compare=false`
     runs the job report-only and uploads `perf-dm-reports`.
  2. Download `mock-dm.json` and `java-h2-dm.json`; add
     `"tolerance_percent": 200.0` (or per-phase overrides) to each.
  3. Commit them as `tools/perf/baselines/mock-dm.json` and
     `tools/perf/baselines/java-h2-dm.json` through a reviewed pull request.
  4. `gh workflow run perf-benchmark.yml --ref <branch> -f perf_compare=true`
     validates the enforced path before the pull request merges.

  The DM baselines are runner-tagged and operator-refreshed (DM registration
  needs elevation); the refreshed baselines carry 28/12 phases with
  `mock.calibrate.cpu` / `sidecar.calibrate.cpu`, so the nightly normalizes by
  the new calibrator and `env.parallel` is compared and gated. The library
  baseline `tools/perf/baselines/java-h2.json` is regenerated on this machine
  in this task (library transport, this machine's tag) and carries 12 phases
  with `sidecar.calibrate.cpu` and `tolerance_percent: 200.0`.
  The 2026-12-24 refresh (`perf-dm-baseline-refresh`) captured 28 mock phases
  and 12 sidecar phases from the nightly artifact and committed them with
  `tolerance_percent: 200.0`; a phase missing from either side is a hard
  failure (exit 1), never a silent skip.
- **Notification.** GitHub sends scheduled-workflow notifications to the user
  who last modified the cron lines, at that account's notification email. No
  mail action, allowlist entry, or SMTP secret is involved, so nothing
  repository-visible carries a personal address.
- **Not a required check.** The job stays non-required and does not block a
  pull request; promotion to required still needs the ADR 0016 §5 evidence
  rule.
