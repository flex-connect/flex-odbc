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
in this revision. This revision specifies the reference's indicator-only
binding (a null *TargetValuePtr* with a non-null *StrLen_or_IndPtr*); it is
host-local ARD state with no new scenario, baseline, or mock change.

This revision adds the reference's separate length/indicator buffer rule for
NULL data: on NULL data `SQLFetch` sets the indicator buffer to
`SQL_NULL_DATA` and does not modify a separate octet-length buffer; when the
two pointers are the same buffer (as `SQLBindCol` sets them), the shared cell
gets `SQL_NULL_DATA`. It is host-local behavior with no new scenario, baseline,
or mock change (the captured scenarios use `SQLBindCol`, which sets both
pointers to the same address).

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-bit?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17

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

### SQLFreeStmt `SQL_UNBIND` option (verbatim)

From the SQLFreeStmt page above.

SQL_UNBIND: Sets the SQL_DESC_COUNT field of the ARD to 0, releasing all column
buffers bound by **SQLBindCol** for the given *StatementHandle*. This does not
unbind the bookmark column; to do that, the SQL_DESC_DATA_PTR field of the ARD
for the bookmark column is set to NULL. Notice that if this operation is
performed on an explicitly allocated descriptor that is shared by more than one
statement, the operation will affect the bindings of all statements that share
the descriptor. For more information, see [Overview of Retrieving Results
(Basic)](../develop-app/retrieving-results-basic).

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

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
- Buffer addresses: "If the bound address is 0, no data value is returned, even
  if the address as calculated by the previous formula is nonzero."

### Argument Mappings

Verbatim from the "Argument Mappings" section.

Conceptually, **SQLBindCol** performs the following steps in sequence:

1. Calls **SQLGetStmtAttr** to obtain the ARD handle.
2. Calls **SQLGetDescField** to get this descriptor's SQL_DESC_COUNT field, and
   if the value in the *ColumnNumber* argument exceeds the value of
   SQL_DESC_COUNT, calls **SQLSetDescField** to increase the value of
   SQL_DESC_COUNT to *ColumnNumber*.
3. Calls **SQLSetDescField** multiple times to assign values to the following
   fields of the ARD:
   - Sets SQL_DESC_TYPE and SQL_DESC_CONCISE_TYPE to the value of *TargetType*,
     except that if *TargetType* is one of the concise identifiers of a datetime
     or interval subtype, it sets SQL_DESC_TYPE to SQL_DATETIME or SQL_INTERVAL,
     respectively; sets SQL_DESC_CONCISE_TYPE to the concise identifier; and
     sets SQL_DESC_DATETIME_INTERVAL_CODE to the corresponding datetime or
     interval subcode.
   - Sets one or more of SQL_DESC_LENGTH, SQL_DESC_PRECISION, SQL_DESC_SCALE,
     and SQL_DESC_DATETIME_INTERVAL_PRECISION, as appropriate for *TargetType*.
   - Sets the SQL_DESC_OCTET_LENGTH field to the value of *BufferLength*.
   - Sets the SQL_DESC_DATA_PTR field to the value of *TargetValuePtr*.
   - Sets the SQL_DESC_INDICATOR_PTR field to the value of *StrLen_or_IndPtr*.
     (See the following paragraph.)
   - Sets the SQL_DESC_OCTET_LENGTH_PTR field to the value of *StrLen_or_IndPtr*.
     (See the following paragraph.)

The variable that the *StrLen_or_IndPtr* argument refers to is used for both
indicator and length information. If a fetch encounters a null value for the
column, it stores SQL_NULL_DATA in this variable; otherwise, it stores the data
length in this variable. Passing a null pointer as *StrLen_or_IndPtr* keeps the
fetch operation from returning the data length but makes the fetch fail if it
encounters a null value and has no way to return SQL_NULL_DATA.

If the call to **SQLBindCol** fails, the content of the descriptor fields that
it would have set in the ARD are undefined and the value of the SQL_DESC_COUNT
field of the ARD is unchanged.

### Implicit Resetting of COUNT Field

