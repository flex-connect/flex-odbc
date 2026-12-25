# Java/H2 sidecar performance target: `--target sidecar`, the external sidecar spawn, the checked-in baseline, and `scripts/perf.ps1 -Target java/h2` (Phase 0)

This spec covers queued task `java-sidecar-perf-target`. It extends
`tools/perf` (`flex-odbc-perf`, built by `0-perf-core` / `perf-local.md` and
extended by `0-perf-mock` / `perf-mock.md`) with an external-sidecar target:
spawn a real sidecar process — the Java/H2 sample is the reference target —
drive it over TLS gRPC through `--library` or `--dll PATH`, run a bounded
end-to-end workload, and compare the report against a checked-in, machine-tagged
baseline with the shared default 200% p95 tolerance (per-phase override
supported). Report-only; never gated.

This is a **tooling** fixture, not an ODBC function capture. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
`test-data/expected/` baseline, and no `PENDING_REPLAY` work. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `docs/deferred.md`, `sdk/`,
`proto/`, `test-harness/`, or `samples/` changes. The spec file is the only
tester artifact; the coder implements it.

## Scope

In scope:

- `--target sidecar` with exactly one transport: `--library` or `--dll PATH`;
- `--sidecar "<COMMAND>"`, a bare command line the tool spawns and extends with
  the TLS flags;
- a bounded end-to-end workload over the Java/H2 sample's data model, and the
  matching two customers queries added to the perf-owned `--serve` sidecar so
  the tests need no Java;
- the report additions: top-level `mode: "sidecar"`, `target: "sidecar"`,
  `transport`, `sidecar`, and optional `machine_tag.sidecar`;
- the comparison fence extension for `sidecar`;
- a checked-in baseline `tools/perf/baselines/java-h2.json` and the
  `scripts/perf.ps1` additions `-Target`, `-Sidecar`, `-SampleData`;
- the phases and tests below.

Out of scope: `--dm`, the scheduled Driver Manager job (the follow-on Java
epic), any change to the Java/H2 backend or `samples/`, any change to
`test-data/`, any new native or workspace dependency, and any CI gate. The
sidecar target stays report-only.

## Normative sources

- The architect's settled contract for this task (target, CLI, spawn, workload,
  report schema, fence, baseline, script).
- `docs/adr/0016-performance-benchmarking.md`: the design. This task implements
  the `--target <sidecar>` row of §2 (the tool value is `sidecar`), the shared
  200% default p95 tolerance of §4 (with per-phase override), the report-only
  staging of §5/§8, and keeps the §6 exclusion of `flex-odbc-perf` from the
  default gate intact.
- `docs/test-specs/phase-0/perf-local.md`: the crate, CLI, report schema,
  machine tag, comparison, percentile, and report-only conventions. Where this
  spec is silent, `perf-local.md` governs.
- `docs/test-specs/phase-0/perf-mock.md`: `--target mock`, the transport trait,
  the trust seams, the perf-owned `--serve` sidecar, and the report additions
  this task extends.
- `samples/java-sample/src/main/java/dev/flexconnect/odbc/model/QueryCatalog.java`
  (`CUSTOMER_IDS`, `CUSTOMER_TYPES`) and `.../backend/H2Backend.java`: the
  reference target's result descriptors and rows. `test-data/customers.csv` is
  the data oracle for the six rows.
- `crates/flex-odbc-test-support/src/{grpc_fixture,driver_config,test_trust}.rs`:
  `GrpcCommandServer::start`, `DriverConfigFixture`, `DllTrustRootsGuard`.
- `.claude/rules/odbc-behavior.md` and `.claude/rules/wire-protocol.md`: the
  host-local behavior of every entrypoint the benchmark drives.

This task adds no ODBC entrypoint, return code, or SQLSTATE. The reference
digests below are reused verbatim from `perf-mock.md` so the coder does not
fetch them; they decide the timed calls' happy-path returns. Every timed call is
`SQL_SUCCESS`; the benchmark never times an error path. The captures decide
nothing here because there is no capture; the Java model is the oracle for the
schema and rows where the reference is silent.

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

## Crate and dependency contract

`tools/perf` stays a workspace member excluded from the default gate
(`scripts/gate.ps1` and both `cargo test --workspace` invocations in
`scripts/test.ps1` already pass `--exclude flex-odbc-perf`). The coder does not
edit the gate scripts. `cargo fmt --all -- --check` still checks the crate, and
the crate is built and tested explicitly.

No `Cargo.toml` change: the sidecar target reuses the dependencies the mock
target already added — `flex-odbc` with the `test-trust-roots` feature,
`flex-odbc-test-support` (`GrpcCommandServer`, `DriverConfigFixture`,
`DllTrustRootsGuard`), `libloading`, `serde`, `serde_json`, `windows-sys`, and
the `tempfile` dev-dependency. No new crate, no native dependency, no
`odbc32`.

Suggested (not mandated) module layout: a `src/sidecar/` module mirroring
`src/mock/` — `client.rs` (the transport trait reuse or a thin wrapper),
`workload.rs` (the 12 phases), and `PHASES`. The perf-owned `--serve` sidecar
stays one mode of the same binary; the customers queries are added to the
existing `src/mock/result.rs` and `src/mock/server.rs`.

## CLI contract

```text
flex-odbc-perf --local [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce]

flex-odbc-perf --target mock (--library | --dll PATH)
               [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce]
               [--scan-rows N] [--environments N]

flex-odbc-perf --target sidecar --sidecar "<COMMAND>" (--library | --dll PATH)
               [--iterations N] [--warmup N] [--out PATH]
               [--compare BASELINE] [--enforce] [--environments N]

flex-odbc-perf --serve --tls-cert PATH --tls-key PATH --bind ADDR --token-file PATH
```

