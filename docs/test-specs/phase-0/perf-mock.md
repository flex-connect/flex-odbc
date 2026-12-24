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

This is a **tooling** fixture, not an ODBC function capture. There is no SQL
Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
new baseline JSON, no `PENDING_REPLAY` work, and no change under
`tools/sqlserver-baseline/`, `test-data/expected/`, `docs/deferred.md`, `sdk/`,
`proto/`, `samples/`, or the conformance mock (`test-harness/`). The tester
artifacts for the measurement-integrity revision are this spec,
`perf-local.md`, and the P1/P2/P3 resolved lines in
`docs/performance/agreed-findings.md`. The coder implements the spec; this
spec does not implement it.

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
- the phases and tests below.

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
- `docs/adr/0016-performance-benchmarking.md`: the design. This task implements
  the `--target mock` row of ADR 0016 §2 and the direct-DLL half of §5; it does
  not implement `--dm`, the sidecar target, or a scheduled job.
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
  benchmark drives.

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

The benchmark passes all four filters as null pointers, so the reply is the
unconstrained catalog.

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
  `mock.lob.getdata.call`), which stream 200 MB each regardless of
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
`flex_odbc_test_support::GrpcCommandServer::start` with the command
`"<executable>" --serve`. `GrpcCommandServer` mints a self-signed certificate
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
- advertises `supports_static_cursor: false`, `supports_bookmarks: false`,
  and no auth capabilities in the `hello` reply.

**SDK fact (see Conflicts/pending).** `flex-odbc-server` forces
`hello.supports_cancel = true` on the reply (`service.rs`). The perf sidecar
therefore advertises cancel support it does not use; the benchmark never sends
a cancel. `supports_static_cursor` is not forced and is advertised false.

Reply shapes are identical to the existing conformance mock's for these
entries (the proto is unchanged):

| Request | Reply |
| --- | --- |
| `hello` | `HelloResponse { version: 1, implementation: "perf-sidecar", supports_cancel: false (forced true by the SDK), supports_static_cursor: false, supports_bookmarks: false, all auth/set-pos/output-parameter bits false }` |
| `alloc_env` | success `OperationResponse` with `connection_id: 0` |
| `set_env_attr` | success `OperationResponse` (the host only sets `SQL_ATTR_ODBC_VERSION` to 3 here) |
| `alloc_connect` | success `OperationResponse { connection_id }`, inserting `connections[id] = false` |
| `connect` | success `OperationResponse { connection_id }`, setting `connections[id] = true` |
| `disconnect` | success `OperationResponse { connection_id }`, setting `connections[id] = false` |
| `free_connect` | success `OperationResponse { connection_id }`, removing the connection and its statements/cursors |
| `free_env` | success `OperationResponse { connection_id: 0 }`, `close: true` |
| `prepare` | success `OperationResponse` carrying `result: Some(<small result metadata>)`, no page; stores the normalized query per statement |
| `execute` | success `OperationResponse` carrying the prepared query's `result` and first `Page` |
| `exec_direct` | success `OperationResponse` carrying the query's `result` and first `Page` |
| `fetch` | success `OperationResponse` carrying the statement cursor's next `Page` |
| `free_stmt` | success `OperationResponse`, drops the statement's prepared text and cursor |
| `free_cursor` | success `OperationResponse`, drops the cursor page but keeps prepared text |
| `get_info` | `GetInfoResponse { success: true, value: Some(Text("perf-mock")) }` for `SQL_DBMS_NAME` (17); `08003` when not connected; `HYC00` for any other InfoType |
| `get_tables` | success `OperationResponse` carrying the five-column catalog and its first `Page` |

The `OperationResponse` success fields are `success: true`, empty
`sql_state`/`error_message`, and `status = OperationStatus::Success`.

## Results, pages, and the synthetic scan

Everything is generated on demand; there is no fixture data file. The server
matches the normalized query text (trimmed, lowercased) exactly:

