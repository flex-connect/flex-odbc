# Read-path cost (phase-10)

Host-internal performance and security hardening for the `SQLFetch` /
`SQLGetData` read path, plus the `SQLGetInfo(SQL_DBMS_NAME/VER)` cache and a
bound on diagnostic message text. There is no new ODBC entrypoint and no
observable behavior change: every return code, SQLSTATE, indicator, warning,
the consumed-column rule, part-read continuation, `SQLGetInfo` width/truncation,
and diagnostic SQLSTATE stays identical. The change removes fixed per-call cost
and allocates O(1) per cell on the hex and decimal text path.

There are no SQL Server baseline scenarios for this task. The behavior matrix
below is the artifact; `test-data/expected/*`, `tools/sqlserver-baseline/`,
`REQUIRED_SCENARIOS`, the golden replay set, and `PENDING_REPLAY` are unchanged.
No capture is taken. All coverage is host unit, SDK conformance, ABI, or the
report-only benchmark.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLFetch — Returns

```
SQL_SUCCESS
SQL_SUCCESS_WITH_INFO
SQL_NO_DATA
SQL_STILL_EXECUTING
SQL_ERROR
SQL_INVALID_HANDLE
```

### SQLFetch — SQLSTATE

| SQLSTATE | Meaning |
| --- | --- |
| 01000 | General warning |
| 01004 | Data truncated |
| 01S01 | Error in row |
| 01S07 | Fractional truncation |
| 07006 | Restricted data type attribute violation |
| 07009 | Invalid descriptor index |
| 08S01 | Communication link failure |
| 22001 | String data, right truncation |
| 22002 | Indicator variable required but not supplied |
| 22003 | Numeric value out of range |
| 22007 | Invalid datetime format |
| 22012 | Division by zero |
| 22015 | Interval field overflow |
| 22018 | Invalid character value for cast specification |
| 24000 | Invalid cursor state |
| 40001 | Serialization failure |
| 40003 | Statement completion unknown |
| HY000 | General error |
| HY001 | Memory allocation error |
| HY008 | Operation canceled |
| HY010 | Function sequence error |
| HY013 | Memory management error |
| HY090 | Invalid string or buffer length |
| HY107 | Row value out of range |
| HY117 | Connection is suspended due to unknown transaction state |
| HYC00 | Optional feature not implemented |
| HYT00 | Timeout expired |
| HYT01 | Connection timeout expired |
| IM001 | Driver does not support this function |
| IM017 | Polling is disabled |
| IM018 | SQLCompleteAsync has not been called |

Argument: `SQLHSTMT StatementHandle [Input]`. On a positioned row,
`SQLFetch` writes every bound column with the `SQLGetData` conversion rules;
row status is reported through the row-status array, and the length/indicator
buffers are separate from the data buffers. A character truncation is
`SQL_SUCCESS_WITH_INFO`/`01004` with the converted length in the indicator;
fractional truncation is `01S07`; an out-of-range numeric is `22003`.

### SQLGetData — Returns

```
SQL_SUCCESS
SQL_SUCCESS_WITH_INFO
SQL_NO_DATA
SQL_STILL_EXECUTING
SQL_ERROR
SQL_INVALID_HANDLE
```

### SQLGetData — SQLSTATE

| SQLSTATE | Meaning |
| --- | --- |
| 01000 | General warning |
| 01004 | Data truncated |
| 01S07 | Fractional truncation |
| 07006 | Restricted data type attribute violation |
| 07009 | Invalid descriptor index |
| 08S01 | Communication link failure |
| 22002 | Indicator variable required but not supplied |
| 22003 | Numeric value out of range |
| 22007 | Invalid datetime format |
| 22012 | Division by zero |
| 22015 | Interval field overflow |
| 22018 | Invalid character value for cast specification |
| 24000 | Invalid cursor state |
| HY000 | General error |
| HY001 | Memory allocation error |
| HY003 | Invalid application buffer type |
| HY008 | Operation canceled |
| HY009 | Invalid use of null pointer |
| HY010 | Function sequence error |
| HY013 | Memory management error |
| HY090 | Invalid string or buffer length |
| HY109 | Invalid cursor position |
| HY117 | Connection is suspended due to unknown transaction state |
| HYC00 | Optional feature not implemented |
| HYT01 | Connection timeout expired |
| IM001 | Driver does not support this function |
| IM017 | Polling is disabled |
| IM018 | SQLCompleteAsync has not been called |