- `--target` accepts `mock` (unchanged) and `sidecar` (new). Any other value is
  a usage error (exit 2) naming `--target`. The error text names both accepted
  values.
- `--sidecar "<COMMAND>"` is required with `--target sidecar` and forbidden with
  `--local` and `--target mock`. It is a bare command line (program plus
  arguments, Windows command-line quoting via `CommandLineToArgvW`); the tool
  appends the TLS flags. An empty or whitespace-only command is a usage error
  naming `--sidecar`. A duplicate is a usage error.
- `--target sidecar` requires exactly one of `--library` or `--dll PATH` (the
  same rule and the same usage errors as `--target mock`).
- `--scan-rows` is valid only with `--target mock`; with `--target sidecar` it
  is a usage error naming `--scan-rows`.
- `--environments` is valid with `--target mock` and `--target sidecar`; with
  `--local` it is a usage error naming `--environments`.
- Defaults: `--iterations 30`, `--warmup 5`, `--environments 4`, `--out` absent
  means stdout. `--iterations N >= 1`, `--warmup N >= 0`, `--environments
  N >= 1`; a missing, non-numeric, or out-of-range value is a usage error
  naming the flag.
- `--out`, `--compare`, and `--enforce` behave exactly as in `perf-local.md`:
  the tool creates the `--out` parent, stdout stays empty with `--out`, stdout
  carries only the JSON report without it, `--enforce` without `--compare` is a
  usage error, and the exit codes are `0` success (including a report-only
  regression and a machine-tag mismatch under `--enforce`), `2` usage error,
  `3` an enforced regression, `1` any other runtime failure.
- The usage text gains the sidecar form. `--help`/`-h` exits 0 and omits
  `--serve`.
- The short human summary always goes to stderr. A usage error writes a message
  naming the flag and the reason to stderr, writes no report, and exits 2.

## Spawn contract

`--target sidecar` starts the external process with
`flex_odbc_test_support::GrpcCommandServer::start(command)`:

- it mints a self-signed certificate (`localhost`, `127.0.0.1`) and a token
  under a temporary directory;
- it appends `--tls-cert <pem> --tls-key <pem> --bind 127.0.0.1:0 --token-file
  <path>` to the command;
- it waits up to 60 seconds for the child's `grpc listening on <addr>` line;
- the child inherits the parent environment (`spawn_child` does not clear it),
  so `FLEX_ODBC_SAMPLE_DATA` exported by `scripts/perf.ps1` reaches the
  Java/H2 backend, which loads `customers.csv`/`orders.csv` from it.

The Java sample accepts exactly these flags and prints
`java-sidecar: grpc listening on <addr>`.

The driver key is the mock target's, unchanged:

- `DriverConfigFixture::new()`, then `set("ProtocolType", "protobuf")`,
  `set("TransportEndpoint", server.endpoint())`,
  `set("TransportTlsServerName", "localhost")`,
  `set("TransportTokenFile", server.token_path())`.
- Trust seam before any phase: `TrustRootsGuard::install(&certificate)` for
  `--library`; `DllTrustRootsGuard::install_for(path, &certificate)` for
  `--dll`.
- The connection string is `DSN=mock;` with `SQL_DRIVER_NOPROMPT`, through the
  same `driver_connect` helper the mock target uses.

On a child startup failure (`spawn` error or no listening line within 60s) or a
failed setup/timed call, the tool writes a stderr message naming the failure,
writes no report, and exits 1.

## Workload

The Java/H2 `QueryCatalog` answers the two queries below. The perf-owned
`--serve` sidecar is extended to answer the same two queries so the integration
tests need no Java (and keeps its existing `perf_small`/`perf_pages`/
`perf_row`/`perf_scan` queries for the mock target).

Normalized text is matched trimmed and lowercased:

- `SMALL` = `select customer_id from customers order by customer_id`
  → `QueryCatalog.Kind.CUSTOMER_IDS`, one column, 6 rows.
- `ROW` = `select customer_id, name, country, created_at, credit_limit, active, rating from customers order by customer_id`
  → `QueryCatalog.Kind.CUSTOMER_TYPES`, seven columns, 6 rows, in this order.
- `SQLTables` (all four null filters, `SQL_NTS`) and `SQLGetInfo`/`SQLGetInfoW`
  (`SQL_DBMS_NAME`) are unchanged paths.

### `SMALL` schema

| # | Name | SQL type | `column_size` | `decimal_digits` | Nullable |
| --- | --- | --- | --- | --- | --- |
| 1 | `customer_id` | `SQL_INTEGER` 4 | 10 | 0 | no |

### `ROW` schema and C targets

`Column` fields are `name`, `type_code`, `column_size`, `decimal_digits`,
`nullable`. The type codes and sizes are `QueryCatalog.customerTypesResult()`
(`QueryCatalog.java:251-259`); the C targets are the settled contract.

