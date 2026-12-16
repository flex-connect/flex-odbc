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
Server 16.00.4245. `test-data/expected/function-baselines.json` has 961
scenarios; the 36 `bind_col_*` scenarios include the four pre-execute additions
in this revision.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-bit?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17

## Reference digest

Verbatim from the SQLBindCol page above. Do not paraphrase.

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL_C_BOOKMARK or SQL_C_VARBOOKMARK. |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLBindCol** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. The argument *ColumnNumber* was 0 and the driver does not support bookmarks. The driver supports only ODBC 2.*x* and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

### Argument rules

- *ColumnNumber* [Input] "Number of the result set column to bind. Columns are
  numbered in increasing column order starting at 0, where column 0 is the
  bookmark column. If bookmarks are not used - that is, the
  SQL_ATTR_USE_BOOKMARKS statement attribute is set to SQL_UB_OFF - then
  column numbers start at 1."
- *TargetType* [Input] "The identifier of the C data type of the
  \**TargetValuePtr* buffer." Intervals take "the default interval leading
  precision (2) and the default interval seconds precision (6)"; SQL_C_NUMERIC
  takes "the default precision (driver-defined) and default scale (0)" from the
  ARD.
- *TargetValuePtr* [Deferred Input/Output] "Pointer to the data buffer to bind
  to the column. **SQLFetch** and **SQLFetchScroll** return data in this
  buffer." "If *TargetValuePtr* is a null pointer, the driver unbinds the data
  buffer for the column." "An application can unbind the data buffer for a
  column but still have a length/indicator buffer bound for the column, if the
  *TargetValuePtr* argument in the call to **SQLBindCol** is a null pointer but
  the *StrLen_or_IndPtr* argument is a valid value."
- *BufferLength* [Input] "Length of the \**TargetValuePtr* buffer in bytes."
  "Notice that the driver counts the null-termination character when it returns
  character data to \**TargetValuePtr*." "When the driver returns fixed-length
  data, such as an integer or a date structure, the driver ignores
  *BufferLength* and assumes the buffer is large enough to hold the data."
  "**SQLBindCol** returns SQLSTATE HY090 (Invalid string or buffer length) when
  *BufferLength* is less than 0 but not when *BufferLength* is 0. However, if
  *TargetType* specifies a character type, an application should not set
  *BufferLength* to 0, because ISO CLI-compliant drivers return SQLSTATE HY090
  (Invalid string or buffer length) in that case."
- *StrLen_or_IndPtr* [Deferred Input/Output] "Pointer to the length/indicator
  buffer to bind to the column. **SQLFetch** and **SQLFetchScroll** return a
  value in this buffer." "If *StrLen_or_IndPtr* is a null pointer, no length or
  indicator value is used. This is an error when fetching data and the data is
  NULL."
- Deferred buffers: "The use of these buffers is deferred; that is, the
  application binds them in **SQLBindCol** but the driver accesses them from
  other functions - namely **SQLBulkOperations**, **SQLFetch**,
  **SQLFetchScroll**, or **SQLSetPos**." "The binding remains in effect until
  it is replaced by a new binding, the column is unbound, or the statement is
  freed."
- Rebinding: "A column can be bound, unbound, or rebound at any time, even
  after data has been fetched from the result set. The new binding takes effect
  the next time that a function that uses bindings is called."

### Argument mappings and failed-bind rule

Verbatim from the "Argument Mappings" section.

- "Calls **SQLGetDescField** to get this descriptor's SQL_DESC_COUNT field, and
  if the value in the *ColumnNumber* argument exceeds the value of
  SQL_DESC_COUNT, calls **SQLSetDescField** to increase the value of
  SQL_DESC_COUNT to *ColumnNumber*."
- "If the call to **SQLBindCol** fails, the content of the descriptor fields
  that it would have set in the ARD are undefined and the value of the
  SQL_DESC_COUNT field of the ARD is unchanged."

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
- The reference states no maximum *ColumnNumber* and defines no SQLSTATE for a
  value above the range of the ARD `SQL_DESC_COUNT` field; the host caps it (see
  "Host rule: ColumnNumber host cap").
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

Pre-execute binding (this revision):

- `bind_col_before_exec_direct` (flex / portable) — bind column 1
  `SQL_C_CHAR` before `SQLExecDirect`, then execute and fetch: the bind
  succeeds with no result set and the fetch writes `"Alice"`.
- `bind_col_before_prepare_execute` (flex / portable) — bind column 1
  `SQL_C_SLONG` before `SQLPrepare`, then prepare, execute, and fetch: the
  binding survives the prepare/execute and the fetch writes `1`.