Verbatim from the "Implicit Resetting of COUNT Field" section.

**SQLBindCol** sets SQL_DESC_COUNT to the value of the *ColumnNumber* argument
only when this would increase the value of SQL_DESC_COUNT. If the value in the
*TargetValuePtr* argument is a null pointer and the value in the *ColumnNumber*
argument is equal to SQL_DESC_COUNT (that is, when unbinding the highest bound
column), then SQL_DESC_COUNT is set to the number of the highest remaining bound
column.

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
- A null `TargetValuePtr` with a null `StrLen_or_IndPtr` unbinds the column and
  returns `SQL_SUCCESS` even if the column was not bound. A null
  `TargetValuePtr` with a non-null `StrLen_or_IndPtr` is an indicator-only
  binding: the data buffer is unbound, the length/indicator binding stays, and
  the next fetch writes the converted length or `SQL_NULL_DATA` to the
  indicator with no data-buffer write. `SQLFreeStmt(SQL_UNBIND)` sets the ARD's
  `SQL_DESC_COUNT` to 0, releasing the ordinary column bindings; it does not
  unbind the bookmark column (the bookmark record and its binding survive).
- `SQL_DESC_COUNT` grows to `ColumnNumber` only when that increases it; a full
  unbind of the highest bound column drops it to the highest remaining bound
  column (indicator-only columns count as bound).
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
  `SQL_SUCCESS_WITH_INFO`/`01004`. For an indicator-only binding no data buffer
  is written, so no truncation occurs: the fetch returns `SQL_SUCCESS` and the
  indicator reports the full converted length (see Architect decisions).
- The binding remains in effect until it is replaced, the column is unbound,
  or the statement is freed.
- `SQLBindCol` failures leave the ARD fields it would have set undefined and
  do not change `SQL_DESC_COUNT`.
- The reference states no maximum *ColumnNumber* and defines no SQLSTATE for a
  value above the range of the ARD `SQL_DESC_COUNT` field; the host caps it (see
  "Host rule: ColumnNumber host cap").
- `SQLGetData` on a bound column is `07009` (marked DM) unless the driver
  advertises `SQL_GD_BOUND`; SQL Server does not.

### SQLFetch reference digest (bound-column indicator/truncation rules)

Verbatim from the SQLFetch page above.

Returns: SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. |
| 22002 | Indicator variable required but not supplied | NULL data was fetched into a column whose *StrLen_or_IndPtr* set by **SQLBindCol** (or SQL_DESC_INDICATOR_PTR set by **SQLSetDescField** or **SQLSetDescRec**) was a null pointer. |

"Returning Data in Bound Columns" steps 1, 6, and 7:

1. "Sets the length/indicator buffer to SQL_NULL_DATA and proceeds to the next
   column if the data is NULL. If the data is NULL and no length/indicator
   buffer was bound, **SQLFetch** returns SQLSTATE 22002 (Indicator variable
   required but not supplied) for the row and proceeds to the next row."
6. "Puts the length of the data in the length/indicator buffer. If the indicator
   pointer and the length pointer were both set to the same buffer (as a call
   to **SQLBindCol** does), the length is written in the buffer for valid data
   and SQL_NULL_DATA is written in the buffer for NULL data. If no
   length/indicator buffer was bound, **SQLFetch** does not return the length.
   - For character or binary data, this is the length of the data after
     conversion and before truncation because of the data buffer being too
     small. If the driver cannot determine the length of the data after
     conversion, as is sometimes the case with long data, it sets the length to
     SQL_NO_TOTAL. If data was truncated because of the SQL_ATTR_MAX_LENGTH
     statement attribute, the value of this attribute is put in the
     length/indicator buffer instead of the actual length. This is because this
     attribute is designed to truncate data on the server before conversion, so
     that the driver has no way of figuring out what the actual length is.
   - For all other data types, this is the length of the data after conversion;
     that is, it is the size of the type to which the data was converted."