### SQLGetData — argument rules

- `SQLHSTMT StatementHandle [Input]`
- `SQLUSMALLINT Col_or_Param_Num [Input]` — the number of the column to
  retrieve; must be `1..=result columns`.
- `SQLSMALLINT TargetType [Input]` — the C data type identifier.
- `SQLPOINTER TargetValuePtr [Output]`
- `SQLLEN BufferLength [Input]` — the number of bytes available in
  `TargetValuePtr`. A negative value is `HY090`; zero is not `HY090`. For a
  fixed-length C target the value is ignored.
- `SQLLEN *StrLen_or_IndPtr [Output]` — the length/indicator. On NULL data a
  null pointer is `22002`.

Variable-length data is retrieved in parts: `SQL_SUCCESS_WITH_INFO`/`01004`
when more data remains, `SQL_SUCCESS` on the last part, and the indicator is
the length available at the start of the current call. Fixed-length data cannot
be returned in parts: after the first call the column is consumed and a later
call is `SQL_NO_DATA`. `SQL_C_NUMERIC` defaults precision/scale as the page
defines.

### SQLGetInfo — Returns

```
SQL_SUCCESS
SQL_SUCCESS_WITH_INFO
SQL_ERROR
SQL_INVALID_HANDLE
```

### SQLGetInfo — SQLSTATE

| SQLSTATE | Meaning |
| --- | --- |
| 01000 | General warning |
| 01004 | Data truncated |
| 08003 | Connection not open |
| 08S01 | Communication link failure |
| HY000 | General error |
| HY001 | Memory allocation error |
| HY010 | Function sequence error |
| HY013 | Memory management error |
| HY024 | Invalid attribute value |
| HY090 | Invalid string or buffer length |
| HY096 | Information type out of range |
| HY117 | Connection is suspended due to unknown transaction state |
| HYC00 | Optional feature not implemented |
| HYT01 | Connection timeout expired |
| IM001 | Driver does not support this function |

Argument rules: `SQLHDBC ConnectionHandle [Input]`, `SQLUSMALLINT InfoType
[Input]`, `SQLPOINTER InfoValuePtr [Output]`, `SQLSMALLINT BufferLength
[Input]`, `SQLSMALLINT *StringLengthPtr [Output]`. A null `InfoValuePtr` still
returns the total byte count in `StringLengthPtr`; `BufferLength` is ignored
for non-character output and for a null pointer. Character output copies at
most `BufferLength - 1` bytes plus a terminator and warns `01004` on
truncation. A Unicode `BufferLength` must be even (odd is `HY090`).

## Decision sources

- `docs/audits/performance/agreed-findings.md` P5 (registry lock and per-fetch
  allocation), P13 (bound-column cache; out of scope), P15 (part-read
  validation), G2-2 (DBMS info cache), G2-3 (fixed per-call read cost),
  G2-4 (part-read cache on a length change), G2-X2 (hex/decimal render
  allocations), G2-X3 (attribute caching; out of scope).
- `docs/audits/security/agreed-findings.md` G6-13 (unbounded diagnostic text).
- ADR 0002 (one data request in flight per environment; the registry lock is
  released before object locks or I/O), ADR 0003 (method on the owning object
  plus a thin FFI adapter), ADR 0016 (the benchmark is report-only).

## Part 1 — Fixed per-call cost of SQLFetch / SQLGetData

