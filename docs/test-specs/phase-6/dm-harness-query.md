# DM tier: exec, metadata, fetch, and truncation coverage (Phase 6)

Task: `6-dm-harness-query`. Branch: `feat/dm-harness-query`.

Scope: second slice of the roadmap's required Driver Manager tier
(`docs/archive/roadmap.md`, "Driver Manager end-to-end testing"). It extends the
opt-in `flex-odbc-test-harness --dm --dsn <name>` run from the connect
lifecycle to the roadmap's flow: `SQLExecDirect` -> result-set metadata ->
mixed `SQLBindCol` -> `SQLFetch` -> `SQLGetData`, plus NULL handling and
truncation, all through `odbc32.dll`. `scripts/test.ps1` stays hermetic and
DM-free.

This fixture is host-internal: there is no new SQL Server capture and no new
driver behavior. The oracle is the checked-in
`test-data/expected/query-baselines.json` (the same rows the hermetic
`--queries` tier uses), the ODBC reference's return-code and SQLSTATE rules
for the statement calls, and the Rust sample's fixed result schemas. No
scenario, `REQUIRED_SCENARIOS`, baseline, `PENDING_REPLAY`, mock-sidecar, or
`tools/sqlserver-baseline` change. Task `6-dm-wide-entrypoint-case` later
extends this spec with the wide entrypoint application case below; it likewise
adds no baseline scenario, no capture, and no driver change.

Normative sources, in order: the roadmap DM section, the descriptor and
statement rules already frozen in `.claude/rules/odbc-behavior.md`, the ODBC
reference pages for the statement calls (for example
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17),
and the frozen decisions below. The prerequisite spec is
`docs/test-specs/phase-6/dm-harness-mode.md`; this task supersedes its
"no statement handle" boundary but not its skip/fail contract.

## Deliverables

- `test-harness/src/dm.rs` (or a `query` submodule beside it): Driver
  Manager wrappers for the statement entrypoints and the query-coverage run.
  It may reuse `crate::query_baselines::{query_cases, compare_rows}`.
- `test-harness/src/dm.rs`, for the wide entrypoint case: a configurable
  `SQLDriverConnectW` wrapper (explicit input pointer/length, output unit
  capacity, and the returned `StringLength2Ptr`) and a numeric
  `SQLColAttributeW` wrapper. The existing `driver_connect_w` /
  `connect_w` lifecycle helpers keep their behavior.
- `scripts/test-dm.ps1`: the healthy-run check under `-RequireRun` requires
  the wide-entrypoint `PASS` lines named below, in addition to its existing
  no-`SKIP:` and at-least-one-`PASS` rules.
- `test-harness/src/main.rs`: `--dm` runs the lifecycle and then the query
  coverage; no new flag. Usage text updated.
- Hermetic tests under `test-harness/tests/` and/or `#[cfg(test)]` for the
  new pure helpers. They must never load `odbc32.dll` or touch the registry.
- `DEVELOPMENT.md`: the DM tier now covers the query flow.
- `docs/archive/deferred.md`: every DM-only gap the run exposes, and the not-yet-wired
  CI provisioning job stays open.

## Frozen decisions

### One mode, one run

- The flag stays `flex-odbc-test-harness --dm --dsn <name>`. It still exits 0
  on pass or skip and 1 on failure. The CLI conflicts and `--dsn` requirement
  are unchanged, so `test-harness/tests/dm_cli.rs` needs no new case unless the
  coder adds one.
- One environment serves the whole run, and the lifecycle connection serves
  every query, metadata, binding, fetch, and diagnostic step. The existing
  lifecycle steps and their `PASS` lines stay in order; statement/query
  coverage runs between `PASS  SQLConnectW` and `PASS  SQLDisconnect`.
  Amendment for the wide entrypoint case: that case may allocate additional
  connection handles (one per probe) under the same environment, because
  `SQLDriverConnectW` on an already-connected handle is `08002`. Each probe
  handle is disconnected (when connected) and freed inside the case; no probe
  handle is live at `PASS  SQLDisconnect`, and the lifecycle connection remains
  the only handle used for query, metadata, and diagnostic coverage.
- Skip versus fail is unchanged: only a non-Windows host, an `odbc32.dll` load
  failure, or `SQLConnectW` failing with `IM002`/`IM003` in the first
  diagnostic record skip. Once connected, every statement, metadata, bind,
  fetch, or conversion error is `FAIL <step>: <SQLSTATE> <message>` from the
  first diagnostic on the failing handle and exits 1. Never widen the skip set.