- `bind_col_before_execute_column_out_of_range` (flex / dm) — bind column 2
  (past the eventual one-column result) before `SQLExecDirect`, then execute
  and fetch. The bind succeeds; SQL Server's fetch also succeeds and writes an
  empty indicator, a server deviation from the reference's `07009`; the host
  follows the reference.
- `bind_col_before_prepare_execute_column_out_of_range` (flex / dm) — the same
  out-of-range bind on the prepared path; identical captured bind/fetch
  answers, reference-only.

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
| `bind_col_before_exec_direct` | `bind_col` | `SQLBindCol(stmt, 1, SQL_C_CHAR, buffer, 64, ind)` before execute | `SQL_SUCCESS` | — | — | return |
| `bind_col_before_exec_direct` | `exec_direct` / `fetch` | `SQLExecDirect` then `SQLFetch` | `SQL_SUCCESS` | — | indicator 5, text `"Alice"` | return, result |
| `bind_col_before_prepare_execute` | `bind_col` / `prepare` / `execute` | bind, prepare, execute | `SQL_SUCCESS` | — | — | return |
| `bind_col_before_prepare_execute` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` | — | indicator 4, `hex 01000000` | return, result |
| `bind_col_before_execute_column_out_of_range` | `bind_col` | bind column 2 (past the one-column result) before execute | `SQL_SUCCESS` | — | — | return |
| `bind_col_before_execute_column_out_of_range` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` (capture; host returns `07009`) | — | indicator 0, text `""` (not matched) | return, sql_state |
| `bind_col_before_prepare_execute_column_out_of_range` | `bind_col` / `prepare` / `execute` | the same bind on the prepared path | `SQL_SUCCESS` | — | — | return |
| `bind_col_before_prepare_execute_column_out_of_range` | `fetch` | `SQLFetch(stmt)` | `SQL_SUCCESS` (capture; host returns `07009`) | — | indicator 0, text `""` (not matched) | return, sql_state |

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
| Bind before execute | `SQL_SUCCESS`; there is no result set to check, so the column-number check is deferred to the first fetch. |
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

## Host rule: ColumnNumber host cap (`07009`)

*ColumnNumber* is `SQLUSMALLINT` (0..=65535), but the ARD `SQL_DESC_COUNT`
header is a `SQLSMALLINT`, so the host caps a bindable column index at
`SQLSMALLINT::MAX` (32767). The reference fixes no maximum *ColumnNumber* and
defines no SQLSTATE for a value above the `SQL_DESC_COUNT` representable range,
so this is a host policy bound, not a captured deviation (memory-audit
finding M3).

- A real bind (non-null *TargetValuePtr*) at `ColumnNumber` 1..=32767 succeeds
  and grows the ARD record list to that column (subject to the existing
  result-set column check).
- A real bind (non-null *TargetValuePtr*) at `ColumnNumber` above 32767 (for
  example 32768 or 65535) is `SQL_ERROR`/`07009` and the record list does not
  grow: the check runs before the records are extended, so one high bind does
  not allocate a 65535-record list. `07009` is the function's
  invalid-descriptor-index state; the host uses it because the number gate and
  the result-set column check already report `07009`, and the reference names no
  other state for an invalid index. The cap is independent of the result set, so
  it applies before an execute, when the column-count check cannot.
- The cap applies only to a real bind (a non-null *TargetValuePtr*): a null
  *TargetValuePtr* unbind at any *ColumnNumber*, including one above 32767,
  still returns `SQL_SUCCESS`, grows nothing, and changes no record, so the
  record-growth cap never rejects an unbind.