7. "If the data is truncated during conversion without a loss of significant
   digits (for example, the real number 1.234 is truncated to the integer 1
   when converted), **SQLFetch** returns SQLSTATE 01S07 (Fractional truncation)
   and SQL_SUCCESS_WITH_INFO. If the data is truncated because the length of
   the data buffer is too small (for example, the string "abcdef" is put in a
   4-byte buffer), **SQLFetch** returns SQLSTATE 01004 (Data truncated) and
   SQL_SUCCESS_WITH_INFO. If data is truncated because of the
   SQL_ATTR_MAX_LENGTH statement attribute, **SQLFetch** returns SQL_SUCCESS and
   does not return SQLSTATE 01S07 (Fractional truncation) or SQLSTATE 01004
   (Data truncated). If data is truncated during conversion with a loss of
   significant digits (for example, if an SQL_INTEGER value greater than
   100,000 were converted to an SQL_C_TINYINT), **SQLFetch** returns SQLSTATE
   22003 (Numeric value out of range) and SQL_ERROR (if the rowset size is 1)
   or SQL_SUCCESS_WITH_INFO (if the rowset size is greater than 1)."

### SQLFetch reference digest: Separate Length and Indicator Buffers

Verbatim from the SQLFetch page above. Do not paraphrase.

Applications can bind a single buffer or two separate buffers that can be used
to hold length and indicator values. When an application calls **SQLBindCol**,
the driver sets the SQL_DESC_OCTET_LENGTH_PTR and SQL_DESC_INDICATOR_PTR fields
of the ARD to the same address, which is passed in the *StrLen_or_IndPtr*
argument. When an application calls **SQLSetDescField** or **SQLSetDescRec**,
it can set these two fields to different addresses.

**SQLFetch** determines whether the application has specified separate length
and indicator buffers. In this case, when the data is not NULL, **SQLFetch**
sets the indicator buffer to 0 and returns the length in the length buffer.
When the data is NULL, **SQLFetch** sets the indicator buffer to SQL_NULL_DATA
and does not modify the length buffer.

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

- `bind_col_unbind_null_target` (flex / portable) — bind, then call
  `SQLBindCol` with a null target and a non-null indicator twice, then fetch:
  success. Under the reference those two calls are indicator-only bindings, not
  unbinds (the scenario name is historical); the fetch step matches only
  `return`, so replay is unaffected and the scenario and baseline are
  unchanged.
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
  all bind successfully against an INTEGER column. Fetch conversion is
  implemented per pair: `SQL_C_DEFAULT` resolves to INTEGER's default
  `SQL_C_SLONG`; `SQL_C_BINARY` writes the 4-byte little-endian image;
  `SQL_C_NUMERIC` writes the 19-byte struct; GUID is a GUID-source-only target
  (`07006` for INTEGER); exact numeric to single-field interval stays `HYC00`
  (D3 policy).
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
| `bind_col_unbind_null_target` | `bind_col`, `bind_col_2`, `bind_col_3` | bind, then two null-target calls with a non-null indicator (indicator-only bindings) | `SQL_SUCCESS` | — | — | return |
| `bind_col_unbind_null_target` | `fetch` | `SQLFetch(stmt)` after the indicator-only binds | `SQL_SUCCESS` | — | — | return |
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
| `bind_col_deferred_c_types` | `bind_col` … `bind_col_5` | `SQL_C_DEFAULT`, `BINARY`, `NUMERIC`, `GUID`, `INTERVAL_YEAR` | `SQL_SUCCESS` | — | — | return, sql_state (bind only; fetch conversions implemented per pair) |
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
| Full unbind via `SQLBindCol(..., TargetValuePtr = NULL, StrLen_or_IndPtr = NULL)` | `SQL_SUCCESS`, including when the column was not bound; clears the binding; no data or indicator on later fetches. |
| Indicator-only bind via `SQLBindCol(..., TargetValuePtr = NULL, StrLen_or_IndPtr != NULL)` | `SQL_SUCCESS`; keeps the length/indicator binding; the next fetch writes the converted length or `SQL_NULL_DATA` to the indicator and no data buffer; `SQL_DESC_DATA_PTR` is null, `SQL_DESC_INDICATOR_PTR`/`SQL_DESC_OCTET_LENGTH_PTR` are set, and `SQL_DESC_COUNT` grows to `ColumnNumber`. |
| Column 0 null target | Releases the bookmark binding (no indicator-only bookmark binding), even with a non-null `StrLen_or_IndPtr`. |
| Unbind via `SQLFreeStmt(SQL_UNBIND)` | `SQL_SUCCESS`; clears the ordinary column bindings and resets `SQL_DESC_COUNT` to 0; the bookmark record and its binding survive (the reference does not unbind the bookmark column), so later fetches write no ordinary bound data. |
| Rebind | `SQL_SUCCESS`; the already-fetched row is not written to the new buffer, the next row is. |
| `SQLCloseCursor` | Binding survives; a later execute/fetch fills the same buffer. |
| `SQLFreeStmt(SQL_CLOSE)` | Binding survives; same as close cursor. |
| `SQLDisconnect` | Statements are invalidated (D1); `SQLBindCol` returns `SQL_INVALID_HANDLE` through the Driver Manager. |
| `SQLFreeHandle(STMT)` | The binding dies with the statement; a bind on the stale handle is `SQL_INVALID_HANDLE` (DM). |
| `SQLFreeStmt(SQL_DROP)` | The binding dies with the statement (same rule; not separately captured). |