- Cleanup after a failure is best effort, in order: free any live statement,
  disconnect when connected, free the DBC, free the ENV, ignoring return codes.
- `FLEX_ODBC_SAMPLE_DATA` is set to the harness data directory when unset,
  exactly as the lifecycle run already does. `FLEX_ODBC_CONFIG` is never
  touched.

### Query cases and row oracle

- The three cases from `query_cases()` (`country_revenue`, `customer_types`,
  `order_types`) are executed with the ANSI `SQLExecDirect` and `SQL_NTS`.
  Every cell is read with `SQLGetData(SQL_C_CHAR, 256)` in column order using
  the existing part-read loop, and the accumulated rows are compared with the
  case's expected rows through `compare_rows`. This is the same oracle and the
  same normalization as the hermetic `--queries` tier.
- After each successful execute, `SQLRowCount` reports `-1` for these
  non-empty SELECTs.
- Allocate one statement handle per case and free it with
  `SQLFreeHandle(SQL_HANDLE_STMT)` before the next case, so no open cursor
  crosses a case.

### Result-set metadata

Through the DM, for each query case:

- `SQLNumResultCols` equals the expected column count.
- `SQLDescribeCol` for each column returns the expected baseline column name,
  a type code other than `SQL_UNKNOWN_TYPE`, a positive column size, and a
  nullable flag of 0 or 1.
- `SQLColAttribute` reports `SQL_DESC_COUNT` equal to the count,
  `SQL_DESC_NAME` equal to the expected name, and a positive
  `SQL_DESC_DISPLAY_SIZE`.
- The wide form is checked once: `SQLExecDirectW` (UTF-16 SQL) on a case whose
  SQL and column names are ASCII, then `SQLDescribeColW` names and
  `SQLColAttributeW` `SQL_DESC_NAME` equal the expected names (the wide
  `StringLengthPtr` is the untruncated byte count).

### Mixed binding, NULL, and truncation

- Mixed flow on `customer_types`: bind `customer_id` as `SQL_C_LONG`,
  `active` as `SQL_C_BIT`, and `rating` as `SQL_C_DOUBLE` with
  `SQLBindCol`; read `name`, `country`, `created_at`, and `credit_limit` with
  `SQLGetData(SQL_C_CHAR)`. The assembled text row must equal the baseline
  row. Each fixed binding's indicator is the C type's size, and the bound
  values match the baseline cells (ids and bits exactly, the double within the
  baseline comparison tolerance).
- `SQLGetData` on a bound column: the ODBC 2.x Driver Manager screens it with
  `SQL_ERROR`/`07009`; the ODBC 3.x DM reaches the driver, which reads the cell
  (the direct-ABI rule). Accept either, and print a `NOTE` for the 3.x path.
  Record the observed behavior in `docs/archive/deferred.md`.
- NULL: `select cast(null as int) as nullable_value` with no binding returns
  one row; `SQLFetch` is `SQL_SUCCESS`, `SQLGetData(SQL_C_CHAR)` is
  `SQL_SUCCESS` with indicator `SQL_NULL_DATA`, and the next read of that
  column is `SQL_NO_DATA`. Re-execute the query, bind the column as
  `SQL_C_LONG`, fetch, and confirm the indicator is `SQL_NULL_DATA` and the
  data buffer is untouched.
- `SQLGetData` right truncation: reading a `name` value with `SQL_C_CHAR` and
  `BufferLength` 4 returns `SQL_SUCCESS_WITH_INFO` with `01004` on the first
  part and `SQL_SUCCESS` on the last, and the assembled text equals the
  baseline value.
- Bound right truncation: binding `name` as `SQL_C_CHAR` with
  `BufferLength` 4 makes `SQLFetch` `SQL_SUCCESS_WITH_INFO` with `01004`; the
  buffer holds at most three bytes plus its NUL and the indicator is the full
  untruncated byte length.
- Wide truncation: `SQLGetData(SQL_C_WCHAR)` with `BufferLength` 4 bytes on a
  `name` value part-reads and assembles to the expected UTF-16 text.
- Wide metadata truncation: execute
  `select name as [😀ab] from customers where 1 = 0` and call
  `SQLDescribeColW` with `BufferLength` 2 units. It returns
  `SQL_SUCCESS_WITH_INFO` with `01004`, `NameLengthPtr` is 4 units, and the
  buffer holds only the NUL terminator: the copy does not split the surrogate
  pair.