- A failed bind leaves every earlier binding and `SQL_DESC_COUNT` unchanged
  (the reference's failed-bind rule above).
- No capture applies: a SQL Server capture cannot exercise a 65535-column bind,
  and the reference is silent above the range. This adds no `ScenarioDefinition`,
  no `REQUIRED_SCENARIOS` entry, no baseline change, and no mock change. The
  rejection test lands with the implementation commit: the unit
  `descriptor.rs::bind_column_rejects_an_index_above_the_host_cap` pins the
  record-list non-growth and the inclusive 32767 boundary, and the SDK test
  `bind_col_rejects_a_column_number_above_the_host_cap` in
  `test-harness/tests/statement_bind_col.rs` pins `SQL_ERROR`/`07009` for a real
  bind at 32768 and 65535, an unchanged `SQL_DESC_COUNT` after an earlier
  in-range bind, and `SQLBindCol(stmt, 65535, ..., NULL, ...)` -> `SQL_SUCCESS`
  with an unchanged `SQL_DESC_COUNT` (the unbind carve-out).

## Error precedence

1. Driver Manager screening (no driver call): null/stale statement handle
   (`SQL_INVALID_HANDLE`), column 0 with a non-bookmark target (`07006`),
   unknown `TargetType` (`HY003`), negative `BufferLength` (`HY090`).
2. Driver bind validation: the host rejects a `ColumnNumber` past the result's
   column count with `SQL_ERROR`/`07009`. SQL Server deviates and accepts it
   (`bind_col_column_out_of_range`, reference-only). A real bind at a
   `ColumnNumber` above the host cap (`SQLSMALLINT::MAX`) is also
   `SQL_ERROR`/`07009`, before any record growth; a null-target unbind is exempt
   (see "Host rule: ColumnNumber host cap"). Both number checks precede the
   C-type and buffer-length checks. No other captured portable bind fails at
   bind time.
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
    `set_env_attr`, `driver_connect`, `exec_direct`, `prepare`, `execute`,
    `fetch`, `close_cursor`, `free_stmt`, `get_data`, `get_diag_rec`,
    `get_diag_field`.
- Catalog classification: `SQLBindCol` is in both `KNOWN_CALLS` and
  `SUPPORTED_CALLS` in `test-harness/src/function_baseline_replay.rs`, so the
  flex/portable bind scenarios replay against the mock. The pre-execute capture
  adds two of them to the golden-set pin
  (`replayable_scenarios_are_the_expected_set`); the two out-of-range
  scenarios are `flex`/`dm` and are not replayed. No `PENDING_REPLAY` entry is
  added.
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
- Host cap: no replay change. The `ColumnNumber` cap has no captured scenario;
  the planned host-local test (unit plus `statement_bind_col.rs`) covers the cap
  and its null-target unbind carve-out, and lands with the implementation
  commit. No `PENDING_REPLAY` entry is added and the golden set is unchanged.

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

Original `SQLBindCol` fixture-commit totals: 172 scenarios; 17 new
flex/portable auto-pending plus 7 flex/dm reference-only. The replayable golden
set was unchanged at that commit (109 scenarios); after the `SQLBindCol`
implementation commit the 17 flex/portable bind scenarios entered the golden
set (109 → 126). Those scenarios all replay today.

### Pre-execute binding (this fixture revision)

The capture pins the deferral rule's timing:

- `SQLBindCol` before either execute entrypoint succeeds with no result set to
  check; the binding is stored and applies at the next `SQLFetch`.
- The column-number check is deferred to the first fetch. On both the direct
  and prepared paths SQL Server's fetch returns `SQL_SUCCESS` and writes an
  empty indicator for the missing column; that is a server deviation from the
  reference's `07009`, so the host follows the reference and returns
  `SQL_ERROR`/`07009` at the fetch. The two out-of-range scenarios are
  reference-only.

| Scenario | Classification | This fixture revision |
|---|---|---|
| `bind_col_before_exec_direct` | flex / portable | replays green; added to the golden set |
| `bind_col_before_prepare_execute` | flex / portable | replays green; added to the golden set |
| `bind_col_before_execute_column_out_of_range` | flex / dm | excluded (reference-only; SQL Server fetch deviation) |
| `bind_col_before_prepare_execute_column_out_of_range` | flex / dm | excluded (reference-only; SQL Server fetch deviation) |

No `PENDING_REPLAY` entry is added. The baseline now has 961 scenarios; the
golden set grows by the two in-range pre-execute scenarios (none removed), and
the suite stays green. The pre-execute bind sends nothing to the sidecar (it is
host-local ARD state), so no mock reply is needed for the new steps.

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
- **Pre-execute bind is accepted and the column check moves to the fetch.**
  The reference permits binding at any time and defers buffer access; with no
  result set the bind cannot return `07009`, so the host stores the binding and
  applies the column-number check on the first fetch. SQL Server's captured
  fetch `SQL_SUCCESS` (empty indicator for the missing column) is a server
  deviation from the reference's `07009`; the host returns `07009` at the
  fetch. `bind_col_before_execute_column_out_of_range` and
  `bind_col_before_prepare_execute_column_out_of_range` are `flex / dm` and
  reference-only.

## Conflicts / pending

- **Out-of-range bind** (including the pre-execute fetch form) and the
  **bound-column SQLGetData** are resolved by the architect decisions above and
  recorded in `docs/deferred.md`; no further action is needed before
  implementation.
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
- **`ColumnNumber` host cap.** The reference states no maximum and defines no
  state above the `SQL_DESC_COUNT` range, so the host's `SQLSMALLINT::MAX`
  bound (`SQL_ERROR`/`07009`) is a host cap, not a capture deviation. No
  scenario, baseline, or mock change applies; the rejection test lands with the
  implementation commit (see "Host rule: ColumnNumber host cap").
