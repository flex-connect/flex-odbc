# SQLExtendedFetch (Phase 9)

This spec covers the ODBC 2.x `SQLExtendedFetch` entrypoint and its 2.x
differences from `SQLFetchScroll`, as frozen by ADR 0010 (decision 7). It
shares the positioning engine, the rowset model, and the cursor attributes
specified in `docs/test-specs/phase-9/sql-fetch-scroll.md`; only the entrypoint
contract, the output buffers, the 2.x error handling, and the bind-offset rule
are proven here.

`SQLExtendedFetch` is exported for direct-FFI 2.x callers. The Windows Driver
Manager maps a 3.x application's `SQLFetchScroll` to it when the driver claims
2.x, but the harness and ABI tests call the DLL directly.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17

The driver's design decisions that this spec operationalizes:

- **Rowset size.** `SQLExtendedFetch` uses `SQL_ROWSET_SIZE`; ADR 0010 decision
  7 stores it as the same ARD header as `SQL_ATTR_ROW_ARRAY_SIZE`, so either
  sets the rowset size for this entrypoint.
- **Output buffers.** The row count goes to `*RowCountPtr` and the statuses to
  `RowStatusArray`. `SQL_ATTR_ROWS_FETCHED_PTR` and `SQL_ATTR_ROW_STATUS_PTR`
  are not written by this entrypoint.
- **Bind offset.** `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored; row-wise binding
  (`SQL_ATTR_ROW_BIND_TYPE`) still applies.
- **Error handling.** A per-row warning sets `SQL_ROW_SUCCESS`, not
  `SQL_ROW_SUCCESS_WITH_INFO`; if every real row errors the return is
  `SQL_SUCCESS_WITH_INFO`, not `SQL_ERROR`; a row's error record precedes its
  `01S01` group marker (a warning-only row starts with `01S01`); every per-row
  record carries the 1-based rowset element in `SQL_DIAG_ROW_NUMBER`, including
  `01S01`, and records are ordered by row number first (see the
  "Per-row diagnostic ordering, row numbers, and the fetch record cap" section
  in `docs/test-specs/phase-9/sql-fetch-scroll.md`).
- **Mixing.** It cannot be mixed with `SQLFetch` or `SQLFetchScroll` on the
  same cursor (`HY010` until the cursor is closed).

### Reference digest (verbatim)

Conformance: version introduced ODBC 1.0; standards compliance: Deprecated.

> **Summary** **SQLExtendedFetch** fetches the specified rowset of data from
> the result set and returns data for all bound columns. Rowsets can be
> specified at an absolute or relative position or by bookmark.

Signature:

```c
SQLRETURN SQLExtendedFetch(
    SQLHSTMT         StatementHandle,
    SQLUSMALLINT     FetchOrientation,
    SQLLEN           FetchOffset,
    SQLULEN *        RowCountPtr,
    SQLUSMALLINT *   RowStatusArray);