The host ARD must therefore survive close/execute and have its ordinary column
bindings cleared by `SQL_UNBIND` (the bookmark record and its binding survive)
and all bindings dropped by statement free. Closing the cursor sends the D17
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
| `INTEGER` | `SQL_C_DEFAULT` | 4 bytes (resolves to `SQL_C_SLONG`) | 4 | `01000000` |
| `INTEGER` | `SQL_C_BINARY` | 4 bytes | 4 | little-endian integer image |
| `INTEGER` | `SQL_C_NUMERIC` | 19 bytes | 19 | `SQL_NUMERIC_STRUCT` (precision driver-defined) |
| `INTEGER` | `SQL_C_GUID` | none | — | `SQL_ERROR`/`07006` (GUID source only) |
| `INTEGER` | `SQL_C_INTERVAL_YEAR` | none | — | `SQL_ERROR`/`HYC00` (D3 policy) |

The host conversion module is shared with `SQLGetData`; the bind slice adds
only the ARD record (`DATA_PTR`, `INDICATOR_PTR`, `OCTET_LENGTH`/`BufferLength`,
concise type) and the fetch-time write.

Indicator-only binding (null *TargetValuePtr*, non-null *StrLen_or_IndPtr*)
writes only the indicator: the converted length (5 for `"Alice"` as
`SQL_C_CHAR`, 10 as `SQL_C_WCHAR` bytes, 4 for `SQL_C_SLONG`) or
`SQL_NULL_DATA`; no data buffer is written. A too-small `BufferLength` still
reports the full converted length and returns `SQL_SUCCESS` (no `01004`),
because no data is written.

## Truncation and indicator rules

- The driver counts the NUL terminator in `BufferLength` for character data
  and truncates to `BufferLength - 1` characters plus the terminator; the
  fetch is `SQL_SUCCESS_WITH_INFO`/`01004`. The capture pins `"Al"` for a
  3-byte buffer holding `"Alice"`.
- Fixed-length targets ignore `BufferLength`; the host must size the write from
  the C type. `bind_col_integer_target` authors 0 to pin this.
- A NULL value sets the indicator to `SQL_NULL_DATA` and leaves the data
  buffer undefined; the host must not write it.