| # | Name | SQL type | `column_size` | `decimal_digits` | Nullable | C target | Buffer / indicator |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `customer_id` | `SQL_INTEGER` 4 | 10 | 0 | no | `SQL_C_SLONG` | 4 bytes; indicator 4 |
| 2 | `name` | `SQL_WVARCHAR` -9 | 64 | 0 | no | `SQL_C_WCHAR` | 64 bytes; indicator = UTF-16LE bytes |
| 3 | `country` | `SQL_VARCHAR` 12 | 2 | 0 | no | `SQL_C_CHAR` | 64 bytes; indicator = converted bytes |
| 4 | `created_at` | `SQL_TYPE_TIMESTAMP` 93 | 23 | 3 | no | `SQL_C_TYPE_TIMESTAMP` | 16-byte `#[repr(C)]` struct; indicator 16 |
| 5 | `credit_limit` | `SQL_DECIMAL` 3 | 10 | 2 | no | `SQL_C_DOUBLE` | 8 bytes; indicator 8 |
| 6 | `active` | `SQL_BIT` -7 | 1 | 0 | no | `SQL_C_BIT` | 1 byte; indicator 1 |
| 7 | `rating` | `SQL_FLOAT` 6 | 53 | 0 | no | `SQL_C_DOUBLE` | 8 bytes; indicator 8 |

`rating` is `SQL_FLOAT` 6 in the reference target, not `SQL_DOUBLE` 8 (see
Conflicts/pending). `SQL_C_DOUBLE` is a defined conversion for `SQL_FLOAT`: the
host dispatches on the decoded value (a `Double` for both `SQL_FLOAT` and
`SQL_DOUBLE`), and `validate_family` accepts a `Double` for `SQL_REAL |
SQL_FLOAT | SQL_DOUBLE` (`sdk/src/odbc/convert/value.rs:117`), so the timed call
stays `SQL_SUCCESS`. The timestamp struct is `TIMESTAMP_STRUCT` (`i16, u16, u16,
u16, u16, u16, u32`), matching `perf-local.md`.

### Rows

`test-data/customers.csv` is the oracle; the perf-owned `--serve` embeds the
same six rows in `CUSTOMER_IDS` order.

| # | `customer_id` | `name` | `country` | `created_at` | `credit_limit` | `active` | `rating` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1 | `Alice` | `US` | 2023-01-15 10:30:00 | 5000.00 | true | 4.5 |
| 2 | 2 | `Bob` | `US` | 2023-02-20 08:00:00 | 2500.50 | true | 3.8 |
| 3 | 3 | `Carol` | `CA` | 2023-03-05 12:15:30 | 7500.00 | false | 4.9 |
| 4 | 4 | `Dan` | `DE` | 2023-04-10 16:45:00 | 1000.00 | true | 2.5 |
| 5 | 5 | `Eve` | `FR` | 2023-05-25 09:05:10 | 3000.75 | true | 4.2 |
| 6 | 6 | `Frank` | `US` | 2023-06-30 23:59:59 | 0.00 | false | 1.0 |

`credit_limit` is a proto `DecimalValue` at scale 2 (`5000.00` → unscaled
500000, `0.00` → unscaled 0); `created_at` is a `TimestampValue` with
nanosecond 0; `rating` is a `DoubleValue`. There are no NULLs. Six rows fit one
`PAGE_SIZE = 500` page, so `Page { first_row: 1, row_count: 6, has_more: false
}`; there is no `sidecar.fetch.page` phase.

## Phases

Twelve phases, in this report order. Setup (the shared env with
`SQL_ATTR_ODBC_VERSION = SQL_OV_ODBC3`, one DBC, one connect, and each phase's
statement allocation and prepare/bind) is outside every clock. Each phase runs
`warmup` unrecorded samples then `iterations` recorded samples; a sample is one
execution of the timed call sequence, timed with `std::time::Instant` and stored
in nanoseconds. All twelve phases have `samples == iterations` (there is no
scan and no page phase). The reset runs before every sample, including the
first. Every timed call returns `SQL_SUCCESS`.

| Phase | Timed call sequence (one sample) | Reset outside the clock |
| --- | --- | --- |
| `sidecar.env.handshake` | `SQLAllocHandle(SQL_HANDLE_ENV, NULL, &env)` then `SQLFreeHandle(SQL_HANDLE_ENV, env)` | none (each sample opens and closes its own channel) |
| `sidecar.connect` | `SQLAllocHandle(SQL_HANDLE_DBC, shared_env, &dbc)`, `SQLDriverConnect(dbc, "DSN=mock;", SQL_NTS, NULL, 0, NULL, SQL_DRIVER_NOPROMPT)`, `SQLDisconnect(dbc)`, `SQLFreeHandle(SQL_HANDLE_DBC, dbc)` | none |
| `sidecar.prepare` | one `SQLPrepare(stmt, ROW, SQL_NTS)` | none (a later prepare replaces the text; no cursor is open) |
| `sidecar.execute` | one `SQLExecute(stmt)` on the statement prepared with `ROW` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `sidecar.getdata.row` | one `SQLFetch(stmt)` (row 1), then one `SQLGetData` per column with the seven C targets | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `sidecar.bindcol.row` | one `SQLFetch(stmt)` (row 1) writing the seven ARD bindings | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `sidecar.catalog.tables` | `SQLTables(stmt, NULL, SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS)`, then one `SQLFetch(stmt)` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `sidecar.info.dbms` | `SQLGetInfo(dbc, SQL_DBMS_NAME, buf[256], 256, &len)` on the shared connection | none |
| `sidecar.wide.exec_direct` | `SQLExecDirectW(stmt, L"select customer_id from customers order by customer_id", SQL_NTS)` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `sidecar.wide.info` | `SQLGetInfoW(dbc, SQL_DBMS_NAME, buf[256], 256, &len)` on the shared connection | none |
| `sidecar.env.parallel` | spawn `--environments` threads, each doing env alloc → `SQL_OV_ODBC3` → DBC alloc → driver connect → disconnect → DBC free → ENV free; join all; the sample is the wall-clock spawn-to-join duration | none |
| `sidecar.calibrate.cpu` | fixed CPU work in the benchmark process (no driver call, no I/O, no allocation), deterministic, `std::hint::black_box`; one sample is one execution of the fixed work | none |