### DM-only gaps

- A behavior that differs from the direct-ABI rule is a DM-only gap. Print a
  `NOTE` beside the failing expectation, keep the run's exit code honest for
  genuine coverage failures, and record the observation in `docs/archive/deferred.md`
  with the call, the observed return code/SQLSTATE, and the direct-ABI rule it
  differs from. Do not hide a gap by relaxing an expectation.
- The known 2.x-DM bound-column `SQLGetData` `07009` is expected; the 3.x DM
  path returns the direct-ABI success instead, with a `NOTE`.

## Wide entrypoint application case

Task: `6-dm-wide-entrypoint-case`. This section extends the fixture above; it
adds no new mode, no new flag, no capture, no baseline scenario, and no driver
change. It drives `SQLDriverConnectW` and `SQLColAttributeW` through
`odbc32.dll` at the application boundary, where the DM (not the direct-ABI
tiers) performs the call.

It is distinct from the existing wide checks: `check_wide_case` executes
`SQLExecDirectW` and reads `SQLDescribeColW`/`SQLColAttributeW` names with ample
buffers, and `check_wide_metadata_truncation` truncates a `SQLDescribeColW`
surrogate name. This case instead drives `SQLDriverConnectW` with a
deliberately short output buffer (unit-count thunking under truncation) and
`SQLColAttributeW` with byte-counted character fields (argument validation and
pair-safe truncation). Do not duplicate either existing check.

### Reference digest (verbatim)

`SQLDriverConnect`,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17

Returns:

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_ERROR,
SQL_INVALID_HANDLE, or SQL_STILL_EXECUTING.
```

SQLSTATE rows used below:

```text
01004: The buffer *OutConnectionString* was not large enough to return the
entire connection string, so the connection string was truncated. The length
of the untruncated connection string is returned in *StringLength2Ptr*.
(Function returns SQL_SUCCESS_WITH_INFO.)

08001: The driver was unable to establish a connection with the data source.

08002: (DM) The specified *ConnectionHandle* had already been used to
establish a connection with a data source, and the connection was still open.

HY090: (DM) The value specified for argument *StringLength1* was less than
0 and was not equal to SQL_NTS. (DM) The value specified for argument
*BufferLength* was less than 0.
```

Argument rules used below:

```text
*OutConnectionString* [Output]: Pointer to a buffer for the completed
connection string. ... If *OutConnectionString* is NULL, *StringLength2Ptr*
will still return the total number of characters (excluding the
null-termination character for character data) available to return in the
buffer pointed to by *OutConnectionString*.

*BufferLength* [Input]: Length of the *OutConnectionString* buffer, in
characters.

*StringLength2Ptr* [Output]: ... total number of characters (excluding the
null-termination character) ... If the number of characters available to
return is greater than or equal to *BufferLength*, the completed connection
string in *OutConnectionString* is truncated to *BufferLength* minus the
length of a null-termination character.
```

Driver Manager and driver copy rules, which make the echo deterministic:

```text
The Driver Manager does not modify the *InConnectionString* argument passed
to it by the application.

SQL_DRIVER_NOPROMPT: The Driver Manager copies the connection string
specified by the application.

SQL_DRIVER_NOPROMPT: If the connection string contains enough information,
the driver connects to the data source and copies *InConnectionString* to
*OutConnectionString*.
```

Through `odbc32.dll` the completed string is not the application's input: the
Driver Manager fills in the DSN's driver, so the provisioned `flex-odbc Test`
DSN echoes `DSN=flex-odbc Test;Driver=flex-odbc;` (36 SQLWCHAR units, observed
in the required tier) and an exact fit needs 37 units. The tier therefore
captures the completed echo with a 1024-unit buffer first and derives every
truncation expectation (text prefix, `StringLength2Ptr`, exact-fit size) from
that capture, so `-DsnName` and future DM enrichment still work. The reference
specifies the truncation and the untruncated count but not whether the Driver
Manager's own copy of the echo posts `01004`; a missing record is accepted and
noted (scenario 1 note below).

`SQLColAttribute`,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17

Returns:

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.
```

SQLSTATE rows used below:

```text
01004: The buffer *CharacterAttributePtr* was not large enough to return
the entire string value, so the string value was truncated. The length of the
untruncated string value is returned in *StringLengthPtr*. (Function
returns SQL_SUCCESS_WITH_INFO.)

HY090: (DM) *CharacterAttributePtr* is a character string, and
*BufferLength* was less than 0 but not equal to SQL_NTS.
```