```

Argument rules:

> *StatementHandle* [Input] Statement handle.
>
> *FetchOrientation* [Input] Type of fetch. This is the same as
> *FetchOrientation* in **SQLFetchScroll**.
>
> *FetchOffset* [Input] Number of the row to fetch. This is the same as
> *FetchOffset* in **SQLFetchScroll**, with one exception. When
> *FetchOrientation* is SQL\_FETCH\_BOOKMARK, *FetchOffset* is a fixed-length
> bookmark, not an offset from a bookmark. In other words, **SQLExtendedFetch**
> retrieves the bookmark from this argument, not the
> SQL\_ATTR\_FETCH\_BOOKMARK\_PTR statement attribute. It does not support
> variable-length bookmarks and does not support fetching a rowset at an offset
> (other than 0) from a bookmark.
>
> *RowCountPtr* [Output] Pointer to a buffer in which to return the number of
> rows actually fetched. This buffer is used in the same manner as the buffer
> specified by the SQL\_ATTR\_ROWS\_FETCHED\_PTR statement attribute. This
> buffer is used only by **SQLExtendedFetch**. It is not used by **SQLFetch**
> or **SQLFetchScroll**.
>
> *RowStatusArray* [Output] Pointer to an array in which to return the status
> of each row. This array is used in the same manner as the array specified by
> the SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute.
>
> However, the address of this array is not stored in the
> SQL\_DESC\_STATUS\_ARRAY\_PTR field in the IRD. Furthermore, this array is
> used only by **SQLExtendedFetch** and by **SQLBulkOperations** with an
> *Operation* of SQL\_ADD or **SQLSetPos** when it is called after
> **SQLExtendedFetch**. It is not used by **SQLFetch** or **SQLFetchScroll**,
> and it is not used by **SQLBulkOperations** or **SQLSetPos** when they are
> called after **SQLFetch** or **SQLFetchScroll**. It is also not used when
> **SQLBulkOperations** with an *Operation* of SQL\_ADD is called before any
> fetch function is called. In other words, it is used only in statement state
> S7. It is not used in statement states S5 or S6.
>
> Applications should provide a valid pointer in the *RowStatusArray* argument;
> if not, the behavior of **SQLExtendedFetch** and the behavior of calls to
> **SQLBulkOperations** or **SQLSetPos** after a cursor has been positioned by
> **SQLExtendedFetch** are undefined.

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. If it was a numeric value, the fractional part of the number was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S01 | Error in row | An error occurred while fetching one or more rows. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S06 | Attempt to fetch before the result set returned the first rowset | The requested rowset overlapped the start of the result set when the current position was beyond the first row, and either *FetchOrientation* was SQL\_PRIOR or *FetchOrientation* was SQL\_RELATIVE with a negative *FetchOffset* whose absolute value was less than or equal to the current SQL\_ROWSET\_SIZE. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S07 | Fractional truncation | The data returned for a column was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | A data value could not be converted to the C data type specified by *TargetType* in **SQLBindCol**. |
| 07009 | Invalid descriptor index | Column 0 was bound with **SQLBindCol**, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22002 | Indicator variable required but not supplied | NULL data was fetched into a column whose *StrLen\_or\_IndPtr* set by **SQLBindCol** was a null pointer. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for one or more columns would have caused the whole (as opposed to fractional) part of the number to be truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22007 | Invalid datetime format | A character column in the result set was bound to a date, time, or timestamp C structure, and a value in the column was, respectively, an invalid date, time, or timestamp. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22012 | Division by zero | A value from an arithmetic expression was returned, which resulted in division by zero. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When fetching data to an interval C type, there was no representation of the value of the SQL type in the interval C type. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 22018 | Invalid character value for cast specification | The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLError** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. ... (DM) The specified *StatementHandle* was not in an executed state. ... (DM) **SQLExtendedFetch** was called for the *StatementHandle* after **SQLFetch** or **SQLFetchScroll** was called and before **SQLFreeStmt** was called with the SQL\_CLOSE option. ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY106 | Fetch type out of range | (DM) The value specified for the argument *FetchOrientation* was invalid. ... The argument *FetchOrientation* was SQL\_FETCH\_BOOKMARK, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. The value of the SQL\_CURSOR\_TYPE statement option was SQL\_CURSOR\_FORWARD\_ONLY, and the value of argument *FetchOrientation* was not SQL\_FETCH\_NEXT. The argument *FetchOrientation* was SQL\_FETCH\_RESUME. |
| HY107 | Row value out of range | The value specified with the SQL\_CURSOR\_TYPE statement option was SQL\_CURSOR\_KEYSET\_DRIVEN, but the value specified with the SQL\_KEYSET\_SIZE statement attribute was greater than 0 and less than the value specified with the SQL\_ROWSET\_SIZE statement attribute. |
| HY111 | Invalid bookmark value | The argument *FetchOrientation* was SQL\_FETCH\_BOOKMARK, and the bookmark specified in the *FetchOffset* argument was not valid. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see **SQLEndTran Function**. |
| HYC00 | Optional feature not implemented | Driver or data source does not support the specified fetch type. The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtOption**, SQL\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

Comments (verbatim, the 2.x differences):

> The behavior of **SQLExtendedFetch** is identical to that of
> **SQLFetchScroll**, with the following exceptions:
>
> - **SQLExtendedFetch** and **SQLFetchScroll** use different methods to
>   return the number of rows fetched. **SQLExtendedFetch** returns the number
>   of rows fetched in *\*RowCountPtr*; **SQLFetchScroll** returns the number
>   of rows fetched directly to the buffer pointed to by
>   SQL\_ATTR\_ROWS\_FETCHED\_PTR.
> - **SQLExtendedFetch** and **SQLFetchScroll** return the status of each row
>   in different arrays.
> - **SQLExtendedFetch** and **SQLFetchScroll** use different methods to
>   retrieve the bookmark when *FetchOrientation* is SQL\_FETCH\_BOOKMARK.
> - **SQLExtendedFetch** and **SQLFetchScroll** use different rowset sizes.
>   **SQLExtendedFetch** uses the value of the SQL\_ROWSET\_SIZE statement
>   attribute, and **SQLFetchScroll** uses the value of the
>   SQL\_ATTR\_ROW\_ARRAY\_SIZE statement attribute.
> - **SQLExtendedFetch** has slightly different error handling semantics than
>   **SQLFetchScroll**.
> - **SQLExtendedFetch** does not support binding offsets (the
>   SQL\_ATTR\_ROW\_BIND\_OFFSET\_PTR statement attribute).
> - Calls to **SQLExtendedFetch** cannot be mixed with calls to **SQLFetch**
>   or **SQLFetchScroll**, and if **SQLBulkOperations** is called before any
>   fetch function is called, **SQLExtendedFetch** cannot be called until the
>   cursor is closed and reopened.

And from the SQLFetchScroll page's "Error Handling" section (verbatim):

> When a warning occurs that applies to a particular row in the rowset,
> SQLExtendedFetch sets the corresponding entry in the row status array to
> SQL\_ROW\_SUCCESS, not SQL\_ROW\_SUCCESS\_WITH\_INFO.
>
> If errors occur in every row in the rowset, SQLExtendedFetch returns
> SQL\_SUCCESS\_WITH\_INFO, not SQL\_ERROR.
>
> In each group of status records that applies to an individual row, the first
> status record returned by SQLExtendedFetch must contain SQLSTATE 01S01
> (Error in row); **SQLFetchScroll** does not return this SQLSTATE. If
> SQLExtendedFetch is unable to return additional SQLSTATEs, it still must
> return this SQLSTATE.

## Scenarios

All are appended to the end of the `Fetch` domain list (after the
`SQLFetchScroll` group) in `tools/sqlserver-baseline/Scenarios/FetchScenarios.cs`.
Each is `flex` / `portable`.

| Scenario | What it proves | Expected outcome (flex, reference + ADR) | Capture (SQLSRV32) |
| --- | --- | --- | --- |
| `extended_fetch_next` | 2.x entrypoint reads `SQL_ROWSET_SIZE` and writes its own `RowCountPtr`/`RowStatusArray` | `SQL_SUCCESS`; rowset 1-2 of six; RowCount 2; statuses [SUCCESS, SUCCESS] | same |
| `extended_fetch_ard_array_size` | The 3.x `SQL_ATTR_ROW_ARRAY_SIZE` is the same ARD header (ADR decision 7) | `SQL_SUCCESS`; rowset 2 rows | RowCount 1: SQLSRV32 keeps `SQL_ROWSET_SIZE` (default 1) separate |
| `extended_fetch_partial_rowset` | A rowset overlapping the end is partial; remaining statuses `SQL_ROW_NOROW` | first call 4 rows, second call rows 5-6 with statuses [SUCCESS, SUCCESS, NOROW, NOROW] and RowCount 2 | same |
| `extended_fetch_stmt_buffers_not_written` | Only the call's own outputs are written; statement attributes stay untouched | `SQL_ATTR_ROWS_FETCHED_PTR` stays 0 and `SQL_ATTR_ROW_STATUS_PTR` stays zeroed | same |
| `extended_fetch_bind_offset_ignored` | `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored (row-wise binding still applies) | bound `customer_id` 1 is written at the bound pointer, not pointer + 4 | SQLSRV32 applies the offset: data appears at pointer + 4 |
| `extended_fetch_orientation_errors` | `BOOKMARK` with bookmarks off, `RESUME`, and an undefined orientation are `HY106` | three times `SQL_ERROR`/`HY106` | same |
| `extended_fetch_bookmark_invalid` | `SQL_FETCH_BOOKMARK` takes the fixed 4-byte bookmark by value from *FetchOffset* (it never reads `SQL_ATTR_FETCH_BOOKMARK_PTR`); 0 is invalid | `SQL_ERROR`/`HY111` | same |
| `extended_fetch_row_warning_status_success` | A per-row truncation warning yields `SQL_ROW_SUCCESS`; only row 1 truncates, so its group is `01S01` then `01004`, both row number 1 | `SQL_SUCCESS_WITH_INFO`/`01S01`; warning row status `SQL_ROW_SUCCESS`; records `[01S01@1, 01004@1]` | `SQL_SUCCESS_WITH_INFO`/`01S01`; statuses [ERROR, SUCCESS] (driver-defined; the result is intentionally not matched) |
| `extended_fetch_all_rows_error` | Every row errors: 2.x returns `SQL_SUCCESS_WITH_INFO`, not `SQL_ERROR`; each row's group is error then `01S01`, grouped by row number | `SQL_SUCCESS_WITH_INFO`/`01S01`; statuses [ERROR, ERROR]; records `[22002@1, 01S01@1, 22002@2, 01S01@2]` | return/state `SQL_SUCCESS_WITH_INFO`/`01S01`; SQLSRV32 returns `01S01` first per failed row (`PENDING_REPLAY` capture deviation) |
| `extended_fetch_mixing` | Cannot mix with `SQLFetch`/`SQLFetchScroll` until the cursor is closed | `HY010` after SQLFetch; after close+re-execute a fresh SQLExtendedFetch succeeds and a later SQLFetch is `HY010`; close again | same |