`SQLBindCol` for `sidecar.bindcol.row` is called once in setup; `SQLExecute`
preserves ARD bindings, so the per-sample reset does not re-bind. The seven
bindings are the C targets in the `ROW` table above. `SQLGetInfoW` passes
`BufferLength = 256` (even), per the reference's Unicode rule. Both info
phases assert `SQL_SUCCESS` only, not the served DBMS name (the Java sidecar
and the perf-owned `--serve` return different names).

`sidecar.calibrate.cpu` is host-side: fixed CPU work in the benchmark process
with no driver call, no I/O, and no allocation, deterministic, using
`std::hint::black_box` so the optimizer cannot elide it. It is measured with
the same `measure()` helper (warmup unrecorded, then `iterations` recorded
samples), and its p95 is in the millisecond range (comparable to
`sidecar.env.parallel`) so the scale is stable. It is report-only: the
comparison excludes the chosen calibrator from compared phases.

## Report schema

`perf-local.md`'s schema is extended; `schema` stays `1` and the per-phase shape
is unchanged (`name`, `samples`, `p50_ns`, `p95_ns`, `p99_ns`,
`throughput_per_sec`).

Top level (all required): `schema` (integer, `1`), `mode` (`"sidecar"`),
`target` (`"sidecar"`), `transport` (`"library"` or `"dll"`), `sidecar` (the
exact `--sidecar` command-line string), `generated_at` (RFC3339 UTC),
`iterations` (integer), `warmup` (integer), `cargo_profile`, `machine_tag`
(object), `phases` (array). With `--compare` only: `comparison` and, when a
comparison re-ran regressed phases, the optional `retry` object
(`perf-local.md`).

`machine_tag` keeps the eight `perf-local.md` keys and the two optional
`perf-mock.md` members, and adds one optional member, serialized only when
present:

| Key | Type | Sidecar-mode source |
| --- | --- | --- |
| `target` | string | `"sidecar"` |
| `transport` | string | `"library"` or `"dll"` |
| `sidecar` | string | the exact `--sidecar` command-line string |

`--local` and `--target mock` are unchanged: a local report's machine tag has
none of the three; a mock report's tag has `target`/`transport` but no
`sidecar`; neither has the top-level `sidecar` field (`skip_serializing_if =
"Option::is_none"`).

Full example (`--iterations 3`, `--warmup 1`, `--environments 2`, `--library`;
values illustrative):

```json
{
  "schema": 1,
  "mode": "sidecar",
  "target": "sidecar",
  "transport": "library",
  "sidecar": "java -jar samples/java-sample/target/java-sidecar.jar",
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
    "target": "sidecar",
    "transport": "library",
    "sidecar": "java -jar samples/java-sample/target/java-sidecar.jar"
  },
  "phases": [
    { "name": "sidecar.env.handshake", "samples": 3, "p50_ns": 42000000.0, "p95_ns": 51000000.0, "p99_ns": 52000000.0, "throughput_per_sec": 23.8 },
    { "name": "sidecar.connect", "samples": 3, "p50_ns": 1800000.0, "p95_ns": 2100000.0, "p99_ns": 2150000.0, "throughput_per_sec": 555555.6 },
    { "name": "sidecar.prepare", "samples": 3, "p50_ns": 620000.0, "p95_ns": 700000.0, "p99_ns": 710000.0, "throughput_per_sec": 1612903.2 },
    { "name": "sidecar.execute", "samples": 3, "p50_ns": 780000.0, "p95_ns": 860000.0, "p99_ns": 870000.0, "throughput_per_sec": 1282051.3 },
    { "name": "sidecar.getdata.row", "samples": 3, "p50_ns": 31000.0, "p95_ns": 34000.0, "p99_ns": 34500.0, "throughput_per_sec": 32258.1 },
    { "name": "sidecar.bindcol.row", "samples": 3, "p50_ns": 820000.0, "p95_ns": 900000.0, "p99_ns": 910000.0, "throughput_per_sec": 1219512.2 },
    { "name": "sidecar.catalog.tables", "samples": 3, "p50_ns": 760000.0, "p95_ns": 830000.0, "p99_ns": 840000.0, "throughput_per_sec": 1315789.5 },
    { "name": "sidecar.info.dbms", "samples": 3, "p50_ns": 640000.0, "p95_ns": 700000.0, "p99_ns": 710000.0, "throughput_per_sec": 1562500.0 },
    { "name": "sidecar.wide.exec_direct", "samples": 3, "p50_ns": 800000.0, "p95_ns": 880000.0, "p99_ns": 890000.0, "throughput_per_sec": 1250000.0 },
    { "name": "sidecar.wide.info", "samples": 3, "p50_ns": 660000.0, "p95_ns": 720000.0, "p99_ns": 730000.0, "throughput_per_sec": 1515151.5 },
    { "name": "sidecar.env.parallel", "samples": 3, "p50_ns": 60000000.0, "p95_ns": 72000000.0, "p99_ns": 73000000.0, "throughput_per_sec": 16.7 },
    { "name": "sidecar.calibrate.cpu", "samples": 3, "p50_ns": 3900000.0, "p95_ns": 4100000.0, "p99_ns": 4200000.0, "throughput_per_sec": 256410.3 }
  ]
}
```

