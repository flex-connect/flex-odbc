# Mock-target performance benchmark: `--target mock`, `--library`/`--dll`, the perf-owned sidecar, and the scan (Phase 0)

This spec covers queued task `0-perf-mock`. It extends `tools/perf`
(`flex-odbc-perf`, built by `0-perf-core` / `perf-local.md`) with a mock-target
mode: the real host over TLS gRPC against a perf-owned sidecar implemented in
the same binary, driven either through the linked SDK (`--library`) or the
built DLL (`--dll PATH`), plus a 1,000,000-row synthetic scan.

Task `perf-measurement-integrity` (performance findings P1, P2, P3) revises
the shared contract recorded here and in `perf-local.md`: the default p95
tolerance is 200% with an optional per-phase override, every benchmark run
does one discarded warm-up process run, the report and machine tag record the
workload keys (`iterations`, `warmup`, `scan_rows`, `environments`,
`mock_mode`) and artifact identity (`commit`, optional `dll_sha256`), and
comparison requires symmetric tag equality and rejects a phase missing from
either side.

Task `perf-mock-phases` (performance findings P7, P8, P9, P12) revises the
mock phase set from 21 to 28 phases, renames the two scan page phases, adds
steady-state small phases, block-cursor phases, a 200-column row fetch, a
1,000-row catalog reply, and a parameterized `SQLExecute`, and adds the
transport entrypoints those phases drive. The exact 28-phase order, sample
counts, acceptance arithmetic, and tests are below. The `perf-mock-phases`
fixture commit is docs/spec-only; the coder implements it and re-captures
`mock-release.json`. `mock-dm.json` was refreshed to the 28 phases from the
2026-12-24 nightly artifact (`perf-dm-baseline-refresh`).

This is a **tooling** fixture, not an ODBC function capture. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
new baseline JSON, no `PENDING_REPLAY` work, and no change under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`, `proto/`,
`samples/`, or the conformance mock (`test-harness/`). The original
`0-perf-mock` fixture changed no `docs/archive/deferred.md`; the `perf-mock-phases`
revision adds one deferred item for the DM baseline refresh. The tester
artifacts for the measurement-integrity revision are this spec,
`perf-local.md`, and the P1/P2/P3 resolved lines in
`docs/audits/performance/agreed-findings.md`; the `perf-mock-phases` tester artifacts
are this spec, `perf-local.md`, `perf-dm-nightly.md`, the P7/P8/P9/P12
resolved lines in `docs/audits/performance/agreed-findings.md`, and the deferred
item. The coder implements the spec; this spec does not implement it.

## Scope

In scope:

- `--target mock` with exactly one transport: `--library` or `--dll PATH`;
- a hidden `--serve` mode of `flex-odbc-perf` implementing the perf sidecar
  over `flex-odbc-server` (TLS gRPC, protocol version 1);
- the synthetic small results and the 1,000,000-row scan generated on demand;
- the new CLI flags `--scan-rows N` and `--environments N`;
- the report additions: top-level `mode: "mock"`, `target: "mock"`,
  `transport`, and optional `machine_tag.target`/`machine_tag.transport`;
- the shared measurement-integrity contract from `perf-local.md` as it applies
  to mock runs: 200% default and per-phase tolerance, the discarded warm-up
  process run, top-level `scan_rows`/`environments`/`mock_mode`, tag
  `iterations`/`warmup`/`scan_rows`/`environments`/`mock_mode`/`commit` and
  optional `dll_sha256`, symmetric tag matching, and the missing-phase error;
- the 28-phase set, the two renamed scan page phases (`page100`), the
  steady-state small phases (P12), the block-cursor phases (P8), the
  parameterized execute, 1,000-row catalog, and 200-column row phases (P9);
- the transport additions `SQLSetStmtAttr`, `SQLFetchScroll`, and
  `SQLBindParameter` in the `Transport` trait, the linked and `--dll`
  implementations, the DM transport's resolved entrypoints, and the `Recorder`
  test double;
- the new deterministic results (`perf_columns200`, the bulk catalog, the
  parameterized small query), the `get_tables` schema-filter branch, the scan
  `page100` measurement change, and the acceptance arithmetic;
- the tests below, the 28-phase `mock-release.json` re-capture, and the
  deferred DM baseline refresh.

Out of scope (later tasks): `--target <sidecar>` (Java/H2), the scheduled
Driver Manager job (`perf-dm-nightly.md`), and any change to the conformance
mock's behavior. `--local` is unchanged by this task except that the shared
crate still builds it; the shared report/tag/comparison rules live in
`perf-local.md`.

## Normative sources

- The architect's settled contract for this task (target mock, transports,
  fixture reuse, server protocol subset, scan, report fields, CLI, workloads,
  tests, dependency policy).
- The settled contract for task `perf-measurement-integrity`: the raised stock
  tolerance and per-phase override, the warm-up process run, the completed
  report comparison key, the artifact identity keys, and the comparison and
  test requirements below.
- The settled contract for task `perf-mock-phases`: performance findings P7,
  P8, P9, and P12 in `docs/audits/performance/agreed-findings.md` (the 28-phase order,
  the scan `page100` measurement and arithmetic, the steady-state small
  phases, the block-cursor phases, the remaining P9 families, and the deferred
  DM baseline refresh).
- `docs/adr/0016-performance-benchmarking.md`: the design. This task implements
  the `--target mock` row of ADR 0016 §2 and the direct-DLL half of §5; it does
  not implement `--dm`, the sidecar target, or a scheduled job. `perf-mock-phases`
  adds phases inside the same mock target and does not change ADR 0016's mode
  or gate rules.
- `docs/adr/0010-scroll-fetch.md` (decisions 5, 6, 7, and 15): rowset size,
  row status array, rows-fetched buffer, `SQLExtendedFetch`, and block
  `SQLGetData`. Decision 15 makes a forward-only block rowset's `SQLGetData`
  `HY109` and advertises `SQL_GD_BLOCK` for a scrollable block rowset.
- `docs/adr/0002` (per-environment single data round trip and bounded IPC) and
  `docs/adr/0004` (parameter conversion and binding): the serialization and
  parameter rules the new phases exercise.
- `docs/developer/conversion-matrix.md`: the SQL/C conversion targets used by the
  200-column row and the steady/block phases.
- `docs/test-specs/phase-0/perf-local.md`: the crate, CLI, report schema,
  machine tag, comparison, percentile, and report-only conventions this task
  extends. Where this spec is silent, `perf-local.md` governs.
- `flex-odbc-server` (`crates/flex-odbc-server/src/{lib,config,server,session}.rs`):
  `ServerConfig`, `TlsIdentity`, `AuthToken`, `bind`, `BoundServer::local_addr`,
  `BoundServer::serve_blocking`, `SessionFactory`, `SessionHandler`,
  `SessionReply`.
- `flex-odbc-test-support` (`crates/flex-odbc-test-support/src/{lib,driver_config,grpc_fixture,test_trust}.rs`):
  `GrpcCommandServer`, `DriverConfigFixture`, `DllTrustRootsGuard`.
- `.claude/rules/wire-protocol.md` and `.claude/rules/odbc-behavior.md`: the
  request/reply envelope and the host-local behavior of every entrypoint the
  benchmark drives. Where `.claude/rules/odbc-behavior.md` states
  `SQL_GETDATA_EXTENSIONS` as 7, the host actually returns 23; see
  Conflicts/pending.
- `proto/statement.proto` (`GetTablesRequest` fields `catalog`, `schema`,
  `table`, `table_type`, `max_rows`, `max_bytes`): the four catalog filters are
  forwarded verbatim to the perf sidecar, which branches on `schema`.

This task adds no ODBC entrypoint, return code, or SQLSTATE. The reference
digests below are reproduced so the coder does not fetch them, and so the
timed calls' expected returns are grounded. Every timed call is a happy-path
`SQL_SUCCESS`; the benchmark never times an error path. The reference decides
those returns; the captures decide nothing here because there is no capture.

## Reference digests

Fetched once for this spec. Verbatim; do not paraphrase.

URLs:

- [SQLGetData Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
- [SQLExecDirect Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17) (the reference defines no separate `SQLExecDirectW` page; the wide form shares this Returns/SQLSTATE)
- [SQLFetch Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)
- [SQLBindCol Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)
- [SQLGetInfo Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17) (the reference defines no separate `SQLGetInfoW` page; the wide form shares this Returns/SQLSTATE and adds the `BufferLength` even rule below)
- [SQLTables Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqltables-function?view=sql-server-ver17)
- [SQLFetchScroll Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
- [SQLSetStmtAttr Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
- [SQLBindParameter Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17)
- [SQLExecute Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecute-function?view=sql-server-ver17)
- [SQLPrepare Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)

### SQLGetData (reused verbatim from `perf-local.md`)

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

The benchmark passes all four filters as null pointers for
`mock.catalog.tables`, so the reply is the unconstrained 1-row catalog, and
passes `SchemaName = "perf_bulk"` with the other three filters null for
`mock.catalog.tables1000`, so the reply is the 1,000-row bulk catalog. The
host forwards all four filters verbatim; the perf sidecar branches on the exact
schema string and ignores the other filters (see the server contract).

### SQLFetchScroll

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLFetchScroll** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
HandleType of SQL_HANDLE_STMT and a Handle of StatementHandle. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. |
| 01S06 | Attempt to fetch before the result set returned the first rowset | The requested rowset overlapped the start of the result set when FetchOrientation was SQL_FETCH_PRIOR, the current position was beyond the first row, and the number of the current row is less than or equal to the rowset size. ... (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in **SQLBindCol**. ... |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22002 | Indicator variable required but not supplied | NULL data was fetched into a column whose *StrLen_or_IndPtr* set by **SQLBindCol** (or SQL_DESC_INDICATOR_PTR set by **SQLSetDescField** or **SQLSetDescRec**) was a null pointer. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | ... (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. ... |
| HY106 | Fetch type out of range | ... The value of the SQL_ATTR_CURSOR_TYPE statement attribute was SQL_CURSOR_FORWARD_ONLY, and the value of argument FetchOrientation was not SQL_FETCH_NEXT. The value of the SQL_ATTR_CURSOR_SCROLLABLE statement attribute was SQL_NONSCROLLABLE, and the value of argument FetchOrientation was not SQL_FETCH_NEXT. |
| HY111 | Invalid bookmark value | The argument FetchOrientation was SQL_FETCH_BOOKMARK, and the bookmark pointed to by the value in the SQL_ATTR_FETCH_BOOKMARK_PTR statement attribute was not valid or was a null pointer. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. The timeout period is set through SQLSetStmtAttr, SQL_ATTR_QUERY_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

*FetchOrientation* [Input] Type of fetch: SQL_FETCH_NEXT, SQL_FETCH_PRIOR,
SQL_FETCH_FIRST, SQL_FETCH_LAST, SQL_FETCH_ABSOLUTE, SQL_FETCH_RELATIVE,
SQL_FETCH_BOOKMARK. For more information, see "Positioning the Cursor" in the
"Comments" section.

*FetchOffset* [Input] Number of the row to fetch. The interpretation of this
argument depends on the value of the *FetchOrientation* argument. For more
information, see "Positioning the Cursor" in the "Comments" section.

**SQL_FETCH_NEXT:** Return the next rowset. This is equivalent to calling
**SQLFetch**. **SQLFetchScroll** ignores the value of *FetchOffset*.

The SQL_ATTR_ROW_ARRAY_SIZE statement attribute specifies the number of rows in
the rowset. If the rowset being fetched by **SQLFetchScroll** overlaps the end
of the result set, **SQLFetchScroll** returns a partial rowset. That is, if S +
R - 1 is greater than L, where S is the starting row of the rowset being
fetched, R is the rowset size, and L is the last row in the result set, then
only the first L - S + 1 rows of the rowset are valid. The remaining rows are
empty and have a status of SQL_ROW_NOROW.

After **SQLFetchScroll** returns, the current row is the first row of the
rowset.

Furthermore, if the cursor is forward-only and FetchOrientation is not
SQL_FETCH_NEXT, **SQLFetchScroll** returns SQLSTATE HY106 (Fetch type out of
range).

**SQLFetchScroll** returns data in bound columns in the same way as
**SQLFetch**. ... **SQLFetchScroll** uses the same formula to determine the
address of data and length/indicator buffers as **SQLFetch**. ...
**SQLFetchScroll** sets values in the row status array in the same manner as
SQLFetch. ... **SQLFetchScroll** returns the number of rows fetched in the rows
fetched buffer in the same manner as **SQLFetch**.

If no columns are bound, **SQLFetchScroll** does not return data but does move
the block cursor to the specified position. Whether data can be retrieved from
unbound columns of a block cursor with **SQLGetData** depends on the driver.
This capability is supported if a call to **SQLGetInfo** returns the
SQL_GD_BLOCK bit for the SQL_GETDATA_EXTENSIONS information type.

**SQLFetchScroll** returns errors and warnings in the same manner as
**SQLFetch**.

### SQLSetStmtAttr

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLSetStmtAttr** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) ... The statement attributes that can be changed are: SQL_ATTR_CONCURRENCY SQL_ATTR_CURSOR_TYPE SQL_ATTR_KEYSET_SIZE SQL_ATTR_MAX_LENGTH SQL_ATTR_MAX_ROWS SQL_ATTR_QUERY_TIMEOUT SQL_ATTR_ROW_ARRAY_SIZE SQL_ATTR_SIMULATE_CURSOR (Function returns SQL_SUCCESS_WITH_INFO.) |
| 24000 | Invalid cursor state | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ATTR_CURSOR_TYPE, SQL_ATTR_SIMULATE_CURSOR, or SQL_ATTR_USE_BOOKMARKS, and the cursor was open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. ... |
| HY011 | Attribute cannot be set now | The *Attribute* was SQL_ATTR_CONCURRENCY, SQL_ATTR_CURSOR_TYPE, SQL_ATTR_SIMULATE_CURSOR, or SQL_ATTR_USE_BOOKMARKS, and the statement was prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. ... |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. ... |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

*Attribute* [Input] Option to set, listed in "Comments."

*ValuePtr* [Input] Value to be associated with *Attribute*. Depending on the
value of *Attribute*, *ValuePtr* will be one of the following:

- An ODBC descriptor handle.
- A SQLUINTEGER value.
- A SQLULEN value.
- A pointer to one of the following:

    - A null-terminated character string.
    - A binary buffer.
    - A value or array of type SQLLEN, SQLULEN, or SQLUSMALLINT.
    - A driver-defined value.

If the *Attribute* argument is a driver-specific value, *ValuePtr* may be a
signed integer.

*StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
*ValuePtr* points to a character string or a binary buffer, this argument
should be the length of *\*ValuePtr*. If *Attribute* is an ODBC-defined
attribute and *ValuePtr* is an integer, *StringLength* is ignored.

Statement attributes for a statement remain in effect until they are changed by
another call to **SQLSetStmtAttr** or until the statement is dropped by calling
**SQLFreeHandle**. Calling **SQLFreeStmt** with the SQL_CLOSE, SQL_UNBIND, or
SQL_RESET_PARAMS option does not reset statement attributes.

SQL_ATTR_ROW_ARRAY_SIZE (ODBC 3.0): An SQLULEN value that specifies the number
of rows returned by each call to **SQLFetch** or **SQLFetchScroll**. It is also
the number of rows in a bookmark array used in a bulk bookmark operation in
**SQLBulkOperations**. The default value is 1. If the specified rowset size
exceeds the maximum rowset size supported by the data source, the driver
substitutes that value and returns SQLSTATE 01S02 (Option value changed). For
more information, see Rowset Size. Setting this statement attribute sets the
SQL_DESC_ARRAY_SIZE field in the ARD header.

SQL_ATTR_ROW_STATUS_PTR (ODBC 3.0): An SQLUSMALLINT * value that points to an
array of SQLUSMALLINT values containing row status values after a call to
**SQLFetch** or **SQLFetchScroll**. The array has as many elements as there are
rows in the rowset. This statement attribute can be set to a null pointer, in
which case the driver does not return row status values. This attribute can be
set at any time, but the new value is not used until the next time
**SQLBulkOperations**, **SQLFetch**, **SQLFetchScroll**, or **SQLSetPos** is
called. For more information, see Number of Rows Fetched and Status. Setting
this statement attribute sets the SQL_DESC_ARRAY_STATUS_PTR field in the IRD
header. This attribute is mapped by an ODBC *2.x* driver to the *rgbRowStatus*
array in a call to **SQLExtendedFetch**.

SQL_ATTR_ROWS_FETCHED_PTR (ODBC 3.0): An SQLULEN * value that points to a buffer
in which to return the number of rows fetched after a call to **SQLFetch** or
**SQLFetchScroll**; the number of rows affected by a bulk operation performed
by a call to **SQLSetPos** with an *Operation* argument of SQL_REFRESH; or the
number of rows affected by a bulk operation performed by **SQLBulkOperations**.
This number includes error rows. For more information, see Number of Rows
Fetched and Status. Setting this statement attribute sets the
SQL_DESC_ROWS_PROCESSED_PTR field in the IRD header. If the call to
**SQLFetch** or **SQLFetchScroll** that fills in the buffer pointed to by this
attribute does not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO, the contents of
the buffer are undefined.

Host rules (verified against `sdk/src/odbc/attributes.rs`): the host stores
`SQL_ATTR_ROW_ARRAY_SIZE` with the `SQL_ROWSET_SIZE` alias and accepts
`1..=65535`; a larger value is `SQL_ERROR`/`HY024` and leaves the stored value
unchanged. The host stores `SQL_ATTR_ROW_STATUS_PTR` and
`SQL_ATTR_ROWS_FETCHED_PTR` in the IRD header; both are honored by the
block-rowset fetch path.

### SQLBindParameter

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLBindParameter** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* was less than 1. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL_C_DEFAULT. |
| HY004 | Invalid SQL data type | The value specified for the argument *ParameterType* was neither a valid ODBC SQL data type identifier nor a driver-specific SQL data type identifier supported by the driver. |
| HY009 | Invalid argument value | (DM) The argument *ParameterValuePtr* was a null pointer, the argument *StrLen_or_IndPtr* was a null pointer, and the argument *InputOutputType* was not SQL_PARAM_OUTPUT. (DM) SQL_PARAM_OUTPUT, where the argument *ParameterValuePtr* was a null pointer, the C type was char or binary, and the BufferLength (*cbValueMax*) was greater than 0. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY021 | Inconsistent descriptor information | ... The value specified for the argument *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY090 | Invalid string or buffer length | (DM) The value in *BufferLength* was less than 0. (See the description of the SQL_DESC_DATA_PTR field in **SQLSetDescField**.) |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY105 | Invalid parameter type | (DM) The value specified for the argument *InputOutputType* was invalid. (See "Comments.") |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

*ParameterNumber* [Input] Parameter number, ordered sequentially in increasing
parameter order, starting at 1.

*InputOutputType* [Input] The type of the parameter. For more information, see
"*InputOutputType* Argument" in "Comments."

*ValueType* [Input] The C data type of the parameter. For more information, see
"*ValueType* Argument" in "Comments."

*ParameterType* [Input] The SQL data type of the parameter. For more
information, see "*ParameterType* Argument" in "Comments."

*ColumnSize* [Input] The size of the column or expression of the corresponding
parameter marker. For more information, see "*ColumnSize* Argument" in
"Comments."

*DecimalDigits* [Input] The decimal digits of the column or expression of the
corresponding parameter marker. For more information about column size, see
Column Size, Decimal Digits, Transfer Octet Length, and Display Size.

*ParameterValuePtr* [Deferred Input] A pointer to a buffer for the parameter's
data. For more information, see "*ParameterValuePtr* Argument" in "Comments."

*BufferLength* [Input/Output] Length of the *ParameterValuePtr* buffer in
bytes. For more information, see "*BufferLength* Argument" in "Comments."

*StrLen_or_IndPtr* [Deferred Input] A pointer to a buffer for the parameter's
length. For more information, see "*StrLen\_or\_IndPtr* Argument" in
"Comments."

An application calls **SQLBindParameter** to bind each parameter marker in a
SQL statement. Bindings remain in effect until the application calls
**SQLBindParameter** again, calls **SQLFreeStmt** with the SQL_RESET_PARAMS
option, or calls **SQLSetDescField** to set the SQL_DESC_COUNT header field of
the APD to 0.

If *ParameterNumber* in the call to **SQLBindParameter** is greater than the
value of SQL_DESC_COUNT, **SQLSetDescField** is called to increase the value of
SQL_DESC_COUNT to *ParameterNumber*.

The *InputOutputType* argument specifies the type of the parameter. This
argument sets the SQL_DESC_PARAMETER_TYPE field of the IPD. All parameters in
SQL statements that do not call procedures, such as **INSERT** statements, are
input parameters. ...

Host rules (verified against `.claude/rules/odbc-behavior.md` and the SDK
constants): `SQL_PARAM_INPUT` is 1, `SQL_C_SLONG` is -16, `SQL_INTEGER` is 4.
The host snapshots the APD bindings on each `SQLExecDirect`/`SQLExecute`,
converts the C value to the bound SQL type, and sends them as
`repeated Parameter { number, sql_type, value, input_output_type }` with
`input_output_type` 0 for input, 2 for input/output, and 4 for output. A
`SQL_C_SLONG` value of 1 bound to `SQL_INTEGER` with `ColumnSize` 10 and
`DecimalDigits` 0 sends `Parameter { number: 1, sql_type: SQL_INTEGER (4),
value: integer 1, input_output_type: 0 }`. An output-capable binding requires
`HelloResponse.supports_output_parameters` (else `HYC00` before any request);
the perf sidecar advertises false, and the parameter phase binds input only.

### SQLExecute

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLExecute** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return
code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. ... (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07002 | COUNT field incorrect | The number of parameters specified in **SQLBindParameter** was less than the number of parameters in the SQL statement contained in *\*StatementText*. ... |
| 07006 | Restricted data type attribute violation | The data value identified by the *ValueType* argument in **SQLBindParameter** for the bound parameter could not be converted to the data type identified by the *ParameterType* argument in **SQLBindParameter**. ... |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncation | The assignment of a character or binary value to a column resulted in the truncation of nonblank (character) or non-null (binary) characters or bytes. |
| 22002 | Indicator variable required but not supplied | NULL data was bound to an output parameter whose *StrLen_or_IndPtr* set by **SQLBindParameter** was a null pointer. |
| 22003 | Numeric value out of range | The prepared statement associated with the *StatementHandle* contained a bound numeric parameter, and the parameter value caused the whole (as opposed to fractional) part of the number to be truncated when assigned to the associated table column. ... |
| 22018 | Invalid character value for cast specification | *\*StatementText* contained a C type that was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. ... |
| 24000 | Invalid cursor state | A cursor was positioned on the *StatementHandle* by **SQLFetch** or **SQLFetchScroll**. ... A cursor was open on the *StatementHandle*. ... |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | ... |
| HY010 | Function sequence error | ... (DM) The *StatementHandle* was not prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | ... |
| HY105 | Invalid parameter type | The value specified for the argument *InputOutputType* in **SQLBindParameter** was SQL_PARAM_OUTPUT, and the parameter was an input parameter. |
| HYC00 | Optional feature not implemented | ... |
| HYT00 | Timeout expired | ... |
| HYT01 | Connection timeout expired | ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

**SQLExecute** executes a statement prepared by **SQLPrepare**. After the
application processes or discards the results from a call to **SQLExecute**, the
application can call **SQLExecute** again with new parameter values. For more
information about prepared execution, see Prepared Execution.

To execute a **SELECT** statement more than once, the application must call
**SQLCloseCursor** before reexecuting the **SELECT** statement.

If the value of the SQL_ATTR_PARAMSET_SIZE statement attribute is greater than
1 and the SQL statement contains at least one parameter marker, **SQLExecute**
executes the SQL statement once for each set of parameter values in the arrays
pointed to by the *\*ParameterValuePtr* argument in the calls to
**SQLBindParameter**. ...

**SQLExecute** can return any SQLSTATE that can be returned by **SQLPrepare**,
based on when the data source evaluates the SQL statement associated with the
statement.

Host rules (verified against `.claude/rules/odbc-behavior.md`): a statement
that was not prepared is `SQL_ERROR`/`HY010`; an open cursor is
`SQL_ERROR`/`24000`, both checked before any request. The host sends
`ExecuteRequest { connection_id, statement_id, max_rows: PAGE_SIZE, parameters }`
re-running the prepared query with the current APD bindings. A successful reply
installs the `Result` and first `Page` while keeping the prepared state, so the
statement is re-executable after its cursor is closed (`SQLFreeStmt(SQL_CLOSE)`
or `SQLCloseCursor`). The perf sidecar ignores `parameters` and returns the
prepared query's result (see the server contract).

### SQLPrepare

#### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

#### SQLSTATE (compact: the success/boundary rows relied on)

When **SQLPrepare** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated
SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType*
of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The return code
associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. ... (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | (DM) A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 42000 | Syntax error or access violation | *\*StatementText* contained a SQL statement that was not preparable or contained a syntax error. *\*StatementText* contained a statement for which the user did not have the required privileges. |
| 42S02 | Base table or view not found | ... *\*StatementText* contained a **SELECT** statement, and a specified table name or view name did not exist. ... |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | ... |
| HY009 | Invalid use of null pointer | (DM) *StatementText* was a null pointer. |
| HY010 | Function sequence error | ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL_NTS. |
| HYC00 | Optional feature not implemented | The concurrency setting was invalid for the type of cursor defined. ... |
| HYT00 | Timeout expired | ... |
| HYT01 | Connection timeout expired | ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

#### Argument rules

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL text string.

*TextLength* [Input] Length of *\*StatementText* in characters.

The application calls **SQLPrepare** to send a SQL statement to the data source
for preparation. ... The application can include one or more parameter markers
in the SQL statement. To include a parameter marker, the application embeds a
question mark (?) into the SQL string at the appropriate position.

The prepared statement associated with the statement handle can be re-executed
by calling **SQLExecute** until the application frees the statement with a call
to **SQLFreeStmt** with the SQL_DROP option or until the statement handle is
used in a call to **SQLPrepare**, **SQLExecDirect**, or one of the catalog
functions (**SQLColumns**, **SQLTables**, and so on).

Host rules (verified against `.claude/rules/odbc-behavior.md`): a null
`StatementText` is `HY009`; a zero or negative `TextLength` other than
`SQL_NTS` is `HY090`; an open cursor on the statement is `SQL_ERROR`/`24000`
before any request. A successful reply installs the IRD from
`OperationResponse.result`, records the prepared query, and opens no cursor; the
perf sidecar validates the query through `result::result` at prepare and
returns its metadata (empty for a non-query).

## Crate and dependency contract

`tools/perf` stays a workspace member, and it stays excluded from the root
gate's clippy/test invocations (`scripts/gate.ps1` and both `cargo test
--workspace` invocations in `scripts/test.ps1` already pass `--exclude
flex-odbc-perf`). The coder does not edit the scripts; `cargo fmt --all -- --
check` still checks the crate, and the crate is built and tested explicitly.

`tools/perf/Cargo.toml` additions (exact; no other new crates and no native
dependency):

```toml
[dependencies]
flex-odbc = { path = "../../sdk", features = ["test-trust-roots"] }
flex-odbc-proto = { path = "../../crates/flex-odbc-proto" }
flex-odbc-server = { path = "../../crates/flex-odbc-server" }
flex-odbc-test-support = { path = "../../crates/flex-odbc-test-support" }
serde.workspace = true
serde_json.workspace = true
sha2.workspace = true