| Query | Result | Rows |
| --- | --- | --- |
| `select n from perf_small` | column `n` `SQL_INTEGER` (4), `column_size` 10, `decimal_digits` 0, not nullable | 10 |
| `select n from perf_pages` | column `n` `SQL_INTEGER` (4) | 250 |
| `select n from perf_row` | the eight all-family columns | 1 |
| `select n from perf_scan` | the eight all-family columns | `--scan-rows` (default 1,000,000) |

Any other query is an operation failure `42000` (`"unknown query"`). This is a
tooling double, not a SQL engine.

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

### Pages

The host requests `PAGE_SIZE = 500` rows (`sdk/src/odbc/mod.rs`). A result of
`R` rows is served in `P = ceil(R / 500)` pages:

- page `k` (1-based) carries rows `(k-1)*500 + 1 ..= min(k*500, R)`;
- `Page { first_row: (k-1)*500 + 1, row_count: rows_on_page, has_more: k < P }`;
- the first page (`k = 1`) is returned by `execute`/`exec_direct`;
- pages `2..=P` are returned to a `fetch` request, one page per request;
- the last page has `has_more: false`; once it is buffered the host sends no
  further `fetch` (a `SQLFetch` past the last row is host-local
  `SQL_NO_DATA`).

For `--scan-rows 250`: one page of 250 rows (`first_row` 1, `row_count` 250,
`has_more` false). For the default 1,000,000 rows: `P = 2,000` pages, all 500
rows except none short.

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
`--compare` only: `comparison`. `--local` and `--target sidecar` report
`mock_mode: "none"`.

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
  equal on both sides), except `cpu` when normalized; `UNMATCHED_TAG_KEYS =
  ["cpu"]` because the mock comparison is always normalized, so a baseline
  captured on another CPU model still matches. Missing keys on either side and
  extra keys on either side are mismatches. This includes `target`,
  `transport`, `iterations`, `warmup`, `scan_rows`, `environments`,
  `mock_mode`, `commit`, `dll_sha256`, and `jar_sha256`. A local baseline
  compared against a mock run is therefore a mismatch, and a mock baseline
  compared against a local run is a mismatch (the keys `target`/`transport`
  are absent from the local tag). A mismatch never gates.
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

Full example (`--scan-rows 250`, `--environments 2`, `--iterations 3`,
`--warmup 1`, `--transport library`; values illustrative, all 21 phases
shown; `dll_sha256`/`jar_sha256` absent for `--library`):