`phases` is ordered exactly as the phase table. `samples` equals `iterations`
for every phase. Every recorded sample is kept (no outlier discard). Write the
report with a trailing newline (pretty JSON is allowed and recommended).

### Machine-tag matching and `comparison`

`perf-local.md`'s matching rules apply with one extension: the fence also
requires the current tag's `sidecar`. `matched` is true only when every key the
baseline `machine_tag` records equals the current tag's value **and** every
optional key the current tag records (`target`, `transport`, `sidecar`) is
present and equal in the baseline tag. A mismatch produces no
`comparison.phases` entries and never gates. Consequences:

- a sidecar run never matches a mock or local baseline, and a mock or local run
  never matches a sidecar baseline (the `target`/`transport`/`sidecar` keys are
  absent or different);
- two sidecar runs match only when their `sidecar` command strings are
  identical (hence the stable forward-slash relative path in the script).

For `--target sidecar`, `compare` takes the calibrator preference list
`["sidecar.calibrate.cpu", "sidecar.env.parallel"]`: it picks the first name
present in both the run and the baseline, records it as
`comparison.calibrator`, and divides each compared phase's p95 by `scale` (the
run's calibrator p95 over the baseline's). The chosen calibrator is the scale
and is not a compared phase. If no candidate is present in both, it is an
invalid-baseline runtime failure (exit 1), never a gate failure. On a
machine-tag mismatch, `comparison.calibrator` is the first candidate
(`sidecar.calibrate.cpu`) and no phases are compared.
`commit`, `cpu`, `dll_sha256`, and `jar_sha256` are ignored in every
comparison (`ALWAYS_UNMATCHED_TAG_KEYS`, absolute and normalized alike), so a
baseline captured on another CPU model or against another commit or JAR digest
still matches, including when a provenance key is absent on one side. There is
no separate normalized ignore set: `NORMALIZED_UNMATCHED_TAG_KEYS` and the
`normalized` matching parameter are removed. `--local` passes no calibrator and
stays absolute; it uses the same tag rule and matches every key outside
`ALWAYS_UNMATCHED_TAG_KEYS`.

All other comparison behavior (per-phase `delta_percent`, strict `>`
tolerance, zero-or-negative baseline p95 → delta 0, `--enforce` exit 3, the
baseline `tolerance_percent` default 200.0 with per-phase override) is
unchanged from `perf-local.md`.

Single-phase retry on regression is `perf-local.md`'s: when the comparison is
matched and a phase regressed, only the regressed phases are re-run (each on a
fresh environment/DBC/connection, up to `MAX_RETRIES = 3` rounds, 1 s cooldown
before each retry, `RETRY_BUDGET = 120s` total), their samples are replaced,
and the comparison is recomputed. The chosen calibrator
(`sidecar.calibrate.cpu`, or the legacy `sidecar.env.parallel`) is never
re-run, so `comparison.scale` stays the recorded run's. The report carries
`retry: { attempts, phases }` when a retry ran, and stderr prints
`flex-odbc-perf: retried N phase(s) in M attempt(s): <names>`.

## Baseline

Checked in at `tools/perf/baselines/java-h2.json`, generated by an actual run
against the Java/H2 jar; do not fabricate numbers. It is the tool's report with
`schema: 1`, `mode: "sidecar"`, `target: "sidecar"`, `transport: "library"`,
the `sidecar` command string, the machine tag (including `target`, `transport`,
`sidecar`), the 12 phase p95 values (including `sidecar.calibrate.cpu`), and a
top-level `tolerance_percent: 200.0`. It is regenerated on the calibration
machine with the 12-phase workload; the runner-tagged DM baseline
(`tools/perf/baselines/java-h2-dm.json`) is operator-refreshed and carries 12
phases with `sidecar.calibrate.cpu` (see `perf-dm-nightly.md`).

Generation (the architect runs this after implementation, with the jar built
and `java` on `PATH`):

```powershell
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
$env:FLEX_ODBC_SAMPLE_DATA = "$PWD\test-data"
cargo run -q -p flex-odbc-perf -- --target sidecar `
  --sidecar "java -jar samples/java-sample/target/java-sidecar.jar" `
  --library --out tools/perf/baselines/java-h2.json
```

The tool's report writer does not emit `tolerance_percent`; `parse_baseline`
defaults it to 200.0 when absent. The checked-in file carries the explicit
`"tolerance_percent": 200.0` field (see Conflicts/pending).

Comparison (report-only; a machine-tag mismatch is a report, not a failure):

```powershell
.\scripts\perf.ps1 -Target java/h2 -Compare tools/perf/baselines/java-h2.json
# or directly:
cargo run -q -p flex-odbc-perf -- --target sidecar `
  --sidecar "java -jar samples/java-sample/target/java-sidecar.jar" `
  --library --compare tools/perf/baselines/java-h2.json --out target/perf/java-h2.json
```

`--enforce` remains opt-in and is not wired into any gate; a mismatched machine
tag reports `matched: false` and exits 0 even with `--enforce`.

## `scripts/perf.ps1`

PowerShell 7, strict mode. The parameter block gains three parameters and keeps
the existing five:

```powershell
param(
    [string]$Compare,
    [switch]$Enforce,
    [string]$Out,
    [int]$Iterations = 30,
    [int]$Warmup = 5,
    [ValidateSet("local", "java/h2")][string]$Target = "local",
    [string]$Sidecar = "java -jar samples/java-sample/target/java-sidecar.jar",
    [string]$SampleData
)
```

- `-Out` default: `target/perf/local.json` for `-Target local` (today's
  behavior) and `target/perf/java-h2.json` for `-Target java/h2`. Resolve it
  inside the script when `$Out` is not bound.