[target.'cfg(windows)'.dependencies]
libloading.workspace = true
windows-sys = { workspace = true, features = [
    "Win32_Foundation",
    "Win32_System_LibraryLoader",
    "Win32_System_SystemInformation",
] }

[dev-dependencies]
tempfile.workspace = true
```

`flex-odbc` gains the `test-trust-roots` feature so `--library` can install the
minted certificate through `flex_odbc::ipc::trust_roots::TrustRootsGuard::install`.
`flex-odbc-server` supplies the sidecar SDK; `flex-odbc-test-support` supplies
`GrpcCommandServer`, `DriverConfigFixture`, and `DllTrustRootsGuard`. Both are
`publish = false` workspace crates. `libloading` resolves the `--dll` export
table; `windows-sys` already backs the machine tag; `sha2.workspace = true` is
added by `perf-measurement-integrity` for the lowercase hex SHA-256 artifact
digests and is already a workspace dependency. `tempfile` is already a
dev-dependency. The perf-owned sidecar is a mode of the same binary, not a
second binary and not a new crate.

Suggested (not mandated) module layout: `src/mock/server.rs` (the `--serve`
mode and `SessionHandler`), `src/mock/result.rs` (deterministic results and
pages), `src/mock/client.rs` (the transport trait and the `--library`/`--dll`
implementations), `src/mock/workload.rs` (non-scan phases), `src/mock/scan.rs`
(the scan phases).

## CLI contract

```text
flex-odbc-perf --local [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce]

flex-odbc-perf --target mock (--library | --dll PATH)
               [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce]
               [--scan-rows N] [--environments N] [--skip-lob]