Argument rules used below:

```text
*CharacterAttributePtr* [Output]: Pointer to a buffer in which to return
the value in the *FieldIdentifier* field of the *ColumnNumber* row of the
IRD, if the field is a character string. Otherwise, the field is unused.

*BufferLength* [Input]: If *FieldIdentifier* is an ODBC-defined field and
*CharacterAttributePtr* points to a character string or binary buffer, this
argument should be the length of *CharacterAttributePtr*. If
*FieldIdentifier* is an ODBC-defined field and *CharacterAttributePtr is
an integer, this field is ignored. If the *CharacterAttributePtr is a
Unicode string (when calling SQLColAttributeW), the *BufferLength*
argument must be an even number.

*StringLengthPtr* [Output]: Pointer to a buffer in which to return the total
number of bytes (excluding the null-termination byte for character data)
available to return in *CharacterAttributePtr*. ... For character data, if
the number of bytes available to return is greater than or equal to
*BufferLength*, the descriptor information in *CharacterAttributePtr* is
truncated to *BufferLength* minus the length of a null-termination
character and is null-terminated by the driver. For all other types of data,
the value of *BufferLength* is ignored and the driver assumes the size of
*CharacterAttributePtr* is 32 bits.

When information is returned in *NumericAttributePtr*, the driver ignores
*CharacterAttributePtr*, *BufferLength*, and *StringLengthPtr*.
```

On `name`, `SQL_DESC_NAME` is 4 characters = 8 UTF-16 bytes (10 with the NUL),
so `BufferLength` 6 keeps `6 - 2 = 4` bytes (`na`) and reports 8; `BufferLength`
7 or -2 is `HY090` with nothing written; `SQL_DESC_COUNT` is numeric and
ignores both.

Note: the reference states the even-`BufferLength` requirement in the argument
text but defines no `SQLSTATE` for an odd value. The driver's `HY090` for an odd
`BufferLength` on a character field is the documented host rule (a reference
gap, not a contradiction). The reference's `HY090` is a (DM) row, so the DM may
screen the negative length before the driver; the host's documented
`SQL_ERROR`-with-no-diagnostic for a negative `BufferLength` is the ANSI-parity
deviation for the driver-side path.

### Harness contract

- Add a configurable wide-connect wrapper on `DriverManager`, for example
  `driver_connect_w_units(dbc, input: Option<&str>, input_length: SQLSMALLINT,
  output_units: Option<&mut [u16]>, buffer_length: SQLSMALLINT) ->
  (SQLRETURN, Option<String>, SQLSMALLINT)`, returning the return code, the
  decoded output text (or `None` for a null buffer), and `StringLength2Ptr`.
  `None` input passes a null `InConnectionString`; a negative `input_length`
  (other than `SQL_NTS`) and a negative `buffer_length` must reach the driver
  unchanged. Keep `driver_connect_w`/`connect_w` for the lifecycle.
- Add `col_attribute_numeric_w(stmt, column, field, buffer_length) ->
  (SQLRETURN, SQLLEN)` that calls the `col_attribute_w` symbol with a null
  `CharacterAttributePtr`, the raw `buffer_length`, a null `StringLengthPtr`,
  and `NumericAttributePtr`; it mirrors `col_attribute_numeric` (which passes
  zero) so the numeric-ignores-character-arguments rule is exercised on the
  wide entrypoint.
- Add `col_attribute_character_w_into(stmt, column, field, buffer: &mut [u16],
  buffer_length: SQLSMALLINT) -> (SQLRETURN, SQLSMALLINT)` that passes the
  caller's buffer and the raw byte `buffer_length` to `col_attribute_w` and
  returns the return code and `StringLengthPtr`. The caller fills the buffer
  with a sentinel first, so scenarios 9 and 10 can prove nothing was written on
  `HY090`; the existing `col_attribute_character_w` returns text only on
  success, so it cannot observe a write on an error path. Size the buffer in
  units as `ceil(buffer_length / 2)` (7 bytes needs 4 units), so an odd-length
  call never declares more writable bytes than it allocates. Scenario 8 fills
  its buffer with zeros and decodes the result.
- Placement in `run()`: after `super::query::run_coverage(...)` and before
  `super::diagnostics::run_diagnostics(...)`, still between `PASS  SQLConnectW`
  and `PASS  SQLDisconnect`. The attribute scenarios execute
  `select name from customers where 1 = 0` on a statement of the lifecycle
  connection (metadata only, no rows). Each connect probe allocates its own
  DBC under the shared ENV and frees it inside the case.