- `-SampleData` default: `<RepoRoot>/test-data`, resolved from `$PSScriptRoot`.
  It is exported as `$env:FLEX_ODBC_SAMPLE_DATA` only for `-Target java/h2`;
  `-Target local` keeps today's behavior and exports nothing.
- `-Target local` runs the existing `--local` invocation with `--iterations`,
  `--warmup`, `--out`, and the optional `--compare`/`--enforce`. `-Sidecar` is
  ignored for `-Target local` (the tool forbids `--sidecar` with `--local`, so
  the script never passes it there).
- `-Target java/h2` exports `FLEX_ODBC_SAMPLE_DATA` and runs
  `cargo run -q -p flex-odbc-perf -- --target sidecar --sidecar "<Sidecar>"
  --library --iterations <N> --warmup <N> --out <Out>`, adding `--compare` and
  `--enforce` when supplied. `--environments` stays the tool default (4).
- Validation (usage error, exit 2, nothing on stdout): `-Enforce` without
  `-Compare`; `-Iterations < 1`; `-Warmup < 0`; `-Target java/h2` with an
  empty or whitespace-only `-Sidecar`.
- Run from the repository root; propagate `$LASTEXITCODE` unchanged; stdout
  stays empty and the tool's summary goes to stderr.
- Report-only by default. `-Enforce` stays opt-in.

## Expected outcomes

Every timed call and every setup call returns `SQL_SUCCESS`; any other return
aborts the run with a stderr message naming the failure, writes no report, and
exits 1. The benchmark asserts only these happy paths; warnings and errors are
conversion-correctness concerns already covered by the SDK and conformance
suites and are not timed.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `SQLAllocHandle(ENV)` / `SQLFreeHandle(ENV)` | `SQL_SUCCESS` | none | n/a (tooling) |
| `SQLAllocHandle(DBC)` / `SQLDriverConnect("DSN=mock;")` / `SQLDisconnect` / `SQLFreeHandle(DBC)` | `SQL_SUCCESS` | none | n/a |
| `SQLPrepare(ROW)` | `SQL_SUCCESS` | none | n/a |
| `SQLExecute` | `SQL_SUCCESS` | none | n/a |
| `SQLFetch` (row 1) | `SQL_SUCCESS` | none | n/a |
| `SQLGetData` (seven C targets) | `SQL_SUCCESS` | none | n/a |
| `SQLBindCol` (seven C targets) | `SQL_SUCCESS` | none | n/a |
| `SQLTables` (all null filters) + `SQLFetch` | `SQL_SUCCESS` | none | n/a |
| `SQLGetInfo`/`SQLGetInfoW` (`SQL_DBMS_NAME`) | `SQL_SUCCESS` | none | n/a |
| `SQLExecDirectW(SMALL)` | `SQL_SUCCESS` | none | n/a |

The `sidecar.calibrate.cpu` phase makes no ODBC call and has no expected-outcome
row.

## Tests the coder must write

This is a tooling fixture, so the tests are the fixture's executable form. The
coder writes them red-first in the implementation commit and reports the
red→green evidence. Unit tests live in `tools/perf/src/**`; integration tests
spawn `env!("CARGO_BIN_EXE_flex-odbc-perf")` or use `GrpcCommandServer`.

| Test | Kind | Assertion |
| --- | --- | --- |
| `cli_sidecar_matrix` | integration | `--target sidecar --library` (no `--sidecar`) → exit 2 naming `--sidecar`; `--target sidecar --sidecar "x"` (no transport) → exit 2 naming `--library`/`--dll`; both transports → exit 2; `--target sidecar --sidecar "x" --library --scan-rows 5` → exit 2 naming `--scan-rows`; `--target mock --library --sidecar "x"` → exit 2 naming `--sidecar`; `--local --sidecar "x"` → exit 2 naming `--sidecar`; duplicate `--sidecar` → exit 2; empty `--sidecar ""` → exit 2; `--target other` → exit 2 naming `--target`; `--target` with no value → exit 2; `--target sidecar --sidecar "x" --library --environments 0` → exit 2; `--iterations 0`, `--warmup -1` → exit 2; `--enforce` without `--compare` → exit 2; unknown flag → exit 2; every usage error writes nothing to stdout; `--help` exits 0, prints the sidecar usage form, and omits `--serve` |
| `server_customers_queries` | unit | the perf-owned `--serve` result table answers `SMALL` with one `customer_id` `SQL_INTEGER` 4 / size 10 / digits 0 / not-nullable column and 6 rows (row 1 id 1, row 6 id 6); answers `ROW` with the exact seven columns in order (name, type code, size, digits, nullable per the `ROW` schema table) and 6 rows; row 1 and row 6 cells exactly match the `Rows` table (`DecimalValue` 500000/2 and 0/2, `TimestampValue` with nanosecond 0, `DoubleValue` 4.5 and 1.0); the page is `first_row 1`, `row_count 6`, `has_more false`; the existing `perf_*` queries still answer |
| `sidecar_report_round_trip` | unit | a report with `mode "sidecar"`, `target "sidecar"`, `transport "library"` (and `"dll"`), and a `sidecar` command serializes and deserializes; the JSON has exactly the required top-level keys plus optional `comparison`; `machine_tag` carries `target`/`transport`/`sidecar`; a `--local` report's tag has none of the three and no top-level `sidecar`; a mock report's tag has `target`/`transport` but no `sidecar`; `compare` matches only a sidecar baseline with the same `target`/`transport`/`sidecar`, and mismatches mock, local, and a different sidecar command |
| `sidecar_phase_table` | unit | `crate::sidecar::PHASES` has 12 names in the phase-table order (including `sidecar.calibrate.cpu` after `sidecar.env.parallel`), `crate::sidecar::CALIBRATOR == "sidecar.calibrate.cpu"`, and `crate::sidecar::workload::PHASES` has 12 names |
| `sidecar_report_covers_phases` | integration | spawn the perf-owned `--serve` as the external command (`"<CARGO_BIN_EXE_flex-odbc-perf>" --serve`), run `--target sidecar --sidecar "<that>" --library --iterations 3 --warmup 1 --environments 2 --out <temp>`; exit 0, stdout empty; the file parses; `schema == 1`, `mode == "sidecar"`, `target == "sidecar"`, `transport == "library"`, `sidecar` equals the passed command, `iterations == 3`, `warmup == 1`, `cargo_profile == "debug"`; `phases` names equal the 12 names in the phase table in order; every phase has `samples == 3` and finite non-negative metrics; the run starts one `--serve` child and reaps it |
| `sidecar_spawn_failure` | integration | `--target sidecar --sidecar "definitely-not-a-real-command-xyz --serve" --library --iterations 1 --out <temp>` exits 1, writes no report (the `--out` file does not exist), and stderr names the command (or the `spawn` failure) |
| `java_h2_baseline_is_valid` | unit, `#[ignore]` | after the architect commits `tools/perf/baselines/java-h2.json`: read and parse it with `serde_json`; `schema == 1`, `mode == "sidecar"`, `tolerance_percent == 200.0`; the machine tag has `target == "sidecar"`, `transport`, and `sidecar`; `phases` names equal the 12 phase names in order (including `sidecar.calibrate.cpu`) and every `p95_ns` is a finite non-negative number; `report::parse_baseline` accepts it; `report::SIDECAR_PHASES` has 12 names including `sidecar.calibrate.cpu` |