- **Separate length and indicator buffers.** `SQLBindCol` sets both
  `SQL_DESC_INDICATOR_PTR` and `SQL_DESC_OCTET_LENGTH_PTR` to the same address
  (`StrLen_or_IndPtr`); `SQLSetDescField`/`SQLSetDescRec` can set them to
  different addresses. On NULL data `SQLFetch` sets the indicator buffer to
  `SQL_NULL_DATA` and does not modify a separate octet-length buffer; when the
  two pointers are the same buffer, the shared cell gets `SQL_NULL_DATA`. On
  non-NULL data with separate buffers the indicator buffer is set to 0 and the
  length buffer receives the converted length.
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
- **Indicator-only binding.** A null `TargetValuePtr` with a non-null
  `StrLen_or_IndPtr` keeps the length/indicator binding and unbinds only the
  data buffer. The next fetch writes the converted length (or `SQL_NULL_DATA`)
  to the indicator and writes no data buffer. `BufferLength` is validated at
  bind time (negative is `HY090`) and stored in `SQL_DESC_OCTET_LENGTH`, but no
  data is written, so a too-small `BufferLength` does not truncate anything:
  the fetch returns `SQL_SUCCESS` (no `01004`) and the indicator reports the
  full converted length (5 for `"Alice"` into a 3-byte buffer). Conversion
  still runs, so conversion errors and warnings (`22018`, `22007`, `22003`,
  `01S07`) still apply.
- **Full unbind.** A null `TargetValuePtr` with a null `StrLen_or_IndPtr`
  clears the column's binding (data and indicator). Column 0 with a null
  `TargetValuePtr` releases the bookmark binding regardless of
  `StrLen_or_IndPtr`.
- **Descriptor reads after a full unbind.** A full unbind of the highest bound
  column trims the record and drops `SQL_DESC_COUNT` to the highest remaining
  bound column (0 when none remain). Per the SQLGetDescField reference,
  `SQLGetDescField` on a record past `SQL_DESC_COUNT` returns `SQL_NO_DATA`
  (the golden scenario `get_desc_field_explicit_descriptor_empty` pins this).
  The cleared-pointer read within the count is covered by the existing
  `bind_col_unbind_releases_a_descriptor_record_binding` test, which binds a
  later column so the unbound record is not trailing. The host-local tests
  `bind_col_indicator_only_descriptor_and_unbind` and
  `bind_col_indicator_only_validation_and_unbind` assert `SQL_NO_DATA` for the
  trimmed record and keep the `SQL_DESC_COUNT` assertions; the cleared binding
  is also proved by the next fetch leaving the indicator untouched.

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

- A bind that grows the record (a non-null *TargetValuePtr* OR a non-null
  *StrLen_or_IndPtr*) at `ColumnNumber` 1..=32767 succeeds and grows the ARD
  record list to that column (subject to the existing result-set column check).
  This includes an indicator-only bind (null *TargetValuePtr*, non-null
  *StrLen_or_IndPtr*).
- A bind that grows the record at `ColumnNumber` above 32767 (for example 32768
  or 65535) is `SQL_ERROR`/`07009` and the record list does not grow: the check
  runs before the records are extended, so one high bind does not allocate a
  65535-record list. `07009` is the function's invalid-descriptor-index state;
  the host uses it because the number gate and the result-set column check
  already report `07009`, and the reference names no other state for an invalid
  index. The cap is independent of the result set, so it applies before an
  execute, when the column-count check cannot.
- The cap applies to any bind that grows the record: a non-null *TargetValuePtr*
  (real bind) or a non-null *StrLen_or_IndPtr* (indicator-only bind). Only a
  full unbind (both *TargetValuePtr* and *StrLen_or_IndPtr* null) is exempt: it
  returns `SQL_SUCCESS` at any *ColumnNumber*, including one above 32767, grows
  nothing, and changes no record.