- Emit these hyphen-free PASS lines (all three are required by
  `scripts/test-dm.ps1 -RequireRun`):
  - `PASS  SQLDriverConnectW (echo and truncation)`
  - `PASS  SQLDriverConnectW (argument validation)`
  - `PASS  SQLColAttributeW (byte counts and argument validation)`

### Scenarios (one line each)

Method names drop the `SQL` prefix. `text`/`units` are SQLWCHAR counts unless
stated; attribute values are bytes.

- `DriverConnect` echo truncation: `driver_connect_w_units(dbc, Some("DSN=flex-odbc Test;"), SQL_NTS, Some(&mut [0u16; 8]), 8)` with `SQL_DRIVER_NOPROMPT`.
- `DriverConnect` exact fit: same input, `Some(&mut [0u16; 37])`, `37` (completed-echo units + 1; 37 for the default).
- `DriverConnect` null output: same input, `None`, `0`, with a non-null `StringLength2Ptr`.
- `DriverConnect` null input: `driver_connect_w_units(dbc, None, 0, Some(&mut [0u16; 64]), 64)`.
- `DriverConnect` negative input length: input `DSN=flex-odbc Test;`, `input_length = -1`, output 64 units.
- `DriverConnect` negative buffer length: same input, `SQL_NTS`, `None`, `-1`.
- `DriverConnect` zero buffer length: same input, `SQL_NTS`, `Some(&mut [0u16; 4])`, `0`.
- `ColAttribute` character truncation: `select name from customers where 1 = 0`, `SQL_DESC_NAME` on column 1, `BufferLength` 6, zero-filled 3-unit buffer.
- `ColAttribute` odd buffer length: same, `BufferLength` 7, sentinel-filled 4-unit buffer.
- `ColAttribute` negative buffer length: same, `BufferLength` -2, sentinel-filled 1-unit buffer.
- `ColAttribute` numeric ignores character args: `SQL_DESC_COUNT` on column 1 with `BufferLength` -2, then with 7.

The echo text, its untruncated count, and the exact-fit buffer are derived from
the Driver Manager's completed echo, not hardcoded and not the application
input: the first step connects with a 1024-unit buffer and captures it, the
truncated echo is its first `BufferLength - 1` units, `StringLength2Ptr` is its
unit count, and the exact-fit buffer and `BufferLength` are its unit count plus
its NUL. The table values above are for the default `flex-odbc Test` DSN's
36-unit completed echo, so `-DsnName` and registry enrichment still work.

### Expected outcomes