```json
{
  "schema": 1,
  "mode": "mock",
  "target": "mock",
  "transport": "library",
  "generated_at": "2026-12-23T14:05:09Z",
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
    { "name": "mock.fetch.page", "samples": 3, "p50_ns": 460000.0, "p95_ns": 480000.0, "p99_ns": 490000.0, "throughput_per_sec": 2173913.0 },
    { "name": "mock.getdata.small", "samples": 3, "p50_ns": 12500.0, "p95_ns": 13000.0, "p99_ns": 13100.0, "throughput_per_sec": 80000.0 },
    { "name": "mock.bindcol.small", "samples": 3, "p50_ns": 6200.0, "p95_ns": 6600.0, "p99_ns": 6700.0, "throughput_per_sec": 161290.3 },
    { "name": "mock.catalog.tables", "samples": 3, "p50_ns": 450000.0, "p95_ns": 470000.0, "p99_ns": 480000.0, "throughput_per_sec": 2222222.2 },
    { "name": "mock.info.dbms", "samples": 3, "p50_ns": 420000.0, "p95_ns": 440000.0, "p99_ns": 450000.0, "throughput_per_sec": 2380952.4 },
    { "name": "mock.wide.exec_direct", "samples": 3, "p50_ns": 470000.0, "p95_ns": 490000.0, "p99_ns": 500000.0, "throughput_per_sec": 2127660.0 },
    { "name": "mock.wide.info", "samples": 3, "p50_ns": 430000.0, "p95_ns": 450000.0, "p99_ns": 460000.0, "throughput_per_sec": 2325581.4 },
    { "name": "mock.env.parallel", "samples": 3, "p50_ns": 3900000.0, "p95_ns": 4200000.0, "p99_ns": 4250000.0, "throughput_per_sec": 256410.3 },
    { "name": "mock.calibrate.cpu", "samples": 3, "p50_ns": 3900000.0, "p95_ns": 4100000.0, "p99_ns": 4200000.0, "throughput_per_sec": 256410.3 },
    { "name": "mock.convert.query", "samples": 3, "p50_ns": 8200000.0, "p95_ns": 8500000.0, "p99_ns": 8600000.0, "throughput_per_sec": 121951.2 },
    { "name": "mock.convert.page", "samples": 3, "p50_ns": 2100000.0, "p95_ns": 2200000.0, "p99_ns": 2250000.0, "throughput_per_sec": 476190.5 },
    { "name": "mock.scan.getdata.call", "samples": 2000, "p50_ns": 2100.0, "p95_ns": 3400.0, "p99_ns": 4200.0, "throughput_per_sec": 476190.5 },
    { "name": "mock.scan.getdata.page", "samples": 3, "p50_ns": 470000.0, "p95_ns": 495000.0, "p99_ns": 500000.0, "throughput_per_sec": 2127660.0 },
    { "name": "mock.scan.bindcol.call", "samples": 250, "p50_ns": 900.0, "p95_ns": 1600.0, "p99_ns": 2200.0, "throughput_per_sec": 1111111.1 },
    { "name": "mock.scan.bindcol.page", "samples": 3, "p50_ns": 440000.0, "p95_ns": 470000.0, "p99_ns": 480000.0, "throughput_per_sec": 2272727.3 },
    { "name": "mock.lob.getdata.page", "samples": 50, "p50_ns": 2100000.0, "p95_ns": 2400000.0, "p99_ns": 2500000.0, "throughput_per_sec": 476190.5 },
    { "name": "mock.lob.getdata.call", "samples": 4000, "p50_ns": 45000.0, "p95_ns": 60000.0, "p99_ns": 70000.0, "throughput_per_sec": 22222.2 }
  ]
}
```

`phases` is ordered exactly as the phase table below. Non-scan, non-LOB phases
have `samples == iterations`; the scan and LOB phases have the counts defined
in the phase table, never `iterations`. Every recorded sample is kept; there is
no outlier discard. Write the report with a trailing newline.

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
  4 environments) apply.
- The cargo fallback is `cargo run --locked -q -p flex-odbc-perf -- ...`
  (`--release` after `--locked` with `-Profile release`); the prebuilt
  `CARGO_BIN_EXE_flex-odbc-perf` branch runs that binary directly.
- P11's acceptance is pinned by `perf_script_dll_mode`,
  `perf_script_environments`, and `perf_script_cargo_locked` in
  `tools/perf/tests/dm_script.rs`: `.\scripts\perf.ps1 -Target mock -Dll
  <path>` yields the same 21-phase list as the raw command and a
  `transport: "dll"` report.

### Release baseline (`tools/perf/baselines/mock-release.json`)

One checked-in release baseline, captured by the coder with the wrapper:

```powershell
.\scripts\perf.ps1 -Target mock -Profile release -Out tools/perf/baselines/mock-release.json
```

Library transport, defaults: 30 iterations, 5 warmup, `--scan-rows 1000000`,
`--environments 4`, no `--skip-lob`. Required content: `schema: 1`,
`mode: "mock"`, `target: "mock"`, `transport: "library"`, `iterations: 30`,
`warmup: 5`, `cargo_profile: "release"`, `machine_tag.cargo_profile:
"release"`, `machine_tag.target: "mock"`, `machine_tag.transport: "library"`,
and all 21 phase names in `mock::PHASES` order. The 15 non-scan/non-LOB phases
have `samples == 30`; the four `mock.scan.*` phases have `[8_000_000, 10_000,
1_000_000, 10_000]` samples; the two `mock.lob.*` phases have `[50, 4_000]`.
No `dll_sha256`, `jar_sha256`, `dm_version`, or `driver_registered` key (the
run is library transport); `tolerance_percent` is optional (default 200.0).
The existing debug baselines (`java-h2.json`, `mock-dm.json`, `java-h2-dm.json`)
are unchanged by P10 (`java-h2.json`'s `tolerance_percent` is raised to 200.0
by P1–P3). The local release baseline
(`tools/perf/baselines/local-release.json`) is specified in `perf-local.md`.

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
outside every clock and outside every reset. Each non-scan, non-LOB phase runs
`warmup` unrecorded samples then `iterations` recorded ones; a sample is one
execution of the timed call sequence, timed with `std::time::Instant` and
stored in nanoseconds. Scan and LOB phases run once (no warm-up) and their
samples are per call or per page. The two `mock.convert.*` phases are specified
in `perf-datatype-conversion.md`: they honor `--iterations`/`--warmup` and
allocate their own environment and connection like the scan phases.