`java_h2_baseline_is_valid` is `#[ignore]` because the baseline lands after
implementation; a plain `cargo test -p flex-odbc-perf` stays green without it,
and the acceptance matrix runs it explicitly after the baseline commit.

## Acceptance commands

Red before implementation (the sidecar target and the customers queries do not
exist):

```powershell
cargo test -p flex-odbc-perf
cargo run -q -p flex-odbc-perf -- --target sidecar --sidecar "x" --library
```

After implementation, from the repository root:

```powershell
cargo test -p flex-odbc-perf
cargo clippy -p flex-odbc-perf --all-targets -- -D warnings
cargo fmt --all -- --check

# The gate exclusion stays green (ADR 0016 decision 6).
cargo clippy --workspace --all-targets --exclude flex-odbc-perf -- -D warnings
cargo test -q --workspace --exclude flex-odbc-perf --no-run
cargo test -q --workspace --exclude flex-odbc-perf -- --test-threads=1
```

The on-demand Java run (the architect, after the jar is built and `java` is on
`PATH`):

```powershell
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
$env:FLEX_ODBC_SAMPLE_DATA = "$PWD\test-data"
cargo run -q -p flex-odbc-perf -- --target sidecar `
  --sidecar "java -jar samples/java-sample/target/java-sidecar.jar" `
  --library --out tools/perf/baselines/java-h2.json
cargo test -p flex-odbc-perf -- --ignored
.\scripts\perf.ps1 -Target java/h2 -Compare tools/perf/baselines/java-h2.json
.\scripts\perf.ps1
```

Acceptance matrix:

| Command | Expected |
| --- | --- |
| `--target sidecar --sidecar "java -jar ..." --library --out tools/perf/baselines/java-h2.json` | exit 0; stdout empty; the file parses with `mode "sidecar"`, `target "sidecar"`, `transport "library"`, the `sidecar` string, the 12 phases in order, `samples == 30` (default); stderr carries the summary; one sidecar child is started and reaped |
| `--target sidecar --sidecar "java -jar ..." --library --compare tools/perf/baselines/java-h2.json` | exit 0 (report-only); `comparison.matched` true on the same machine tag, false on a mismatch; a mismatch never fails |
| `--target sidecar` with neither/both transports, no `--sidecar`, `--scan-rows`, or `--sidecar` with mock/local | exit 2; stderr names the flag; no report |
| `--target sidecar --dll <test-trust-roots DLL>` (optional) | exit 0 with `transport "dll"`, using the `--features test-trust-roots` DLL from `perf-mock.md` |
| `cargo test -p flex-odbc-perf` | all non-ignored tests green |
| `cargo test -p flex-odbc-perf -- --ignored` | `java_h2_baseline_is_valid` green after the baseline commit |
| `cargo clippy -p flex-odbc-perf --all-targets -- -D warnings`, `cargo fmt --all -- --check` | green |
| gate exclusion commands | green; the workspace clippy/test invocations still exclude `flex-odbc-perf` |
| `.\scripts\perf.ps1 -Target java/h2` | exit 0; `target/perf/java-h2.json` written and parses; stdout empty |
| `.\scripts\perf.ps1` (default local) | exit 0; unchanged `target/perf/local.json`; stdout empty |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no
  `test-data/expected/` baseline, no `PENDING_REPLAY` entry, and no
  `docs/deferred.md` change: there is no captured ODBC behavior in this task.
- Classification: every phase and every test is a host-only tooling fixture
  (`replay: none`, `portability: host`). All run green in their own binary after
  implementation. The checked-in `tools/perf/baselines/java-h2.json` is a
  performance baseline, not an ODBC expectation; it is generated by the
  architect's actual Java run, never hand-fabricated.