- A failed bind leaves every earlier binding and `SQL_DESC_COUNT` unchanged
  (the reference's failed-bind rule above).
- `SQL_DESC_COUNT` follows the reference: an indicator-only bind grows it to
  `ColumnNumber` only when that increases it; a full unbind of the highest bound
  column drops it to the highest remaining bound column, including
  indicator-only columns; a full unbind below the count leaves it unchanged.
- No capture applies: a SQL Server capture cannot exercise a 65535-column bind,
  and the reference is silent above the range. This adds no `ScenarioDefinition`,
  no `REQUIRED_SCENARIOS` entry, no baseline change, and no mock change. The
  rejection test lands with the implementation commit: the unit
  `descriptor.rs::bind_column_rejects_an_index_above_the_host_cap` pins the
  record-list non-growth and the inclusive 32767 boundary, and the SDK test
  `bind_col_rejects_a_column_number_above_the_host_cap` in
  `test-harness/tests/statement_bind_col.rs` pins `SQL_ERROR`/`07009` for a real
  bind and an indicator-only bind at 32768 and 65535, an unchanged
  `SQL_DESC_COUNT` after an earlier in-range bind, and a full unbind
  (`SQLBindCol(stmt, 65535, ..., NULL, NULL)`) -> `SQL_SUCCESS` with an
  unchanged `SQL_DESC_COUNT` (the unbind carve-out).

## Error precedence

1. Driver Manager screening (no driver call): null/stale statement handle
   (`SQL_INVALID_HANDLE`), column 0 with a non-bookmark target (`07006`),
   unknown `TargetType` (`HY003`), negative `BufferLength` (`HY090`).
2. Driver bind validation: the host rejects a `ColumnNumber` past the result's
   column count with `SQL_ERROR`/`07009`. SQL Server deviates and accepts it
   (`bind_col_column_out_of_range`, reference-only). A bind that grows the
   record (non-null target OR non-null indicator) at a `ColumnNumber` above the
   host cap (`SQLSMALLINT::MAX`) is also `SQL_ERROR`/`07009`, before any record
   growth; only a full unbind (both null) is exempt (see "Host rule:
   ColumnNumber host cap"). Both number checks precede the C-type and
   buffer-length checks. An indicator-only bind (null target, non-null
   indicator) runs the same validation as a real bind: host cap `07009`,
   result-column check `07009`, unknown C type `HY003`, negative `BufferLength`
   `HY090`. No other captured portable bind fails at bind time.
3. Fetch-time: NULL data with a null indicator (`22002`); character truncation
   (`01004`) for a real data buffer; the conversion errors (`22003`, `01S07`,
   `07006`) defined by the SQLGetData matrix, which the bind path reuses. An
   indicator-only binding writes no data buffer, so it does not truncate and
   does not return `01004`; it still converts, so conversion errors and
   warnings still apply.
4. The binding is unchanged when `SQLBindCol` fails (reference); a failed bind
   does not clear an earlier binding, and `SQL_DESC_COUNT` does not grow.

## Replay plan

- `DriverApi` methods needed:
  - `bind_col(stmt, column, target_type, buffer_length, target_mode,
    indicator_mode) -> SQLRETURN` (name after the entrypoint). The replay
    implementation allocates and retains the data/indicator buffers per
    statement and column; `target_mode == "null"` passes a null
    `TargetValuePtr` (a full unbind when `indicator_mode` is also `"null"`,
    indicator-only otherwise), and `indicator_mode == "null"` passes a null
    indicator pointer. The replay driver's `bind_retained` currently passes a
    null indicator whenever the target is null, so
    `bind_col_unbind_null_target`'s null-target calls replay as full unbinds;
    the fetch step matches only `return`, so replay is unaffected.
    `target_type` maps from the step's `targetType` symbol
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
  the planned host-local test (unit plus `statement_bind_col.rs`) covers the cap,
  the indicator-only bind above the cap, and the full-unbind carve-out, and
  lands with the implementation commit. No `PENDING_REPLAY` entry is added and
  the golden set is unchanged.
- Indicator-only binding: host-local ARD state; no new scenario, no
  `REQUIRED_SCENARIOS` change, no baseline change, and no mock change. The
  host-local tests in `test-harness/tests/statement_bind_col.rs` (and
  `statement_bookmarks.rs` for column 0) cover the fetch write-back, NULL,
  truncation length, validation, descriptor reads, full unbind, `SQL_UNBIND`,
  and the bookmark release.
- `SQL_UNBIND` bookmark survival: host-local ARD state; no new scenario, no
  `REQUIRED_SCENARIOS` change, no baseline change, and no mock change. The
  reference says `SQLFreeStmt(SQL_UNBIND)` sets the ARD `SQL_DESC_COUNT` to 0
  and releases the ordinary column bindings but does not unbind the bookmark
  column. The unit test
  `descriptor.rs::clear_bindings_keeps_the_bookmark_record_and_its_binding`
  pins that `clear_bindings` empties the ordinary records and resets
  `SQL_DESC_COUNT` to 0 while keeping the ARD bookmark record and its
  `SQL_DESC_DATA_PTR`/`SQL_DESC_INDICATOR_PTR`/`SQL_DESC_OCTET_LENGTH_PTR`
  binding; the SDK test
  `free_stmt_unbind_keeps_the_bookmark_binding_through_the_dll` in
  `sdk/abi-tests/tests/statement_descriptor.rs` pins the same through the DLL
  (ordinary column bindings cleared, `SQL_DESC_COUNT` 0, bookmark record and
  binding intact, and the next fetch still writes the bound bookmark).
- Separate length and indicator buffers: host-local ARD state; no new scenario,
  no `REQUIRED_SCENARIOS` change, no baseline change, and no mock change. The
  captured scenarios use `SQLBindCol`, which sets both pointers to the same
  address, so the shared-cell `SQL_NULL_DATA` behavior is unchanged. The coder
  updates the pinned test `bind_col_separate_indicator_and_octet_length` in
  `test-harness/tests/statement_bind_col.rs` (and the unit test
  `separate_indicator_and_octet_length_buffers_both_report_null_data` in
  `sdk/src/odbc/result_set.rs`) and adds a test for the separate-buffer NULL
  case.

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
| `bind_col_unbind_null_target` | flex / portable | auto-pending | **green** (the two null-target calls are indicator-only bindings under the reference; fetch matches only `return`) |
| `bind_col_unbind_free_stmt` | flex / portable | auto-pending | **green** |
| `bind_col_rebind` | flex / portable | auto-pending | **green** |
| `bind_col_across_close_cursor` | flex / portable | auto-pending | **green** |
| `bind_col_across_free_stmt_close` | flex / portable | auto-pending | **green** |
| `bind_col_deferred_c_types` | flex / portable | auto-pending | **green**: the host accepts all five targets at bind time; fetch conversion is implemented per pair (DEFAULT/BINARY/NUMERIC convert; GUID `07006`; INTERVAL `HYC00` D3) |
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
- **Formerly deferred C targets bind; fetch conversion is implemented per
  pair.** SQL Server accepts `SQL_C_DEFAULT`, `SQL_C_BINARY`,
  `SQL_C_NUMERIC`, `SQL_C_GUID`, and `SQL_C_INTERVAL_YEAR` at bind time
  (captured). The bind returns remain pinned. At fetch the shared converter
  handles `SQL_C_DEFAULT` (resolved to the SQL type's default C type),
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID` (GUID SQL source only; another
  source is `07006`), and the interval C targets (character source literal,
  interval source text cell); exact numeric to a single-field interval target
  remains `HYC00` by the D3 policy.
- **Pre-execute bind is accepted and the column check moves to the fetch.**
  The reference permits binding at any time and defers buffer access; with no
  result set the bind cannot return `07009`, so the host stores the binding and
  applies the column-number check on the first fetch. SQL Server's captured
  fetch `SQL_SUCCESS` (empty indicator for the missing column) is a server
  deviation from the reference's `07009`; the host returns `07009` at the
  fetch. `bind_col_before_execute_column_out_of_range` and
  `bind_col_before_prepare_execute_column_out_of_range` are `flex / dm` and
  reference-only.
- **Indicator-only binding follows the reference.** A null `TargetValuePtr`
  with a non-null `StrLen_or_IndPtr` keeps the length/indicator binding and
  unbinds only the data buffer. The next fetch writes the converted length or
  `SQL_NULL_DATA` to the indicator and writes no data buffer. A null
  `TargetValuePtr` with a null `StrLen_or_IndPtr` is a full unbind. Column 0
  with a null `TargetValuePtr` releases the bookmark binding regardless of
  `StrLen_or_IndPtr` (no indicator-only bookmark binding).
- **Indicator-only fetch return code when `BufferLength` is too small.** The
  fetch returns `SQL_SUCCESS` (no `01004`) and the indicator reports the full
  converted length (5 for `"Alice"` into a 3-byte buffer). No data buffer is
  written, so no data is truncated; SQLFetch step 6 still reports the converted
  length before truncation. Conversion still runs, so conversion errors and
  warnings (`22018`, `22007`, `22003`, `01S07`) still apply.
- **Indicator-only bind validation.** An indicator-only bind runs the same
  validation as a real bind: host cap `07009`, result-column check `07009`,
  unknown C type `HY003`, negative `BufferLength` `HY090`. It sets
  `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE`, `SQL_DESC_OCTET_LENGTH`,
  `SQL_DESC_INDICATOR_PTR`, and `SQL_DESC_OCTET_LENGTH_PTR`, sets
  `SQL_DESC_DATA_PTR` to null, and grows `SQL_DESC_COUNT` to `ColumnNumber` when
  that increases it.
- **`SQL_DESC_COUNT` for indicator-only bind and full unbind.** An
  indicator-only bind grows `SQL_DESC_COUNT` to `ColumnNumber` per the
  reference. A full unbind of the highest bound column drops it to the highest
  remaining bound column, including indicator-only columns; a full unbind below
  the count leaves it unchanged; a full unbind of an unbound column is
  `SQL_SUCCESS` and changes nothing. A full unbind of the highest bound column
  trims the record, so `SQLGetDescField` on that record (now past
  `SQL_DESC_COUNT`) returns `SQL_NO_DATA` per the SQLGetDescField reference;
  the cleared-pointer read within the count is covered by
  `bind_col_unbind_releases_a_descriptor_record_binding`.
- **`bind_col_unbind_null_target` is an indicator-only capture.** Its two
  null-target calls carry a non-null indicator, so under the reference they are
  indicator-only bindings, not unbinds. The fetch step matches only `return`,
  so replay is unaffected; the scenario and baseline are unchanged.
- **Separate length and indicator buffers on NULL data follow the reference.**
  `SQLBindCol` sets `SQL_DESC_INDICATOR_PTR` and `SQL_DESC_OCTET_LENGTH_PTR` to
  the same address, so the shared cell gets `SQL_NULL_DATA` on NULL data. When
  `SQLSetDescField`/`SQLSetDescRec` sets them to different addresses, a NULL
  cell sets the indicator buffer to `SQL_NULL_DATA` and leaves the separate
  octet-length buffer unmodified; a non-NULL cell sets the indicator buffer to
  0 and writes the converted length to the octet-length buffer. The existing
  test-harness test `bind_col_separate_indicator_and_octet_length` in
  `test-harness/tests/statement_bind_col.rs` pins the old behavior (it asserts
  the separate octet-length cell becomes `SQL_NULL_DATA`) and must be updated
  by the coder; the unit test
  `separate_indicator_and_octet_length_buffers_both_report_null_data` in
  `sdk/src/odbc/result_set.rs` pins the same old behavior and must be updated
  too. This is host-local behavior with no new scenario, baseline, or mock
  change.

## Conflicts / pending

- **Out-of-range bind** (including the pre-execute fetch form) and the
  **bound-column SQLGetData** are resolved by the architect decisions above and
  recorded in `docs/archive/deferred.md`; no further action is needed before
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
- **`bind_col_unbind_null_target` naming.** The scenario name and comment call
  the null-target calls unbinds, but the captured args carry a non-null
  indicator, so under the reference they are indicator-only bindings. The
  capture's fetch step matches only `return`, so there is no capture
  contradiction and no baseline change; the scenario is left as captured.
- **Deferred entry resolved.** `DEF-2026-12-17-sqlbindcol-cannot-keep-an-indicator-only`
  in `docs/archive/deferred/open.md` is resolved by this task; the implementation
  commit should close it (and the phase-10 note in
  `docs/test-specs/phase-10/type-binding-conformance.md`).
- **Deferred entry resolved.** `DEF-2026-12-19-null-data-writes-the-separate-length-buffer`
  in `docs/archive/deferred/open.md` is resolved by this task (D4 separate fix PR); the
  implementation commit should close it.