| # | Scenario | Return | SQLSTATE (first record) | Buffer / indicator | Connection |
|---|---|---|---|---|---|
| 1 | Echo truncation, `BufferLength` 8 | `SQL_SUCCESS_WITH_INFO` | `01004` or none (DM copy, noted) | first 7 units of the completed echo (`DSN=flex` for the default); `StringLength2Ptr` = completed unit count (36) | established; `SQLAllocHandle(STMT)`, ANSI `select name from customers where 1 = 0`, free, disconnect, free DBC all succeed |
| 2 | Exact fit, completed units + 1 (37) | `SQL_SUCCESS` | none | full completed echo (36 units + NUL for the default); `StringLength2Ptr` = completed unit count (36) | established; disconnect and free succeed |
| 3 | Null output, `BufferLength` 0 | `SQL_SUCCESS` | none | no text buffer; `StringLength2Ptr` = completed unit count (36) | established; disconnect and free succeed |
| 4 | Null input | `SQL_ERROR` | `08001` (driver) or `HY009`/`IM002` (DM-screened) | none | not established; free DBC |
| 5 | Negative input length | `SQL_ERROR` | `HY090` | none | not established; free DBC |
| 6 | Negative buffer length | `SQL_ERROR` | `HY090` (DM) or no diagnostic (driver) | nothing written | DM-screened: not established; driver-side: the driver connected but the DM keeps the DBC closed, so free the DBC (never `SQLDisconnect`) |
| 7 | Zero buffer length | `SQL_SUCCESS` | none | no text; `StringLength2Ptr` = completed unit count (36) | established; disconnect and free succeed |
| 8 | `SQL_DESC_NAME`, `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | `01004` | `na` + NUL (4 bytes); `StringLengthPtr` 8 | lifecycle connection, statement freed |
| 9 | `SQL_DESC_NAME`, `BufferLength` 7 | `SQL_ERROR` | `HY090` | sentinel buffer unchanged | lifecycle connection, statement freed |
| 10 | `SQL_DESC_NAME`, `BufferLength` -2 | `SQL_ERROR` | `HY090` | sentinel buffer unchanged | lifecycle connection, statement freed |
| 11 | `SQL_DESC_COUNT`, `BufferLength` -2 then 7 | `SQL_SUCCESS`, `SQL_SUCCESS` | none | numeric 1 both times; character arguments ignored | lifecycle connection, statement freed |

Notes on the table:

- Scenario 4 (null input): the reference does not define a null
  `InConnectionString`; the host rule is `08001`. If the DM screens it first
  with another SQLSTATE (`HY009` or `IM002`), accept that return, print a
  `NOTE`, and record the observed state in `docs/archive/deferred.md`. A `SKIP:` is
  never correct here: `SQLConnectW` already proved the DSN is registered, so a
  failure that leaves the probe unconnected is not a provisioning skip.
- Scenario 1 (echo truncation): the reference's `01004` row is not marked
  (DM), but the Windows Driver Manager truncates its own copy of the echo and
  can return `SQL_SUCCESS_WITH_INFO` with no diagnostic record. Accept
  `01004` or no record, print a `NOTE` for the recordless path, and record the
  observed state in `docs/archive/deferred.md`. The lengths come from the captured
  completed echo, because the DM appends the DSN's driver keyword. The driver's
  own `01004` stays pinned by the ABI tier, so driver coverage is unchanged.
- Scenario 6 (negative `BufferLength`): the reference row is (DM), so accept
  `SQL_ERROR`/`HY090` (DM-screened) or `SQL_ERROR` with no diagnostic and no
  text (driver-side ANSI parity). Print a `NOTE` when the driver-side path is
  observed and record it in `docs/archive/deferred.md`; do not relax the expectation to
  success. The driver validates the output buffer only after the connect
  succeeds, so on the driver-side path the driver's connection exists beneath
  the DM; the DM itself reports `SQL_ERROR` and keeps the app-level DBC closed,
  so `SQLDisconnect` returns `08003` — free the DBC instead, which tears the
  driver connection down.
- Scenario 7 (zero `BufferLength`): the reference's truncation formula
  degenerates at zero; the host returns `SQL_SUCCESS`, writes no text, and
  reports the full count. Treat this as reference-silent, not a deviation; a
  differing DM behavior is a `NOTE` plus `docs/archive/deferred.md` entry. The
  architect confirmed this expectation against `write_wide_output_string`,
  which returns `SQL_SUCCESS` (after writing the full length) when
  `BufferLength` is 0.
- Scenarios 8-11: the reference states `BufferLength` must be even; the host
  `HY090` on an odd value is a reference gap (no `SQLSTATE` row) and is
  recorded as such, not as a contradiction.
- No capture is consulted, so there is no reference-versus-capture conflict to
  resolve.

### PASS, SKIP, and FAIL policy

- Unchanged skip set: only a non-Windows host, an `odbc32.dll` load failure, or
  `SQLConnectW` failing with `IM002`/`IM003` in the first diagnostic record
  skips. The wide case runs only after that connect succeeded.
- A wrong return code, SQLSTATE, buffer, indicator, or a probe connection that
  cannot be used is `FAIL <step>: <SQLSTATE> <message>` from the first
  diagnostic on the failing probe handle, and the run exits 1.
- Best-effort cleanup on failure, in order: free the probe statement, free any
  live probe DBC (disconnect first when connected), then the existing
  lifecycle cleanup order.
- The probe DBCs and the attribute statement are all freed before the run
  reaches `PASS  SQLDisconnect`; the environment and lifecycle connection
  lifetimes are unchanged.

### Replay plan and classification

- Portability class: `dm` for all eleven scenarios. They run only through
  `odbc32.dll` on Windows; they cannot run in the direct-ABI or hermetic tiers
  and are not added to `REQUIRED_SCENARIOS`.
- Replay: fixture-internal. There is no baseline scenario and no
  `PENDING_REPLAY` entry; nothing in `test-data/expected/` changes. The
  `--replay`/`--queries` golden tiers and `scripts/test.ps1` stay DM-free and
  unchanged.
- Execution: `.\scripts\test-dm.ps1 -Provision` runs all eleven and prints the
  three required PASS lines. Without `-RequireRun`, a provisioning `SKIP:` still
  exits 0; with it, a `SKIP:`, a nonzero exit, a missing PASS line, or a missing
  wide-entrypoint PASS line fails.
- `test-harness/tests/dm_cli.rs` needs no new case: there is no new flag.

## Cursor re-execute sequencing case

Task: `6-dm-cursor-sequencing-spec`. This section extends the fixture above;
it adds no new mode, no new flag, no capture, no baseline scenario, and no
driver change. It drives a second `SQLExecDirect` on a statement whose cursor is
already positioned through `odbc32.dll`, where the DM (not the direct-ABI
tiers) screens the call. It is a follow-up to the deferred item "The DM screens
cursor sequencing before the driver" (`docs/archive/deferred.md`, 2026-12-02), which
stays open until this case lands.

The direct-ABI host `SQLExecDirect` does not gate on an open cursor: it replaces
the open cursor as a close followed by a new open
(`sdk/src/odbc/ffi/statement.rs`), pinned by `test-harness/tests/statement_attributes.rs`
("A second SQLExecDirect while the cursor is open replaces it"). The host's
prepared `SQLExecute` over an open cursor is the host's own `SQL_ERROR`/`24000`
(`test-harness/tests/statement_execute.rs`), which this task does not change.
So the DM's `24000` on a second `SQLExecDirect` is a DM-only screen that only
the DM tier can observe.

### Reference digest (verbatim)

`SQLExecDirect`,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17

Returns:

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NEED_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, SQL_NO_DATA, SQL_INVALID_HANDLE, or SQL_PARAM_DATA_AVAILABLE.
```