### Defect

Each read-path FFI call takes the process-wide registry `Mutex` more than once
(`get_stmt` then `get_dbc`), and each `SQLFetch` allocates a fresh `outcomes`
and `rowset_statuses` `Vec` sized to the rowset, even for a single-row fetch.
`SQLFetch` also re-reads `array_size`, `bind_type`, and `bind_offset_ptr` under
separate descriptor locks.

### Required behavior

- The registry lock is taken once per read-path call. `get_stmt_and_dbc(id)`
  returns both `Arc`s under one lock (either is `None` when the token is not a
  statement whose `connection` resolves to a DBC). The registry lock is still
  released before any object lock or I/O.
- A `HeaderSnapshot { array_size, bind_type, bind_offset_ptr }` is read from
  the ARD header under one lock and used for the fetch.
- The per-fetch `outcomes` and `rowset_statuses` buffers are reused across
  calls on one statement; a one-row fetch does not allocate them per call.
- `bound_columns()` and the bound-path row/cell clone stay as they are (P13 is
  out of scope).
- Returns, SQLSTATEs, row status, and indicator behavior are unchanged.

### Scenarios

- `fetch_call_cost`: after connect/execute, a first `SQLFetch` succeeds; a
  second `SQLFetch` on a second row succeeds; the mock report shows exactly the
  expected `fetch` round trips (one page, no per-call re-fetch) and no extra
  `get_info`/registry-driven request. Bounded by the harness's normal request
  deadline (no unbounded wait; the mock replies immediately).
- `fetch_reuses_scratch`: unit test on `Statement::fetch_scratch_snapshot()`
  proving the `outcomes`/`rowset_statuses` buffers keep their capacity and
  pointer across two single-row fetches.
- `registry_one_lock_lookup`: unit test that `get_stmt_and_dbc` returns the
  statement and its connection for a live token and `None` for a DBC/ENV/stale
  token.

## Part 2 — SQLGetData part-read cache when BufferLength changes

### Defect

A continuation part read is honored only when `validated_buffer_length` equals
the new `BufferLength`; otherwise the cell is decoded again. For a
`CharacterSource::Character` cell the encoded bytes are already cached and only
the length-dependent validation needs re-running.

### Required behavior

- For `CharacterSource::Character`, a changed `BufferLength` on a continuation
  re-runs only length-dependent validation and slices the cached encoded bytes;
  it does not re-decode the cell.
- For the length-sensitive whole-part categories (numeric, bit, date, time,
  timestamp, GUID) a changed `BufferLength` continues to re-validate the whole
  part: a too-small buffer is `22003`, a larger retry succeeds, and after a
  successful read the column is consumed (`SQL_NO_DATA`).
- The indicator, the `01004` warning, and the consumed-column rule are
  unchanged.

### Scenarios

- `getdata_partial_buffer`: a character column read first with a 3-byte buffer
  (`SQL_SUCCESS_WITH_INFO`/`01004`, indicator 5), then the same column with a
  16-byte buffer (`SQL_SUCCESS`, indicator 3, `Alice` reassembled), and a third
  read `SQL_NO_DATA`; a decimal column with a too-small buffer is `22003`, a
  larger retry succeeds, and a third read is `SQL_NO_DATA`. Bounded by the
  mock's immediate reply.
- `char_continuation_slices_cache`: unit test over a 300-byte value (8-byte
  buffer, indicator 300; 512-byte buffer, indicator 293) that mutates the
  positioned cell to malformed after the first part read; the changed-length
  continuation must still succeed from the cache (RED today: it re-decodes and
  returns `HY000`).
- `numeric_retry_after_small_buffer`: unit test that a numeric cell read with a
  buffer below its whole-digit count is `22003`, a larger retry succeeds, and a
  third read is `SQL_NO_DATA`.
- `bit_temporal_guid_retry`: unit tests over the bit, date, time, timestamp,
  and GUID categories with the same small-then-large-then-`SQL_NO_DATA` shape.