- No SQL Server capture, no baseline JSON under `test-data/`, no deviation
  entry. Regression is frozen by `cargo test -p flex-odbc-perf`, the explicit
  `--ignored` baseline check, and the gate exclusion, all of which must stay
  green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `cli_sidecar_matrix` | host-only tooling | red: `--target sidecar` is rejected ("accepts only mock") and `--sidecar` is unknown | **green** |
| `server_customers_queries` | host-only tooling | red: the `--serve` result table has no customers queries | **green** |
| `sidecar_report_round_trip` | host-only tooling | red: the report has no `sidecar` field and the fence ignores it | **green** |
| `sidecar_phase_table` | host-only tooling | red: `PHASES` has 11 names and `CALIBRATOR` is `sidecar.env.parallel` | **green** |
| `sidecar_report_covers_phases` | host-only tooling | red: no sidecar target | **green** |
| `sidecar_spawn_failure` | host-only tooling | red: no sidecar target | **green** |
| `java_h2_baseline_is_valid` | host-only tooling | red/ignored: the baseline does not exist yet | **green** after the architect's baseline commit (`--ignored`) |
| `.\scripts\perf.ps1 -Target java/h2` | host-only tooling | red: no `-Target` parameter | **green** |
| `.\scripts\perf.ps1` (default local) | host-only tooling | red: no `-Target` parameter (the script still runs local) | **green**, unchanged behavior |

## Conflicts / pending

- **`rating` SQL type contradicts the reference target.** The contract says
  `rating` is `SQL_DOUBLE` 8. The Java/H2 `QueryCatalog.customerTypesResult()`
  reports `new ColumnSpec("rating", 6, 53, 0, false)` — `SQL_FLOAT` 6, size 53,
  digits 0 — and `H2Backend.toCell` maps type codes 6 and 8 identically to a
  real (`Double`) value (`QueryCatalog.java:259`, `H2Backend.java:327-329`).
  This spec adopts the model's `SQL_FLOAT` 6 for the perf-owned `--serve` and
  the exact-schema test, because the Java/H2 sidecar is the reference target
  and the contract's `DOUBLE(8)` is contradicted by it. The C target stays
  `SQL_C_DOUBLE` (defined for both, `to_c.rs:118`), so the timed call is
  unchanged. The architect should confirm; if the intent is to change the Java
  catalog to `SQL_DOUBLE`, that is a `samples/` change outside this task.
- **Baseline `tolerance_percent` emission.** The contract says the checked-in
  baseline carries `tolerance_percent: 200.0`, but the tool's report writer does
  not emit that field (the report schema above does not list it) and
  `report::parse_baseline` defaults it to 200.0 when absent. The generation
  command therefore produces the report, and the architect adds the single
  explicit `"tolerance_percent": 200.0` top-level field to the checked-in file.
  If the architect prefers, the tool may emit it; the spec does not require it
  in a normal report.
- **Perf-owned `--serve` vs Java differences.** The perf-owned `--serve`
  returns `SQL_DBMS_NAME` `"perf-mock"` and a one-row `SQLTables` catalog
  (`perf_table`), while the Java sidecar returns its own DBMS name and the
  `customers`/`orders` catalog. The workload asserts only `SQL_SUCCESS` for
  both info phases and one successful `SQLFetch` for the catalog phase, so the
  test target is a faithful protocol double, not a row-for-row Java clone. The
  two customers queries are the only row-level parity requirement, and they are
  exact.
- **Calibrator preference list and refreshed DM baseline.** `compare` takes
  `["sidecar.calibrate.cpu", "sidecar.env.parallel"]` and picks the first name
  present in both the run and the baseline. `java-h2.json` is regenerated on
  this machine with 12 phases and `sidecar.calibrate.cpu`;
  `tools/perf/baselines/java-h2-dm.json` is runner-tagged and operator-refreshed
  (DM registration needs elevation) and carries 12 phases with
  `sidecar.calibrate.cpu`, so the nightly normalizes by the new calibrator and
  `sidecar.env.parallel` is compared and gated. If no candidate is present in
  both, the runtime error names the side lacking a candidate; if each side has
  a different candidate, it names both.
- **Naming.** The tool's target value is `sidecar` (the contract and ADR 0016
  §2 call the mode "a sidecar command line" / `--target <sidecar>`); the
  script's user-facing `-Target` value is `java/h2` and maps to
  `--target sidecar --sidecar "<Sidecar>" --library`. Both spellings are
  intentional; the spec keeps the tool value stable and the script value
  descriptive.
- **Script refinements beyond the brief.** `-Out` has a per-target default
  (`target/perf/local.json` vs `target/perf/java-h2.json`);
  `FLEX_ODBC_SAMPLE_DATA` is exported only for `-Target java/h2` so the local
  path is byte-for-byte today's behavior; an empty `-Sidecar` with `-Target
  java/h2` is a usage error; `--environments` stays the tool default (4)
  because the brief adds no `-Environments` switch.
- **Jar and `java` are external prerequisites.** The tool does not build the
  Java jar or locate `java`; the architect's generation run requires
  `mvn -B -q -f samples\java-sample\pom.xml package -DskipTests` and `java` on
  `PATH`. A missing jar or `java` makes `GrpcCommandServer::start` fail with a
  stderr message and exit 1, which is the specified spawn-failure behavior.
- **No capture questions.** This is tooling with no SQL Server capture; the
  reference digests above are complete for the happy paths asserted, and the
  Java model is the oracle for the schema and rows.