Every `--target mock` benchmark run (`Parsed::Run`) first performs the
discarded warm-up process run specified in `perf-local.md` ("Warm-up process
run"): `lib.rs::run` spawns `current_exe()` once with the same arguments minus
`--out <path>`, `--compare <path>`, `--enforce`, and `--require-match`, with
`FLEX_ODBC_PERF_WARMUP_CHILD=1`; the child runs the same mock workload
(including its own `--serve` sidecar), writes no `--out` file, and does no
comparison, and the parent then runs the recorded workload with its own
`--serve` sidecar. The warm-up child's stdout is discarded and its stderr is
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
phases stream the 200 MB `perf_lob` result (1,000 rows of 200,000 bytes) and
ignore `--iterations` and `--scan-rows`; `--skip-lob` omits them.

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
| `mock.fetch.page` | one `SQLFetch(stmt)` that consumes the 501st row and so sends the `fetch` request for page 2 of `select n from perf_pages` | `SQLFreeStmt(stmt, SQL_CLOSE)`, `SQLExecute(stmt)`, then 500 `SQLFetch` calls to drain page 1 |
| `mock.getdata.small` | one `SQLFetch(stmt)` then one `SQLGetData` per column of `select n from perf_row` with the C targets below | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.bindcol.small` | one `SQLFetch(stmt)` writing the eight ARD bindings on `select n from perf_row` | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.catalog.tables` | `SQLTables(stmt, NULL, SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS, NULL, SQL_NTS)`, then one `SQLFetch(stmt)` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.info.dbms` | `SQLGetInfo(dbc, SQL_DBMS_NAME, buf[256], 256, &len)` on the shared connection | none |
| `mock.wide.exec_direct` | `SQLExecDirectW(stmt, L"select n from perf_small", SQL_NTS)` | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.wide.info` | `SQLGetInfoW(dbc, SQL_DBMS_NAME, buf[256], 256, &len)` on the shared connection | none |
| `mock.env.parallel` | spawn `--environments` threads, each doing env alloc → `SQL_OV_ODBC3` → DBC alloc → driver connect → disconnect → DBC free → ENV free; join all; the sample is the wall-clock spawn-to-join duration | none |
| `mock.calibrate.cpu` | fixed CPU work in the benchmark process (no driver call, no I/O, no allocation), deterministic, `std::hint::black_box`; one sample is one execution of the fixed work | none |
| `mock.convert.query` | one `SQLExecDirect` of the `perf_convert` query, then fetch every row and read every column with its non-default `SQLGetData` target (`perf-datatype-conversion.md`) | `SQLFreeStmt(stmt, SQL_CLOSE)` |
| `mock.convert.page` | one page of `SQLFetch` calls over the 500 bound rows of the `perf_convert` query (one page, no round trip) | `SQLFreeStmt(stmt, SQL_CLOSE)`, then `SQLExecute(stmt)` |
| `mock.scan.getdata.call` | each `SQLGetData` call of the scan variant is one sample | scan runs once; see below |
| `mock.scan.getdata.page` | reading one page of the scan variant is one sample | scan runs once |
| `mock.scan.bindcol.call` | each `SQLFetch` call of the bound scan variant is one sample | scan runs once |
| `mock.scan.bindcol.page` | reading one page of the bound scan variant is one sample | scan runs once |
| `mock.lob.getdata.page` | reading one page of the `perf_lob` result (20 rows, each streamed with `SQLGetData`) is one sample; 50 samples | the LOB query executes once per variant; no per-sample reset |
| `mock.lob.getdata.call` | each data-bearing `SQLGetData` call of the `perf_lob` stream is one sample (4 calls per row); 4,000 samples | the LOB query executes once per variant; no per-sample reset |

Buffer and binding table for `mock.getdata.small`, the scan, and
`mock.bindcol.small` (`Column` = position 1-8):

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

`SQLBindCol` is called in setup for `mock.bindcol.small` and the bound scan
variant; `SQLExecute`/`SQLExecDirect` preserves ARD bindings, so the
per-iteration reset does not re-bind. The date/time struct definitions mirror
`perf-local.md` (`TIMESTAMP_STRUCT` is `i16, u16, u16, u16, u16, u16, u32`).

`mock.info.dbms`/`mock.wide.info` use `SQL_DBMS_NAME` (17), which the host
forwards, so the reply is the served `"perf-mock"` text (8 bytes plus NUL,
well inside 256). `mock.wide.info` passes `BufferLength = 256` (even), per the
reference's Unicode rule.

### Scan contract

Each scan variant executes `select n from perf_scan` once and walks every row
(the phrase "samples equals the number of pages or calls" means these phases
ignore `--iterations`):

- `mock.scan.getdata.call`: `SQLFetch` each row and run the eight `SQLGetData`
  calls above; every individual `SQLGetData` call is one sample. Samples =
  `scan_rows * 8` (8,000,000 at the default).
- `mock.scan.getdata.page`: sample is the read of one fixed 100-row
  measurement window (`SCAN_PAGE_ROWS`) via `SQLFetch` + `SQLGetData`,
  including the `fetch` round trip when the window is reached; page 1's data
  arrived with `execute`. Samples = `P`.
- `mock.scan.bindcol.call`: bind the eight columns once, then `SQLFetch` every
  row; every individual `SQLFetch` call is one sample. Samples = `scan_rows`.
- `mock.scan.bindcol.page`: sample is the read of one fixed 100-row
  measurement window via bound `SQLFetch`; includes the window's `fetch` round
  trip when reached. Samples = `P`.

`P = ceil(scan_rows / SCAN_PAGE_ROWS)` with `SCAN_PAGE_ROWS = 100`, independent
of the host page size. A scan phase's report entry has
`samples = P` or `samples = scan_rows * 8` / `scan_rows` as above, and the
normalized metrics. `--warmup` does not apply to a scan phase; the scan's own
pre-pass is the one execution. The scan is one pass per variant, so the four
scan phases are four executions of the query.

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
| `SQLPrepare("select n from perf_small")` | `SQL_SUCCESS` | none | n/a |
| `SQLExecute` | `SQL_SUCCESS` | none | n/a |
| `SQLFetch` (row / page 2 / scan) | `SQL_SUCCESS` | none | n/a |
| `SQLGetData` (eight targets) | `SQL_SUCCESS` | none | n/a |
| `SQLBindCol` (eight targets) | `SQL_SUCCESS` | none | n/a |
| `SQLTables` (all null filters) + `SQLFetch` | `SQL_SUCCESS` | none | n/a |
| `SQLGetInfo`/`SQLGetInfoW` (`SQL_DBMS_NAME`) | `SQL_SUCCESS` | none | n/a |
| `SQLExecDirectW("select n from perf_small")` | `SQL_SUCCESS` | none | n/a |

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
| `mock_phase_table` | unit | `crate::mock::PHASES` has 21 names in the phase-table order (including `mock.calibrate.cpu` after `mock.env.parallel` and the two `mock.lob.*` phases last), `crate::mock::CALIBRATOR == "mock.calibrate.cpu"`, and `crate::mock::workload::PHASES` has 13 names |
| `mock_mode_mapping` | unit | the shared `mock_mode` mapping (also listed in `perf-local.md`): unset/empty/`"ok"`/other → `"ok"`, `"bench"` → `"bench"`, `"bench-floor"` → `"bench-floor"`; `--local` and `--target sidecar` report/tag `"none"`; the mock report and tag record the effective value |
| `scan_phase_sample_counts` | integration | `--target mock --library --iterations 2 --warmup 0 --scan-rows 250 --environments 2 --out <temp>` exits 0; `mock.scan.getdata.call` samples `2000`, `mock.scan.bindcol.call` `250`, both `.page` phases `3`; the four scan phase names are present and ordered as in the phase table |
| `parallel_environments` | integration | the same run's `mock.env.parallel` and `mock.calibrate.cpu` each have `samples == 2` and finite non-negative metrics; with `--environments 1` it also succeeds |
| `skip_lob_omits_the_lob_phases` | integration | `--target mock --library --iterations 1 --warmup 0 --scan-rows 200 --environments 1 --skip-lob --out <temp>` exits 0; the report's phase names are the 19 non-LOB names in order (including `mock.calibrate.cpu`) and contain no `mock.lob.*` phase |
| `wide_phases_succeed` | integration | the same run's `mock.wide.exec_direct` and `mock.wide.info` are present with finite non-negative metrics (the run asserts their `SQL_SUCCESS`) |
| `mock_report_covers_phases` | integration | a `--target mock --library --iterations 3 --warmup 1 --scan-rows 250 --environments 2 --out <temp>` report parses; `schema == 1`, `mode == "mock"`, `target == "mock"`, `transport == "library"`, `iterations == 3`, `warmup == 1`, `scan_rows == 250`, `environments == 2`, `mock_mode == "ok"` (with `MOCK_SIDECAR_MODE` unset), `cargo_profile == "debug"`; `machine_tag` carries `target`, `transport`, `iterations == 3`, `warmup == 1`, `scan_rows == 250`, `environments == 2`, `mock_mode == "ok"`, and non-empty `commit`, and no `dll_sha256`/`jar_sha256` for `--library`; `phases` names equal the 21 names in the phase table in order; every phase outside the four scan phases and the two LOB phases (including `mock.calibrate.cpu`) has `samples == 3`; every metric is a finite non-negative JSON number; the run exits 0 with stdout empty and writes exactly one report file (the warm-up child does not overwrite it) |
| `mock_report_carries_workload_and_identity_keys` | integration | `--target mock --library --iterations 2 --warmup 1 --scan-rows 250 --environments 2 --out <temp>` exits 0; the report top level carries `scan_rows: 250`, `environments: 2`, `mock_mode: "ok"` (and with `MOCK_SIDECAR_MODE=bench` in the environment, both report and tag carry `"bench"`), and no top-level `commit`; the tag carries `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`, and `commit` with the same values |
| `mock_scan_rows_mismatch_is_a_tag_mismatch` | integration | a baseline built from a `--scan-rows 1000` mock run compared against a `--scan-rows 1000000` run gives `comparison.matched == false` with no compared phases and exits 0 even with `--enforce` (the two runs differ in the tag's `scan_rows` key) |
| `mock_missing_phase_exits_1` | integration | with otherwise matching tags, a baseline missing a non-calibrator mock phase (or a baseline phase the run does not have, e.g. a full baseline against `--skip-lob`) makes the binary exit 1, write no report, and name the missing phase and side on stderr; never a gate verdict |
| `dll_without_trust_seam_is_rejected` | integration | `--target mock --dll <System32>\kernel32.dll --iterations 1` exits 1, writes no report, and its stderr contains `test trust seam absent` (the `--dll` transport must refuse a DLL without the ADR 0008 decision 11 seam; the warm-up child fails with this error and the parent propagates the child's stderr) |
| `dll_transport_parity` | integration, `#[ignore]` | with `FLEX_ODBC_DLL` naming the `test-trust-roots` DLL, the same small workload (`--scan-rows 250 --iterations 1`) via `--library` and via `--dll` returns identical rows for the deterministic queries; requires the explicit DLL build below; the `--dll` report carries `dll_sha256` equal to the lowercase hex SHA-256 of that DLL and the `--library` report has no `dll_sha256` |
| `perf_script_profile` | script (spec in `perf-local.md`) | `-Target mock -Profile release` records `["run", "--locked", "--release", "-q", "-p", "flex-odbc-perf", "--", "--target", "mock", "--library", ...]` via the stub cargo and leaves the tool arguments unchanged from debug; `-Profile bogus`/`''`/`Release` exit 2 naming `-Profile`; the prebuilt branch never invokes cargo and reports the binary's own cfg |
| `release_baselines_are_valid` | integration (spec in `perf-local.md`) | `tools/perf/baselines/mock-release.json` parses with `schema 1`, `mode "mock"`, `target "mock"`, `transport "library"`, `cargo_profile "release"`, tag profile `"release"` and tag target/transport, 21 phases in order, `samples == 30` for the 15 non-scan/non-LOB phases, `[8_000_000, 10_000, 1_000_000, 10_000]` for `mock.scan.*`, `[50, 4_000]` for `mock.lob.*`, finite non-negative metrics, no `dll_sha256`/`jar_sha256`/`dm_version`/`driver_registered`; a debug-tag mock report compared against it is `matched == false` with no compared phases; the same test also validates `local-release.json` |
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
| `--target mock --library ... --out target/perf/mock.json` | exit 0; stdout empty; the file parses with `mode "mock"`, `target "mock"`, `transport "library"`, top-level `scan_rows`/`environments`/`mock_mode` (no top-level `commit`), tag `iterations`/`warmup`/`scan_rows`/`environments`/`mock_mode`/`commit`, all 21 phases in order, `mock.scan.*` sample counts per `--scan-rows`; stderr carries the summary; one discarded warm-up child runs first (each of the warm-up child and the recorded run starts and reaps its own `--serve` sidecar sequentially) |
| `--target mock --dll %FLEX_ODBC_DLL% ...` | exit 0; same schema with `transport "dll"` and `dll_sha256` equal to the DLL's SHA-256 (no `jar_sha256`) |
| `--target mock --dll <release DLL>` | exit 1; stderr names the path and `test trust seam absent` (propagated from the warm-up child); no report |
| `--target mock` with neither/both transports | exit 2; stderr names the flag; no report |
| `--local` (shared contract from `perf-local.md`) | exit 0; the JSON keys and 26 phases are exactly `perf-local.md`'s, including `scan_rows: 1000000`, `environments: 4`, `mock_mode: "none"`, and the new tag keys; `machine_tag` has no `target`/`transport` and no digest keys |
| `.\scripts\perf.ps1 -Target mock -Profile release -Out tools/perf/baselines/mock-release.json` | exit 0; baseline parses with `schema 1`, `mode "mock"`, `target "mock"`, `transport "library"`, `cargo_profile "release"`, 21 phases in order, no digest or DM keys |
| `.\scripts\perf.ps1 -Target mock -Profile debug -Compare tools/perf/baselines/mock-release.json` | exit 0; `comparison.matched == false`, `comparison.phases == []` |
| `cargo test -p flex-odbc-perf` | all non-ignored tests green |
| `cargo test -p flex-odbc-perf -- --ignored` | `dll_transport_parity` green with `FLEX_ODBC_DLL` set |
| `cargo clippy -p flex-odbc-perf --all-targets -- -D warnings` and `cargo fmt --all -- --check` | green |
| gate exclusion commands | green; the workspace clippy/test invocations still exclude `flex-odbc-perf` |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no new baseline JSON,
  no `PENDING_REPLAY` entry, and no `docs/deferred.md` change: there is no
  captured ODBC behavior in this task.
- Classification: every phase and every test is a host-only tooling fixture
  (`replay: none`, `portability: host`). All run green in their own binary
  after implementation; the two that need a built DLL are explicit acceptance
  runs (`dll_transport_parity` is `#[ignore]`; the release-DLL rejection needs
  the production DLL only for the manual acceptance command).
- No SQL Server capture, no new baseline JSON, no deviation entry. Regression
  is frozen by `cargo test -p flex-odbc-perf`, the explicit `--ignored` parity
  run, and the gate exclusion, all of which must stay green. Temp comparison
  baselines live under each test's `tempfile` directory, never
  `test-data/expected/`.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `cli_mock_matrix` | host-only tooling | red: `--target mock` errors "not implemented" | **green** |
| `server_page_boundaries` | host-only tooling | red: no server module | **green** |
| `server_echoes_request_id` | host-only tooling | red: no server module | **green** |
| `mock_report_round_trip` | host-only tooling | red: report lacks `mode`/`target`/`transport` and new keys | **green** (updated) |
| `mock_phase_table` | host-only tooling | red: `PHASES` has 20 names and `CALIBRATOR` is `mock.env.parallel` | **green** |
| `mock_mode_mapping` | host-only tooling | red: `mock_mode` absent | **green** |
| `scan_phase_sample_counts` | host-only tooling | red: no scan | **green** |
| `parallel_environments` | host-only tooling | red: no `--environments` | **green** |
| `skip_lob_omits_the_lob_phases` | host-only tooling | red: no `--skip-lob` | **green** |
| `wide_phases_succeed` | host-only tooling | red: no mock target | **green** |
| `mock_report_covers_phases` | host-only tooling | red: no mock target | **green** (updated) |
| `mock_report_carries_workload_and_identity_keys` | host-only tooling | red: workload/identity fields absent | **green** |
| `mock_scan_rows_mismatch_is_a_tag_mismatch` | host-only tooling | red: scan_rows absent / tags compared one way | **green** |
| `mock_missing_phase_exits_1` | host-only tooling | red: missing phase silently skipped | **green** |
| `dll_without_trust_seam_is_rejected` | host-only tooling | red: no `--dll` | **green** (warm-up child failure propagates) |
| `dll_transport_parity` | host-only tooling | red: no `--dll` | **green** with `FLEX_ODBC_DLL` |
| `perf_script_profile` | host-only tooling (`replay: none`, `portability: host`) | red: `-Profile` is an unknown parameter | **green** |
| `release_baselines_are_valid` | host-only tooling (`replay: none`, `portability: host`) | red: `mock-release.json` and `local-release.json` do not exist | **green** |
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
  `docs/deferred.md`. With the measurement-integrity warm-up process run, the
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
  - The warm-up process run doubles benchmark execution and sequentially
    starts the perf sidecar twice (warm-up child, then recorded parent run).
    The recorded report and its sample counts are unchanged; only elapsed wall
    time grows.
  - `mock_mode` is read from the inherited `MOCK_SIDECAR_MODE` by both the
    parent and the warm-up child with the same mapping (unset/empty/other →
    `"ok"`), so the recorded value stays consistent with the sidecar that
    answered the run.
  - `jar_sha256` is absent for `--target mock` by contract; only
    `--target sidecar` records it (documented in `perf-local.md`).
- **No capture questions.** This is tooling with no SQL Server capture; the
  reference digests above are complete for the happy paths asserted, so there
  is no open capture question to escalate.
- **P11/P14 already satisfied.** `-Target mock -Dll`, `-ScanRows`,
  `-Environments`, and `--locked` are on `origin/main` from PR #812 (commit
  e79a7873), pinned by the `dm_script.rs` tests; ADR 0016 §5 already names
  `--local` and `--target mock --dll <path>` separately
  (`docs/adr/0016-performance-benchmarking.md:148`). Only P10 (`-Profile` and
  the release baselines) needs implementation.
- **Baseline-refresh follow-up (P1–P3, PR #953 not on `origin/main`).**
  `mock-release.json` is captured against the current tag keys only (no
  `commit`, `iterations`, `warmup`, `scan_rows`, `environments`, `mock_mode`,
  or `dll_sha256`/`jar_sha256`). When `perf-measurement-integrity` (#953)
  lands, symmetric tag matching makes it report `matched: false` until
  re-captured, as the existing DM baselines will; re-capture then. Not a spec
  defect.
- **Release baseline transport.** `mock-release.json` is captured through the
  library transport (`--library`), so it carries no `dll_sha256`; a future
  direct-DLL release baseline would be a separate baseline (and needs the
  test-trust-roots DLL), not a replacement for this one.