## Part 3 — O(1) allocations for hex and decimal text

### Defect

`render_hex` calls `format!` once per byte (one allocation per byte);
`render_decimal` builds 2–4 intermediate `String`s. Both are on the
binary→`SQL_C_CHAR` and decimal→`SQL_C_CHAR` cell path.

### Required behavior

- `render_hex` writes into a pre-sized `String` through a nibble table and
  allocates O(1) per cell. Output bytes are identical (uppercase hex, two
  characters per byte).
- `render_decimal` writes into a reusable buffer and allocates O(1) per cell.
  Output bytes are identical for zero, negative, scale 0, scale above the digit
  count, and maximum scale.
- No other output changes.

### Scenarios

- `render_alloc`: a counting global allocator (test-only) proves at most a
  constant number of allocations per `render_hex` call and per `render_decimal`
  call across the edge cases, and asserts the exact output bytes.
- `hex_output_exact`: `0x00` → `"00"`, `0xFF` → `"FF"`, `[0x00,0xFF,0x7F]` →
  `"00FF7F"`, empty → `""`.
- `decimal_output_exact`: `(0, 0)` → `"0"`, `(-1234, 2)` → `"-12.34"`,
  `(12345, 0)` → `"12345"`, `(5, 2)` → `"0.05"`, max-scale and `i128::MIN`
  cases match the current text exactly.

## Part 4 — Cache SQL_DBMS_NAME / SQL_DBMS_VER per Connection

### Defect

Every `SQLGetInfo(SQL_DBMS_NAME)` and `SQLGetInfo(SQL_DBMS_VER)` sends a
`get_info` round trip even though the value cannot change for a connection.

### Required behavior

- The first successful `get_info` reply for `SQL_DBMS_NAME`/`SQL_DBMS_VER`
  stores the value on the `Connection`; later calls reuse it with no request.
- The cache is cleared on disconnect and on teardown; it never survives a
  failed call (a failure caches nothing).
- Classification, output width, and truncation are unchanged; a null
  `InfoValuePtr` still reports the untruncated byte count.

### Scenarios

- `dbms_cache`: two `SQLGetInfo(SQL_DBMS_NAME)` calls return the same value and
  the mock report shows one `request get_info`; disconnect and reconnect
  re-fetches (a second `request get_info`); a `SQLGetInfo(SQL_DBMS_VER)` call
  after the name is cached still fetches its own value once. Bounded by the
  mock's immediate reply.
- `dbms_cache_cleared_on_disconnect`: unit test that `clear_dbms_cache` drops
  both slots and a post-disconnect call is `08003` (no cached value leaks).
- A failed forward stores nothing because the caller caches only on a
  successful reply; the harness disconnect case asserts no stale value answers
  after a reconnect (the reconnect fetches again).

## Part 5 — Safe subset of read-path copies

### Defect

`SQLGetData` decodes the cell (`value_from_cell`) before checking whether the
column was already consumed, so a consumed column can fail on a malformed cell
instead of answering `SQL_NO_DATA`. Some ownership-transferred rows are cloned
where `mem::take` suffices.

### Required behavior

- The column-consumed rule is checked before decoding a cell: a consumed
  column (including a NULL cell) answers `SQL_NO_DATA` for every target.
- A row whose ownership already transfers is taken with `mem::take`; the
  remaining copy counts are unchanged.
- Returns, SQLSTATEs, and indicators are unchanged.

### Scenarios

- `consumed_column_no_decode`: unit test that reads a column successfully, then
  mutates the buffered cell to malformed; a second read must be `SQL_NO_DATA`
  (RED today: `HY000` from `value_from_cell`).
- `consumed_null_column_no_decode`: the same shape for a NULL cell.
- Covered by the existing `SQLGetData` conformance tier for the observable
  returns (no new harness file).

## Part 6 — Bound diagnostic message text (G6-13)