## Replay plan

The replay policy admits every scenario (`flex` / `portable`). The replay needs
a `DriverApi` method `extended_fetch` (the `SQL` prefix is dropped, like the
other wrappers). Each one calls
`SQLExtendedFetch`, which is in `KNOWN_CALLS` but not in `SUPPORTED_CALLS`, so
seven are **auto-pending** with the runner's standard reason ("call
'SQLExtendedFetch' has no replay mapping yet"). Those seven are not listed in
`PENDING_REPLAY`; the mapping lands with the Phase 9 implementation.

- Auto-pending (7): `extended_fetch_next`,
  `extended_fetch_partial_rowset`, `extended_fetch_stmt_buffers_not_written`,
  `extended_fetch_orientation_errors`,
  `extended_fetch_row_warning_status_success`, `extended_fetch_all_rows_error`,
  `extended_fetch_mixing`.
- `PENDING_REPLAY` permanent capture deviations (2):
  `extended_fetch_ard_array_size` (SQLSRV32 keeps `SQL_ROWSET_SIZE` separate
  and fetches one row; flex aliases the ARD header and fetches two) and
  `extended_fetch_bind_offset_ignored` (SQLSRV32 applies the bind offset; flex
  ignores it). `PENDING_REPLAY` is checked before auto-pending, so both stay
  pending after the mapping lands.