flex-odbc-perf --serve --tls-cert PATH --tls-key PATH --bind ADDR --token-file PATH
```

- `--local` behaves exactly as in `perf-local.md`. `--scan-rows` and
  `--environments` are valid only with `--target mock`; supplying either with
  `--local` is a usage error naming the flag.
- `--skip-lob` omits the two LOB phases (`mock.lob.getdata.page` and
  `mock.lob.getdata.call`), which share one 120 MB stream regardless of
  `--iterations` and `--scan-rows`. It is valid only with `--target mock`;
  supplying it with `--local` or `--target sidecar` is a usage error naming
  the flag. The report lists the remaining phases in order.
- `--target mock` requires exactly one of `--library` or `--dll PATH`. Neither,
  or both, is a usage error.
- `--local` and `--target mock` are mutually exclusive. `--local` with
  `--library`/`--dll` is a usage error.
- `--target` accepts only `mock`. Any other value is a usage error naming
  `--target` and the value.
- `--dm` is a usage error ("not implemented"), as in `perf-local.md`. `--target`
  with no value, or an empty value, is a usage error.
- Defaults: `--iterations 30`, `--warmup 5`, `--scan-rows 1000000`,
  `--environments 4`, `--out` absent means stdout (as in `perf-local.md`).
- `--iterations N`: integer `>= 1`. `--warmup N`: integer `>= 0`.
  `--scan-rows N`: integer `>= 1`. `--environments N`: integer `>= 1`. A
  missing, non-numeric, or out-of-range value is a usage error naming the flag.
- `--out`, `--compare`, `--enforce` behave exactly as in `perf-local.md`
  (parent creation, stdout empty with `--out`, `--enforce` requires
  `--compare`, exit codes 0/2/3/1).
- Value flags may appear once; a duplicate is a usage error. `--enforce`,
  `--library`, and `--serve` may appear once.
- `--help`/`-h` prints the usage for the two benchmark modes (not `--serve`)
  to stdout and exits 0.
- The hidden `--serve` mode: all four server flags are required; a missing or
  malformed one is a usage error. `--serve` combined with any benchmark flag is
  a usage error. It prints `grpc listening on <local_addr>` to stderr (the
  exact prefix `GrpcCommandServer` parses) and serves until killed; it writes
  no report.
- The short human summary always goes to stderr. Stdout carries only the JSON
  report (when `--out` is absent).
- A usage error writes a message naming the flag and the reason to stderr,
  writes no report, and exits 2.

## Server contract (`--serve`)

The perf sidecar is started once per run by
`flex_odbc_test_support::GrpcCommandServer::start_with_env` with the command
`"<executable>" --serve` and the environment variable
`MOCK_SIDECAR_SCAN_ROWS` set to the run's `--scan-rows` value (the server
serves that many `perf_scan` rows; unset or invalid falls back to 1,000,000).
`GrpcCommandServer` mints a self-signed certificate
(`localhost`, `127.0.0.1`) and a token, writes both to a temporary directory,
and appends `--tls-cert <pem> --tls-key <pem> --bind 127.0.0.1:0 --token-file
<path>`. The executable is `std::env::current_exe()` at runtime and
`env!("CARGO_BIN_EXE_flex-odbc-perf")` inside the crate's integration tests. The
one process serves every channel (one channel per ODBC environment), so
handshake/connect/N-environment timing is not process-spawn noise.

`--serve` builds:

```rust
ServerConfig {
    bind: <parsed --bind>,
    tls: TlsIdentity {
        cert_pem: read(--tls-cert),
        key_pem: read(--tls-key),
        client_ca_pem: None,
    },
    token: Some(AuthToken::from_first_line(read(--token-file))),
    idle_timeout: Duration::ZERO,
    principal: "perf-sidecar".to_owned(),
    policy: None,
}
```

then `bind(config, factory)`, `eprintln!("grpc listening on {}", bound.local_addr())`,
and `bound.serve_blocking()`.

One `SessionFactory` creates one session per accepted channel. The handler:

- echoes `request_id` on every reply and sets `protocol_version = 1`;
- enforces protocol version 1: a request with any other version (or no body)
  gets an operation failure `08001` (`"unsupported protocol version"` /
  `"request had no body"`) and the session stays open;
- tracks per-session `connections: HashMap<connection_id, open: bool>`,
  `next_connection_id` (starts at 1), per-statement prepared SQL, and
  per-statement page cursors;
- supports exactly: `hello`, `alloc_env`, `set_env_attr`, `alloc_connect`,
  `connect`, `disconnect`, `free_connect`, `free_env`, `prepare`, `execute`,
  `exec_direct`, `fetch`, `free_stmt`, `free_cursor`, `get_info`, `get_tables`.
  Any other body is an operation failure `HYC00` (`"unsupported request"`);
- for an unknown `connection_id`, an operation failure `HY000`
  (`"unknown connection id"`); for a known but closed connection, `08003`
  (`"connection not open"`), matching the existing mock's shapes;
- returns `SessionReply { response, close: true }` for `free_env` so the SDK
  closes the channel; every other reply has `close: false`;
- advertises `supports_static_cursor: false`, `supports_set_pos: false`,
  `supports_bookmarks: false`, and no auth or output-parameter capabilities in
  the `hello` reply.

**SDK fact (see Conflicts/pending).** `flex-odbc-server` forces
`hello.supports_cancel = true` on the reply (`service.rs`). The perf sidecar
therefore advertises cancel support it does not use; the benchmark never sends
a cancel. `supports_static_cursor` is not forced and is advertised false.
`supports_set_pos` and `supports_bookmarks` are advertised false.

`perf-mock-phases` adds no request type. The existing `prepare`, `execute`, and
`exec_direct` handlers already serve every query known to `result::result`
(`select * from perf_columns200` and `select n from perf_small where n = ?`
included); `prepare` validates the query through `result::result` and returns
its metadata, and `execute` ignores the request's `parameters` (the mock
ignores the bound parameter value; see Results). The `get_tables` handler gains
one branch: when the forwarded `schema` filter is exactly `Some("perf_bulk")`,
it serves the 1,000-row bulk catalog; every other filter set (including all
null filters) serves the unchanged 1-row `perf_table` catalog. The other three
filters are ignored by the mock.

Reply shapes are identical to the existing conformance mock's for these
entries (the proto is unchanged):

| Request | Reply |
| --- | --- |
| `hello` | `HelloResponse { version: 1, implementation: "perf-sidecar", supports_cancel: false (forced true by the SDK), supports_static_cursor: false, supports_set_pos: false, supports_bookmarks: false, all auth/output-parameter bits false }` |
| `alloc_env` | success `OperationResponse` with `connection_id: 0` |
| `set_env_attr` | success `OperationResponse` (the host only sets `SQL_ATTR_ODBC_VERSION` to 3 here) |
| `alloc_connect` | success `OperationResponse { connection_id }`, inserting `connections[id] = false` |
| `connect` | success `OperationResponse { connection_id }`, setting `connections[id] = true` |
| `disconnect` | success `OperationResponse { connection_id }`, setting `connections[id] = false` |
| `free_connect` | success `OperationResponse { connection_id }`, removing the connection and its statements/cursors |
| `free_env` | success `OperationResponse { connection_id: 0 }`, `close: true` |
| `prepare` | success `OperationResponse` carrying `result: Some(<the known query's result metadata>)`, no page; stores the normalized query per statement |
| `execute` | success `OperationResponse` carrying the prepared query's `result` and first `Page`; the request's `parameters` are ignored |
| `exec_direct` | success `OperationResponse` carrying the query's `result` and first `Page` |
| `fetch` | success `OperationResponse` carrying the statement cursor's next `Page` |
| `free_stmt` | success `OperationResponse`, drops the statement's prepared text and cursor |
| `free_cursor` | success `OperationResponse`, drops the cursor page but keeps prepared text |
| `get_info` | `GetInfoResponse { success: true, value: Some(Text("perf-mock")) }` for `SQL_DBMS_NAME` (17); `08003` when not connected; `HYC00` for any other InfoType |
| `get_tables` | success `OperationResponse` carrying the five-column catalog and its first `Page`: the 1,000-row bulk catalog (`perf_table_0001`..`perf_table_1000`, page 1 500 rows `has_more true`, cursor `next_row: 501`) when `schema == Some("perf_bulk")`; otherwise the unchanged 1-row `perf_table` catalog (`has_more false`, cursor `next_row: 2`) |

The `OperationResponse` success fields are `success: true`, empty
`sql_state`/`error_message`, and `status = OperationStatus::Success`.

## Results, pages, and the synthetic scan

Everything is generated on demand; there is no fixture data file. The server
matches the normalized query text (trimmed, lowercased) exactly:

| Query | Result | Rows |
| --- | --- | --- |
| `select n from perf_small` | column `n` `SQL_INTEGER` (4), `column_size` 10, `decimal_digits` 0, not nullable | 10 |
| `select n from perf_small where n = ?` | column `n` `SQL_INTEGER` (4), `column_size` 10, `decimal_digits` 0, not nullable; the bound parameter is ignored and the result is the same as `select n from perf_small` | 10 |
| `select n from perf_pages` | column `n` `SQL_INTEGER` (4) | 250 |
| `select n from perf_row` | the eight all-family columns | 1 |
| `select * from perf_columns200` | 200 columns `col_001`..`col_200` cycling the eight all-family types (see below) | 1 |
| `select n from perf_scan` | the eight all-family columns | `--scan-rows` (default 1,000,000) |

Any other query is an operation failure `42000` (`"unknown query"`). This is a
tooling double, not a SQL engine. The bulk `SQLTables` catalog is not a client
query; it is an internal catalog source served by the `get_tables` branch (see
below) and recognized by the page/cursor machinery so the second page is
served through `fetch`.

### Eight all-family columns

`Column` fields are `name`, `type_code`, `column_size`, `decimal_digits`,
`nullable`.

| # | Name | SQL type (`type_code`) | `column_size` | `decimal_digits` | Nullable |
| --- | --- | --- | --- | --- | --- |
| 1 | `varchar_col` | `SQL_VARCHAR` 12 | 32 | 0 | no |
| 2 | `wvarchar_col` | `SQL_WVARCHAR` -9 | 32 | 0 | no |
| 3 | `bit_col` | `SQL_BIT` -7 | 1 | 0 | no |
| 4 | `decimal_col` | `SQL_DECIMAL` 3 | 10 | 2 | no |
| 5 | `integer_col` | `SQL_INTEGER` 4 | 10 | 0 | no |
| 6 | `double_col` | `SQL_DOUBLE` 8 | 15 | 0 | no |
| 7 | `timestamp_col` | `SQL_TYPE_TIMESTAMP` 93 | 23 | 3 | no |
| 8 | `binary_col` | `SQL_VARBINARY` -3 | 8 | 0 | no |

Text is ASCII on both `SQL_VARCHAR` and `SQL_WVARCHAR`; there is no
wide-character result matrix (`SQL_C_WCHAR` is not run across every family).

### Deterministic cell values

For a 1-based row index `i`, every cell is a pure function of `i` (no NULLs, no
empty strings, no variants):

| Column | Value |
| --- | --- |
| `varchar_col` | text `format!("row-{i}")` |
| `wvarchar_col` | text `format!("row-{i}")` |
| `bit_col` | bit `i % 2 == 0` |
| `decimal_col` | decimal unscaled `(i % 1_000_000) as i64`, scale 2 |
| `integer_col` | integer `i as i64` |
| `double_col` | double `i as f64 / 8.0` |
| `timestamp_col` | timestamp `2023-01-15`, hour `(i / 3600) % 24`, minute `(i / 60) % 60`, second `i % 60`, nanosecond 0 |
| `binary_col` | binary 4 bytes `[i as u8, (i >> 8) as u8, (i >> 16) as u8, (i >> 24) as u8]` |

So row 1 is `"row-1"`, not-bit, `0.01`, `1`, `0.125`, `01:00:00` on
2023-01-15, bytes `01 00 00 00`; row 101 is `"row-101"`, etc. Tests assert the
first and last rows exactly.

### 200-column row (`select * from perf_columns200`)

The query returns one row of 200 columns. Column `j` (1-based, `j = 1..=200`)
has name `format!("col_{j:03}")` (`col_001`..`col_200`) and takes the family
`(j - 1) % 8` from the eight all-family columns in the order of the table above
(varchar, wvarchar, bit, decimal, integer, double, timestamp, binary). Its
`type_code`, `column_size`, `decimal_digits`, and `nullable` are that family's
values from the table; the cell is that family's deterministic row-1 value
(the "Deterministic cell values" table with `i = 1`): `row-1`, `row-1`, bit 0,
decimal `0.01`, integer `1`, double `0.125`, timestamp 2023-01-15 01:00:00,
binary bytes `01 00 00 00`. Thus column 1 is varchar `col_001`, column 8 is
binary `col_008`, column 9 is varchar `col_009`, ..., column 193 is varchar
`col_193`, column 200 is binary `col_200`. Every column is non-NULL.

`result::result`/`row_count`/`row`/`page_at` must know this query:
`result::result` returns the 200-column metadata, `row_count` is 1, `row(1)`
returns the 200 cells, and `page_at` serves the single page (`first_row` 1,
`row_count` 1, `has_more` false). The server's existing `prepare`/`execute`/
`exec_direct` handlers need no new request handling.

### Bulk catalog (`SQLTables` with `SchemaName = "perf_bulk"`)

The five catalog columns are the same metadata as the small catalog
(`TABLE_CAT`, `TABLE_SCHEM`, `TABLE_NAME` `SQL_WVARCHAR` 128; `TABLE_TYPE`
`SQL_VARCHAR` 32; `REMARKS` `SQL_VARCHAR` 254; all nullable). The bulk catalog
has 1,000 rows; row `i` (1-based, `i = 1..=1000`) is `[NULL, NULL,
format!("perf_table_{i:04}"), "TABLE", NULL]`, i.e. `perf_table_0001` through
`perf_table_1000`, `TABLE_TYPE` `"TABLE"`, and NULL in `TABLE_CAT`,
`TABLE_SCHEM`, and `REMARKS`. The 1,000 rows are served in two 500-row pages by
the page rules below: page 1 rows 1..=500 (`first_row` 1, `row_count` 500,
`has_more` true) and page 2 rows 501..=1000 (`first_row` 501, `row_count` 500,
`has_more` false). The statement cursor records the next 1-based row, so after
page 1 its state is `next_row = 501`; a `fetch` request returns page 2 and
leaves `next_row = 1001`. The small catalog (`schema` other than `Some("perf_bulk")`)
remains the 1-row `perf_table` result with `has_more` false and cursor
`next_row = 2`.

### Pages

The host requests `PAGE_SIZE = 500` rows (`sdk/src/odbc/mod.rs`). A result of
`R` rows is served in `P = ceil(R / 500)` pages:

- page `k` (1-based) carries rows `(k-1)*500 + 1 ..= min(k*500, R)`;
- `Page { first_row: (k-1)*500 + 1, row_count: rows_on_page, has_more: k < P }`;
- the first page (`k = 1`) is returned by `execute`/`exec_direct` (and by
  `SQLTables` for the catalog);
- pages `2..=P` are returned to a `fetch` request, one page per request;
- the last page has `has_more: false`; once it is buffered the host sends no
  further `fetch` (a `SQLFetch` past the last row is host-local
  `SQL_NO_DATA`).

For `--scan-rows 250`: one page of 250 rows (`first_row` 1, `row_count` 250,
`has_more` false). For the default 1,000,000 rows: `P = 2,000` pages, all 500
rows except none short. `perf_columns200` is one page of 1 row. The bulk
catalog is two pages of 500 rows each (`first_row` 1 and 501, `has_more` true
then false).

## Report schema

`perf-local.md`'s schema is extended; `schema` stays `1` and the per-phase shape
is unchanged (`name`, `samples`, `p50_ns`, `p95_ns`, `p99_ns`,
`throughput_per_sec`).

Top level (all required): `schema` (integer, `1`), `mode` (`"mock"`),
`target` (`"mock"`), `transport` (`"library"` or `"dll"`), `generated_at`
(RFC3339 UTC), `iterations` (integer), `warmup` (integer), `scan_rows`
(integer; `options.scan_rows`, default `1,000,000` or `--scan-rows`),
`environments` (integer; `options.environments`, default `4` or
`--environments`), `mock_mode` (string; effective `MOCK_SIDECAR_MODE`: `"ok"`
when unset or empty, `"bench"`, `"bench-floor"`, and any other value maps to
`"ok"`), `cargo_profile`, `machine_tag` (object), `phases` (array). With
`--compare` only: `comparison` and, when a comparison re-ran regressed phases,
the optional `retry` object (`perf-local.md`). `--local` and `--target sidecar`
report `mock_mode: "none"`.

`machine_tag` keeps the 0-perf-core keys, the shared measurement-integrity keys
from `perf-local.md` (`iterations`, `warmup`, `scan_rows`, `environments`,
`mock_mode`, `commit`, and optional `dll_sha256`/`jar_sha256`), and adds two
optional members, serialized only when present:

| Key | Type | Mock-mode source |
| --- | --- | --- |
| `target` | string | `"mock"` |
| `transport` | string | `"library"`, `"dll"`, or `"dm"` |

For `--target mock`: `iterations`, `warmup`, `scan_rows`, `environments`, and
`mock_mode` equal the report's top-level values; `commit` is resolved as in
`perf-local.md`; `dll_sha256` is present for `--dll PATH` (hash `PATH`) and
`--dm` (hash `FLEX_ODBC_DLL`), and absent for `--library`; `jar_sha256` is
absent (no JAR is used). `--local` leaves `target`/`transport` absent, so its
JSON keys are the base keys plus the shared measurement-integrity keys.

Comparison is `perf-local.md`'s plus the mock calibrator preference list and
the mock-specific workload values:

- `matched` is true only when the current and baseline tags are
  **symmetrically equal** (every key present on either side is present and
  equal on both sides), except the four provenance keys: `commit`, `cpu`,
  `dll_sha256`, and `jar_sha256` (`ALWAYS_UNMATCHED_TAG_KEYS`) are ignored in
  every comparison (absolute and normalized, value, presence, and absence).
  There is no separate normalized ignore set: `NORMALIZED_UNMATCHED_TAG_KEYS`
  and the `normalized` matching parameter are removed, so the mock comparison
  (normalized by the calibrator preference list) and an absolute `--local`
  comparison use the same tag rule. A baseline captured on another CPU model
  or against another commit, DLL digest, or JAR digest still matches, and an
  ignored key present on only one side also matches. Missing keys on either
  side and extra keys on either side are mismatches for every other key,
  including `target`, `transport`, `iterations`, `warmup`, `scan_rows`,
  `environments`, and `mock_mode`. A local baseline compared against a
  mock run is therefore a mismatch, and a mock baseline compared against a
  local run is a mismatch (the keys `target`/`transport` are absent from the
  local tag). A mismatch never gates.
- For `--target mock`, `compare` takes the calibrator preference list
  `["mock.calibrate.cpu", "mock.env.parallel"]`: it picks the first name
  present in both the run and the baseline, records it as
  `comparison.calibrator`, and divides each compared phase's p95 by `scale`
  (the run's calibrator p95 over the baseline's). The chosen calibrator is the
  scale and is not a compared phase. If no candidate is present in both, it is
  an invalid-baseline runtime failure (exit 1), never a gate failure. On a
  machine-tag mismatch, `comparison.calibrator` is the first candidate
  (`mock.calibrate.cpu`) and no phases are compared. `--local` passes no
  calibrator and stays absolute.
- With matched tags, every current phase except the chosen calibrator must have
  a baseline entry and every baseline phase except the chosen calibrator must
  have a current entry; otherwise `compare` returns `Err` naming the missing
  phase and side (`baseline` or `run`), exits 1, writes no report, and is never
  a gate verdict. In particular a `--skip-lob` run compared against a baseline
  that includes the LOB phases (or the reverse) is a missing-phase error, not
  a silently shorter comparison. The legacy calibrator fallback
  (`mock.env.parallel`) applies only when both sides lack
  `mock.calibrate.cpu`.
- Per-phase and default tolerance are `perf-local.md`'s: the effective
  tolerance is the baseline phase's optional `tolerance_percent` override when
  present, else the baseline top-level `tolerance_percent` (default `200.0`);
  `regressed = gated && delta_percent > tolerance_percent` (strict `>`). All
  other comparison and enforcement behavior (per-phase delta, zero-or-negative
  baseline p95, `--enforce` exit 3, report-only exit 0) is unchanged.
- Single-phase retry on regression is `perf-local.md`'s: when the comparison is
  matched and a phase regressed, only the regressed phases are re-run (each on
  a fresh environment/DBC/connection, up to `MAX_RETRIES = 3` rounds, 1 s
  cooldown before each retry unless the test-only
  `FLEX_ODBC_PERF_RETRY_COOLDOWN_MS` overrides it, `RETRY_BUDGET = 120s`
  total), their samples are
  replaced, and the comparison is recomputed. The chosen calibrator
  (`mock.calibrate.cpu`, or the legacy `mock.env.parallel`) is never re-run, so
  `comparison.scale` stays the recorded run's. The report carries
  `retry: { attempts, phases }` when a retry ran, and stderr prints
  `flex-odbc-perf: retried N phase(s) in M attempt(s): <names>`.

Full example (`--scan-rows 250`, `--environments 2`, `--iterations 3`,
`--warmup 1`, `--transport library`; values illustrative, all 28 phases
shown; `dll_sha256`/`jar_sha256` absent for `--library`):

```json
{
  "schema": 1,
  "mode": "mock",
  "target": "mock",
  "transport": "library",
  "generated_at": "2026-12-24T14:05:09Z",
  "iterations": 3,
  "warmup": 1,
  "scan_rows": 250,
  "environments": 2,
  "mock_mode": "ok",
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
    "iterations": 3,
    "warmup": 1,
    "scan_rows": 250,
    "environments": 2,
    "mock_mode": "ok",
    "commit": "0123456789abcdef0123456789abcdef01234567",
    "target": "mock",
    "transport": "library"
  },
  "phases": [
    { "name": "mock.env.handshake", "samples": 3, "p50_ns": 2410000.0, "p95_ns": 3100000.0, "p99_ns": 3200000.0, "throughput_per_sec": 414937.8 },
    { "name": "mock.connect", "samples": 3, "p50_ns": 840000.0, "p95_ns": 900000.0, "p99_ns": 910000.0, "throughput_per_sec": 1190476.2 },
    { "name": "mock.prepare", "samples": 3, "p50_ns": 410000.0, "p95_ns": 430000.0, "p99_ns": 440000.0, "throughput_per_sec": 2439024.4 },
    { "name": "mock.execute", "samples": 3, "p50_ns": 430000.0, "p95_ns": 450000.0, "p99_ns": 460000.0, "throughput_per_sec": 2325581.4 },
    { "name": "mock.execute.param", "samples": 3, "p50_ns": 440000.0, "p95_ns": 460000.0, "p99_ns": 470000.0, "throughput_per_sec": 2272727.3 },
    { "name": "mock.fetch.page", "samples": 3, "p50_ns": 460000.0, "p95_ns": 480000.0, "p99_ns": 490000.0, "throughput_per_sec": 2173913.0 },
    { "name": "mock.getdata.small", "samples": 3, "p50_ns": 12500.0, "p95_ns": 13000.0, "p99_ns": 13100.0, "throughput_per_sec": 80000.0 },
    { "name": "mock.getdata.small.steady", "samples": 3, "p50_ns": 850000.0, "p95_ns": 875500.0, "p99_ns": 884000.0, "throughput_per_sec": 1176.5 },
    { "name": "mock.bindcol.small", "samples": 3, "p50_ns": 6200.0, "p95_ns": 6600.0, "p99_ns": 6700.0, "throughput_per_sec": 161290.3 },
    { "name": "mock.bindcol.small.steady", "samples": 3, "p50_ns": 45000.0, "p95_ns": 46800.0, "p99_ns": 47300.0, "throughput_per_sec": 22222.2 },
    { "name": "mock.catalog.tables", "samples": 3, "p50_ns": 450000.0, "p95_ns": 470000.0, "p99_ns": 480000.0, "throughput_per_sec": 2222222.2 },
    { "name": "mock.catalog.tables1000", "samples": 3, "p50_ns": 4200000.0, "p95_ns": 4500000.0, "p99_ns": 4600000.0, "throughput_per_sec": 238095.2 },
    { "name": "mock.info.dbms", "samples": 3, "p50_ns": 420000.0, "p95_ns": 440000.0, "p99_ns": 450000.0, "throughput_per_sec": 2380952.4 },
    { "name": "mock.wide.exec_direct", "samples": 3, "p50_ns": 470000.0, "p95_ns": 490000.0, "p99_ns": 500000.0, "throughput_per_sec": 2127660.0 },
    { "name": "mock.wide.info", "samples": 3, "p50_ns": 430000.0, "p95_ns": 450000.0, "p99_ns": 460000.0, "throughput_per_sec": 2325581.4 },
    { "name": "mock.columns200.fetch", "samples": 3, "p50_ns": 680000.0, "p95_ns": 720000.0, "p99_ns": 730000.0, "throughput_per_sec": 1470588.2 },
    { "name": "mock.env.parallel", "samples": 3, "p50_ns": 3900000.0, "p95_ns": 4200000.0, "p99_ns": 4250000.0, "throughput_per_sec": 256410.3 },
    { "name": "mock.calibrate.cpu", "samples": 3, "p50_ns": 3900000.0, "p95_ns": 4100000.0, "p99_ns": 4200000.0, "throughput_per_sec": 256410.3 },
    { "name": "mock.convert.query", "samples": 3, "p50_ns": 8200000.0, "p95_ns": 8500000.0, "p99_ns": 8600000.0, "throughput_per_sec": 121951.2 },
    { "name": "mock.convert.page", "samples": 3, "p50_ns": 2100000.0, "p95_ns": 2200000.0, "p99_ns": 2250000.0, "throughput_per_sec": 476190.5 },
    { "name": "mock.scan.getdata.call", "samples": 2000, "p50_ns": 2100.0, "p95_ns": 3400.0, "p99_ns": 4200.0, "throughput_per_sec": 476190.5 },
    { "name": "mock.scan.getdata.page100", "samples": 3, "p50_ns": 1680000.0, "p95_ns": 1720000.0, "p99_ns": 1740000.0, "throughput_per_sec": 595.2 },
    { "name": "mock.scan.bindcol.call", "samples": 250, "p50_ns": 900.0, "p95_ns": 1600.0, "p99_ns": 2200.0, "throughput_per_sec": 1111111.1 },
    { "name": "mock.scan.bindcol.page100", "samples": 3, "p50_ns": 90000.0, "p95_ns": 95000.0, "p99_ns": 98000.0, "throughput_per_sec": 11111.1 },
    { "name": "mock.block.fetch", "samples": 3, "p50_ns": 90000.0, "p95_ns": 95000.0, "p99_ns": 97000.0, "throughput_per_sec": 11111.1 },
    { "name": "mock.block.fetch_scroll", "samples": 3, "p50_ns": 92000.0, "p95_ns": 97000.0, "p99_ns": 99000.0, "throughput_per_sec": 10869.6 },
    { "name": "mock.lob.getdata.page", "samples": 30, "p50_ns": 2100000.0, "p95_ns": 2400000.0, "p99_ns": 2500000.0, "throughput_per_sec": 476190.5 },
    { "name": "mock.lob.getdata.call", "samples": 2400, "p50_ns": 45000.0, "p95_ns": 60000.0, "p99_ns": 70000.0, "throughput_per_sec": 22222.2 }
  ]
}
```

`phases` is ordered exactly as the phase table below. The 22 non-scan,
non-LOB phases (including the two steady-state small phases and the two block
phases) have `samples == iterations`; the four scan phases and the two LOB
phases have the counts defined in the phase table, never `iterations`. Every
recorded sample is kept; there is no outlier discard. No report field is added
for the steady or block per-row metrics; acceptance computes them from
`p50_ns`/`p95_ns` (see the acceptance arithmetic). Write the report with a
trailing newline.

## `scripts/perf.ps1` mock wrapper and release baseline

The mock wrapper is already implemented by PR #812 (commit e79a7873) and is
not re-spec'd here; the full switch matrix is frozen in `perf-dm-nightly.md`,
and `-Profile` is specified in `perf-local.md`. For `-Target mock`:

- `-Target mock` (without `-Dm`) runs `--target mock --library ...` by
  default; with `-Dll <path>` (and without `-Dm`) it selects the direct-DLL
  transport: the path is resolved against the repository root when not rooted,
  must name an existing file, is exported as `FLEX_ODBC_DLL`, and is passed as
  `--dll <path>` instead of `--library`. `-Dm` stays the Driver Manager switch.
- `-ScanRows N` (mock only, `>= 1`) is passed as `--scan-rows N`;
  `-Environments N` (mock or java/h2, `>= 1`) is passed as
  `--environments N`; when unbound the tool defaults (1,000,000 rows,
  4 environments) apply. `-SkipLob` (mock only) is passed as `--skip-lob`,
  omitting the two LOB phases; without `-Target mock` it is a usage error
  naming `-SkipLob`.
- The cargo fallback is `cargo run --locked -q -p flex-odbc-perf -- ...`
  (`--release` after `--locked` with `-Profile release`); the prebuilt
  `CARGO_BIN_EXE_flex-odbc-perf` branch runs that binary directly, and a set
  variable naming a missing file exits 1 naming the path instead of falling
  back to cargo (CI speedup step 1).
- P11's acceptance is pinned by `perf_script_dll_mode`,
  `perf_script_environments`, and `perf_script_cargo_locked` in
  `tools/perf/tests/dm_script.rs`: `.\scripts\perf.ps1 -Target mock -Dll
  <path>` yields the same 28-phase list as the raw command and a
  `transport: "dll"` report.

### Release baseline (`tools/perf/baselines/mock-release.json`)

One checked-in release baseline, captured on the GitHub `windows-latest` runner
by the `perf_release_capture` dispatch job in `.github/workflows/perf-benchmark.yml`
with the same command the CI `perf` job runs (Stage 2, `perf-ci-stage2`):

```powershell
.\scripts\perf.ps1 -Target mock -Dll target\test-dll\debug\flex_odbc.dll -Profile release -ScanRows 100000 -Out target\perf\mock-dll.json
```

DLL transport, defaults: 30 iterations, 5 warmup, `--scan-rows 100000`,
`--environments 4`, no `--skip-lob`. Required content: `schema: 1`,
`mode: "mock"`, `target: "mock"`, `transport: "dll"`, `iterations: 30`,
`warmup: 5`, `cargo_profile: "release"`, `machine_tag.cargo_profile:
"release"`, `machine_tag.target: "mock"`, `machine_tag.transport: "dll"`,
`machine_tag.dll_sha256` (the lowercase hex SHA-256 of the test DLL),
`machine_tag.commit` (the capture commit; ignored in every comparison), and all
28 phase names in `mock::PHASES` order. The 22 non-scan/non-LOB phases
(including `mock.execute.param`, the two steady-state small phases,
`mock.catalog.tables1000`, `mock.columns200.fetch`, `mock.block.fetch`, and
`mock.block.fetch_scroll`) have `samples == 30`; the four `mock.scan.*` phases
have, in phase order, `800_000` (`mock.scan.getdata.call`), `1_000`
(`mock.scan.getdata.page100`), `100_000` (`mock.scan.bindcol.call`), and
`1_000` (`mock.scan.bindcol.page100`) samples; the two `mock.lob.*` phases
have `[30, 2_400]`. No `jar_sha256`, `dm_version`, or `driver_registered` key;
`tolerance_percent` is optional (default 200.0). The existing debug baselines
(`java-h2.json`, `mock-dm.json`, `java-h2-dm.json`) are unchanged by P10
(`java-h2.json`'s `tolerance_percent` is raised to 200.0 by P1–P3). The local
release baseline (`tools/perf/baselines/local-release.json`) is specified in
`perf-local.md` and is captured by the same dispatch job. The DM baseline
`tools/perf/baselines/mock-dm.json` was refreshed to the 28 `mock::PHASES`
names from the 2026-12-24 nightly artifact (`perf-dm-baseline-refresh`);
`report::dm_baselines_are_valid` requires the exact `mock::PHASES` order, and a
phase missing from either side is a hard failure (exit 1), never a silent
skip. The coder does not hand-edit `mock-dm.json`.

Cross-profile: `cargo_profile` is a machine-tag key, so a debug report
compared against `mock-release.json` (or a release report against a debug
baseline) is `matched: false` with an empty `comparison.phases` and never
gates. P10 acceptance: three consecutive release mock runs on the same tag
give a median `mock.execute` p95 of at most 620,250 ns (50% of the debug audit
median 1,240,500 ns, per P6's acceptance); the coder cites the measured
release values.

## Phases and timed call sequences

`PAGE_SIZE = 500`. Setup (registry key, `GrpcCommandServer`, trust roots,
one long-lived connected environment/connection used by the small phases) is
outside every clock and outside every reset. Each non-scan, non-LOB phase (22
phases: all phases except the four scan phases and the two LOB phases) runs
`warmup` unrecorded samples then `iterations` recorded ones; a sample is one
execution of the timed call sequence, timed with `std::time::Instant` and
stored in nanoseconds. Scan and LOB phases run once (no warm-up) and their
samples are per call or per page. The two `mock.convert.*` phases are specified
in `perf-datatype-conversion.md`: they honor `--iterations`/`--warmup` and
allocate their own environment and connection like the scan phases.

The 28-phase order, module ownership, and sample counts are fixed:

| # | Phase | Module | Samples |
| --- | --- | --- | --- |
| 1 | `mock.env.handshake` | `workload` | `iterations` |
| 2 | `mock.connect` | `workload` | `iterations` |
| 3 | `mock.prepare` | `workload` | `iterations` |
| 4 | `mock.execute` | `workload` | `iterations` |
| 5 | `mock.execute.param` | `workload` | `iterations` |
| 6 | `mock.fetch.page` | `workload` | `iterations` |
| 7 | `mock.getdata.small` | `workload` | `iterations` |
| 8 | `mock.getdata.small.steady` | `workload` | `iterations` |
| 9 | `mock.bindcol.small` | `workload` | `iterations` |
| 10 | `mock.bindcol.small.steady` | `workload` | `iterations` |
| 11 | `mock.catalog.tables` | `workload` | `iterations` |
| 12 | `mock.catalog.tables1000` | `workload` | `iterations` |
| 13 | `mock.info.dbms` | `workload` | `iterations` |
| 14 | `mock.wide.exec_direct` | `workload` | `iterations` |
| 15 | `mock.wide.info` | `workload` | `iterations` |
| 16 | `mock.columns200.fetch` | `workload` | `iterations` |
| 17 | `mock.env.parallel` | `workload` | `iterations` |
| 18 | `mock.calibrate.cpu` | `workload` | `iterations` |
| 19 | `mock.convert.query` | `convert` | `iterations` |
| 20 | `mock.convert.page` | `convert` | `iterations` |
| 21 | `mock.scan.getdata.call` | `scan` | `scan_rows * 8` |
| 22 | `mock.scan.getdata.page100` | `scan` | `ceil(scan_rows / 100)` |
| 23 | `mock.scan.bindcol.call` | `scan` | `scan_rows` |
| 24 | `mock.scan.bindcol.page100` | `scan` | `ceil(scan_rows / 100)` |
| 25 | `mock.block.fetch` | `scan` (block) | `iterations` |
| 26 | `mock.block.fetch_scroll` | `scan` (block) | `iterations` |
| 27 | `mock.lob.getdata.page` | `lob` | `30` |
| 28 | `mock.lob.getdata.call` | `lob` | `2_400` |

`mock::PHASES` is the 28 names in this order; `workload::PHASES` is the 18
names 1-18, `convert::PHASES` the 2 names 19-20, `scan::PHASES` the 6 names
21-26 (the four scan phases plus the two block phases), and `lob::PHASES` the
2 names 27-28. `mock::run` emits them in exactly that concatenation order;
`PHASES[16] == "mock.env.parallel"`, `PHASES[17] == "mock.calibrate.cpu"`, and
`PHASES[26..]` are the two LOB phases. The block phases may live in a
`block` helper inside `scan.rs` or a `scan` submodule, but they are in
`scan::PHASES` and are non-scan (`samples == iterations`).

Every `--target mock` benchmark run (`Parsed::Run`) first performs the
discarded warm-up process run specified in `perf-local.md` ("Warm-up process
run"), unless the test-only `FLEX_ODBC_PERF_NO_WARMUP=1` environment variable
suppresses it (only the exact value `"1"` suppresses it; benchmark tests set it
so they skip the extra process, and a recorded run leaves it unset):
`lib.rs::run` spawns `current_exe()` once with the same arguments minus
`--out <path>`, `--compare <path>`, `--enforce`, `--require-match`,
`--scan-rows <N>`, `--skip-lob`, `--iterations <N>`, and `--warmup <N>`,
appending `--skip-lob --scan-rows 1000 --iterations 1 --warmup 0`, with
`FLEX_ODBC_PERF_WARMUP_CHILD=1`; the child runs the mock workload with
that cheap scan, one iteration, no warmup, and no LOB phases (including its
own `--serve` sidecar),
writes no `--out` file, and does no comparison, and the parent then runs the
recorded workload with its own `--serve` sidecar. The warm-up child's stdout is discarded and its stderr is
captured; a failing warm-up child aborts the parent with an error containing
the child's stderr and exit 1. A process that sees
`FLEX_ODBC_PERF_WARMUP_CHILD=1` skips spawning a warm-up child, and `--serve`
never spawns one. Parent and child read the same inherited `MOCK_SIDECAR_MODE`,
so `mock_mode` is identical in both; only the parent's report is written.

`mock.calibrate.cpu` is host-side: fixed CPU work in the benchmark process with
no driver call, no I/O, and no allocation, deterministic, using
`std::hint::black_box` so the optimizer cannot elide it. It is measured with
the same `measure()` helper (warmup unrecorded, then `iterations` recorded
samples), and its p95 is in the millisecond range (comparable to
`mock.env.parallel`) so the scale is stable. It is report-only: the comparison
excludes the chosen calibrator from compared phases. The two `mock.lob.*`
phases share one pass over the 120 MB `perf_lob` result (600 rows of 200,000
bytes) and ignore `--iterations` and `--scan-rows`; `--skip-lob` omits them.

One environment (`SQLAllocHandle(SQL_HANDLE_ENV)`, then
`SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION, SQL_OV_ODBC3)`), one DBC, and one
connection are created once for the shareable small phases; each phase
allocates its own fresh statement where the table says so. Connection string is
`"DSN=mock;"` with `SQL_DRIVER_NOPROMPT`; the driver key is the
`DriverConfigFixture`'s.

| Phase | Timed call sequence (one sample) | Reset outside the clock |
| --- | --- | --- |
| `mock.env.handshake` | `SQLAllocHandle(SQL_HANDLE_ENV, NULL, &env)` then `SQLFreeHandle(SQL_HANDLE_ENV, env)` | none (each sample opens and closes its own channel) |
| `mock.connect` | `SQLAllocHandle(SQL_HANDLE_DBC, shared_env, &dbc)`, `SQLDriverConnect(dbc, "DSN=mock;", SQL_NTS, NULL, 0, NULL, SQL_DRIVER_NOPROMPT)`, `SQLDisconnect(dbc)`, `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` | none |
| `mock.prepare` | one `SQLPrepare(stmt, "select n from perf_small", SQL_NTS)` | none (no cursor is open; a later prepare replaces the text) |
| `mock.execute` | one `SQLExecute(stmt)` on the statement prepared with `select n from perf_small` | `SQLFreeStmt(stmt, SQL_CLOSE)` (§ sends `free_cursor`) |
| `mock.execute.param` | one `SQLExecute(stmt)` on the statement prepared with `select n from perf_small where n = ?` and bound with one input parameter (§ P9) | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.fetch.page` | one `SQLFetch(stmt)` that consumes the 501st row and so sends the `fetch` request for page 2 of `select n from perf_pages` | `SQLFreeStmt(stmt, SQL_CLOSE)`, `SQLExecute(stmt)`, then 500 `SQLFetch` calls to drain page 1 |
| `mock.getdata.small` | one `SQLFetch(stmt)` then one `SQLGetData` per column of `select n from perf_row` with the C targets below | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.getdata.small.steady` | the eight `SQLGetData` calls of each timed row (rows 51..=100 at the default window; § P12) of the 100-row window of `perf_scan`, summed over the rows | `SQLFreeStmt(stmt, SQL_CLOSE)`, `SQLExecute(stmt)`, drain the first `head` rows (50 at the default window) including their eight `SQLGetData` reads (§ P12) |
| `mock.bindcol.small` | one `SQLFetch(stmt)` writing the eight ARD bindings on `select n from perf_row` | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.bindcol.small.steady` | the bound `SQLFetch` calls of each timed row (rows 51..=100 at the default window; § P12) of the 100-row window of `perf_scan`, summed over the rows | `SQLFreeStmt(stmt, SQL_CLOSE)`, `SQLExecute(stmt)`, drain the first `head` rows (50 at the default window) with bound fetches (§ P12) |
| `mock.catalog.tables` | `SQLTables(stmt, NULL, SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS)`, then one `SQLFetch(stmt)` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.catalog.tables1000` | one `SQLTables(stmt, NULL, SQL_NTS, "perf_bulk", SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS)` plus draining all 1,000 rows with bound `SQLFetch` (§ P9) | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.info.dbms` | `SQLGetInfo(dbc, SQL_DBMS_NAME, buf[256], 256, &len)` on the shared connection | none |
| `mock.wide.exec_direct` | `SQLExecDirectW(stmt, L"select n from perf_small", SQL_NTS)` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.wide.info` | `SQLGetInfoW(dbc, SQL_DBMS_NAME, buf[256], 256, &len)` on the shared connection | none |
| `mock.columns200.fetch` | one `SQLFetch(stmt)` of `select * from perf_columns200`, then `SQLGetData` for all 200 columns (§ P9) | `SQLFreeStmt(stmt, SQL_CLOSE)`, `SQLExecute(stmt)` |
| `mock.env.parallel` | spawn `--environments` threads, each doing env alloc → `SQL_OV_ODBC3` → DBC alloc → driver connect → disconnect → DBC free → ENV free; join all; the sample is the wall-clock spawn-to-join duration | none |
| `mock.calibrate.cpu` | fixed CPU work in the benchmark process (no driver call, no I/O, no allocation), deterministic, `std::hint::black_box`; one sample is one execution of the fixed work | none |
| `mock.convert.query` | one `SQLExecDirect` of the `perf_convert` query, then fetch every row and read every column with its non-default `SQLGetData` target (`perf-datatype-conversion.md`) | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.convert.page` | one page of `SQLFetch` calls over the 500 bound rows of the `perf_convert` query (one page, no round trip) | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.scan.getdata.call` | each `SQLGetData` call of the scan variant is one sample | scan runs once for both getdata phases; see below |
| `mock.scan.getdata.page100` | one 100-row window of the scan variant is one sample; `SQLFetch` advances outside the clock and the window times the eight `SQLGetData` calls per row summed (§ Scan contract) | scan runs once for both getdata phases |
| `mock.scan.bindcol.call` | each `SQLFetch` call of the bound scan variant is one sample | scan runs once for both bindcol phases |
| `mock.scan.bindcol.page100` | one 100-row window of the bound scan variant is one sample; the window times the bound `SQLFetch` calls (§ Scan contract) | scan runs once for both bindcol phases |
| `mock.block.fetch` | one 100-row block page: 10 `SQLFetch(stmt)` calls at row array size 10, each returning 10 rows (§ Block cursor phases) | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.block.fetch_scroll` | one 100-row block page: 10 `SQLFetchScroll(stmt, SQL_FETCH_NEXT, 0)` calls at row array size 10, each returning 10 rows (§ Block cursor phases) | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.lob.getdata.page` | reading one page of the `perf_lob` result (20 rows, each streamed with `SQLGetData`) is one sample; 30 samples | the LOB query executes once for both LOB phases; no per-sample reset |
| `mock.lob.getdata.call` | each data-bearing `SQLGetData` call of the `perf_lob` stream is one sample (4 calls per row); 2,400 samples | the LOB query executes once for both LOB phases; no per-sample reset |

Buffer and binding table for `mock.getdata.small`, the scan, the steady-state
small phases, `mock.bindcol.small`, `mock.columns200.fetch`, and the block
phases (`Column` = position 1-8):

| Column | C target | Buffer / indicator |
| --- | --- | --- |
| `varchar_col` | `SQL_C_CHAR` | 64 bytes; `SQLLEN` indicator = converted bytes |
| `wvarchar_col` | `SQL_C_WCHAR` | 64 bytes; indicator = UTF-16LE bytes |
| `bit_col` | `SQL_C_BIT` | 1 byte; indicator 1 |
| `decimal_col` | `SQL_C_DOUBLE` | 8 bytes; indicator 8 |
| `integer_col` | `SQL_C_SLONG` | 4 bytes; indicator 4 |
| `double_col` | `SQL_C_DOUBLE` | 8 bytes; indicator 8 |
| `timestamp_col` | `SQL_C_TYPE_TIMESTAMP` | 16-byte `#[repr(C)]` struct (`TIMESTAMP_STRUCT`); indicator 16 |
| `binary_col` | `SQL_C_CHAR` | 16 bytes; indicator = converted bytes (hex text) |

`SQLBindCol` is called in setup for `mock.bindcol.small`, `mock.bindcol.small.steady`,
the bound scan variant, `mock.columns200.fetch` (read path below), and the
block phases; `SQLExecute`/`SQLExecDirect` preserves ARD bindings, so the
per-iteration reset does not re-bind. The date/time struct definitions mirror
`perf-local.md` (`TIMESTAMP_STRUCT` is `i16, u16, u16, u16, u16, u16, u32`).

Array-mode binding for the block phases (column-wise, `SQL_ATTR_ROW_ARRAY_SIZE =
10`, `SQL_ATTR_ROW_BIND_TYPE = SQL_BIND_BY_COLUMN`): each column's data buffer
is 10 elements of the C target's size (`varchar_col` and `wvarchar_col` 10 ×
64 bytes, `binary_col` 10 × 16 bytes, fixed targets 10 × their C size), and
each column has a 10-element `[SQLLEN; 10]` indicator array (stride 8 bytes).
`SQL_ATTR_ROW_STATUS_PTR` points to a `[SQLUSMALLINT; 10]` array;
`SQL_ATTR_ROWS_FETCHED_PTR` points to one `SQLULEN` (the reference defines it
as a single `SQLULEN *`, not an array). The eight columns are the same eight
as the table above. A short last rowset at small `--scan-rows` keeps the same
10-element arrays: valid rows get `SQL_ROW_SUCCESS`, the unused tail elements
`SQL_ROW_NOROW`, and `SQL_ATTR_ROWS_FETCHED_PTR` counts only the valid rows.

`mock.info.dbms`/`mock.wide.info` use `SQL_DBMS_NAME` (17), which the host
forwards, so the reply is the served `"perf-mock"` text (8 bytes plus NUL,
well inside 256). `mock.wide.info` passes `BufferLength = 256` (even), per the
reference's Unicode rule.

### Scan contract

Each scan variant executes `select n from perf_scan` once and walks every row
in a single pass that records both its `.call` and `.page100` phases (the
phrase "samples equals the number of pages or calls" means these phases
ignore `--iterations`):

- `mock.scan.getdata.call`: `SQLFetch` each row and run the eight `SQLGetData`
  calls above; every individual `SQLGetData` call is one sample. Samples =
  `scan_rows * 8` (8,000,000 at the default).
- `mock.scan.getdata.page100`: sample is one fixed 100-row measurement window
  (`SCAN_PAGE_ROWS = 100`). The `SQLFetch` calls that advance the cursor over
  the window (including the `fetch` round trip when the window reaches a new
  host page; page 1's data arrived with `execute`) run **outside** the clock.
  The window clock starts after the last advancing `SQLFetch` and times the
  eight `SQLGetData` calls per row, summed over the window's rows (up to
  `SCAN_PAGE_ROWS`; the last window may be shorter). Samples =
  `ceil(scan_rows / SCAN_PAGE_ROWS)`.
- `mock.scan.bindcol.call`: bind the eight columns once, then `SQLFetch` every
  row; every individual `SQLFetch` call is one sample. Samples = `scan_rows`.
- `mock.scan.bindcol.page100`: sample is one fixed 100-row measurement window
  of the bound scan variant; the window times the bound `SQLFetch` calls over
  the window's rows (including any `fetch` round trip; the last window may be
  shorter). Samples = `ceil(scan_rows / SCAN_PAGE_ROWS)`.

`P = ceil(scan_rows / SCAN_PAGE_ROWS)` with `SCAN_PAGE_ROWS = 100`, independent
of the host page size. A scan phase's report entry has
`samples = P` or `samples = scan_rows * 8` / `scan_rows` as above, and the
normalized metrics. `--warmup` does not apply to a scan phase; the scan's own
pre-pass is the one execution. The scan is one pass per variant, so the four
scan phases are two executions of the query (one getdata pass, one bindcol
pass). `mock.scan.getdata.page100` and
`mock.scan.bindcol.page100` are the renamed `.page` phases; the `.page` names
no longer exist in `mock::PHASES`, `scan::PHASES`, or a report.

Scan acceptance arithmetic (P7; the coder records the three-run measured values
in the implementation commit): with `SCAN_PAGE_ROWS = 100`, the per-row bound
cost implied by a window sample is `p50(bindcol.page100) / 100` and the
per-call bound cost is `p50(bindcol.call)`; the acceptance requires
`p50(bindcol.page100) / 100` within 20% of `p50(bindcol.call)`. For the
getdata window the window sums 100 rows × 8 calls, so the implied per-call cost
is `p50(getdata.page100) / 800` and the acceptance requires
`p50(getdata.page100) / 100` within 20% of `8 * p50(getdata.call)`. Both
comparisons use the same run's report entries. When a short final window makes
the sample count non-uniform, the acceptance uses the median `p50` values as
reported (the coder records the observed values; a default `--scan-rows
1000000` run has 10,000 full windows).

### Steady-state small phases (P12)

`mock.getdata.small.steady` and `mock.bindcol.small.steady` are non-scan
phases: they run `measure(iterations, warmup, reset, timed)` with
`samples == iterations` (30 default), and honor `--iterations`/`--warmup`. Both
use the first `window = min(scan_rows, 100)` rows of `select n from perf_scan`
so the same `scan_rows` tag keys their data size. Let
`head = min(50, window - 1)` (50 at the default window) and
`rows_timed = min(50, window - head)`; the timed rows are the 1-based rows
`head + 1 ..= head + rows_timed` (window 100: head 50, rows_timed 50, rows
51..=100). The 50-row head keeps the timed rows past the measured
post-`SQLExecute` cold region: the 2026-12-24 audit-tag probe over the old
timed loop (rows 11..=90) showed ~31–32 µs/row for rows 11..=26, a decay from
29.8 to 19.8 µs over rows 27..=36, ~18 µs through row 42, and a flat 16.8–17.3
µs/row from row 43 onward; page-install/first-touch cost, not RPC or
`SQLGetData` cost. Edge cases are deterministic and `rows_timed >= 1` for
every `scan_rows >= 1`: scan_rows 100 (and 250, 1,000,000) → window 100, head
50, rows_timed 50, rows 51..=100; scan_rows 50 → window 50, head 49,
rows_timed 1, row 50; scan_rows 10 → window 10, head 9, rows_timed 1, row 10;
scan_rows 1 → window 1, head 0, rows_timed 1, row 1. No phase divides by zero.

- Reset (outside the clock): `SQLFreeStmt(stmt, SQL_CLOSE)` (§ sends
  `free_cursor`), `SQLExecute(stmt)` to re-run `select n from perf_scan`, then
  advance through the first `head` rows. For `getdata.small.steady` the drain
  reads all eight `SQLGetData` cells of each drained row; for
  `bindcol.small.steady` the drain is bound `SQLFetch` calls (reading the
  bound cells). The drain includes the first advancing `SQLFetch`; its purpose
  is to leave the cursor on row `head` (row 50 at the default window) with the
  IPC stream, host page buffer, and per-row cache warm, paying the
  page-install/first-touch cold cost outside the clock.
- Timed (inside the clock): for `getdata.small.steady`, advance the `SQLFetch`
  calls for the timed rows outside the clock, and time only the eight
  `SQLGetData` calls per timed row (same C targets as the buffer table),
  summed over the `rows_timed` rows. For `bindcol.small.steady`, time the
  bound `SQLFetch` calls for the `rows_timed` timed rows. The timed rows are
  at most rows 51..=100, so they stay inside the first 500-row host page
  installed by the reset's `SQLExecute` and no `fetch` round trip occurs in
  the timed window. The clock stops after the last timed row; the cursor is
  closed by the next reset.
- Each phase reports the usual sample vector; the per-row value is derived at
  comparison/read time as `p50_ns / rows_timed` (and `p95_ns / rows_timed`);
  no new report field is added.
- Acceptance (unchanged): `getdata.small.steady` per-row p50
  (`p50_ns / rows_timed`) within 20% of `8 * p50(mock.scan.getdata.call)`.
  The cold-region evidence behind the 50-row head: at the old head 10 the
  timed rows 11..=90 had a three-run median p50 of 1,849,700 ns over 80 rows =
  23,121 ns/row against `8 * 2,100 = 16,800 ns` (+37.6%), because rows 11..~42
  were still in the cold region; rows 43 onward are flat at 16.8–17.3 µs/row,
  so the revised timed rows 51..=100 sit past the cold region. For
  `bindcol.small.steady`, the coder records the per-row p50 against
  `p50(mock.scan.bindcol.call)` (at the old window: 1,540,200 ns / 80 =
  19,252 ns/row against 11,500 ns, +67.4%) and the cold `mock.bindcol.small`
  p50 (old window: 26,700 ns); the steady phase is report-only where no 20%
  bound is stated, and the coder records the three-run measured values in the
  implementation commit.

### Block cursor phases (P8)

`mock.block.fetch` and `mock.block.fetch_scroll` are non-scan phases in
`scan::PHASES`: one sample is one 100-row block page per iteration
(`samples == iterations`, 30 default), and they honor `--iterations`/`--warmup`.
Setup (outside every clock): allocate a fresh statement, set
`SQL_ATTR_ROW_ARRAY_SIZE` to 10, set `SQL_ATTR_ROW_STATUS_PTR` to the
10-element status array and `SQL_ATTR_ROWS_FETCHED_PTR` to one `SQLULEN` (see
the array-mode binding above), bind the eight columns
array-mode (column-wise, 10 elements each), and `SQLPrepare(stmt, "select n
from perf_scan", SQL_NTS)`. Reset (outside the clock): `SQLFreeStmt(stmt,
SQL_CLOSE)`, then `SQLExecute(stmt)`. Timed (one sample): 10 `SQLFetch(stmt)`
calls for `mock.block.fetch`, or 10 `SQLFetchScroll(stmt, SQL_FETCH_NEXT, 0)`
calls for `mock.block.fetch_scroll`; each call must return `SQL_SUCCESS`,
report 10 rows fetched, and mark all 10 status elements `SQL_ROW_SUCCESS`
(except a short last rowset at small `--scan-rows`, where the valid rows are
`SQL_ROW_SUCCESS`, the tail is `SQL_ROW_NOROW`, and rows fetched is the valid
count). `R = min(scan_rows, 100)` rows are read per sample with
`calls = ceil(R / 10)` fetch calls (10 at scan_rows ≥ 100; at CI smoke
`scan_rows = 200`, R = 100 and 10 calls). The coder also deterministically
checks one bound cell of the first rowset (e.g. `integer_col` of row 1 is 1)
so the block path is known to have written the data.

Only bound columns are read; `SQLGetData` is not used on a block rowset (a
forward-only cursor with rowset size > 1 makes `SQLGetData` `HY109`; see the
`SQLGetData` host rule). Static/scroll cursors, `SQLSetPos`, and bookmarks are
out of scope (U-8): the mock `hello` advertises `supports_static_cursor: false`,
`supports_set_pos: false`, and `supports_bookmarks: false`, and the block
phases use only `SQL_FETCH_NEXT`. `SQLFetchScroll` with `SQL_FETCH_NEXT` shares
the forward-only positioning path with `SQLFetch`, so both phases cross the
same wire path.

Block acceptance (P8): three-run median p95 for each new phase on the audit tag
(debug, default command), plus the per-row ratio to `mock.scan.bindcol.call`:
`(p95(block.fetch) / 100) / p95(mock.scan.bindcol.call)` and the same for
`mock.block.fetch_scroll`; the coder records both the p50 and p95 ratios in
the implementation commit. No speed change is required by this fixture.

### P9 phases

- `mock.execute.param`: setup prepares `select n from perf_small where n = ?`
  and binds parameter 1 with `SQLBindParameter(stmt, 1, SQL_PARAM_INPUT,
  SQL_C_SLONG, SQL_INTEGER, 10, 0, &value, 4, &indicator)` where
  `value: i32 = 1` and `indicator: SQLLEN = 4`. Reset is
  `SQLFreeStmt(stmt, SQL_CLOSE)`; the timed sample is one `SQLExecute(stmt)`.
  The host converts the bound input and sends `parameters`; the mock sidecar
  ignores the parameter value and serves the 10-row `perf_small` result, which
  the coder documents as mock-only behavior. Non-scan, `samples == iterations`.
- `mock.catalog.tables1000`: setup binds the five catalog columns to ANSI
  `SQL_C_CHAR` buffers sized `128, 128, 128, 32, 254` bytes with five `SQLLEN`
  indicators (matching the five columns `TABLE_CAT`, `TABLE_SCHEM`,
  `TABLE_NAME`, `TABLE_TYPE`, `REMARKS`). Reset is `SQLFreeStmt(stmt,
  SQL_CLOSE)`; the timed sample is one `SQLTables(stmt, NULL, SQL_NTS,
  "perf_bulk", SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS)` followed by draining all
  1,000 rows with bound `SQLFetch` calls (page 1 has 500 rows from the
  `SQLTables` reply, page 2 is one `fetch` round trip; `has_more` is true on
  page 1 and false on page 2; the cursor starts at `next_row` 501 after page
  1 and ends at 1,001). The coder deterministically checks row 1
  (`perf_table_0001`, `"TABLE"`, NULL catalog/schema/remarks), row 500
  (`perf_table_0500`), row 501 (`perf_table_0501`), and row 1,000
  (`perf_table_1000`). `mock.catalog.tables` stays the 1-row `perf_table`
  reply. Non-scan, `samples == iterations`.
- `mock.columns200.fetch`: setup prepares and binds nothing; `SQLExecDirect`
  is not used per iteration, instead the statement is prepared with `select *
  from perf_columns200` outside the clock and reset is `SQLFreeStmt(stmt,
  SQL_CLOSE)`, `SQLExecute(stmt)`. The timed sample is one `SQLFetch(stmt)`
  followed by 200 `SQLGetData` calls, one per column `col_001`..`col_200`,
  using the C target of the column's family (the eight C targets in the
  buffer table, cycling `(j - 1) % 8` for column `j`); the coder checks the
  deterministic row-1 cells of representative columns (e.g. `col_001`,
  `col_008`, `col_009`, `col_200`). The mock result must know the query in
  `result::result`, `row_count`, `row`, and `page_at`. Non-scan,
  `samples == iterations`.

The P9 coder records three-run median p95 for each new phase on the audit tag
(debug, default command) in the implementation commit; no speed change is
required by this fixture.

### Metrics

Unchanged from `perf-local.md`: nearest-rank percentiles
(`sorted[ceil(p*n) - 1]`, clamped to `n - 1`, no interpolation);
`throughput_per_sec = 1e9 / p50_ns` (0 when `p50_ns <= 0`); every sample kept;
`warmup` warm-ups run the same reset + timed sequence and are not recorded.
Defaults (`iterations 30`) satisfy the "at least 30 fixed iterations" policy;
the report records the actual counts.

## Expected outcomes

Every timed call in the table above returns `SQL_SUCCESS`
(`SQL_SUCCESS_WITH_INFO` would also be accepted for a warning, but none is
expected) and every setup call returns `SQL_SUCCESS`; any other return aborts
the run with a stderr message and exit 1. The benchmark asserts only these
happy paths; warnings and errors are conversion-correctness concerns already
covered by the SDK and conformance suites and are not timed.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `SQLAllocHandle(ENV)` / `SQLFreeHandle(ENV)` | `SQL_SUCCESS` | none | n/a (tooling) |
| `SQLAllocHandle(DBC)` / `SQLDriverConnect("DSN=mock;")` / `SQLDisconnect` / `SQLFreeHandle(DBC)` | `SQL_SUCCESS` | none | n/a |
| `SQLPrepare("select n from perf_small")` / `SQLPrepare("select n from perf_small where n = ?")` / `SQLPrepare("select n from perf_scan")` / `SQLPrepare("select * from perf_columns200")` | `SQL_SUCCESS` | none | n/a |
| `SQLExecute` | `SQL_SUCCESS` | none | n/a |
| `SQLBindParameter` (param 1, `SQL_PARAM_INPUT`, `SQL_C_SLONG` → `SQL_INTEGER`, value 1) | `SQL_SUCCESS` | none | n/a |
| `SQLFetch` (row / page 2 / scan / 200-column row / steady / block) | `SQL_SUCCESS` | none | n/a |
| `SQLFetchScroll(stmt, SQL_FETCH_NEXT, 0)` (block) | `SQL_SUCCESS` | none | n/a |
| `SQLGetData` (eight targets / 200 columns / steady) | `SQL_SUCCESS` | none | n/a |
| `SQLBindCol` (eight targets / array mode / catalog) | `SQL_SUCCESS` | none | n/a |
| `SQLSetStmtAttr` (`SQL_ATTR_ROW_ARRAY_SIZE` 10, `SQL_ATTR_ROW_STATUS_PTR`, `SQL_ATTR_ROWS_FETCHED_PTR`) | `SQL_SUCCESS` | none | n/a |
| `SQLTables` (all null filters) + `SQLFetch` | `SQL_SUCCESS` | none | n/a |
| `SQLTables` (`SchemaName = "perf_bulk"`) + 1,000 bound `SQLFetch` | `SQL_SUCCESS` | none | n/a |
| `SQLGetInfo`/`SQLGetInfoW` (`SQL_DBMS_NAME`) | `SQL_SUCCESS` | none | n/a |
| `SQLExecDirectW("select n from perf_small")` | `SQL_SUCCESS` | none | n/a |

For the block phases each `SQLFetch`/`SQLFetchScroll` call in a full 100-row
sample returns `SQL_SUCCESS` with 10 rows fetched and all 10 status elements
`SQL_ROW_SUCCESS`; a short last rowset (small `--scan-rows`) returns
`SQL_SUCCESS` with the valid rows `SQL_ROW_SUCCESS`, the unused tail
`SQL_ROW_NOROW`, and rows fetched equal to the valid count. The steady-state
drain and reset calls and the P9 deterministic checks are setup assertions:
any non-`SQL_SUCCESS` return or mismatched cell aborts with stderr and exit 1.

The `mock.calibrate.cpu` phase makes no ODBC call and has no expected-outcome
row.

## Tests the coder must write

This is a tooling fixture, so the tests are the fixture's executable form. The
coder writes them red-first in the implementation commit and reports the
red→green evidence. Unit tests live in `tools/perf/src/**`; integration tests
spawn `env!("CARGO_BIN_EXE_flex-odbc-perf")` or use `GrpcCommandServer`.

| Test | Kind | Assertion |
| --- | --- | --- |
| `cli_mock_matrix` | integration | `--target mock` with neither/both transports → exit 2 naming the missing/duplicate flag; `--local --target mock` → exit 2; `--local --library` → exit 2; `--local --scan-rows 5`, `--local --environments 2`, and `--local --skip-lob` → exit 2 naming the flag; `--target sidecar ... --skip-lob` → exit 2 naming `--skip-lob`; `--target other` → exit 2 naming `--target`; `--dm` → exit 2; `--scan-rows 0`, `--environments 0`, `--iterations 0`, `--warmup -1` → exit 2; duplicate `--target`, `--library`, `--scan-rows`, `--skip-lob` → exit 2; `--enforce` without `--compare` → exit 2; unknown flag → exit 2; `--help` exits 0 and does not mention `--serve`; every usage error writes nothing to stdout |
| `server_page_boundaries` | unit | with `scan_rows = 1250`, execute page 1 is `first_row 1`, `row_count 500`, `has_more true`; fetch page 2 is `first_row 501`, `row_count 500`, `has_more true`; fetch page 3 is `first_row 1001`, `row_count 250`, `has_more false`; row 1 is exactly the deterministic values above and row 1250 too |
| `server_echoes_request_id` | unit | every reply's `request_id` equals its request's, for `hello`, `alloc_env`, `alloc_connect`, `connect`, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `free_cursor`, `get_info`, `get_tables`, and `free_env`; the reply's `protocol_version` is 1 |
| `mock_report_round_trip` | unit | a report with `mode "mock"`, `target "mock"`, `transport "library"` (and with `"dll"`) serializes and deserializes; the JSON has exactly the required top-level keys (`cargo_profile`, `generated_at`, `iterations`, `machine_tag`, `mode`, `phases`, `schema`, `scan_rows`, `environments`, `mock_mode`, `target`, `transport`, `warmup`) plus optional `comparison`; `machine_tag` carries `target`/`transport`, `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`, `commit`, and (for `"dll"` only) `dll_sha256`, never `jar_sha256`; a `--local` report's `machine_tag` has no `target`/`transport`, has `mock_mode: "none"`, `scan_rows: 1000000`, `environments: 4`, a `commit`, and no digest keys; comparison matches only a baseline with the same symmetric tag and mismatches a local baseline |
| `mock_phase_table` | unit | `crate::mock::PHASES` has 28 names in the phase-table order (including `mock.execute.param` after `mock.execute`, the two `.steady` phases, `mock.catalog.tables1000`, `mock.columns200.fetch`, the renamed `mock.scan.getdata.page100`/`mock.scan.bindcol.page100`, `mock.block.fetch`/`mock.block.fetch_scroll` before the two `mock.lob.*` phases last), `crate::mock::CALIBRATOR == "mock.calibrate.cpu"`, `crate::mock::workload::PHASES` has 18 names, `crate::mock::convert::PHASES` has 2, `crate::mock::scan::PHASES` has 6 (the four scan names plus the two block names), and `crate::mock::lob::PHASES` has 2 |
| `mock_mode_mapping` | unit | the shared `mock_mode` mapping (also listed in `perf-local.md`): unset/empty/`"ok"`/other → `"ok"`, `"bench"` → `"bench"`, `"bench-floor"` → `"bench-floor"`; `--local` and `--target sidecar` report/tag `"none"`; the mock report and tag record the effective value |
| `scan_phase_sample_counts` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 250 --environments 2 --skip-lob --out <temp>` exits 0; `mock.scan.getdata.call` samples `2000`, `mock.scan.bindcol.call` `250`, both `.page100` phases `3`; the four scan phase names are present and ordered as in the phase table, and no `.page` name appears |
| `steady_state_window_math` | unit | the steady-state window helper: `scan_rows` 100 (and 250, 1,000,000; `window = min(scan_rows, 100)`) → `head 50`, `rows_timed 50`, rows `51..=100`; 50 → `head 49`, `rows_timed 1`, row `50`; 10 → `head 9`, `rows_timed 1`, row `10`; 1 → `head 0`, `rows_timed 1`, row `1`; no zero `rows_timed` for any `scan_rows >= 1` |
| `steady_phase_sample_counts` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 100 --environments 2 --skip-lob --out <temp>` exits 0; `mock.getdata.small.steady` and `mock.bindcol.small.steady` each have `samples == 1` and finite non-negative metrics; with `--scan-rows 50` (rows_timed 1, row 50) and `--scan-rows 1` (rows_timed 1, row 1), each `--iterations 1 --warmup 0 --environments 1 --skip-lob`, the run still exits 0 with `samples == 1` (window clamp) |
| `block_phase_sample_counts` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 100 --environments 2 --skip-lob --out <temp>` exits 0; `mock.block.fetch` and `mock.block.fetch_scroll` each have `samples == 1` and finite non-negative metrics; a `--scan-rows 95 --iterations 1 --warmup 0 --environments 1 --skip-lob` run also exits 0 (short last rowset: 10 calls, last 5 rows `SQL_ROW_SUCCESS`, 5 `SQL_ROW_NOROW`) |
| `p9_phase_sample_counts` | integration | the `--target mock --library --iterations 1 --warmup 0 --scan-rows 100 --environments 2 --skip-lob` run's `mock.execute.param`, `mock.catalog.tables1000`, and `mock.columns200.fetch` each have `samples == 1` and finite non-negative metrics; the P9 deterministic checks pass |
| `server_columns200_result` | unit | `result::result("select * from perf_columns200")` has 200 columns `col_001`..`col_200` with family `(j-1)%8`; `row_count` is 1; `row(1)` cells match the deterministic row-1 values; `page_at` returns one page of 1 row with `has_more false` |
| `server_bulk_catalog_pages` | unit | `get_tables` with `schema == Some("perf_bulk")` returns page 1 of 500 rows (`perf_table_0001`..`perf_table_0500`, `first_row 1`, `has_more true`) and inserts cursor `next_row 501`; `fetch` returns page 2 of 500 rows (`perf_table_0501`..`perf_table_1000`, `first_row 501`, `has_more false`); all-null filters still return the 1-row `perf_table` catalog with `has_more false`; row types are `"TABLE"`, other columns NULL |
| `server_parameter_execute` | unit | `prepare`/`execute` of `select n from perf_small where n = ?` succeeds with and without a parameter and returns the 10-row `perf_small` result (the mock ignores the parameter value); an unknown query is still `42000` |
| `dm_baselines_are_valid` | unit | the checked-in `tools/perf/baselines/mock-dm.json` carries the 28 `mock::PHASES` names in order; a baseline whose names are not the exact `mock::PHASES` list is rejected |
| `dm_connection_text_counts` | unit | `workload::dm_connection_text` reports the mock phase counts 18 / 28 / 12 (workload / mock / sidecar) |
| `ci_smoke_command` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 200 --environments 1 --skip-lob --out <temp>` exits 0; 26 non-LOB phases in order; every non-scan/non-LOB phase has `samples == 1`; scan samples are `1600`, `2`, `200`, `2`; the 200-column row, 1,000-row catalog, steady, block, and parameter phases all succeed |
| `parallel_environments` | integration | a `--target mock --library --iterations 1 --warmup 0 --scan-rows 250 --environments 2 --skip-lob` run's `mock.env.parallel` and `mock.calibrate.cpu` each have `samples == 1` and finite non-negative metrics; with `--environments 1` it also succeeds |
| `skip_lob_omits_the_lob_phases` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 200 --environments 1 --skip-lob --out <temp>` exits 0; the report's phase names are the 26 non-LOB names in order (including `mock.calibrate.cpu`, the steady and block phases, and the P9 phases) and contain no `mock.lob.*` phase |
| `wide_phases_succeed` | integration | a `--target mock --library --iterations 1 --warmup 0 --scan-rows 250 --environments 2 --skip-lob` run's `mock.wide.exec_direct` and `mock.wide.info` are present with finite non-negative metrics (the run asserts their `SQL_SUCCESS`) |
| `mock_report_covers_phases` | integration | a `--target mock --library --iterations 3 --warmup 1 --scan-rows 250 --environments 2 --skip-lob --out <temp>` report parses; `schema == 1`, `mode == "mock"`, `target == "mock"`, `transport == "library"`, `iterations == 3`, `warmup == 1`, `scan_rows == 250`, `environments == 2`, `mock_mode == "ok"` (with `MOCK_SIDECAR_MODE` unset), `cargo_profile == "debug"`; `machine_tag` carries `target`, `transport`, `iterations == 3`, `warmup == 1`, `scan_rows == 250`, `environments == 2`, `mock_mode == "ok"`, and non-empty `commit`, and no `dll_sha256`/`jar_sha256` for `--library`; `phases` names equal the 26 non-LOB names in the phase table in order; every phase outside the four scan phases (22 phases, including `mock.calibrate.cpu`) has `samples == 3`; every metric is a finite non-negative JSON number; the run exits 0 with stdout empty and writes exactly one report file (the warm-up child runs for this test and does not overwrite it) |
| `mock_report_carries_workload_and_identity_keys` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 100 --environments 2 --skip-lob --out <temp>` exits 0; the report top level carries `scan_rows: 100`, `environments: 2`, `mock_mode: "ok"` (and with `MOCK_SIDECAR_MODE=bench` in the environment, both report and tag carry `"bench"`), and no top-level `commit`; the tag carries `iterations == 1`, `warmup == 0`, `scan_rows == 100`, `environments == 2`, `mock_mode`, and `commit` with the same values |
| `mock_scan_rows_mismatch_is_a_tag_mismatch` | integration | a baseline built from a `--scan-rows 200` mock run compared against a `--scan-rows 100` run (both `--iterations 1 --warmup 0 --environments 1 --skip-lob`) gives `comparison.matched == false` with no compared phases and exits 0 even with `--enforce` (the two runs differ in the tag's `scan_rows` key) |
| `mock_missing_phase_exits_1` | integration | with otherwise matching tags, a baseline built from a `--target mock --library --iterations 1 --warmup 0 --scan-rows 100 --environments 1 --skip-lob` run missing a non-calibrator mock phase (or a baseline phase the run does not have, e.g. a full baseline against `--skip-lob`) makes the binary exit 1, write no report, and name the missing phase and side on stderr; never a gate verdict |
| `mock_retry_reruns_only_the_regressed_phase` | integration | a baseline built from a `--target mock --library --iterations 1 --warmup 0 --scan-rows 100 --environments 1 --skip-lob` run with `mock.connect` at `100_000.0`, every other non-calibrator phase at `1e12`, and `mock.calibrate.cpu` at its measured p95 makes only `mock.connect` regress; `--compare <baseline> --enforce` exits 3, the report has `retry.attempts == 3`, `retry.phases == ["mock.connect"]`, only `mock.connect` regressed with `samples == 1`, and stderr contains `retried 1 phase(s) in 3 attempt(s): mock.connect`; a baseline with every non-calibrator phase at `1e12` exits 0 and writes no `retry` object |
| `dll_without_trust_seam_is_rejected` | integration | `--target mock --dll <System32>\kernel32.dll --iterations 1` exits 1, writes no report, and its stderr contains `test trust seam absent` (the `--dll` transport must refuse a DLL without the ADR 0008 decision 11 seam) |
| `dll_transport_parity` | integration, `#[ignore]` | with `FLEX_ODBC_DLL` naming the `test-trust-roots` DLL, the same small workload (`--scan-rows 250 --iterations 1 --skip-lob`) via `--library` and via `--dll` returns identical rows for the deterministic queries; requires the explicit DLL build below; the `--dll` report carries `dll_sha256` equal to the lowercase hex SHA-256 of that DLL and the `--library` report has no `dll_sha256` |
| `perf_script_profile` | script (spec in `perf-local.md`) | `-Target mock -Profile release` records `["run", "--locked", "--release", "-q", "-p", "flex-odbc-perf", "--", "--target", "mock", "--library", ...]` via the stub cargo and leaves the tool arguments unchanged from debug; `-Profile bogus`/`''`/`Release` exit 2 naming `-Profile`; the prebuilt branch never invokes cargo and reports the binary's own cfg |
| `release_baselines_are_valid` | integration (spec in `perf-local.md`) | `tools/perf/baselines/mock-release.json` parses with `schema 1`, `mode "mock"`, `target "mock"`, `transport "dll"`, `cargo_profile "release"`, tag profile `"release"` and tag target/transport, `iterations 30`, `warmup 5`, `scan_rows 100000`, `environments 4`, 28 phases in order, `samples == 30` for the 22 non-scan/non-LOB phases, `800_000` (`mock.scan.getdata.call`), `1_000` (`mock.scan.getdata.page100`), `100_000` (`mock.scan.bindcol.call`), `1_000` (`mock.scan.bindcol.page100`), `30`/`2_400` for `mock.lob.*`, finite non-negative metrics, tag `dll_sha256` a 64-character lowercase hex digest, no `jar_sha256`/`dm_version`/`driver_registered`; a debug-tag mock report compared against it is `matched == false` with no compared phases; the same test also validates `local-release.json` |
| `adr_0016_names_dll_and_local_separately` | integration (spec in `perf-local.md`) | ADR 0016 §5 names `--local` and `--target mock --dll <path>` separately and contains no `--dll --local` or `--local --dll` (P14) |
| P11 re-assertion (no new test) | existing script tests | `perf_script_dll_mode`, `perf_script_environments`, and `perf_script_cargo_locked` stay green |

`dll_transport_parity` is `#[ignore]` so a plain `cargo test -p flex-odbc-perf`
stays green without a built DLL; the acceptance matrix runs it explicitly.

## Acceptance commands

Red before implementation (the package builds, but `--target` is still the
"not implemented in this task" usage error and the new tests do not exist):

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --target mock --library
```

After implementation, from the repository root:

```powershell
cargo build -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --target mock --library --iterations 3 --warmup 1 --scan-rows 250 --environments 2 --out target/perf/mock.json
cargo test -p flex-odbc-perf
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
cargo fmt --all -- --check

# P10: the release baseline and the cross-profile mismatch.
.\scripts\perf.ps1 -Target mock -Profile release -Out tools/perf/baselines/mock-release.json
.\scripts\perf.ps1 -Target mock -Profile debug -Compare tools/perf/baselines/mock-release.json -Out target\perf\mock-debug-vs-release.json

# P7/P8/P9/P12: three default debug runs on the audit tag (median p95 for the
# new phases and the scan/block ratios recorded in the implementation commit).
1..3 | ForEach-Object { .\scripts\perf.ps1 -Target mock -Profile debug -Out "target\perf\mock-phases-$_.json" }

# CI smoke: one iteration, short scan, no LOB.
cargo run -q -p flex-odbc-perf -- --target mock --library --iterations 1 --warmup 0 --scan-rows 200 --environments 1 --skip-lob --out target\perf\mock-smoke.json

# The test-trust-roots DLL for --dll and the parity test.
cargo build -q -p flex-odbc --features test-trust-roots --target-dir target\test-dll
$env:FLEX_ODBC_DLL = "$PWD\target\test-dll\debug\flex_odbc.dll"
cargo run -q -p flex-odbc-perf -- --target mock --dll $env:FLEX_ODBC_DLL --iterations 3 --warmup 1 --scan-rows 250 --environments 2 --out target/perf/mock-dll.json
cargo test -p flex-odbc-perf -- --ignored

# The production DLL is system-store-only and must be refused.
cargo run -q -p flex-odbc-perf -- --target mock --dll target\release\flex_odbc.dll --iterations 1

# The gate exclusion stays green.
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q --workspace --exclude flex-odbc-perf --no-run
```

Acceptance matrix:

| Command | Expected |
| --- | --- |
| `--target mock --library ... --out target/perf/mock.json` | exit 0; stdout empty; the file parses with `mode "mock"`, `target "mock"`, `transport "library"`, top-level `scan_rows`/`environments`/`mock_mode` (no top-level `commit`), tag `iterations`/`warmup`/`scan_rows`/`environments`/`mock_mode`/`commit`, all 28 phases in order, non-scan/non-LOB `samples == iterations`, `mock.scan.*` sample counts per `--scan-rows`; stderr carries the summary; one discarded warm-up child runs first (each of the warm-up child and the recorded run starts and reaps its own `--serve` sidecar sequentially) |
| `--target mock --library --iterations 1 --warmup 0 --scan-rows 200 --environments 1 --skip-lob` (CI smoke) | exit 0; 26 non-LOB phases in order; non-scan/non-LOB `samples == 1`; scan samples `1600`, `2`, `200`, `2`; all new phases succeed |
| `--target mock --dll %FLEX_ODBC_DLL% ...` | exit 0; same schema with `transport "dll"` and `dll_sha256` equal to the DLL's SHA-256 (no `jar_sha256`) |
| `--target mock --dll <release DLL>` | exit 1; stderr names the path and `test trust seam absent` (propagated from the warm-up child); no report |
| `--target mock` with neither/both transports | exit 2; stderr names the flag; no report |
| `--local` (shared contract from `perf-local.md`) | exit 0; the JSON keys and 26 phases are exactly `perf-local.md`'s, including `scan_rows: 1000000`, `environments: 4`, `mock_mode: "none"`, and the new tag keys; `machine_tag` has no `target`/`transport` and no digest keys |
| `.\scripts\perf.ps1 -Target mock -Dll target\test-dll\debug\flex_odbc.dll -Profile release -ScanRows 100000 -Out tools/perf/baselines/mock-release.json` | exit 0; baseline parses with `schema 1`, `mode "mock"`, `target "mock"`, `transport "dll"`, `cargo_profile "release"`, `scan_rows 100000`, 28 phases in order, `samples == 30` for the 22 non-scan/non-LOB phases, `[800_000, 1_000, 100_000, 1_000]` for the four scan phases in phase order, `[30, 2_400]` for `mock.lob.*`, no `jar_sha256` or DM keys |
| three default debug runs on the audit tag (`perf.ps1 -Target mock -Profile debug`) | exit 0 each; the implementation commit records the three-run median p95 for `mock.execute.param`, `mock.catalog.tables1000`, `mock.columns200.fetch`, `mock.getdata.small.steady`, `mock.bindcol.small.steady`, `mock.block.fetch`, `mock.block.fetch_scroll`, and the P7 scan acceptance values (`p50(bindcol.page100)/100` vs `p50(bindcol.call)`, `p50(getdata.page100)/100` vs `8 * p50(getdata.call)`, each within 20%) and the P8 block/bindcol ratios |
| `--target mock --library --iterations 1 --warmup 0 --scan-rows 200 --environments 1 --skip-lob` | exit 0; CI smoke passes with the 26 non-LOB phases and the short scan windows |
| `.\scripts\perf.ps1 -Target mock -Profile debug -Compare tools/perf/baselines/mock-release.json` | exit 0; `comparison.matched == false`, `comparison.phases == []` |
| `cargo test -p flex-odbc-perf` | all non-ignored tests green |
| `cargo test -p flex-odbc-perf -- --ignored` | `dll_transport_parity` green with `FLEX_ODBC_DLL` set |
| `cargo clippy -p flex-odbc-perf --all-targets -- -D warnings` and `cargo fmt --all -- --check` | green |
| gate exclusion commands | green; the workspace clippy/test invocations still exclude `flex-odbc-perf` |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no new baseline JSON,
  no `PENDING_REPLAY` entry, and no `docs/archive/deferred.md` change: there is no
  captured ODBC behavior in this task. `perf-mock-phases` adds one deferred
  item to `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md`
  (`DEF-2026-12-24-perf-mock-dm-baseline-stale`, the DM baseline refresh).
- Classification: every phase and every test is a host-only tooling fixture
  (`replay: none`, `portability: host`). All run green in their own binary
  after implementation; the two that need a built DLL are explicit acceptance
  runs (`dll_transport_parity` is `#[ignore]`; the release-DLL rejection needs
  the production DLL only for the manual acceptance command).
- No SQL Server capture, no new baseline JSON, no deviation entry. Regression
  is frozen by `cargo test -p flex-odbc-perf`, the explicit `--ignored` parity
  run, the CI smoke command, and the gate exclusion, all of which must stay
  green. Temp comparison baselines live under each test's `tempfile`
  directory, never `test-data/expected/`.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `cli_mock_matrix` | host-only tooling | red: `--target mock` errors "not implemented" | **green** |
| `server_page_boundaries` | host-only tooling | red: no server module | **green** |
| `server_echoes_request_id` | host-only tooling | red: no server module | **green** |
| `server_columns200_result` | host-only tooling (`replay: none`, `portability: host`) | red: `perf_columns200` is an unknown query | **green** |
| `server_bulk_catalog_pages` | host-only tooling (`replay: none`, `portability: host`) | red: `get_tables` ignores the schema filter and serves 1 row | **green** |
| `server_parameter_execute` | host-only tooling (`replay: none`, `portability: host`) | red: the parameter query is an unknown query | **green** |
| `mock_report_round_trip` | host-only tooling | red: report lacks `mode`/`target`/`transport` and new keys | **green** (updated) |
| `mock_phase_table` | host-only tooling (`replay: none`, `portability: host`) | red: `PHASES` has 21 names (no steady/block/P9 phases, old `.page` names) | **green** (updated: 28 names) |
| `mock_mode_mapping` | host-only tooling | red: `mock_mode` absent | **green** |
| `scan_phase_sample_counts` | host-only tooling (`replay: none`, `portability: host`) | red: the `.page100` names and measurement do not exist | **green** (updated) |
| `steady_state_window_math` | host-only tooling (`replay: none`, `portability: host`) | red: no steady-state helper | **green** |
| `steady_phase_sample_counts` | host-only tooling (`replay: none`, `portability: host`) | red: no steady-state phases | **green** |
| `block_phase_sample_counts` | host-only tooling (`replay: none`, `portability: host`) | red: no block phases or transport wrappers | **green** |
| `p9_phase_sample_counts` | host-only tooling (`replay: none`, `portability: host`) | red: no P9 phases or result/catalog/parameter queries | **green** |
| `ci_smoke_command` | host-only tooling (`replay: none`, `portability: host`) | red: `--skip-lob` run has 19 phases and no new phases | **green** |
| `parallel_environments` | host-only tooling | red: no `--environments` | **green** |
| `skip_lob_omits_the_lob_phases` | host-only tooling (`replay: none`, `portability: host`) | red: no `--skip-lob` | **green** (updated: 26 non-LOB names) |
| `wide_phases_succeed` | host-only tooling | red: no mock target | **green** |
| `mock_report_covers_phases` | host-only tooling (`replay: none`, `portability: host`) | red: no mock target | **green** (updated: 28 phases, 22 non-scan/non-LOB) |
| `mock_report_carries_workload_and_identity_keys` | host-only tooling | red: workload/identity fields absent | **green** |
| `mock_scan_rows_mismatch_is_a_tag_mismatch` | host-only tooling | red: scan_rows absent / tags compared one way | **green** |
| `mock_missing_phase_exits_1` | host-only tooling | red: missing phase silently skipped | **green** |
| `dll_without_trust_seam_is_rejected` | host-only tooling | red: no `--dll` | **green** (warm-up child failure propagates) |
| `dll_transport_parity` | host-only tooling | red: no `--dll` | **green** with `FLEX_ODBC_DLL` |
| `perf_script_profile` | host-only tooling (`replay: none`, `portability: host`) | red: `-Profile` is an unknown parameter | **green** |
| `dm_baselines_are_valid` | host-only tooling (`replay: none`, `portability: host`) | red: `dm_baselines_are_valid` requires 28 names and rejects the checked-in 21-phase baseline | **green** |
| `dm_connection_text_counts` | host-only tooling (`replay: none`, `portability: host`) | red: `dm_connection_text` reports 13/21 | **green** |
| `release_baselines_are_valid` | host-only tooling (`replay: none`, `portability: host`) | red: `mock-release.json` and `local-release.json` do not exist | **green** (updated: 28 phases) |
| `adr_0016_names_dll_and_local_separately` | host-only tooling (`replay: none`, `portability: host`) | red: the test does not exist (the ADR sentence landed in e79a7873) | **green** |
| `perf_script_dll_mode` / `perf_script_environments` / `perf_script_cargo_locked` (P11 re-assertion) | host-only tooling (`replay: none`, `portability: host`) | already green since e79a7873 | **green** |

## Conflicts / pending

- **Release-DLL hard constraint (supersedes the task note's
  `target\release` path).** The production `target\release\flex_odbc.dll` is
  system-store-only: it has no ADR 0008 decision 11 trust seam, so it cannot
  trust the minted fixture certificate. `--dll` must therefore use a DLL built
  with `--features test-trust-roots` (for example
  `target\test-dll\debug\flex_odbc.dll`, built by the acceptance command) and
  must reject a DLL without the seam with a clear `test trust seam absent`
  error. `DllTrustRootsGuard::install_for` already produces that message; the
  perf crate calls it before any phase and exits 1 on failure. Do not edit
  `docs/archive/deferred.md`. With the measurement-integrity warm-up process run, the
  warm-up child fails first with this error and the parent propagates the
  child's stderr (same exit 1, no report).
- **SDK fact: `supports_cancel` cannot be advertised false.** The brief asks
  the perf sidecar to advertise neither `supports_cancel` nor
  `supports_static_cursor`. `flex-odbc-server`'s service forces
  `hello.supports_cancel = true` on every hello reply
  (`crates/flex-odbc-server/src/service.rs`). The benchmark never sends a
  cancel and the sidecar never sees one, so the behavior is unaffected, but
  the hello reply advertises cancel. `supports_static_cursor` and
  `supports_bookmarks` are advertised false as required. This is an SDK
  property, not a spec defect; the architect is informed rather than asked to
  block.
- **Scan granularity.** The brief says "per-page and per-call p95" and
  "samples ... equals the number of pages or calls". This spec settles `call`
  as one `SQLGetData` call (getdata variant) or one `SQLFetch` call (bindcol
  variant), and `page` as the read of one fixed 100-row measurement window
  including its `fetch` round trip. At the default `--scan-rows 1000000` that
  is 8,000,000 `getdata.call` samples (64 MiB of `u64`) and 10,000 `page`
  samples; the run is a benchmark, and retaining every sample matches the
  "no outlier discard" rule. Tests use `--scan-rows 250`.
- **No separate wide reference pages.** `SQLExecDirectW` and `SQLGetInfoW`
  have no standalone Microsoft pages (the `sqlexecdirectw-function` URL is 404);
  the reference documents the wide forms on the ANSI pages, whose Returns and
  SQLSTATE tables are reproduced above. The `SQLGetInfoW` `BufferLength`
  even-number rule is quoted from the SQLGetInfo page.
- **Measurement-integrity baseline and warm-up consequences.**
  - Existing checked-in DM baseline tags (`mock-dm.json`, `java-h2-dm.json`)
    predate the P2/P3 tag keys (`iterations`, `warmup`, `scan_rows`,
    `environments`, `mock_mode`, `commit`, `dll_sha256`/`jar_sha256`) and keep
    their recorded `tolerance_percent` of 30.0 in this task; with symmetric tag
    matching they report `matched: false` against new runs until re-captured.
    Recorded for the architect as a baseline-refresh follow-up, not a spec
    defect.
  - Comparison now treats a phase missing from either side as a runtime error
    (exit 1). A `--skip-lob` run against a full mock baseline (or a full run
    against a `--skip-lob` baseline) therefore errors naming the missing LOB
    phases; baseline and run phase sets must match.
  - The warm-up process run sequentially starts the perf sidecar twice
    (warm-up child, then recorded parent run). The mock warm-up child is cheap
    (`--skip-lob --scan-rows 1000 --iterations 1 --warmup 0`), so it adds
    seconds rather than a second full benchmark. The recorded report and its
    sample counts are unchanged.
  - `mock_mode` is read from the inherited `MOCK_SIDECAR_MODE` by both the
    parent and the warm-up child with the same mapping (unset/empty/other →
    `"ok"`), so the recorded value stays consistent with the sidecar that
    answered the run.
  - `jar_sha256` is absent for `--target mock` by contract; only
    `--target sidecar` records it (documented in `perf-local.md`).

### `perf-mock-phases` settled details (2026-12-24)

- **Host `SQL_GETDATA_EXTENSIONS` is 23, not 7.** The brief assumed
  `SQL_GD_BLOCK` is not advertised and a block-rowset `SQLGetData` would be
  `HY109`/`HYC00`. The host actually returns `SQL_GD_ANY_COLUMN |
  SQL_GD_ANY_ORDER | SQL_GD_BLOCK | SQL_GD_OUTPUT_PARAMS` (23)
  (`sdk/src/odbc/info.rs`); `.claude/rules/odbc-behavior.md` still says 7
  (stale, not edited by the tester). ADR 0010 decision 15 makes `SQLGetData`
  on a forward-only cursor with rowset size > 1 `HY109`, which is why the block
  phases read bound columns only. Recorded for the architect; no spec change.
- **DM baseline refresh.** `tools/perf/baselines/mock-dm.json` was refreshed
  to the 28 `mock::PHASES` names from the 2026-12-24 nightly artifact
  (`perf-dm-baseline-refresh`); the elevated DM run is not available in the
  lane, so the refresh is operator-run. `report::dm_baselines_are_valid`
  requires the exact `mock::PHASES` order, and a phase missing from either
  side is a hard failure (exit 1), never a silent skip. The tester never
  hand-edits `mock-dm.json`.
- **`SQL_ATTR_ROWS_FETCHED_PTR` is one `SQLULEN`, not a 10-element array.**
  The brief says "set `SQL_ATTR_ROWS_FETCHED_PTR` and
  `SQL_ATTR_ROW_STATUS_PTR` to 10-element arrays"; the reference defines
  rows-fetched as a single `SQLULEN *` and the host writes one `SQLULEN`. The
  spec uses one `SQLULEN` for rows fetched and a `[SQLUSMALLINT; 10]` for the
  row status array.
- **Module and order.** The block phases live in `scan::PHASES` (after the four
  scan names, before LOB) but are non-scan (`samples == iterations`).
  `mock.columns200.fetch` is a workload phase, not a `mock.wide.*` phase, and
  stays before `mock.env.parallel`. `mock::run` concatenates workload (18),
  convert (2), scan (6, including block), lob (2). The `mock.lob.*` phases stay
  last so `--skip-lob` is a prefix.
- **Short-rowset and steady-window edges.** At small `--scan-rows` the block
  phases fetch `R = min(scan_rows, 100)` rows in `ceil(R / 10)` calls; the
  last rowset marks unused tail elements `SQL_ROW_NOROW` and rows fetched is
  the valid count. The steady phases use `window = min(scan_rows, 100)`,
  `head = min(50, window - 1)`, `rows_timed = min(50, window - head)`, timed
  rows `head+1 ..= head+rows_timed` (scan_rows 100/250/1,000,000: rows
  51..=100; 50: row 50; 10: row 10; 1: row 1). These edges keep the CI smoke
  command (`--scan-rows 200 --iterations 1 --skip-lob`) green.
- **P9 read paths.** `mock.columns200.fetch` reads the 200 columns with
  `SQLGetData` (one call per column, family C target cycling) rather than 200
  `SQLBindCol` bindings; `mock.catalog.tables1000` binds the five catalog
  columns to ANSI `SQL_C_CHAR` buffers; `mock.execute.param` binds
  `SQL_PARAM_INPUT` `SQL_C_SLONG` value 1 with indicator 4. The mock sidecar
  ignores the bound parameter value and the `SchemaName = "perf_bulk"` branch
  matches the exact schema string (the host forwards filters verbatim). P9's
  LOB family was already covered by `mock.lob.getdata.page`/`.call`, so no new
  LOB phase is added.
- **Renamed scan phases and measurement.** `mock.scan.getdata.page` and
  `mock.scan.bindcol.page` become `mock.scan.getdata.page100` and
  `mock.scan.bindcol.page100`. `getdata.page100` now advances `SQLFetch`
  outside the clock and times only the eight `SQLGetData` calls per row summed
  over the window; `bindcol.page100` times the bound `SQLFetch` calls over the
  window. The P7 acceptance arithmetic compares `p50(bindcol.page100)/100` with
  `p50(bindcol.call)` and `p50(getdata.page100)/100` with
  `8 * p50(getdata.call)`, each within 20%, using one run's values; the coder
  records the three-run measured values in the implementation commit. The
  historical specs (`perf-page-size.md`, `perf-datatype-conversion.md`,
  `perf-ci-per-push.md`) are not rewritten.
- **Steady-state cold-cache effect.** The coder's probe on the audit tag
  (three default debug runs, `target/perf/mock-phases-{1,2,3}.json`) showed
  the old head 10 timed rows 11..=90 still inside a post-`SQLExecute`
  page-install/first-touch cold region, not RPC or `SQLGetData` cost: per-row
  cost was ~31–32 µs for rows 11..=26, decayed 29.8→19.8 µs over rows 27..=36,
  ~18 µs through row 42, and was flat 16.8–17.3 µs/row from row 43 onward; the
  same cold effect appears at the start of a freshly fetched page 2 (rows
  501..=530), and a 10 ms sleep after execute does not remove it. The old
  window therefore failed the 20% bound: `getdata.small.steady` p50 median
  1,849,700 ns / 80 = 23,121 ns/row vs `8 * 2,100 = 16,800 ns` (+37.6%), and
  `bindcol.small.steady` p50 median 1,540,200 ns / 80 = 19,252 ns/row vs
  `mock.scan.bindcol.call` 11,500 ns (+67.4%; cold `mock.bindcol.small` p50
  26,700 ns). The revised window uses `head = min(50, window - 1)` and
  `rows_timed = min(50, window - head)`, so the timed rows 51..=100 at the
  default window sit past the cold region (they stay inside the reset's first
  500-row page, so no `fetch` round trip occurs); the reset drains `head` rows
  including cell reads outside the clock. The acceptance bound is unchanged:
  `getdata.small.steady` per-row p50 (`p50_ns / rows_timed`) within 20% of
  `8 * p50(mock.scan.getdata.call)`; for `bindcol.small.steady` the coder
  records the per-row p50 against `p50(mock.scan.bindcol.call)` and the cold
  `mock.bindcol.small` value, and documents the observed effect per phase.
- **Baselines.** `mock-release.json` is re-captured by the coder with 28 phases
  and the renamed scan keys; `tools/perf/tests/release_baselines.rs` asserts 28
  names, 22 non-scan/non-LOB phases with `samples == 30`, and the scan counts
  `8_000_000 / 10_000 / 1_000_000 / 10_000` in phase order. `mock-dm.json`,
  `java-h2.json`, and `java-h2-dm.json` are not touched by the tester.
- **No capture questions.** This is tooling with no SQL Server capture; the
  reference digests above are complete for the happy paths asserted, so there
  is no open capture question to escalate.
- **P11/P14 already satisfied.** `-Target mock -Dll`, `-ScanRows`,
  `-Environments`, and `--locked` are on `origin/main` from PR #812 (commit
  e79a7873), pinned by the `dm_script.rs` tests; ADR 0016 §5 already names
  `--local` and `--target mock --dll <path>` separately
  (`docs/adr/0016-performance-benchmarking.md:148`). Only P10 (`-Profile` and
  the release baselines) needs implementation.