### Defect

`DiagSink::set`, `set_warning`, `push`, `set_reply`, and `push_reply` copy an
unbounded sidecar message, and `IpcError::Server` is built from an unbounded
`status.message()`. A hostile or buggy sidecar can force large allocations and
control characters into a diagnostic.

### Required behavior

- Every diagnostic message is truncated to 4 KiB on a UTF-8 character
  boundary.
- Control characters other than `\n` and `\t` are stripped.
- A normal message (short, no control characters) is unchanged.
- `records()` borrows or copies only the requested record; it does not clone
  every record.
- The same bound applies at the `IpcError::Server` construction in
  `sdk/src/ipc/grpc.rs`.
- Diagnostic SQLSTATEs and record ordering are unchanged.

### Scenarios

- `diagnostics_bound`: an oversized sidecar error message (mock `exec-fail`
  with `MOCK_SIDECAR_MESSAGE`) is truncated to 4 KiB and the call is
  non-fatal (the session stays usable for a following `SQLExecDirect`). Bounded
  by the mock's immediate reply.
- `diag_truncation_char_boundary`: unit test that a multi-byte character
  straddling the 4 KiB boundary is not split.
- `diag_control_chars_stripped`: unit test that `\u{0}`, `\u{1}`, `\r`, and
  `\u{7f}` are removed while `\n` and `\t` survive.
- `diag_normal_message_unchanged`: unit test that a short message is byte
  identical.
- `diag_record_accessor`: unit test that `record(i)` returns only record `i`.
- `server_failure_bounds_message`: unit test on `server_failure` that an
  oversized status message is bounded.

## Expected outcomes

No SQL Server capture; every value below is from the reference digest or the
current behavior, which this task must preserve. `Match` is exact.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| second `SQLFetch` on a buffered page | `SQL_SUCCESS` | — | same rows, same row status |
| character part read, buffer 8 then 512 | `SQL_SUCCESS_WITH_INFO`/`01004` then `SQL_SUCCESS` | `01004` | indicator 300 then 293 |
| third read of a consumed character column | `SQL_NO_DATA` | — | — |
| numeric read, buffer below whole digits | `SQL_ERROR` | `22003` | no consume |
| numeric read, larger retry | `SQL_SUCCESS` | — | value intact |
| `SQLGetInfo(SQL_DBMS_NAME)` twice | `SQL_SUCCESS` | — | same value, one `get_info` |
| `SQLGetInfo` after reconnect | `SQL_SUCCESS` | — | re-fetched |
| `SQLGetInfo` after disconnect | `SQL_ERROR` | `08003` | no cached value |
| consumed column, malformed cell | `SQL_NO_DATA` | — | no decode |
| consumed NULL column | `SQL_NO_DATA` | — | — |
| oversized diagnostic message | unchanged return | unchanged | ≤ 4 KiB, no control chars |
| normal diagnostic message | unchanged | unchanged | byte identical |

## Replay plan

- `DriverApi` methods needed: none new. The tests use `SQLFetch`,
  `SQLGetData`, `SQLGetInfo`, `SQLExecDirect`, `SQLDisconnect`,
  `SQLConnect`, `SQLGetDiagRec`, and `SQLAllocHandle` as they exist.
- Replay test location and scenario filter: no `function_baselines.json`
  scenarios are added, so no `PENDING_REPLAY` entries and no golden-list
  change. Coverage lives in `sdk/` unit tests, five new
  `test-harness/tests/*` SDK conformance files, and the report-only
  `tools/perf` benchmark.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: every scenario is `replay: none`, `portability: host`
  (host-internal behavior, no capture, no SQL text). None is portable to a
  sidecar implementation; the wire is unchanged.
- Perf coverage: `local.getdata.char_parts_probe` (probe-then-large-buffer
  continuation beside `local.getdata.char_parts`), plus binary→`SQL_C_CHAR`
  and decimal→`SQL_C_CHAR` mock targets. The benchmark is report-only; no
  threshold gates a merge.