- `extended_fetch_row_warning_status_success` matches only `return` and
  `sql_state`; the capture's row statuses ([ERROR, SUCCESS]) are driver-defined,
  so flex's `SQL_ROW_SUCCESS` rule is not asserted by the capture. The
  host-only coverage is recorded in `docs/deferred.md`.
- `PENDING_REPLAY` (1): `extended_fetch_bookmark_invalid` is pending the
  Phase 9 bookmark implementation (the mock does not yet advertise
  `supports_bookmarks`); the capture agrees (`HY111`). SQLSRV32 rejects every
  fixed-bookmark bind (`HY003`), so the successful fixed-bookmark
  `SQLExtendedFetch` path has no capture and stays host-only coverage in
  `docs/deferred.md`.
- **Addendum (task `per-row-diagnostic-ordering-beyond-01s01`).** The
  `extended_fetch` mapping has landed. This task adds no scenario and changes
  no replay classification: `extended_fetch_ard_array_size`,
  `extended_fetch_bind_offset_ignored`, and `extended_fetch_bookmark_invalid`
  remain `PENDING_REPLAY` as above, `extended_fetch_all_rows_error` is the
  explicit `PENDING_REPLAY` capture deviation (SQLSRV32 returns `01S01` first
  per failed row; flex groups each row as `[22002, 01S01]` with the row number),
  and `extended_fetch_row_warning_status_success` still matches return and
  first SQLSTATE `01S01`. The new row-number/order/cap assertions are host-only
  tests specified in the `sql-fetch-scroll.md` section above (SDK conformance
  tests over `select n from many_rows`, rowset 20, in
  `test-harness/tests/statement_extended_fetch.rs`, and ABI tests in
  `sdk/abi-tests/tests/diagnostics.rs`). `REQUIRED_SCENARIOS`, the golden list,
  and `test-data/expected/*` are unchanged.

## Deviations to record

- `extended_fetch_ard_array_size`: SQLSRV32 does not alias `SQL_ROWSET_SIZE`
  and `SQL_ATTR_ROW_ARRAY_SIZE`; ADR decision 7 does. The capture is the
  documented deviation, not the host expectation, and the scenario is in
  `PENDING_REPLAY` permanently.
- `extended_fetch_bind_offset_ignored`: SQLSRV32 applies
  `SQL_ATTR_ROW_BIND_OFFSET_PTR` on `SQLExtendedFetch`; the reference says it
  is not supported. The capture is the documented deviation, and the scenario
  is in `PENDING_REPLAY` permanently.
- `extended_fetch_row_warning_status_success`: SQLSRV32's row statuses
  ([SQL_ROW_ERROR, SQL_ROW_SUCCESS]) and diagnostic detail are driver-defined;
  the scenario asserts the return and SQLSTATE only. The reference's
  `SQL_ROW_SUCCESS` rule for a per-row warning is host-only coverage recorded
  in `docs/deferred.md`, with no fabricated baseline. The memory side effect
  the capture exposed (SQLSRV32 applies the bind offset to the indicator
  pointer and can write past a tightly sized buffer) is a capture-tool hazard,
  not driver behavior under test.
- `extended_fetch_all_rows_error`: SQLSRV32 returns `01S01` first for each
  failed row, while the reference's "Sequence of Status Records" ranks the
  row error (`22002`) before the class `01` marker within a row and orders
  rows by `SQL_DIAG_ROW_NUMBER`; flex returns
  `[22002@1, 01S01@1, 22002@2, 01S01@2]`. The capture is the documented
  deviation and the scenario stays in `PENDING_REPLAY` (never promoted to a
  golden expectation).