SQLSTATE row used below:

```text
24000: Invalid cursor state. A cursor was positioned on the *StatementHandle*
by SQLFetch or SQLFetchScroll. This error is returned by the Driver Manager if
SQLFetch or SQLFetchScroll has not returned SQL_NO_DATA, and is returned by the
driver if SQLFetch or SQLFetchScroll has returned SQL_NO_DATA. A cursor was
open but not positioned on the *StatementHandle*. \**StatementText* contained a
positioned update or delete statement, and the cursor was positioned before the
start of the result set or after the end of the result set.
```

Argument rules used below:

```text
*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL statement to be executed.

*TextLength* [Input] Length of *StatementText* in characters.
```

`SQLCloseCursor`,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17

Returns:

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.
```

SQLSTATE row used below:

```text
24000: Invalid cursor state. No cursor was open on the *StatementHandle*. (This
is returned only by an ODBC 3.x driver.)
```

Argument rule used below:

```text
*StatementHandle* [Input] Statement handle.
```

`SQLFetch`,
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17

Returns:

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.
```

Argument rule used below:

```text
*StatementHandle* [Input] Statement handle.
```

### Scenario (one line)

- `exec_direct_open_cursor_sequence`: on a statement from the lifecycle
  connection, execute the `customer_types` case SQL (`SQL_SUCCESS`), `SQLFetch`
  one row (`SQL_SUCCESS`, cursor still open), then a second `SQLExecDirect` on
  the same statement (`SQL_ERROR`/`24000`, DM-screened before the driver),
  `SQLCloseCursor` (`SQL_SUCCESS`), re-execute (`SQL_SUCCESS`), and free the
  statement. Row content is not asserted; only cursor state is.

### Harness contract

- Reuse the existing `DriverManager` wrappers: `exec_direct(stmt, sql.as_bytes())`,
  `fetch(stmt)`, `close_cursor(stmt)`, and the existing
  `SQLFreeHandle(SQL_HANDLE_STMT)` path. Read the first diagnostic with the
  existing `first_state` / `failure_from_diagnostic` helpers.
- Add one check (for example `check_cursor_sequencing`) and call it from
  `run_coverage` after the timestamp-binding case, printing
  `PASS  query (cursor sequencing)`. The check allocates its own
  statement from the lifecycle connection and frees it before returning; no
  statement is live at `PASS  SQLDisconnect`.
- Do not add a new flag, wrapper, or `scripts/` change.

### Expected outcomes

| # | Call | Return | SQLSTATE (first record) | State |
|---|---|---|---|---|
| 1 | `SQLExecDirect` (`customer_types` SQL) | `SQL_SUCCESS` | none | cursor opened, positioned before the first row |
| 2 | `SQLFetch` | `SQL_SUCCESS` | none | cursor positioned on a row and still open (not `SQL_NO_DATA`) |
| 3 | second `SQLExecDirect` (same statement) | `SQL_ERROR` | `24000` | DM rejects before the driver; no driver `ENTER SQLExecDirect`/`SQLExecDirectW` boundary follows in the trace |
| 4 | `SQLCloseCursor` | `SQL_SUCCESS` | none | the failed execute left the cursor open; close releases it |
| 5 | `SQLExecDirect` again | `SQL_SUCCESS` | none | closing the cursor permits re-execute |
| 6 | `SQLFreeHandle(SQL_HANDLE_STMT)` | `SQL_SUCCESS` | none | statement freed; no cursor live at `PASS  SQLDisconnect` |

