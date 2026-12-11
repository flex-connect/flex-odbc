# SQLBindCol (Phase 2)

This spec covers ANSI `SQLBindCol` with the C target types the host's
conversion layer supports today (`SQL_C_CHAR`, `SQL_C_WCHAR`, the integer
family, `SQL_C_FLOAT`/`DOUBLE`, `SQL_C_BIT`,
`SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`) plus the C targets the host defers
(`SQL_C_DEFAULT`, `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, and the
interval types). Binding is captured column-wise, single-row only. Row-wise
binding and `SQL_ATTR_ROW_BIND_OFFSET_PTR` are specified independently in
`docs/test-specs/phase-5/sql-row-wise-binding.md` (reference-derived, no
capture); array binding (`SQL_ATTR_ROW_ARRAY_SIZE` above 1) and block cursors
remain deferred.

Captured from the SQL Server driver `SQLSRV32.DLL` 10.00.26100 against SQL
Server 16.00.4245. `test-data/expected/function-baselines.json` has 172
scenarios; the 24 `bind_col_*` scenarios are new.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-bit?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17

Key points used here (the SQLBindCol reference):

- `SQLBindCol(StatementHandle, ColumnNumber, TargetType, TargetValuePtr,
  BufferLength, StrLen_or_IndPtr)` returns `SQL_SUCCESS`,
  `SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`.
- Columns are numbered from 1; column 0 is the bookmark column and requires
  bookmarks (otherwise `07006`). `TargetType` may include `SQL_C_DEFAULT`;
  `SQL_C_NUMERIC` and interval types take default precision/scale from the
  ARD.
- Binding is deferred: the driver reads the buffers on the next
  `SQLFetch`/`SQLFetchScroll`, `SQLBulkOperations`, or `SQLSetPos`, not during
  `SQLBindCol`. The application must keep the pointers valid while the binding
  is in effect.
- A null `TargetValuePtr` unbinds the column and returns `SQL_SUCCESS` even if
  the column was not bound. `SQLFreeStmt(SQL_UNBIND)` unbinds all columns; it
  can also be done by setting `SQL_DESC_COUNT` of the ARD to zero.
- A column can be bound, unbound, or rebound at any time, even after rows have
  been fetched. A new binding takes effect on the next fetch, not the row just
  fetched.
- `BufferLength` is in bytes. For character/binary data it bounds the write and
  includes the null-termination character. For fixed-length data the driver
  ignores it and writes the C type's size. `BufferLength < 0` is `HY090`; 0 is
  accepted by the driver (ISO CLI drivers could return `HY090` for character
  targets).
- A null `StrLen_or_IndPtr` means no length or indicator is returned; fetching
  NULL data is then an error (`22002`, from SQLFetch).
- The length/indicator buffer receives the length of the data available to
  return, `SQL_NO_TOTAL`, or `SQL_NULL_DATA`. If the buffer is too small for a
  character value, the driver truncates and returns
  `SQL_SUCCESS_WITH_INFO`/`01004`.
- The binding remains in effect until it is replaced, the column is unbound,
  or the statement is freed.
- `SQLBindCol` failures leave the ARD fields it would have set undefined and
  do not change `SQL_DESC_COUNT`.
- `SQLGetData` on a bound column is `07009` (marked DM) unless the driver
  advertises `SQL_GD_BOUND`; SQL Server does not.

## Scenarios

Appended as a new `Bind` domain at the end of `Catalog.All` (the checked-in
JSON order stays insertion-only).

Column binds, one per C target family:

- `bind_col_char_target` (flex / portable) — `select name ...`, bind column 1
  `SQL_C_CHAR` with a 64-byte buffer; fetch row 1.
- `bind_col_wchar_target` (flex / portable) — the same column bound as
  `SQL_C_WCHAR`.
- `bind_col_integer_target` (flex / portable) — `customer_id` bound as
  `SQL_C_SLONG` with `BufferLength` 0 (proves fixed targets ignore it).
- `bind_col_double_target` (flex / portable) — `rating` (FLOAT) bound as
  `SQL_C_DOUBLE`.
- `bind_col_bit_target` (flex / portable) — `active` bound as `SQL_C_BIT`.
- `bind_col_timestamp_target` (flex / portable) — `created_at` bound as
  `SQL_C_TYPE_TIMESTAMP`.
- `bind_col_two_columns` (flex / portable) — `customer_id` as `SQL_C_SLONG`
  and `name` as `SQL_C_CHAR` in one fetch; the result records both buffers.

NULL and truncation:

- `bind_col_null_value` (flex / portable) — NULL integer with a real indicator
  buffer; fetch succeeds and the indicator is `SQL_NULL_DATA`.
- `bind_col_null_value_no_indicator` (flex / portable) — the same NULL cell
  with a null `StrLen_or_IndPtr`; the bind succeeds and the fetch is
  `SQL_ERROR`/`22002`.
- `bind_col_char_truncation` (flex / portable) — `"Alice"` in a 3-byte buffer;
  fetch is `SQL_SUCCESS_WITH_INFO`/`01004`, the buffer holds `"Al"`, and the
  captured indicator is 8 (not matched; see Architect decisions).

Unbind, rebind, and lifecycle:

- `bind_col_unbind_null_target` (flex / portable) — bind, then unbind with a
  null target twice (the second proves the reference's unbound-column
  success), then fetch: success, no bound data.
- `bind_col_unbind_free_stmt` (flex / portable) — bind, fetch row 1, then
  `SQLFreeStmt(SQL_UNBIND)`; the next fetch succeeds and writes no data.
- `bind_col_rebind` (flex / portable) — bind, fetch row 1 (`"Alice"`), rebind
  to a second buffer, fetch row 2 (`"Bob"`); the new binding does not receive
  the already-fetched row.
- `bind_col_across_close_cursor` (flex / portable) — bind survives
  `SQLCloseCursor` and a later execute/fetch.
- `bind_col_across_free_stmt_close` (flex / portable) — bind survives
  `SQLFreeStmt(SQL_CLOSE)` and a later execute/fetch.
- `bind_col_get_data_after_fetch` (flex / dm) — `SQLGetData` on a bound
  column is screened by the Driver Manager as `07009` (reference-only).

Errors and handle state:

- `bind_col_column_zero` (flex / dm) — column 0 with a non-bookmark target is
  `07006`.
- `bind_col_column_out_of_range` (flex / dm) — column 3 of a two-column result
  captures `SQL_SUCCESS` from SQL Server, a server deviation; the host follows
  the reference and returns `07009`, so the scenario is reference-only (see
  Architect decisions).
- `bind_col_unknown_c_type` (flex / dm) — `TargetType` 9999 is `HY003`.
- `bind_col_deferred_c_types` (flex / portable) — `SQL_C_DEFAULT`,
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, and `SQL_C_INTERVAL_YEAR`
  all bind successfully against an INTEGER column; the conversions stay
  deferred.
- `bind_col_negative_buffer_length` (flex / dm) — `BufferLength` -1 is
  `HY090`.
- `bind_col_stale_handle` (flex / dm) — a freed statement handle is
  `SQL_INVALID_HANDLE`.
- `bind_col_after_disconnect` (flex / portable) — D1: a statement after
  `SQLDisconnect` is `SQL_INVALID_HANDLE` (the host's direct-FFI contract).
- `bind_col_null_handle` (flex / dm) — a null statement handle is
  `SQL_INVALID_HANDLE`.

The capture helper records every bind's handle name, column, target-type
symbol, authored `BufferLength`, and whether the target/indicator pointer was
`buffer` or `null`; a fetch with tracked bindings records
`{"bindings": [{"column", "indicator", "text"|"hex"|"text": null}, ...]}` in
column order. Setup steps (allocations, connect) are skipped by the matcher.

## Expected outcomes

From `test-data/expected/function-baselines.json`. Only assert steps are
shown; every scenario's `exec_direct` is `SQL_SUCCESS` and every setup step is
skipped. `hex` is the raw C value in native little-endian byte order. Setup
`connect` is `SQL_SUCCESS_WITH_INFO` with SQL Server `01000` records and is not
asserted.

| Scenario | Step | Call | Return | SQLSTATE | Result | Match |
|---|---|---|---|---|---|---|
| `bind_col_char_target` | `bind_col` | `SQLBindCol(stmt, 1, SQL_C_CHAR, buffer, 64, ind)` | `SQL_SUCCESS` | — | — | return |
| `bind_col_char_target` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | indicator 5, text `"Alice"` | return, result |
| `bind_col_wchar_target` | `bind_col` | `SQLBindCol(stmt, 1, SQL_C_WCHAR, buffer, 64, ind)` | `SQL_SUCCESS` | — | — | return |
| `bind_col_wchar_target` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | indicator 10, text `"Alice"` (not matched) | return |
| `bind_col_integer_target` | `bind_col` | `SQLBindCol(stmt, 1, SQL_C_SLONG, buffer, 0, ind)` | `SQL_SUCCESS` | — | — | return |
| `bind_col_integer_target` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | indicator 4, `hex 01000000` | return, result |
| `bind_col_double_target` | `fetch` | `SQLFetch(stmt)` after `SQL_C_DOUBLE` bind | `SQL_SUCCESS` | — | indicator 8, `hex 0000000000001240` | return, result |
| `bind_col_bit_target` | `fetch` | `SQLFetch(stmt)` after `SQL_C_BIT` bind | `SQL_SUCCESS` | — | indicator 1, `hex 01` | return, result |
| `bind_col_timestamp_target` | `fetch` | `SQLFetch(stmt)` after `SQL_C_TYPE_TIMESTAMP` bind | `SQL_SUCCESS` | — | indicator 16, `hex e70701000f000a001e00000000000000` | return, result |
| `bind_col_two_columns` | `fetch` | `SQLFetch(stmt)` with columns 1/2 bound | `SQL_SUCCESS` | — | `[{1,4,01000000}, {2,5,"Alice"}]` | return, result |
| `bind_col_null_value` | `fetch` | `SQLFetch(stmt)` on a NULL integer | `SQL_SUCCESS` | — | indicator -1 (no buffer) | return, result |
| `bind_col_null_value_no_indicator` | `bind_col` | null `StrLen_or_IndPtr` | `SQL_SUCCESS` | — | — | return |
| `bind_col_null_value_no_indicator` | `fetch` | `SQLFetch(stmt)` of NULL data | `SQL_ERROR` | `22002` | — | return, sql_state |
| `bind_col_char_truncation` | `fetch` | `SQLFetch(stmt)` with a 3-byte buffer | `SQL_SUCCESS_WITH_INFO` | `01004` | indicator 8, text `"Al"` (not matched) | return, sql_state |
| `bind_col_unbind_null_target` | `bind_col`, `bind_col_2`, `bind_col_3` | bind, then unbind with null target twice | `SQL_SUCCESS` | — | — | return |
| `bind_col_unbind_null_target` | `fetch` | `SQLFetch(stmt)` with no target bound | `SQL_SUCCESS` | — | — | return |
| `bind_col_unbind_free_stmt` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | indicator 5, text `"Alice"` | return, result |
| `bind_col_unbind_free_stmt` | `free_stmt_SQL_UNBIND` | `SQLFreeStmt(stmt, SQL_UNBIND)` | `SQL_SUCCESS` | — | — | return |
| `bind_col_unbind_free_stmt` | `fetch_2` | `SQLFetch(stmt)` after unbinding | `SQL_SUCCESS` | — | — | return |
| `bind_col_rebind` | `fetch` / `fetch_2` | row 1 / row 2 with the rebind between | `SQL_SUCCESS` | — | `"Alice"` (ind 5) / `"Bob"` (ind 3) | return, result |
| `bind_col_across_close_cursor` | `close_cursor`, `exec_direct_2`, `fetch_2` | close, re-execute, fetch | `SQL_SUCCESS` | — | `"Alice"` again | return, result |
| `bind_col_across_free_stmt_close` | `free_stmt_SQL_CLOSE`, `exec_direct_2`, `fetch_2` | close, re-execute, fetch | `SQL_SUCCESS` | — | `"Alice"` again | return, result |
| `bind_col_get_data_after_fetch` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` on the bound column | `SQL_ERROR` | `07009` | — | return, sql_state |
| `bind_col_column_zero` | `bind_col` | `SQLBindCol(stmt, 0, SQL_C_CHAR, ...)` | `SQL_ERROR` | `07006` | — | return, sql_state |
| `bind_col_column_out_of_range` | `bind_col` | `SQLBindCol(stmt, 3, SQL_C_CHAR, ...)` on two columns | `SQL_SUCCESS` (capture; host returns `07009`) | — | — | return, sql_state |
| `bind_col_unknown_c_type` | `bind_col` | `SQLBindCol(stmt, 1, 9999, ...)` | `SQL_ERROR` | `HY003` | — | return, sql_state |
| `bind_col_deferred_c_types` | `bind_col` … `bind_col_5` | `SQL_C_DEFAULT`, `BINARY`, `NUMERIC`, `GUID`, `INTERVAL_YEAR` | `SQL_SUCCESS` | — | — | return, sql_state |
| `bind_col_negative_buffer_length` | `bind_col` | `BufferLength` -1 | `SQL_ERROR` | `HY090` | — | return, sql_state |
| `bind_col_stale_handle` | `bind_col` | bind after `SQLFreeHandle(STMT)` | `SQL_INVALID_HANDLE` | — | — | return |
| `bind_col_after_disconnect` | `bind_col` | bind after `SQLDisconnect` | `SQL_INVALID_HANDLE` | — | — | return, sql_state |
| `bind_col_null_handle` | `bind_col` | null statement handle | `SQL_INVALID_HANDLE` | — | — | return |

Captured detail the coder needs:

- Fixed-target indicators are the C type size: 4 for `SQL_C_SLONG`, 8 for
  `SQL_C_DOUBLE`, 1 for `SQL_C_BIT`, 16 for `SQL_C_TYPE_TIMESTAMP`.
- `SQL_C_CHAR` complete values report the converted length excluding the
  terminator (`"Alice"` → 5, `"Bob"` → 3).
- `SQL_C_WCHAR` reports UTF-16 byte counts on the bound path too (`"Alice"` →
  10), matching the SQLGetData capture; the fixture does not match the value.
- The truncated `SQL_C_CHAR` fetch reports indicator 8 for `"Alice"`, which is
  a SQL Server source-length value; the reference's converted length is 5. The
  fixture records 8 but matches only the return and `01004`. The host follows
  the reference and reports 5 (architect decision; see Architect decisions).
- The null-indicator fetch error is `22002` (Indicator variable required but
  not supplied), the SQLFetch state the SQLBindCol reference delegates to.
- `bind_col_deferred_c_types` proves SQL Server accepts all five C targets at
  bind time; it says nothing about conversion, which the host defers.

## Binding lifecycle

| Event | Captured behavior |
|---|---|
| Bind | `SQL_SUCCESS`; binding takes effect on the next fetch only. |
| Unbind via `SQLBindCol(..., TargetValuePtr = NULL, ...)` | `SQL_SUCCESS`, including when the column was not bound; no data on later fetches. |
| Unbind via `SQLFreeStmt(SQL_UNBIND)` | `SQL_SUCCESS`; later fetches write no bound data. |
| Rebind | `SQL_SUCCESS`; the already-fetched row is not written to the new buffer, the next row is. |
| `SQLCloseCursor` | Binding survives; a later execute/fetch fills the same buffer. |
| `SQLFreeStmt(SQL_CLOSE)` | Binding survives; same as close cursor. |
| `SQLDisconnect` | Statements are invalidated (D1); `SQLBindCol` returns `SQL_INVALID_HANDLE` through the Driver Manager. |
| `SQLFreeHandle(STMT)` | The binding dies with the statement; a bind on the stale handle is `SQL_INVALID_HANDLE` (DM). |
| `SQLFreeStmt(SQL_DROP)` | The binding dies with the statement (same rule; not separately captured). |

The host ARD must therefore survive close/execute and be cleared by
`SQL_UNBIND` and statement free. Closing the cursor sends the D17
`FreeCursorRequest` (see `sql-close-cursor.md`), but ARD bindings stay
host-local and the release does not touch them, so the binding lifecycle needs
no message of its own.

## C target matrix

The captured slice pins one representative per source/target family (the
conversion rules themselves are the SQLGetData slice; SQLBindCol adds the
buffer/indicator plumbing):

| Source | Bound C target | Buffer | Indicator | Buffer content |
|---|---|---|---|---|
| `WVARCHAR` | `SQL_C_CHAR` | `BufferLength` bytes | converted length (5) | `"Alice"` NUL-terminated |
| `WVARCHAR` | `SQL_C_WCHAR` | `BufferLength` bytes | UTF-16 bytes (10) | `"Alice"` UTF-16LE |
| `INTEGER` | `SQL_C_SLONG` | 4 bytes (ignores `BufferLength`) | 4 | `01000000` |
| `FLOAT` | `SQL_C_DOUBLE` | 8 bytes | 8 | `0000000000001240` |
| `BIT` | `SQL_C_BIT` | 1 byte | 1 | `01` |
| `TIMESTAMP` | `SQL_C_TYPE_TIMESTAMP` | 16 bytes | 16 | `e707…` (`{2023,1,15,10,30,0,0}`) |
| NULL integer | `SQL_C_SLONG` | untouched | `SQL_NULL_DATA` (-1) | — |
| `WVARCHAR`, 3-byte buffer | `SQL_C_CHAR` | 3 bytes | 8 (SQL Server; not matched) | `"Al"` NUL-terminated |
| `INTEGER` | `SQL_C_DEFAULT`, `BINARY`, `NUMERIC`, `GUID`, `INTERVAL_YEAR` | not fetched | — | bind succeeds; conversion deferred |

The host conversion module is shared with `SQLGetData`; the bind slice adds
only the ARD record (`DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH`/`BufferLength`,
concise type) and the fetch-time write.

## Truncation and indicator rules

- The driver counts the NUL terminator in `BufferLength` for character data
  and truncates to `BufferLength - 1` characters plus the terminator; the
  fetch is `SQL_SUCCESS_WITH_INFO`/`01004`. The capture pins `"Al"` for a
  3-byte buffer holding `"Alice"`.
- Fixed-length targets ignore `BufferLength`; the host must size the write from
  the C type. `bind_col_integer_target` authors 0 to pin this.
- A NULL value sets the indicator to `SQL_NULL_DATA` and leaves the data
  buffer undefined; the host must not write it.
- A null indicator pointer with NULL data makes the fetch
  `SQL_ERROR`/`22002`; the bind itself succeeds.
- **`SQL_C_WCHAR` indicator units.** The SQL-to-C Character appendix describes
  the indicator as a number of characters; the SQL Server driver reports UTF-16
  byte counts (10 for `"Alice"`) on both `SQLGetData` and the bound path. The
  architect decision recorded for SQLGetData is **bytes** (matching the
  byte-oriented `BufferLength`); the bound path follows it. The fixture records
  the captured 10 but matches only the return, so the unit is not pinned by
  replay.
- **NVARCHAR-to-`SQL_C_CHAR` truncation indicator.** SQL Server reports 8 for
  the 3-byte read; the reference requires the converted length before this
  call's truncation (5). The host follows the reference and reports 5; the
  fixture records 8 but matches only the return and `01004` (see Architect
  decisions).

## SQLGetData on a bound column

`SQLGetData` on column 1 while it is bound captures `SQL_ERROR`/`07009`. The
SQLGetData reference marks the bound-column case `(DM)` and relaxes it only
when the driver advertises `SQL_GD_BOUND`; SQL Server does not. The scenario is
classified `flex / dm` and is reference-only.

**Architect decision:** the host keeps the existing SQLGetData behavior — it
reads the buffered cell for the current row regardless of whether the column is
also bound. The captured `07009` is a Driver-Manager/server restriction for
direct-FFI callers to bypass deliberately; the host does not add a
bound-column check. `bind_col_get_data_after_fetch` records the captured
behavior but is never replayed.

## Error precedence

1. Driver Manager screening (no driver call): null/stale statement handle
   (`SQL_INVALID_HANDLE`), column 0 with a non-bookmark target (`07006`),
   unknown `TargetType` (`HY003`), negative `BufferLength` (`HY090`).
2. Driver bind validation: the host rejects a `ColumnNumber` past the result's
   column count with `SQL_ERROR`/`07009`. SQL Server deviates and accepts it
   (`bind_col_column_out_of_range`, reference-only). No other captured portable
   bind fails at bind time.
3. Fetch-time: NULL data with a null indicator (`22002`); character truncation
   (`01004`); the conversion errors (`22003`, `01S07`, `07006`) defined by the
   SQLGetData matrix, which the bind path reuses.
4. The binding is unchanged when `SQLBindCol` fails (reference); a failed bind
   does not clear an earlier binding, and `SQL_DESC_COUNT` does not grow.

## Replay plan

- `DriverApi` methods needed:
  - `bind_col(stmt, column, target_type, buffer_length, target_mode,
    indicator_mode) -> SQLRETURN` (name after the entrypoint). The replay
    implementation allocates and retains the data/indicator buffers per
    statement and column; `target_mode == "null"` passes a null
    `TargetValuePtr` (unbind), and `indicator_mode == "null"` passes a null
    indicator pointer. `target_type` maps from the step's `targetType` symbol
    (`SQL_C_CHAR` = 1, `SQL_C_WCHAR` = -8, …, `SQL_C_DEFAULT` = 99,
    `SQL_C_BINARY` = -2, `SQL_C_NUMERIC` = 2, `SQL_C_GUID` = -11,
    `SQL_C_INTERVAL_YEAR` = 101).
  - Extend the fetch mapping so an `SQLFetch` step over a scenario with bound
    columns reports `result.bindings` in column order (`column`, `indicator`,
    and `text` for character targets / `hex` for fixed targets). The runner
    must read the buffers only for `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`.
  - Existing mappings used by the bind scenarios: `alloc_handle`,
    `set_env_attr`, `driver_connect`, `exec_direct`, `fetch`, `close_cursor`,
    `free_stmt`, `get_data`, `get_diag_rec`, `get_diag_field`.
- Catalog classification: `SQLBindCol` is added to `KNOWN_CALLS` in
  `test-harness/src/function_baseline_replay.rs` but **not** to
  `SUPPORTED_CALLS`, so the catalog validates and every flex/portable bind
  scenario auto-pends on the missing mapping. No `PENDING_REPLAY` entry is
  added; the golden-set pin (`replayable_scenarios_are_the_expected_set`) is
  unchanged because all new scenarios are pending.
- Replay test location and scenario filter: `replay_document` in
  `test-harness/src/function_baseline_replay.rs`, driven by
  `test-harness/tests/function_baseline_replay.rs`; the harness CLI runs the
  same replay with `--replay`. A focused test can call `replay_scenario` for
  one scenario.
- Assertions: `step_matches` over each step's `match` list; setup steps are
  skipped. Character/wide results that are recorded but not matched (WCHAR
  indicator, truncation indicator) do not block replay.
- Mock sidecar data: the SQLGetData slice already serves typed cells for
  `select customer_id from customers order by customer_id`,
  `select name from customers order by customer_id`,
  `select rating from customers order by customer_id`,
  `select active from customers order by customer_id`,
  `select created_at from customers order by customer_id`, and
  `select cast(null as int) as nullable_value`. The two-column
  `select customer_id, name from customers order by customer_id` needs typed
  cells before `bind_col_two_columns` can go green (the metadata functions only
  needed its columns); adding them to the mock is part of the implementation
  commit, not this fixture.

Per-scenario outcome at this fixture commit:

| Scenario | Classification | Fixture commit | After `SQLBindCol` lands |
|---|---|---|---|
| `bind_col_char_target` | flex / portable | auto-pending on `SQLBindCol` | **green** once the `bind_col` mapping and fetch result land |
| `bind_col_wchar_target` | flex / portable | auto-pending | **green** (matches return only) |
| `bind_col_integer_target` | flex / portable | auto-pending | **green** |
| `bind_col_double_target` | flex / portable | auto-pending | **green** |
| `bind_col_bit_target` | flex / portable | auto-pending | **green** |
| `bind_col_timestamp_target` | flex / portable | auto-pending | **green** |
| `bind_col_two_columns` | flex / portable | auto-pending | **green** once the mock serves the two-column cells |
| `bind_col_null_value` | flex / portable | auto-pending | **green** |
| `bind_col_null_value_no_indicator` | flex / portable | auto-pending | **green** |
| `bind_col_char_truncation` | flex / portable | auto-pending | **green** (matches return/SQLSTATE only) |
| `bind_col_unbind_null_target` | flex / portable | auto-pending | **green** |
| `bind_col_unbind_free_stmt` | flex / portable | auto-pending | **green** |
| `bind_col_rebind` | flex / portable | auto-pending | **green** |
| `bind_col_across_close_cursor` | flex / portable | auto-pending | **green** |
| `bind_col_across_free_stmt_close` | flex / portable | auto-pending | **green** |
| `bind_col_deferred_c_types` | flex / portable | auto-pending | **green** if the host accepts the five deferred targets at bind time (conversion deferred) |
| `bind_col_column_out_of_range` | flex / dm | excluded (reference-only; SQL Server deviation) | host returns `07009`; never replayed |
| `bind_col_get_data_after_fetch` | flex / dm | excluded (Driver Manager) | reference-only |
| `bind_col_column_zero` | flex / dm | excluded | reference-only |
| `bind_col_unknown_c_type` | flex / dm | excluded | reference-only |
| `bind_col_negative_buffer_length` | flex / dm | excluded | reference-only |
| `bind_col_stale_handle` | flex / dm | excluded | reference-only |
| `bind_col_null_handle` | flex / dm | excluded | reference-only |

Fixture-commit totals: 172 scenarios; 17 new flex/portable auto-pending plus 7
flex/dm reference-only. The replayable golden set is unchanged at this fixture
commit (109 scenarios); after the `SQLBindCol` implementation commit the 17
flex/portable bind scenarios enter the golden set, growing it from **109 to
126** (17 new, none removed). The suite stays green.

## Architect decisions

- **Out-of-range bind follows the reference.** The host returns
  `SQL_ERROR`/`07009` when `ColumnNumber` exceeds the result set's column
  count. SQL Server's captured `SQL_SUCCESS` (it extends `SQL_DESC_COUNT`) is a
  **server deviation**, not host behavior. `bind_col_column_out_of_range` is
  therefore `flex / dm`: the name and capture stay, but the scenario is
  reference-only and never replayed.
- **SQLGetData on a bound column keeps the existing behavior.** The host reads
  the buffered cell for the current row regardless of whether the column is
  also bound. The captured `07009` is a Driver-Manager/SQL Server restriction;
  `bind_col_get_data_after_fetch` stays `flex / dm` and reference-only, and the
  host adds no bound-column check.
- **Bound `SQL_C_CHAR` truncation indicator follows the reference.** The host
  reports the converted length before this call's truncation (5 for `"Alice"`
  into a 3-byte buffer), not SQL Server's captured 8. The fixture records 8 but
  matches only the return and `01004`.