## Test seams the coder must wire

Each is RED today: an `unimplemented!()` stub keeps the crate compiling while
the behavior test fails, or the test asserts new observable behavior that the
current code does not produce.

- `sdk/src/odbc/handles/registry.rs`:
  `pub fn get_stmt_and_dbc(id: usize) -> Option<(Arc<Statement>, Arc<Connection>)>`.
- `sdk/src/odbc/descriptor.rs`:
  `pub struct HeaderSnapshot { pub array_size: SQLLEN, pub bind_type: SQLLEN, pub bind_offset_ptr: usize }`
  and `Descriptor::header_snapshot(&self) -> HeaderSnapshot`.
- `sdk/src/odbc/handles/statement.rs` (natural owner of the per-statement
  scratch): `Statement::fetch_scratch_snapshot(&self) -> ((usize, usize), (usize, usize))`
  returning `(outcomes.capacity, outcomes.as_ptr as usize)` and the same for
  `rowset_statuses`. `sdk/src/odbc/ffi/statement.rs`: the fetch path uses
  `get_stmt_and_dbc`, `header_snapshot`, and the reused buffers.
- `sdk/src/odbc/result_set.rs`: the changed-length character continuation and
  the consumed-before-decode ordering.
- `sdk/src/odbc/convert/text.rs`: `render_hex` nibble table and
  `render_decimal` reusable buffer; tests live in the file's test module.
- `sdk/src/odbc/handles/connection.rs`:
  `Connection::cached_dbms(&self) -> Option<(String, String)>`,
  `Connection::cache_dbms(&self, name: &str, ver: &str)`,
  `Connection::clear_dbms_cache(&self)`; `sdk/src/odbc/info.rs` consults it
  and `sdk/src/odbc/ffi/connection.rs` clears it on disconnect/teardown.
- `sdk/src/odbc/diag.rs`: bound and sanitize in `set`, `set_warning`, `push`,
  `set_reply`, `push_reply`; `DiagSink::record(&self, index: usize) -> Option<DiagRecord>`
  copies only the requested record, and `records()` may build on it.
- `sdk/src/ipc/grpc.rs`: bound and sanitize `server_failure`'s message.
- `tools/perf/src/local.rs`, `tools/perf/src/mock/{convert,result}.rs`,
  `tools/perf/src/mock/server.rs`, `tools/perf/tests/mock_acceptance.rs`: the
  new phase and two targets.

## Conflicts / pending

- The harness `diagnostics()` helper now clamps the decoded message to the
  buffer length. `StringLengthPtr` is the untruncated message length, so an
  oversized message made the old slice panic. This is a fixture fix; no driver
  behavior changes.
- None otherwise. The reference is silent on the internal caching, allocation, and
  copy strategy, so the current observable behavior is the oracle and must be
  preserved; the digest supplies the returns, SQLSTATEs, and argument rules
  those tests pin. No capture is involved and no deviation is recorded.
- P13 (`bound_columns()` cache, bound-path row/cell clone) and G2-X3
  (attribute read-back caching) are explicitly out of scope and must not be
  changed by this task.

## Acceptance criteria

- Gate green; one PR; no `test-data` or baseline change.
- Every return code, SQLSTATE, indicator, warning, the consumed-column rule,
  part-read continuation, and `SQLGetInfo` width/truncation is unchanged.
- The read path takes the registry lock once per call and reuses the per-fetch
  scratch buffers; hex and decimal text allocate O(1) per cell.
- Two `SQLGetInfo(SQL_DBMS_NAME)` calls send one `get_info`; disconnect clears
  the cache; a failure caches nothing.
- An oversized or control-laden diagnostic is bounded to 4 KiB on a character
  boundary with `\n`/`\t` preserved, and the session stays usable.
- The benchmark reports the new phases without gating.