Trace evidence: in the first-run trace `SQL.LOG.flow-with-24000`
(`%TEMP%\flex-trace\`, local, outside the repo — cite it, do not copy it into
the repo) the failed second `SQLExecDirect` has no following driver
`ENTER SQLExecDirect`/`SQLExecDirectW` boundary, while the successful calls
cross it. Do not assert the DM's diagnostic message text (DM-defined); only the
`24000` SQLSTATE.

### PASS, SKIP, and FAIL policy

- Unchanged skip set: only a non-Windows host, an `odbc32.dll` load failure, or
  `SQLConnectW` failing with `IM002`/`IM003` in the first diagnostic record
  skips. The case runs only after that connect succeeded.
- Any wrong return code or SQLSTATE after connect is
  `FAIL <step>: <SQLSTATE> <message>` from the first diagnostic on the failing
  statement and exits 1.
- Best-effort cleanup on failure: free the statement, then the existing
  lifecycle cleanup order. The statement is freed before the run reaches
  `PASS  SQLDisconnect`.

### Notes and classification

- The harness prints a hyphen-free `PASS  query (cursor sequencing)`
  line with a `NOTE` beside it: the DM returned `24000` before the driver,
  whereas the direct-ABI `SQLExecDirect` replaces the open cursor, so only the
  DM tier observes this screen; the host's prepared `SQLExecute` `24000` is
  unchanged.
- Portability class `dm`: it runs only through `odbc32.dll` on Windows, cannot
  run in the direct-ABI or hermetic tiers, and is not added to
  `REQUIRED_SCENARIOS`.
- No baseline scenario, no `PENDING_REPLAY` entry, and no `test-data/expected/`
  change. `--replay`/`--queries` and `scripts/test.ps1` stay DM-free.

### Replay plan and classification

- Portability class: `dm`. It is reference-only and never replays; it is not
  added to `REQUIRED_SCENARIOS`.
- Replay: fixture-internal. There is no capture, no baseline scenario, and no
  `PENDING_REPLAY` entry; nothing in `test-data/expected/` changes.
- Implementation lands under `test-harness/src/dm/` only. It adds no new flag
  and does not require a `scripts/` edit: the existing `-RequireRun`
  required-PASS set is unchanged, so the new `PASS  query (cursor sequencing)`
  line is emitted but not required.
- Confirming run: the provisioned `dm-tier` CI job.

## Acceptance

- `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `.\scripts\test.ps1` are green. `scripts/test.ps1` does not invoke the DM.
- `.\scripts\test-dm.ps1 -Provision` passes the lifecycle, the query
  coverage, and the eleven wide-entrypoint scenarios through `odbc32.dll`
  against the staged mock sidecar, prints the three wide-entrypoint
  `PASS` lines, and removes every registry key and value it created. No probe
  DBC or attribute statement is live at `PASS  SQLDisconnect`.
- `.\scripts\test-dm.ps1 -Provision -RequireRun` fails when any required
  wide-entrypoint `PASS` line is missing, in addition to its existing
  no-`SKIP:` and nonzero-exit rules.
- A second `.\scripts\test-dm.ps1` with those keys removed prints `SKIP:` and
  exits 0; so does `flex-odbc-test-harness --dm --dsn <unregistered>`.
- Hermetic unit/CLI tests run without `odbc32.dll` or the registry.

## Out of scope

- Diagnostics coverage: `SQLGetDiagRec`/`SQLGetDiagField` record walking and
  disconnect/cleanup diagnostics — task `6-dm-harness-diagnostics`.
- Catalog functions (`SQLTables`/`SQLColumns`/`SQLGetTypeInfo`/`SQLGetInfo`)
  through the DM; the other tiers already cover them and the roadmap flow here
  is execute -> result metadata -> fetch.
- Row-wise/array binding, `SQLMoreResults`, prepared `SQLExecute`/parameter
  binding through the DM, and unixODBC.
- The required CI job on a provisioned Windows runner; the open item in
  `docs/archive/deferred.md` stays open.