- **`SQL_C_WCHAR` indicators are bytes.** Capture 10 for `"Alice"`; the
  appendix says characters. Same decision as SQLGetData: bytes. The fixture
  records the indicator but matches only the return.
- **Deferred C targets bind but do not convert.** SQL Server accepts
  `SQL_C_DEFAULT`, `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, and
  `SQL_C_INTERVAL_YEAR` at bind time (captured). The host implements none of
  their conversions yet; the bind returns are pinned and fetch conversion is
  deferred.

## Conflicts / pending

- **Out-of-range bind** and the **bound-column SQLGetData** are resolved by the
  architect decisions above and recorded in `docs/deferred.md`; no further
  action is needed before implementation.
- **Deferred C targets.** The five captured targets bind successfully but
  their conversions are not implemented; capture the fetch conversions when
  they land.
- **Row-wise binding and bind offsets.** Specified in
  `docs/test-specs/phase-5/sql-row-wise-binding.md` (reference-derived, no
  capture). **Array binding deferred:** `SQL_ATTR_ROW_ARRAY_SIZE` above 1,
  block cursors, the row status/rows-fetched pointers, APD offsets, and
  explicit `SQL_ATTR_APP_ROW_DESC` assignment remain deferred.
- **No timeout/cancel test.** Per-request deadlines and cancellation remain
  deferred to #1 (ADR 0002).