- **Baseline-refresh follow-up (P1–P3, landed as #953 / 50ac1402).**
  The checked-in `mock-release.json` predates the P2/P3 tag keys (no
  `commit`, `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`,
  or `dll_sha256`/`jar_sha256`), so symmetric tag matching makes it report
  `matched: false` until re-captured; `perf-mock-phases` re-captures it with
  the 28 phases (see Baselines above), as the existing DM baselines will need
  re-capturing. Not a spec defect.
- **Release baseline transport.** Stage 2 (`perf-ci-stage2`) re-captures
  `mock-release.json` on the `windows-latest` runner through the DLL transport
  (`-Target mock -Dll target\test-dll\debug\flex_odbc.dll -Profile release`),
  matching the CI `perf` job, so it carries `transport: "dll"` and
  `machine_tag.dll_sha256`; the earlier library-transport baseline is replaced
  because the CI job compares against it with `-RequireMatch`.

## Bound fetch allocations (P13)

This section covers queued task `perf-p13-bound-fetch-clones`. It is a
**tooling / performance** change, not an ODBC function capture: there is no
SQL Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change,
no baseline JSON, no `PENDING_REPLAY` change, and no change under
`tools/sqlserver-baseline/` or `test-data/expected/`. It adds no ODBC
entrypoint, return code, or SQLSTATE, so it has no reference digest and the
coder fetches no reference page. The governing documents are
`docs/audits/performance/agreed-findings.md` (P13),
`.claude/rules/odbc-behavior.md` (`SQLFetch`/block/`SQLSetPos`/bookmarks), and
this file (the mock phases and release baseline).

### Finding, verified against the current tree

The P13 record (`docs/audits/performance/agreed-findings.md:658-688`) was measured at
commit `58d3b436`. Its row-clone evidence is stale: `Cursor::advance`
(`sdk/src/odbc/result_set.rs:705`) already takes the page row with
`std::mem::take`, `next_rowset` (`:848`) moves `self.current.take()`,
`install_rowset_current` (`:523`) consumes the row, and the fetch paths move
the first row rather than cloning it (`fetch_forward_only`
`sdk/src/odbc/ffi/statement/fetch.rs:1457`, `write_forward_rows` `:1600`,
`fetch_static` `:2164`, `fetch_static_host_local` `:2326`,
`fetch_static_remote` `:2397`); those moves landed in #748/#799 and must stay.

The remaining P13 cost is the per-fetch binding `Vec`:
`Descriptor::bound_columns()` (`sdk/src/odbc/descriptor/mod.rs:1066`) allocates
a fresh `Vec<(usize, ColumnBinding)>`, and `FetchPlan::new`
(`sdk/src/odbc/ffi/statement/fetch.rs:58-64`) calls it on every fetch. The
per-statement scratch already exists: `FetchScratch`
(`sdk/src/odbc/result_set.rs:2191`) holds reusable outcomes/statuses/marks,
`handles::Statement::fetch_scratch` (`sdk/src/odbc/handles/statement.rs:833`)
owns it, `fetch_scratch_snapshot` (`:1096`) exposes it to tests,
`take_fetch_scratch` (`:1112`) and `restore_fetch_scratch` (`:1122`) take and
restore it around one fetch, and `FetchScratchGuard`
(`sdk/src/odbc/ffi/statement/fetch.rs:1382`) restores it on every return path
including early returns.

### Decision

Reuse one binding `Vec` per statement for the duration of a fetch:

- Add a binding buffer to the existing per-fetch scratch (for example
  `bindings: Vec<(usize, ColumnBinding)>` on `FetchScratch`, or an equivalent
  statement-cached buffer taken through `take_fetch_scratch` /
  `restore_fetch_scratch`), cleared on take and restored by
  `FetchScratchGuard` on every return path (including errors).
- Add `Descriptor::bound_columns_into(&mut Vec<(usize, ColumnBinding)>)` (or
  equivalent) that clears and fills the caller's buffer under the same lock and
  filter order as `bound_columns()`, and keep `bound_columns()` for callers
  outside the fetch path (for example the `SQLSetPos` `collect_update_values`
  and `set_pos_refresh_row` calls at `fetch.rs:416` and `:1159`).
- Have `FetchPlan::new` fill and borrow the cached slice for the fetch instead
  of allocating a `Vec` (`FetchPlan` holds `&[(usize, ColumnBinding)]` or an
  equivalent borrow). The coder may choose the exact mechanism (scratch field
  or separate statement cache) provided the lifetime keeps the scratch taken
  for the fetch and the buffer restored by the guard on every path.
- No behavior changes: the binding list order/content, bookmark binding, bind
  type, bind offset, `SQL_RD_OFF`, extended-fetch rules, and all write/error
  results stay byte-identical to today.

**Context.** The checked-in release baseline
`tools/perf/baselines/mock-release.json` records `mock.scan.bindcol.call`
p95 4,800 ns, p50 2,100 ns (commit `0ec007dc`, release profile, library
transport). P10 originally captured 3,200 ns p95 at `11fe615e`; the
`perf-mock-phases` re-capture moved it to 4,800 ns. The P13 acceptance bound is
90% of the current release baseline: **4,320 ns** median p95.

### Behavior-preservation contract

None of the following may change. In particular, do not re-introduce a row
clone while touching the fetch plan; the row move is already in place and must
stay.

| Behavior | Pinned by |
| --- | --- |
| ADR 0010 decision 9: only the rowset's first row is retained for `SQLGetData` | `sdk/src/odbc/result_set.rs` `install_rowset_current`/`next_rowset`/`Cursor::advance`; unit `a_static_rowset_does_not_retain_rows_from_earlier_pages` (`:4464`), `advancing_to_a_new_row_resets_the_get_data_offset` (`:2969`), `replacing_a_page_resets_the_get_data_offset` (`:2979`); `statement_get_data.rs` `get_data_block_rowset_reads_positioned_row`, `get_data_block_rowset_partial_rowset_reads_first_row` |
| Forward-only fetch path (row moved into `first_row`, no clone) | `statement_fetch.rs` `statement_fetch`, `statement_fetch_cursor_state_without_a_result_set`; `fetch_call_cost.rs` `fetch_call_cost`; unit `a_one_row_fetch_reuses_the_scratch_buffers` (`sdk/src/odbc/ffi/statement/mod.rs:1415`), `a_failed_fetch_still_sets_the_fetch_family` |
| Static cursor paths (host-local and sidecar) | `statement_static_cursor.rs` `statement_static_cursor`, `static_host_catalog_is_served_locally`, `static_sidecar_catalog_is_served_by_the_sidecar`; unit `a_static_cursor_records_the_snapshot_and_pages_by_absolute_row` (`result_set.rs:4198`), `a_forward_only_cursor_ignores_the_snapshot_fields` (`:4309`), `an_empty_static_fetch_page_echoes_the_requested_start` (`:4254`) |
| Block fetch (`SQL_ATTR_ROW_ARRAY_SIZE`) and rows-fetched/status outputs | `statement_fetch.rs` rowset attribute cases; unit `rowset_stops_at_end_and_marks_norow` (`result_set.rs:3727`), `rowset_counts_rows_fetched` (`:3740`), `max_rows_caps_a_rowset` (`:3749`), `rowset_return_codes_distinguish_all_errors` (`:3758`), `max_rows_stops_the_cursor_within_a_page` (`:2852`); perf `block_phase_sample_counts` |
| `SQLSetPos` operations and positioned row reads | `statement_set_pos.rs` (`set_pos_update_then_refresh_reads_new_value`, `set_pos_refresh_preserves_value_and_sets_success`, `set_pos_position_succeeds_without_capability`, `set_pos_update_positions_on_row_and_refreshes_buffered_row`, `set_pos_delete_positions_on_deleted_row`, …) |
| `SQL_RD_OFF` positions without retrieving data | `statement_fetch.rs` `retrieve_data_off_fetch_single_row`, `retrieve_data_on_default_fetch`, `retrieve_data_off_open_cursor_toggle`, `retrieve_data_off_read_back`, `retrieve_data_off_get_data`; `statement_static_cursor.rs` `retrieve_data_off_fetch_scroll`; `statement_extended_fetch.rs` `retrieve_data_off_extended_fetch`; `statement_get_data.rs` `get_data_block_rowset_retrieve_data_off_reads_positioned_row` |
| Bookmarks (column 0 binding, fixed/variable, `SQL_FETCH_BOOKMARK`) | `statement_bookmarks.rs` `fixed_bookmarks_roundtrip_through_bind_and_fetch_scroll`, `extended_fetch_takes_the_fixed_bookmark_by_value`, `bookmark_descriptor_record_bind_and_fetch_still_work`, `bookmark_record_zero_data_ptr_written_while_off_does_not_fetch`, `bookmark_null_target_releases_the_binding` |
| Error paths restore the scratch and keep their return/SQLSTATE | `statement_fetch.rs` `statement_fetch_cursor_state_without_a_result_set`; unit `a_failed_fetch_still_sets_the_fetch_family`; `statement_extended_fetch.rs` `fetch_scroll_function_error_keeps_no_row_number`, `extended_fetch_function_error_keeps_no_row_number`; `statement_get_data.rs` `statement_get_data_rejects_a_mismatched_cell` |
| `SQLGetData` on the first row after a fetch (block and single-row) | `statement_get_data.rs` `get_data_block_rowset_reads_positioned_row`, `get_data_block_rowset_partial_rowset_reads_first_row`, `get_data_block_rowset_consumed_column_is_no_data`; unit `getdata_is_blocked_while_a_rowset_is_positioned` (`result_set.rs:3789`) |
| `SQL_ATTR_ROW_NUMBER` | `statement_attributes.rs` `statement_row_number` |
| `SQLFetchScroll` / `SQLExtendedFetch` | `statement_extended_fetch.rs` (`extended_fetch_warning_group_starts_with_01s01`, `extended_fetch_second_rowset_restarts_row_numbers`, `extended_fetch_large_rowset_groups_retained`, `extended_fetch_twenty_bound_columns_keep_the_row_group`); `statement_static_cursor.rs` |
| Bind offset and row-wise binding | unit `bind_offset_reads_the_current_value_each_fetch` (`result_set.rs:3808`), `row_wise_element_size_does_not_shift_a_single_row_fetch` (`:3669`) |

### Tests the coder must add or update

**The new binding-reuse guard is the white-box red-first evidence.** The return
codes, SQLSTATEs, and written buffers are identical before and after, so the
only red test is white-box: `a_bound_fetch_reuses_the_binding_buffer` observes
the binding buffer reuse (capacity/address snapshot) that does not exist before
the change, so it is red before (or does not compile until the snapshot method
exists) and green after. The existing contract tests are green before and after
and must stay green; the executable form is the acceptance benchmark plus the
contract tests and this new guard.

| Test | Kind | Assertion |
| --- | --- | --- |
| new: `a_bound_fetch_reuses_the_binding_buffer` (name may follow the module convention) | unit (`sdk/src/odbc/ffi/statement/mod.rs`, next to `a_one_row_fetch_reuses_the_scratch_buffers` at `:1415`) | red before the change and green after (white-box red-first evidence): install a result with at least one bound column, `SQLFetch` twice, snapshot the binding buffer as `(capacity, address)` after each fetch through a statement snapshot like `fetch_scratch_snapshot` (`handles/statement.rs:1096`), and assert both are unchanged (capacity and address reused across fetches); a `SQLFetch` error path still restores the buffer so a later fetch reuses it |
| existing fetch/getdata/block/static/`SQLSetPos`/bookmark/attribute tests above | integration and unit | unchanged and green before and after the change; must stay green |
| `mock.scan.bindcol.call` phase | perf | unchanged: still asserts 1,000,000 samples at the default `--scan-rows 1000000` and the P7 scan arithmetic (`p50(mock.scan.bindcol.page100)/100` within 20% of `p50(mock.scan.bindcol.call)`); `tools/perf` is not changed |

Run `cargo test -q -p flex-odbc --lib -- --test-threads=1` and the harness
binaries `statement_fetch`, `statement_get_data`, `statement_extended_fetch`,
`statement_static_cursor`, `statement_set_pos`, `statement_bookmarks`,
`statement_attributes`, `fetch_call_cost` before and after; all stay green.

### Acceptance

From the repository root (PowerShell), after implementation:

```powershell
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo test -q -p flex-odbc-perf -- --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
.\scripts\gate.ps1
```

Then three consecutive same-session release runs on the implementation commit
(machine tag recorded by the report), using the canonical wrapper:

```powershell
.\scripts\perf.ps1 -Target mock -Profile release -Out target\perf\p13-release-1.json
.\scripts\perf.ps1 -Target mock -Profile release -Out target\perf\p13-release-2.json
.\scripts\perf.ps1 -Target mock -Profile release -Out target\perf\p13-release-3.json
```

or equivalently:

```powershell
cargo run --locked --release -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/p13-release-1.json
cargo run --locked --release -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/p13-release-2.json
cargo run --locked --release -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/p13-release-3.json
```

Pass: median `mock.scan.bindcol.call` p95 **≤ 4,320 ns** (90% of the checked-in
release baseline p95 4,800 ns; P10 original 3,200 ns at `11fe615e`), spread
**≤ 1.1×** (max/min of the three p95 values), and the phase still asserts
1,000,000 samples and the scan arithmetic. Report all three p95 and p50 values
against the baseline p95 4,800 ns / p50 2,100 ns and the machine tag; if the
bound is missed, report and do not loosen the bound.

### Docs and one-PR scope

- `docs/audits/performance/agreed-findings.md`: update the P13 status line/record with
  the resolved paragraph (measured three-run p95/p50 values, baseline 4,800 /
  2,100 ns at `0ec007dc` and P10 original 3,200 ns at `11fe615e`, implementation
  commit, machine tag, verified code evidence, and the new unit test), and
  update the queue-disposition sentence at `:88-90` which still says P13 is
  `operator-run` until P10 lands.
- `docs/test-specs/phase-0/perf-mock.md`: this section (the tester's fixture
  commit stays docs-only).
- Code files: `sdk/src/odbc/ffi/statement/fetch.rs`,
  `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/descriptor/mod.rs`, and
  `sdk/src/odbc/handles/statement.rs` as needed, plus the new unit test in
  `sdk/src/odbc/ffi/statement/mod.rs`.
- No `tools/perf` change, no baseline hand-edit, no `test-data/expected/`
  change, no `sdk/abi-tests` change, no `.claude/` change, and no
  `docs/archive/deferred.md` / `docs/archive/deferred/open.md` change.

### Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY` change, no `docs/archive/deferred.md` change: there is no captured
  ODBC behavior in this task and `replay`/`portability` classification does not
  apply.
- Classification: the new unit test and every affected test are host-only
  tooling (`replay: none`, `portability: host`). All run green in their own
  binary before and after implementation; the acceptance benchmark is the
  three-run release measurement above. No deviation entry is added.

## Fetch/get-data fixed per-call cost (G2-3)

This section covers queued task G2-3 (`docs/tracking/items/2026-12/G2-3.md`).
It is a **host-local performance verification/closure** task, not an ODBC
function capture: there is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` change, and
no change under `tools/sqlserver-baseline/` or `test-data/expected/`. It adds
no ODBC entrypoint, return code, or SQLSTATE, so it has no reference digest and
the coder fetches no reference page. The governing documents are
`docs/audits/performance/agreed-findings.md` (G2-3),
`docs/test-specs/phase-10/read-path-cost.md` Part 1, and this section.

### Finding, verified against the current tree

The G2-3 fix shape is already present on `main` from #748 and #912/ADR 0024.
This task verifies and closes it; the only missing artifact is the one-lookup
unit test. The four fix-shape parts, verified at branch base `3e5420a8`:

- **Registry lock and identity hasher.** `sdk/src/odbc/handles/registry.rs`:
  `TokenHasher` (identity hasher over token `usize`s), `TokenMap`/`TokenSet`
  aliases (`HashMap<usize, V, BuildHasherDefault<TokenHasher>>`),
  `struct Registry`, and `static REGISTRY: OnceLock<RwLock<Registry>>`; lookups
  go through `get_dbc` and `get_stmt`.
- **One lookup and parent traversal.** `sdk/src/odbc/ffi/common.rs`:
  `StmtCtx::resolve` calls `handles::get_stmt(stmt_id)` once and takes the
  connection by parent traversal via `Arc::clone(stmt.connection())`
  (`Statement::connection` in `sdk/src/odbc/handles/statement.rs`) instead of a
  second registry lookup. ADR 0024 removed `get_stmt_and_dbc`;
  `StmtCtx::resolve` is the single lookup site. Do not re-add
  `get_stmt_and_dbc`. `StmtCtx::resolve_connected` applies the connected-state
  check on top of the resolved context.
- **One header snapshot.** `sdk/src/odbc/handles/descriptor.rs`:
  `Descriptor::header_snapshot` reads `array_size`, `bind_type`, and
  `bind_offset_ptr` under one header lock and returns `HeaderSnapshot`
  (`sdk/src/odbc/descriptor/mod.rs`). `FetchPlan::new`
  (`sdk/src/odbc/stmt/fetch.rs`) takes it once per fetch.
- **Scratch reuse.** `sdk/src/odbc/result_set.rs` `FetchScratch` holds the
  reusable outcomes/statuses/marks buffers; `sdk/src/odbc/handles/statement.rs`
  exposes `fetch_scratch_snapshot`, `take_fetch_scratch`, and
  `restore_fetch_scratch`; `sdk/src/odbc/stmt/fetch.rs` `FetchScratchGuard`
  takes the scratch for a fetch and restores it on every return path, including
  errors.

Existing tests already pin the snapshot and scratch parts:
`header_snapshot_reads_the_three_fetch_fields` in
`sdk/src/odbc/descriptor/tests/header.rs`, and
`a_one_row_fetch_reuses_the_scratch_buffers` and
`a_bound_fetch_reuses_the_binding_buffer` in
`sdk/src/odbc/ffi/statement/mod.rs`. They must stay green.

Missing: a unit test for the one-lookup path. The old
`registry_one_lock_lookup` test was removed together with `get_stmt_and_dbc`
in #912.

### Decision

Closure task: add the missing one-lookup regression test; make no production
change. Do not re-add `get_stmt_and_dbc`, do not change the registry, the
header snapshot, or the scratch buffers. If the new test exposes a defect,
report it to the architect rather than altering the fix shape here.

### Tests the coder must add or update

| Test | Kind | Assertion |
| --- | --- | --- |
| new: `stmt_ctx_resolves_statement_and_connection_in_one_lookup` | unit (`sdk/src/odbc/ffi/statement/mod.rs` tests, next to `a_one_row_fetch_reuses_the_scratch_buffers`) | Build a live connected statement with `connected_statement()`. `StmtCtx::resolve(handles::to_handle(stmt.get()))` is `Ok(ctx)`: `ctx.stmt_id == stmt`; `Arc::ptr_eq(&ctx.stmt, &handles::get_stmt(stmt).expect("stmt"))`; `Arc::ptr_eq(&ctx.dbc, &handles::get_dbc(dbc).expect("dbc"))`; and `Arc::ptr_eq(&ctx.dbc, ctx.stmt.connection())`, so the returned connection is the registry's DBC object obtained through the statement's parent `Arc`, not a second lookup. A DBC token (`handles::to_handle(dbc.get())`) returns `Err(SQL_INVALID_HANDLE)`. After `handles::free(SQL_HANDLE_STMT, …)` the stale statement token returns `Err(SQL_INVALID_HANDLE)`. Free the connection and environment at the end. This is a regression guard on the public contract (the returned Arcs are the registered objects); the single-lookup property is pinned by `StmtCtx::resolve` taking the connection from `stmt.connection()` (`handles::get_stmt` is the only lookup in the path), so the test is green on the current tree and goes red if a second lookup site or a distinct connection Arc is introduced. |
| existing `header_snapshot_reads_the_three_fetch_fields` (`sdk/src/odbc/descriptor/tests/header.rs`) | unit | unchanged and green; one header lock yields `array_size`/`bind_type`/`bind_offset_ptr` |
| existing `a_one_row_fetch_reuses_the_scratch_buffers`, `a_bound_fetch_reuses_the_binding_buffer` (`sdk/src/odbc/ffi/statement/mod.rs`) | unit | unchanged and green; outcome/status/marks and binding buffers keep capacity and address across fetches |
| existing `disconnected_connection_with_live_statement_is_invalid_handle` (`sdk/src/odbc/ffi/common.rs` tests) | unit | unchanged and green; `StmtCtx::resolve_connected` still rejects a disconnected connection |
| affected harness binaries: `statement_fetch`, `statement_get_data`, `statement_extended_fetch`, `statement_static_cursor`, `statement_set_pos`, `statement_bookmarks`, `statement_attributes`, `fetch_call_cost` | integration | unchanged and green; no observable behavior change |

Run `cargo test -q -p flex-odbc --lib -- --test-threads=1` and the harness
binaries above before and after; all stay green. `tools/perf` is not changed.

### Behavior-preservation contract

No observable behavior changes. In particular:

- No return code, SQLSTATE, indicator, row-status value, or wire message/
  field changes; the host sends exactly the same requests.
- ADR 0002 invariant stays true: the registry lock is released before the
  caller takes any object lock or does I/O.
- ADR 0024 stays in force: `StmtCtx::resolve` is the single lookup site and
  takes the connection from `stmt.connection()`; do not re-add
  `get_stmt_and_dbc`.
- P13 scope stays out: the row clone removal (already in place and must stay)
  and the `bound_columns` cache are not touched by G2-3.
- `HeaderSnapshot` is still taken once per fetch, and `FetchScratch` is still
  restored on every fetch return path.

### Measurement (report-only)

After the test lands, record the two phases (report-only against the 50%
tolerance; no merge gate):

```powershell
cargo run --locked -q -p flex-odbc-perf -- --local --iterations 30 --warmup 5 --out target/perf/g2-fetch-call-after.json
cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/g2-fetch-call-mock-after.json
```

Report `local.bindcol.fetch` p50 from the first output and
`mock.scan.getdata.call` p50 from the second. Checked-in release baselines for
context: `tools/perf/baselines/local-release.json` (`local.bindcol.fetch` p50
2,500 ns, p95 2,600 ns) and `tools/perf/baselines/mock-release.json`
(`mock.scan.getdata.call` p50 2,800 ns, p95 5,800 ns). This is report-only: do
not loosen or add a bound, and do not gate the merge on the numbers.

### Docs and one-PR scope

- `docs/test-specs/phase-0/perf-mock.md`: this section (the tester's fixture
  commit stays docs-only).
- `sdk/src/odbc/ffi/statement/mod.rs`: the new unit test only. No production
  code change expected.
- `docs/audits/performance/agreed-findings.md`: the coder updates the G2-3 status and
  record (verified current-tree evidence, the new unit test, the two reported
  p50 values, and the note that ADR 0024 replaced `get_stmt_and_dbc` with
  `StmtCtx::resolve`).
- `docs/tracking/items/2026-12/G2-3.md` is closed and
  `docs/tracking/items.csv` regenerated by the architect, not the coder.
- No `docs/test-specs/phase-10/read-path-cost.md` change, no `tools/perf`
  change, no baseline hand-edit, no `test-data/expected/` change, no
  `tools/sqlserver-baseline/` change, no `sdk/abi-tests` change, no `.claude/`
  change, and no `docs/archive/deferred.md` / `docs/archive/deferred/open.md` change.

### Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline JSON, no
  `PENDING_REPLAY` change, no `docs/archive/deferred.md` change: there is no captured
  ODBC behavior in this task and scenario `replay`/`portability` classification
  does not apply.
- Classification: the new unit test and every affected test are host-only
  (`replay: none`, `portability: host`). All run green in their own binary; the
  two measurements above are report-only. No deviation entry is added.

### Conflicts / pending

- None. The tracking item's `action` text still names `get_stmt_and_dbc`;
  ADR 0024 replaced it with `StmtCtx::resolve` (one lookup plus parent
  traversal). The closure record notes this documentation-only drift; no
  behavior change.
