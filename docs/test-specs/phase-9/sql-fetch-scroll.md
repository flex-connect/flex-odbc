# SQLFetchScroll and the scrollable-cursor surface (Phase 9)

This spec covers the `SQLFetchScroll` entrypoint, the cursor and rowset
statement attributes that shape it, and the `SQLGetInfo` cursor values that
advertise it. It is frozen against ADR 0010 (decisions 1-9) as amended by
**ADR 0041** (decisions 1, 2, 3, 5, 8, 10, and 13 of ADR 0010 are amended;
ADR 0012's `SQL_ATTR_SIMULATE_CURSOR` pass-through is removed and the
attribute becomes host-owned) and the Microsoft ODBC 3.5 Programmer's
Reference. `SQLExtendedFetch` is specified separately in
`docs/test-specs/phase-9/sql-extended-fetch.md`.

Scope:

- the cursor types flex supports: forward-only (the default), static,
  keyset-driven, dynamic, and mixed (keyset-driven with
  `SQL_ATTR_KEYSET_SIZE > 0`), with forward-only/static gated by
  `supports_static_cursor` and the live types (keyset-driven, mixed, dynamic)
  gated by `HelloResponse.supports_live_cursors = 26` (next free after ADR
  0040's 25; `HelloRequest.supports_live_cursors = 19` is the host side);
  26 requires `supports_static_cursor = 6` (26 without 6 is ignored and
  treated as not live-capable); `positioned_operations` is
  `supports_static_cursor && supports_set_pos` (6 && 11). A sidecar without 26
  keeps today's behavior except the ADR 0041 section 11 corrections;
- the reference's cursor positioning rules, rowset/status/rows-fetched
  semantics, and SQLSTATEs;
- the attribute consistency rules and the `01S02`/`HYC00`/`HY024`/`24000`/
  `HY011` outcomes for the cursor and rowset attributes, including the ADR
  0041 implied-change and substitution split, `SQL_SENSITIVITY_SENSITIVE`,
  the updatable concurrencies, `SQL_ATTR_KEYSET_SIZE`, and host-owned
  `SQL_ATTR_SIMULATE_CURSOR`;
- the `SQLGetInfo` values from ADR 0010 section 8 as amended by ADR 0041
  section 7;
- `SQLFetch` parity (`SQLFetch` is `SQLFetchScroll(SQL_FETCH_NEXT)` and may be
  mixed with it).

Out of scope: positioned update/delete and bulk operations (specified in
`docs/test-specs/phase-9/sqlsetpos.md`; bulk and multirow operations are ADR
0040's scope), the ADR 0041 implementation itself (a follow-up, Slices 1-4),
and live-cursor bookmarks (bookmarks stay static-only; live cursors behave
like forward-only). Bookmarks are covered by the decision 12 section at the
end of this file (the bookmark-column surface,
`SQL_ATTR_FETCH_BOOKMARK_PTR`, `SQL_FETCH_BOOKMARK`, the bookmark
`SQLGetInfo` bits, and the bookmark descriptor record). The ADR 0041 live
cursor surface, optimistic concurrency, and `SQL_ATTR_SIMULATE_CURSOR` are
specified in the capability-gated section "ADR 0041 live cursors ..." below;
that section is **not yet implemented**.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17

### SQLFetchScroll reference digest (verbatim)

Signature:

```c
SQLRETURN SQLFetchScroll(
    SQLHSTMT      StatementHandle,
    SQLSMALLINT   FetchOrientation,
    SQLLEN        FetchOffset);
```

Argument rules:

> *FetchOrientation* [Input] Type of fetch: SQL\_FETCH\_NEXT,
> SQL\_FETCH\_PRIOR, SQL\_FETCH\_FIRST, SQL\_FETCH\_LAST,
> SQL\_FETCH\_ABSOLUTE, SQL\_FETCH\_RELATIVE, SQL\_FETCH\_BOOKMARK.
>
> *FetchOffset* [Input] Number of the row to fetch. The interpretation of this
> argument depends on the value of the *FetchOrientation* argument.

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | String or binary data returned for a column resulted in the truncation of nonblank character or non-NULL binary data. If it was a string value, it was right-truncated. |
| 01S01 | Error in row | An error occurred while fetching one or more rows. (If this SQLSTATE is returned when an ODBC 3\*.x\* application is working with an ODBC 2\*.x\* driver, it can be ignored.) |
| 01S06 | Attempt to fetch before the result set returned the first rowset | The requested rowset overlapped the start of the result set when FetchOrientation was SQL\_FETCH\_PRIOR, the current position was beyond the first row, and the number of the current row is less than or equal to the rowset size. The requested rowset overlapped the start of the result set when FetchOrientation was SQL\_FETCH\_PRIOR, the current position was beyond the end of the result set, and the rowset size was greater than the result set size. The requested rowset overlapped the start of the result set when FetchOrientation was SQL\_FETCH\_RELATIVE, FetchOffset was negative, and the absolute value of FetchOffset was less than or equal to the rowset size. The requested rowset overlapped the start of the result set when FetchOrientation was SQL\_FETCH\_ABSOLUTE, FetchOffset was negative, and the absolute value of FetchOffset was greater than the result set size but less than or equal to the rowset size. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S07 | Fractional truncation | The data returned for a column was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set could not be converted to the data type specified by *TargetType* in **SQLBindCol**. Column 0 was bound with a data type of SQL\_C\_BOOKMARK, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE. Column 0 was bound with a data type of SQL\_C\_VARBOOKMARK, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was not set to SQL\_UB\_VARIABLE. |
| 07009 | Invalid descriptor index | The driver was an ODBC 2\*.x\* driver that does not support **SQLExtendedFetch**, and a column number specified in the binding for a column was 0. Column 0 was bound, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncated | A variable-length bookmark returned for a column was truncated. |
| 22002 | Indicator variable required but not supplied | NULL data was fetched into a column whose *StrLen\_or\_IndPtr* set by **SQLBindCol** (or SQL\_DESC\_INDICATOR\_PTR set by **SQLSetDescField** or **SQLSetDescRec**) was a null pointer. |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for one or more bound columns would have caused the whole (as opposed to fractional) part of the number to be truncated. |
| 22007 | Invalid datetime format | A character column in the result set was bound to a date, time, or timestamp C structure, and a value in the column was, respectively, an invalid date, time, or timestamp. |
| 22012 | Division by zero | A value from an arithmetic expression was returned, which resulted in division by zero. |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When fetching data to an interval C type, there was no representation of the value of the SQL type in the interval C type. |
| 22018 | Invalid character value for cast specification | A character column in the result set was bound to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state but no result set was associated with the *StatementHandle*. |
| 40001 | Serialization failure | The transaction in which the fetch was executed was terminated to prevent deadlock. |
| 40003 | Statement completion unknown | The associated connection failed during the execution of this function, and the state of the transaction cannot be determined. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. ... |
| HY010 | Function sequence error | (DM) ... (DM) The specified *StatementHandle* was not in an executed state. ... (DM) **SQLFetch** was called for the *StatementHandle* after **SQLExtendedFetch** was called and before **SQLFreeStmt** with the SQL\_CLOSE option was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | The SQL\_ATTR\_USE\_BOOKMARK statement attribute was set to SQL\_UB\_VARIABLE, and column 0 was bound to a buffer whose length was not equal to the maximum length for the bookmark for this result set. |
| HY106 | Fetch type out of range | (DM) The value specified for the argument FetchOrientation was invalid. (DM) The argument FetchOrientation was SQL\_FETCH\_BOOKMARK, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. The value of the SQL\_ATTR\_CURSOR\_TYPE statement attribute was SQL\_CURSOR\_FORWARD\_ONLY, and the value of argument FetchOrientation was not SQL\_FETCH\_NEXT. The value of the SQL\_ATTR\_CURSOR\_SCROLLABLE statement attribute was SQL\_NONSCROLLABLE, and the value of argument FetchOrientation was not SQL\_FETCH\_NEXT. |
| HY107 | Row value out of range | The value specified with the SQL\_ATTR\_CURSOR\_TYPE statement attribute was SQL\_CURSOR\_KEYSET\_DRIVEN, but the value specified with the SQL\_ATTR\_KEYSET\_SIZE statement attribute was greater than 0 and less than the value specified with the SQL\_ATTR\_ROW\_ARRAY\_SIZE statement attribute. |
| HY111 | Invalid bookmark value | The argument FetchOrientation was SQL\_FETCH\_BOOKMARK, and the bookmark pointed to by the value in the SQL\_ATTR\_FETCH\_BOOKMARK\_PTR statement attribute was not valid or was a null pointer. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* in **SQLBindCol** and the SQL data type of the corresponding column. |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the requested result set. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

Comments (verbatim, the parts this spec relies on):

> **SQLFetchScroll** returns a specified rowset from the result set. Rowsets
> can be specified by absolute or relative position or by bookmark.
> **SQLFetchScroll** can be called only while a result set exists - that is,
> after a call that creates a result set and before the cursor over that
> result set is closed. ... Calls to **SQLFetchScroll** can be mixed with calls
> to **SQLFetch** but cannot be mixed with calls to **SQLExtendedFetch**.

> The SQL\_ATTR\_ROW\_ARRAY\_SIZE statement attribute specifies the number of
> rows in the rowset. If the rowset being fetched by **SQLFetchScroll**
> overlaps the end of the result set, **SQLFetchScroll** returns a partial
> rowset. That is, if S + R - 1 is greater than L, where S is the starting row
> of the rowset being fetched, R is the rowset size, and L is the last row in
> the result set, then only the first L - S + 1 rows of the rowset are valid.
> The remaining rows are empty and have a status of SQL\_ROW\_NOROW.
>
> After **SQLFetchScroll** returns, the current row is the first row of the
> rowset.

> Furthermore, if the cursor is forward-only and FetchOrientation is not
> SQL\_FETCH\_NEXT, **SQLFetchScroll** returns SQLSTATE HY106 (Fetch type out
> of range).

Cursor positioning rules (verbatim; `C` = current rowset start, `R` = rowset
size, `L` = last result row, `O` = FetchOffset):

- `SQL_FETCH_NEXT`: before start -> 1; `C + R_prev <= L` -> `C + R_prev`;
  otherwise after end.
- `SQL_FETCH_PRIOR`: before start or `C = 1` -> before start; `1 < C <= R` ->
  1 with `01S06`; `C > R` -> `C - R`; after end and `L < R` -> 1 with
  `01S06`; after end and `L >= R` -> `L - R + 1`.
- `SQL_FETCH_RELATIVE O`: before start with `O > 0`, or after end with `O < 0`
  -> resolve as `SQL_FETCH_ABSOLUTE O`; before start with `O <= 0`, or `C = 1`
  with `O < 0` -> before start; `C + O < 1` with `|O| > R` -> before start;
  `C + O < 1` with `|O| <= R` -> 1 with `01S06`; `1 <= C + O <= L` ->
  `C + O`; `C + O > L`, or after end with `O >= 0` -> after end.
- `SQL_FETCH_ABSOLUTE O`: `O < 0` and `|O| <= L` -> `L + O + 1`; `O < 0`,
  `|O| > L`, and `|O| > R` -> before start; `O < 0`, `|O| > L`, and
  `|O| <= R` -> 1 with `01S06`; `O = 0` -> before start; `1 <= O <= L` -> `O`;
  `O > L` -> after end.
- `SQL_FETCH_FIRST`: 1. `SQL_FETCH_LAST`: `R <= L` -> `L - R + 1`, otherwise 1.
- `SQL_FETCH_BOOKMARK`: with bookmarks off, `HY106`.

> A before-start or after-end result returns SQL\_NO\_DATA, writes 0 to the
> rows-fetched buffer (when set), and leaves the row status array undefined.

SQLFetchScroll's error handling for bound-column data is SQLFetch's (see
below); it does not return `01S01`.

### SQLSetStmtAttr reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY SQL\_ATTR\_CURSOR\_TYPE SQL\_ATTR\_KEYSET\_SIZE SQL\_ATTR\_MAX\_LENGTH SQL\_ATTR\_MAX\_ROWS SQL\_ATTR\_QUERY\_TIMEOUT SQL\_ATTR\_ROW\_ARRAY\_SIZE SQL\_ATTR\_SIMULATE\_CURSOR (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 24000 | Invalid cursor state | The *Attribute* was SQL\_ATTR\_CONCURRENCY, SQL\_ATTR\_CURSOR\_TYPE, SQL\_ATTR\_SIMULATE\_CURSOR, or SQL\_ATTR\_USE\_BOOKMARKS, and the cursor was open. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY009 | Invalid use of null pointer | The *Attribute* argument identified a statement attribute that required a string attribute, and the *ValuePtr* argument was a null pointer. |
| HY010 | Function sequence error | (DM) ... |
| HY011 | Attribute cannot be set now | The *Attribute* was SQL\_ATTR\_CONCURRENCY, SQL\_ ATTR\_CURSOR\_TYPE, SQL\_ ATTR\_SIMULATE\_CURSOR, or SQL\_ ATTR\_USE\_BOOKMARKS, and the statement was prepared. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY017 | Invalid use of an automatically allocated descriptor handle | (DM) ... |
| HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. ... |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and the *StringLength* argument was less than 0 but was not SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | (DM) The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. (DM) The value specified for the argument *Attribute* was a read-only attribute. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. ... |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| S1118 | Driver does not support asynchronous notification | If calling **SQLSetStmtAttr** to set SQL\_ATTR\_ASYNC\_STMT\_EVENT; asynchronous notification is not supported by the driver. |

Attribute rules (verbatim, the attributes this spec sets):

> **SQL\_ATTR\_CONCURRENCY** (ODBC 2.0) An SQLULEN value that specifies the
> cursor concurrency: SQL\_CONCUR\_READ\_ONLY = Cursor is read-only. No updates
> are allowed. SQL\_CONCUR\_LOCK = Cursor uses the lowest level of locking
> sufficient to ensure that the row can be updated. SQL\_CONCUR\_ROWVER =
> Cursor uses optimistic concurrency control, comparing row versions ...
> SQL\_CONCUR\_VALUES = Cursor uses optimistic concurrency control, comparing
> values. The default value for SQL\_ATTR\_CONCURRENCY is
> SQL\_CONCUR\_READ\_ONLY. This attribute cannot be specified for an open
> cursor. ... If the specified concurrency is not supported by the data
> source, the driver substitutes a different concurrency and returns SQLSTATE
> 01S02 (Option value changed).

> **SQL\_ATTR\_CURSOR\_SCROLLABLE** (ODBC 3.0) An SQLULEN value that specifies
> the level of support that the application requires. Setting this attribute
> affects subsequent calls to **SQLExecDirect** and **SQLExecute**.
> SQL\_NONSCROLLABLE = Scrollable cursors are not required on the statement
> handle. If the application calls **SQLFetchScroll** on this handle, the only
> valid value of *FetchOrientation* is SQL\_FETCH\_NEXT. This is the default.
> SQL\_SCROLLABLE = Scrollable cursors are required on the statement handle.
> When calling **SQLFetchScroll**, the application may specify any valid value
> of *FetchOrientation*, achieving cursor positioning in modes other than the
> sequential mode.

> **SQL\_ATTR\_CURSOR\_SENSITIVITY** (ODBC 3.0) An SQLULEN value that
> specifies whether cursors on the statement handle make visible the changes
> made to a result set by another cursor. ... SQL\_UNSPECIFIED = It is
> unspecified what the cursor type is and whether cursors on the statement
> handle make visible the changes ... This is the default. SQL\_INSENSITIVE =
> All cursors on the statement handle show the result set without reflecting
> any changes made to it by any other cursor. Insensitive cursors are
> read-only. This corresponds to a static cursor, which has a concurrency that
> is read-only. SQL\_SENSITIVE = All cursors on the statement handle make
> visible all changes made to a result set by another cursor.

> **SQL\_ATTR\_CURSOR\_TYPE** (ODBC 2.0) An SQLULEN value that specifies the
> cursor type: SQL\_CURSOR\_FORWARD\_ONLY = The cursor only scrolls forward.
> SQL\_CURSOR\_STATIC = The data in the result set is static.
> SQL\_CURSOR\_KEYSET\_DRIVEN = The driver saves and uses the keys for the
> number of rows specified in the SQL\_ATTR\_KEYSET\_SIZE statement attribute.
> SQL\_CURSOR\_DYNAMIC = The driver saves and uses only the keys for the rows
> in the rowset. The default value is SQL\_CURSOR\_FORWARD\_ONLY. This
> attribute cannot be specified after the SQL statement has been prepared. If
> the specified cursor type is not supported by the data source, the driver
> substitutes a different cursor type and returns SQLSTATE 01S02 (Option value
> changed). For a mixed or dynamic cursor, the driver substitutes, in order, a
> keyset-driven or static cursor. For a keyset-driven cursor, the driver
> substitutes a static cursor.

> **SQL\_ATTR\_KEYSET\_SIZE** (ODBC 2.0) An SQLULEN that specifies the number
> of rows in the keyset for a keyset-driven cursor. If the keyset size is 0
> (the default), the cursor is fully keyset-driven. If the keyset size is
> greater than 0, the cursor is mixed ... If the specified size exceeds the
> maximum keyset size, the driver substitutes that size and returns SQLSTATE
> 01S02 (Option value changed).

> **SQL\_ATTR\_ROW\_ARRAY\_SIZE** (ODBC 3.0) An SQLULEN value that specifies
> the number of rows returned by each call to **SQLFetch** or
> **SQLFetchScroll**. ... The default value is 1. If the specified rowset size
> exceeds the maximum rowset size supported by the data source, the driver
> substitutes that value and returns SQLSTATE 01S02 (Option value changed).

> **SQL\_ATTR\_ROW\_BIND\_OFFSET\_PTR** (ODBC 3.0) An SQLULEN \* value that
> points to an offset added to pointers to change binding of column data. If
> this field is non-null, the driver dereferences the pointer, adds the
> dereferenced value to each of the deferred fields in the descriptor record
> (SQL\_DESC\_DATA\_PTR, SQL\_DESC\_INDICATOR\_PTR, and
> SQL\_DESC\_OCTET\_LENGTH\_PTR), and uses the new pointer values when binding.
> It is set to null by default. Setting this statement attribute sets the
> SQL\_DESC\_BIND\_OFFSET\_PTR field in the ARD header.

> **SQL\_ATTR\_ROW\_BIND\_TYPE** (ODBC 1.0) An SQLULEN value that sets the
> binding orientation to be used when **SQLFetch** or **SQLFetchScroll** is
> called on the associated statement. Column-wise binding is selected by
> setting the value to SQL\_BIND\_BY\_COLUMN. Row-wise binding is selected by
> setting the value to the length of a structure or an instance of a buffer
> into which result columns will be bound. ... Column-wise binding is the
> default binding orientation for **SQLFetch** and **SQLFetchScroll**.

> **SQL\_ATTR\_ROW\_STATUS\_PTR** (ODBC 3.0) An SQLUSMALLINT \* value that
> points to an array of SQLUSMALLINT values containing row status values after
> a call to **SQLFetch** or **SQLFetchScroll**. The array has as many elements
> as there are rows in the rowset. This statement attribute can be set to a
> null pointer, in which case the driver does not return row status values.
> ... This attribute is mapped by an ODBC *2.x* driver to the *rgbRowStatus*
> array in a call to **SQLExtendedFetch**.

> **SQL\_ATTR\_ROWS\_FETCHED\_PTR** (ODBC 3.0) An SQLULEN \* value that points
> to a buffer in which to return the number of rows fetched after a call to
> **SQLFetch** or **SQLFetchScroll** ... This number includes error rows. ...
> If the call to **SQLFetch** or **SQLFetchScroll** that fills in the buffer
> pointed to by this attribute does not return SQL\_SUCCESS or
> SQL\_SUCCESS\_WITH\_INFO, the contents of the buffer are undefined.

> **SQL\_ATTR\_USE\_BOOKMARKS** (ODBC 2.0) An SQLULEN value that specifies
> whether an application will use bookmarks with a cursor: SQL\_UB\_OFF = Off
> (the default) SQL\_UB\_VARIABLE = An application will use bookmarks with a
> cursor, and the driver will provide variable-length bookmarks if they are
> supported. SQL\_UB\_FIXED is deprecated in ODBC *3.x*. ... To use bookmarks
> with a cursor, the application must specify this attribute with the
> SQL\_UB\_VARIABLE value before opening the cursor.

### SQLGetStmtAttr reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The data returned in *\*ValuePtr* was truncated to be *BufferLength* minus the length of a null-termination character. The length of the untruncated string value is returned in \**StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 24000 | Invalid cursor state | The argument *Attribute* was SQL\_ATTR\_ROW\_NUMBER and the cursor was not open, or the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | *(DM) \*ValuePtr* is a character string, and BufferLength was less than zero, but not equal to SQL\_NTS. |
| HY092 | Invalid attribute/option identifier | The value specified for the argument *Attribute* was not valid for the version of ODBC supported by the driver. |
| HY109 | Invalid cursor position | The *Attribute* argument was SQL\_ATTR\_ROW\_NUMBER and the row had been deleted or could not be fetched. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver, but was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |

Argument and read-only rules (verbatim):

> *ValuePtr* [Output] Pointer to a buffer in which to return the value of the
> attribute specified in *Attribute*.
>
> If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number
> of bytes (excluding the null-termination character for character data)
> available to return in the buffer pointed to by *ValuePtr*.
>
> ... If the value is a SQLULEN value, some drivers may only write the lower
> 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged.
> Therefore, applications should use a buffer of SQLULEN and initialize the
> value to 0 before calling this function.

> The following statement attributes are read-only, so can be retrieved by
> **SQLGetStmtAttr**, but not set by **SQLSetStmtAttr**:
> SQL\_ATTR\_IMP\_PARAM\_DESC, SQL\_ATTR\_IMP\_ROW\_DESC,
> SQL\_ATTR\_ROW\_NUMBER.

Attribute semantics used here are the SQLSetStmtAttr descriptions above:
`SQL_ATTR_CURSOR_TYPE` defaults to `SQL_CURSOR_FORWARD_ONLY`,
`SQL_ATTR_CURSOR_SCROLLABLE` defaults to `SQL_NONSCROLLABLE`,
`SQL_ATTR_CURSOR_SENSITIVITY` defaults to `SQL_UNSPECIFIED`,
`SQL_ATTR_CONCURRENCY` defaults to `SQL_CONCUR_READ_ONLY`,
`SQL_ATTR_ROW_ARRAY_SIZE` defaults to 1, `SQL_ATTR_ROW_BIND_TYPE` defaults to
`SQL_BIND_BY_COLUMN`, `SQL_ATTR_MAX_ROWS` defaults to 0,
`SQL_ATTR_USE_BOOKMARKS` defaults to `SQL_UB_OFF`, and `SQL_ATTR_KEYSET_SIZE`
defaults to 0. `SQL_ATTR_ROW_NUMBER` is the current row (0 before the start or
after the end).

`SQL_ROWSET_SIZE` (ODBC 2.x) is accepted by both functions as the same ARD
header as `SQL_ATTR_ROW_ARRAY_SIZE` (ADR 0010 decision 7).

### SQLGetInfo reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \**StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL\_ODBC\_VER can be returned without an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | (DM) The *InfoType* argument was SQL\_DRIVER\_HSTMT, and the value pointed to by *InfoValuePtr* was not a valid statement handle. (DM) The *InfoType* argument was SQL\_DRIVER\_HDESC, and the value pointed to by *InfoValuePtr* was not a valid descriptor handle. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and *\*InfoValuePtr* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

Argument rules (verbatim):

> *InfoType* [Input] Type of information.
>
> *InfoValuePtr* [Output] Pointer to a buffer in which to return the
> information. Depending on the *InfoType* requested, the information returned
> will be one of the following: a null-terminated character string, an
> SQLUSMALLINT value, an SQLUINTEGER bitmask, an SQLUINTEGER flag, a
> SQLUINTEGER binary value, or a SQLULEN value.
>
> If *InfoValuePtr* is NULL, *StringLengthPtr* will still return the total
> number of bytes (excluding the null-termination character for character
> data) available to return in the buffer pointed to by *InfoValuePtr*.
>
> *BufferLength* [Input] Length of the \**InfoValuePtr* buffer. If the value in
> \*InfoValuePtr* is not a character string or if *InfoValuePtr* is a null
> pointer, the *BufferLength* argument is ignored. The driver assumes that the
> size of \*InfoValuePtr is SQLUSMALLINT or SQLUINTEGER, based on the
> *InfoType*. ...
>
> For all other types of data, the value of *BufferLength* is ignored and the
> driver assumes the size of \**InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER,
> depending on the *InfoType*.

Retrieved cursor-related InfoType entries (verbatim):

> **SQL\_ROW\_UPDATES** (1.0) A character string: "Y" if a keyset-driven or
> mixed cursor maintains row versions or values for all fetched rows and
> therefore can detect any updates that were made to a row by any user since
> the row was last fetched. (This applies only to updates, not to deletions or
> insertions.) The driver can return the SQL\_ROW\_UPDATED flag to the row
> status array when **SQLFetchScroll** is called. Otherwise, "N".

> **SQL\_CURSOR\_COMMIT\_BEHAVIOR** (1.0) An SQLUSMALLINT value that indicates
> how a **COMMIT** operation affects cursors and prepared statements in the
> data source ... SQL\_CB\_DELETE = Close cursors and delete prepared
> statements. ... SQL\_CB\_CLOSE = Close cursors. ... SQL\_CB\_PRESERVE =
> Preserve cursors in the same position as before the **COMMIT** operation.

> **SQL\_CURSOR\_ROLLBACK\_BEHAVIOR** (1.0) An SQLUSMALLINT value that
> indicates how a **ROLLBACK** operation affects cursors and prepared
> statements in the data source: SQL\_CB\_DELETE = ... SQL\_CB\_CLOSE = ...
> SQL\_CB\_PRESERVE = Preserve cursors in the same position as before the
> **ROLLBACK** operation.

> **SQL\_FORWARD\_ONLY\_CURSOR\_ATTRIBUTES1** (3.0) An SQLUINTEGER bitmask
> that describes the attributes of a forward-only cursor that are supported by
> the driver. ... SQL\_CA1\_NEXT SQL\_CA1\_LOCK\_EXCLUSIVE ...

> **SQL\_FORWARD\_ONLY\_CURSOR\_ATTRIBUTES2** (3.0) An SQLUINTEGER bitmask ...
> SQL\_CA2\_READ\_ONLY\_CONCURRENCY SQL\_CA2\_LOCK\_CONCURRENCY ...

> **SQL\_KEYSET\_CURSOR\_ATTRIBUTES1** / **SQL\_KEYSET\_CURSOR\_ATTRIBUTES2**
> / **SQL\_DYNAMIC\_CURSOR\_ATTRIBUTES1** / **SQL\_DYNAMIC\_CURSOR\_ATTRIBUTES2**
> (3.0) SQLUINTEGER bitmasks describing the attributes of a keyset-driven or
> dynamic cursor that are supported by the driver.

The retrieved page text was truncated inside the alphabetical table before the
descriptions of `SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`,
`SQL_FETCH_DIRECTION`, `SQL_STATIC_SENSITIVITY`, and
`SQL_STATIC_CURSOR_ATTRIBUTES1/2`; those names appear only in the page's
information-type lists. Their expected values below come from ADR 0010
section 8, which is the driver's normative choice for a capability-gated
environment.

### SQLFetch reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Comments (verbatim):

> Calls to **SQLFetch** can be mixed with calls to **SQLFetchScroll** but
> cannot be mixed with calls to **SQLExtendedFetch**.

> When the result set is created, the cursor is positioned before the start of
> the result set. **SQLFetch** fetches the next rowset. It is equivalent to
> calling **SQLFetchScroll** with *FetchOrientation* set to SQL\_FETCH\_NEXT.

> If no columns are bound, **SQLFetch** returns no data but does move the block
> cursor forward. The data can still be retrieved by using **SQLGetData**. If
> the cursor is a multirow cursor (that is, the SQL\_ATTR\_ROW\_ARRAY\_SIZE is
> greater than 1), **SQLGetData** can be called only if SQL\_GD\_BLOCK is
> returned when **SQLGetInfo** is called with an *InfoType* of
> SQL\_GETDATA\_EXTENSIONS.

Rows-fetched rule (verbatim):

> The contents of the rows fetched buffer are undefined if **SQLFetch** or
> **SQLFetchScroll** does not return SQL\_SUCCESS or SQL\_SUCCESS\_WITH\_INFO,
> except when SQL\_NO\_DATA is returned, in which case the value in the rows
> fetched buffer is set to 0.

`SQLFetch`'s SQLSTATE table matches `SQLFetchScroll`'s for the states this
spec exercises (`01004`, `01S01`, `24000`, `HY010`); `HY106` is
`SQLFetchScroll`-only. Its `HY010` description includes the mixing rule with
`SQLExtendedFetch`.

## Expected outcomes

The flex column is the host expectation from the reference plus ADR 0010 as
amended by ADR 0041. The capture column records what SQLSRV32 returned, for
the documented deviations. All scenarios are `flex` / `portable`.
`SelectCustomerIds` is `select customer_id from customers order by
customer_id` and returns six rows (1-6); `ROW_NUMBER` values in the assertions
follow the reference's "current row is the first row of the rowset" rule.

**Capability split (ADR 0041).** Every existing scenario below is kept with
its name and its expectation for a sidecar **without**
`supports_live_cursors = 26` (the default/mock behavior): keyset-driven and
dynamic substitute static or forward-only with `01S02`;
`SQL_SENSITIVITY_SENSITIVE` is `HYC00`; a positive keyset size substitutes 0
with `01S02`; `VALUES`/`ROWVER` substitute `LOCK` when `positioned_operations`
(6 + 11) holds and `READ_ONLY` otherwise with `01S02`; keyset/dynamic
`SQLGetInfo` masks are 0; `SQL_STATIC_SENSITIVITY` is 0 and `SQL_ROW_UPDATES`
is `"N"` without positioned updates (with 6 + 11 the merged task
`static-cursor-self-update-detection` sets sensitivity `0x6` and `"Y"`, plus
the lock/sensitivity CA1/CA2 bits); `SQL_ATTR_SIMULATE_CURSOR` is `HYC00`
without 11; bookmarks stay static-only. The existing `PENDING_REPLAY` reasons and the permanent-deviation
list stay valid for no-live sidecars. The only existing-expectation changes
are the four ADR 0041 section 11 no-live corrections ("No-live corrections"
below), applied in implementation Slices 1/3; the scenario rows affected are
marked with that correction. The live-sidecar counterparts are host-only SDK
conformance scenarios in the ADR 0041 section (no capture, no
`REQUIRED_SCENARIOS` or baseline entry).

The existing `set_concurrency_lock` and `set_concurrency_values` rows assume
the default mock capability set (static, no `supports_set_pos`); a no-live
sidecar with 6 + 11 keeps ADR 0010 decision 13's behavior (`LOCK` accepted,
`VALUES`/`ROWVER` substituted with `LOCK` and `01S02`).

### SQLFetchScroll entrypoint (26)

| Scenario | Expected outcome (flex) | Capture (SQLSRV32) |
| --- | --- | --- |
| `fetch_scroll_next_forward_only` | `SQL_SUCCESS`; first row (id 1) | same |
| `fetch_scroll_prior_forward_only` | `SQL_ERROR`/`HY106` (forward-only, non-NEXT) | same |
| `fetch_scroll_static_next` | `SQL_SUCCESS`; first row (id 1) | same |
| `fetch_scroll_static_prior` | `SQL_NO_DATA`; at rowset start 1, PRIOR is before start (no `01S06`) | same |
| `fetch_scroll_static_absolute_zero` | `SQL_NO_DATA` (`ABSOLUTE 0` is before start) | same |
| `fetch_scroll_static_absolute` | `ABSOLUTE 3` -> `SQL_SUCCESS` row 3; `ABSOLUTE 99` -> `SQL_NO_DATA` | same |
| `fetch_scroll_static_absolute_negative` | `ABSOLUTE -2` -> `SQL_SUCCESS` row 5 | same |
| `fetch_scroll_static_relative` | `NEXT` -> 1; `RELATIVE 2` -> 3; `RELATIVE -2` -> 1 | same |
| `fetch_scroll_static_relative_overlap` | rowset 2, start 2, `RELATIVE -2` -> rows from 1 with `SQL_SUCCESS_WITH_INFO`/`01S06`; first bound id 1 | same |
| `fetch_scroll_static_prior_overlap` | rowset 2, start 2, `PRIOR` -> rows from 1 with `01S06`; first bound id 1 | same |
| `fetch_scroll_static_first` | `ABSOLUTE 4` -> row 4; then `FIRST` -> row 1 | same |
| `fetch_scroll_static_last` | rowset 2 over six: `LAST` -> start 5, rows 5-6, rows fetched 2, statuses [SUCCESS, SUCCESS], first bound id 5 | same |
| `fetch_scroll_static_bookmark_off` | `SQL_ERROR`/`HY106` (BOOKMARK with bookmarks off) | same |
| `fetch_scroll_static_resume` | `SQL_ERROR`/`HY106` (RESUME is not a 3.x orientation) | same |
| `fetch_scroll_static_unknown_orientation` | orientation 99 -> `SQL_ERROR`/`HY106` | same |
| `fetch_scroll_before_execute` | `SQL_ERROR`/`HY010` (statement never executed) | same |
| `fetch_scroll_executed_no_result` | `SQL_ERROR`/`24000` (executed, no result set) | same |
| `fetch_scroll_absolute_non_scrollable` | `SQL_ERROR`/`HY106` (non-scrollable cursor, non-NEXT) | same |
| `fetch_scroll_mix_fetch_and_scroll` | `SQLFetch`, `SQLFetchScroll(NEXT)`, `SQLFetch` all `SQL_SUCCESS`; bound ids 1, 2, 3 | same |
| `fetch_scroll_row_number` | rowset 2: after `NEXT` `SQL_ATTR_ROW_NUMBER` = 1 and bound id 1; after `RELATIVE 2` it is 3 and bound id 3 | same |
| `fetch_scroll_get_data_forward_only_rowset_two` | `SQLGetData` on a block rowset of a forward-only cursor -> `SQL_ERROR`/`HY109` (`SQL_GD_BLOCK` advertised; forward-only block rowset stays `HY109`) | same |
| `fetch_scroll_get_data_scrollable_rowset_two` | `SQLGetData` on a scrollable block rowset reads the positioned row (row 1 after `NEXT`) -> `SQL_SUCCESS`, indicator 4, hex `01000000` (ADR decision 15) | same |
| `fetch_scroll_row_array_partial` | rowset 4 over six: first call 4 rows/statuses [S,S,S,S]/fetched 4/bound id 1; second call rows 5-6/statuses [S,S,NOROW,NOROW]/fetched 2/bound id 5 | same |
| `fetch_scroll_rows_fetched_zero_no_data` | rowset 2 over six: three rowsets, then `SQL_NO_DATA` with rows fetched 0 | rows fetched stays 2 (permanent deviation) |
| `fetch_scroll_row_bind_type` | `ROW_BIND_TYPE` get 0, set 0, get 0, set 64, get 64 | same |
| `fetch_scroll_row_bind_offset` | row-wise stride 32, bind offset 4: `customer_id` 1 is written at bound pointer + 4 | same |

### Cursor and rowset attributes (16)

| Scenario | Expected outcome (flex) | Capture (SQLSRV32) |
| --- | --- | --- |
| `set_cursor_type_static` | `SQL_SUCCESS`; reads back `SQL_CURSOR_STATIC` (capability present) | same |
| `set_cursor_type_keyset` | `SQL_SUCCESS_WITH_INFO`/`01S02`; substituted static | `SQL_SUCCESS` (native keyset) |
| `set_cursor_type_dynamic` | `SQL_SUCCESS_WITH_INFO`/`01S02`; substituted static | `SQL_SUCCESS` (native dynamic) |
| `set_cursor_type_invalid` | `SQL_ERROR`/`HY024` | same |
| `set_cursor_scrollable_consistency` | `SCROLLABLE` -> `SQL_SUCCESS` (implies static); `NONSCROLLABLE` -> `SQL_SUCCESS` (implies forward-only); the read-back values are driver-defined and only the returns are asserted | `SQL_SUCCESS`; SQLSRV32 reads `SQL_ATTR_CURSOR_TYPE` back as 1 (keyset-driven) after `SCROLLABLE` and 0 after `NONSCROLLABLE`, so the capture cannot assert flex's static/forward-only values |
| `set_cursor_sensitivity_insensitive` | `SQL_SUCCESS`; `CURSOR_TYPE` = static, `CONCURRENCY` = read-only | `SQL_SUCCESS`; reads back type 3/key value per SQLSRV32 |
| `set_cursor_sensitivity_sensitive` | `SQL_ERROR`/`HYC00` (sensitive unsupported) | `SQL_SUCCESS` (SQLSRV32 accepts it) |
| `set_concurrency_read_only` | `SQL_SUCCESS`; `CURSOR_SENSITIVITY` reads back `SQL_INSENSITIVE` (ADR consistency table) and `CONCURRENCY` reads back read-only | `SQL_SUCCESS`; sensitivity 1, concurrency 1 |
| `set_concurrency_values` | `SQL_SUCCESS_WITH_INFO`/`01S02` (substituted read-only) | `SQL_SUCCESS` (native values) |
| `set_concurrency_lock` | `SQL_SUCCESS_WITH_INFO`/`01S02` (substituted read-only) | `SQL_SUCCESS` (native lock) |
| `set_keyset_size_positive` | `SQL_SUCCESS_WITH_INFO`/`01S02` (substituted 0); `KEYSET_SIZE` reads back 0 | `SQL_SUCCESS_WITH_INFO`/`01S02`; reads back 0 |
| `set_keyset_size_zero` | `SQL_SUCCESS`; `KEYSET_SIZE` reads back 0 | same |
| `set_use_bookmarks_on` | `SQL_SUCCESS`; reads back `SQL_UB_VARIABLE` (2) when the sidecar advertises `supports_bookmarks` (`HYC00` without it) | `SQL_SUCCESS`; reads back 2 |
| `set_use_bookmarks_invalid` | `SQL_ERROR`/`HY024` | same |
| `set_cursor_attr_state_gates` | open cursor: `CURSOR_TYPE`, `CONCURRENCY`, `USE_BOOKMARKS` each `SQL_ERROR`/`24000` | same |
| `set_cursor_type_prepared` | prepared statement: `CURSOR_TYPE` -> `SQL_ERROR`/`HY011` | same |

### Attribute reads and SQLGetInfo (6)

| Scenario | Expected outcome (flex) | Capture (SQLSRV32) |
| --- | --- | --- |
| `get_cursor_attrs_defaults` | type 0, scrollable 0, sensitivity 0, concurrency 1, array size 1, bind type 0, max rows 0, bookmarks 0, keyset size 0 | sensitivity 1; other values match |
| `rows_size_alias` | `SQL_ROWSET_SIZE` and `SQL_ATTR_ROW_ARRAY_SIZE` share one ARD header: 2 then 3 read back through either name; only the call returns are asserted | SQLSRV32 keeps the two separate (array size 1 after rowset 2; rowset size 2 after array size 3) |
| `get_info_scroll_options_and_limits` | `SCROLL_OPTIONS` = 0x11 (forward-only + static); `SCROLL_CONCURRENCY` = 1 (read-only); `FETCH_DIRECTION` = 0x3F (NEXT/FIRST/LAST/PRIOR/ABSOLUTE/RELATIVE), 0xBF (191) when the sidecar advertises bookmarks (`\| SQL_FD_FETCH_BOOKMARK` 0x80), never RESUME (0x40); `STATIC_SENSITIVITY` = 0; `ROW_UPDATES` = "N" | 23; 15; 191; 10517887; three 0xFF bytes |
| `get_info_cursor_attributes_forward_static` | forward A1 = 1, A2 = 0x881; static A1 = 0x20F (7 + `SQL_CA1_POS_POSITION` 0x200, advertised whenever static is supported even without `supports_set_pos`, + `SQL_CA1_BOOKMARK` 0x8; 0x207 without bookmarks; with positioned updates 0x1FCF), A2 = 0x2881 (with positioned updates 0x28E3) | 57345; 3983; 3; 7585780 |
| `get_info_cursor_attributes_keyset_dynamic` | all four masks 0 | keyset 1048143 / 73695; dynamic 3 / 1 |
| `get_info_cursor_behavior` | commit 2 (`SQL_CB_PRESERVE`), rollback 2 | 1 (`SQL_CB_CLOSE`) |

## Replay plan

Policy: every scenario is `flex` / `portable`, so the runner either executes it
against the DLL or records it pending. The replay needs a `DriverApi` method
`fetch_scroll` (the `SQL` prefix is dropped, like the other wrappers); the
cursor-attribute steps use the existing `set_stmt_attr_handle`/
`get_stmt_attr_handle`.

**Capability split (ADR 0041).** This replay plan and its `PENDING_REPLAY`
lists describe the existing scenarios against a sidecar **without**
`supports_live_cursors = 26` (the default/mock sidecar): every existing
`PENDING_REPLAY` reason and the permanent-deviation list stay valid for
no-live sidecars. The ADR 0041 live-sidecar scenarios are host-only SDK
conformance tests in the new section below; they have no SQL Server capture,
add no `PENDING_REPLAY` entry, are not added to `REQUIRED_SCENARIOS` or
`function-baselines.json`, and do not change the replay expectations here.
The only existing-expectation change is the `SQL_CA1_POS_POSITION` correction
to `get_info_cursor_attributes_forward_static` (and the static+LOCK
sensitivity read-back correction in `sqlsetpos.md`), applied in Slices 1/3;
its permanent `PENDING_REPLAY` reason (SQLSRV32's own mask) is unchanged.

### Entrypoint mapping

`SQLFetchScroll` is in `SUPPORTED_CALLS` and maps to
`DriverApi::fetch_scroll`, so these 22 scenarios are golden:

- `fetch_scroll_next_forward_only`, `fetch_scroll_prior_forward_only`,
  `fetch_scroll_static_next`, `fetch_scroll_static_prior`,
  `fetch_scroll_static_absolute_zero`, `fetch_scroll_static_absolute`,
  `fetch_scroll_static_absolute_negative`, `fetch_scroll_static_relative`,
  `fetch_scroll_static_relative_overlap`, `fetch_scroll_static_prior_overlap`,
  `fetch_scroll_static_first`, `fetch_scroll_static_last`,
  `fetch_scroll_static_bookmark_off`, `fetch_scroll_static_resume`,
  `fetch_scroll_static_unknown_orientation`, `fetch_scroll_before_execute`,
  `fetch_scroll_executed_no_result`, `fetch_scroll_absolute_non_scrollable`,
  `fetch_scroll_mix_fetch_and_scroll`, `fetch_scroll_row_number`,
  `fetch_scroll_row_array_partial`, `fetch_scroll_row_bind_offset`.

`fetch_scroll_rows_fetched_zero_no_data` also calls `SQLFetchScroll`, but
`PENDING_REPLAY` is checked before the call mapping, so it keeps its permanent
capture-deviation reason below. `fetch_scroll_get_data_scrollable_rowset_two`
is golden (ADR decision 15).

### PENDING_REPLAY: permanent capture deviations

The captured value is SQLSRV32's behavior, not flex's, so these stay pending
after Phase 9 and are recorded in `docs/archive/deferred.md`. These reasons stay valid
for a no-live sidecar (`supports_live_cursors` absent); ADR 0041 does not
change the no-live expectation of these scenarios:

- `set_cursor_type_keyset`, `set_cursor_type_dynamic` — SQLSRV32 supports the
  native type with `SQL_SUCCESS`; flex substitutes static with `01S02`.
- `set_cursor_scrollable_consistency` — SQLSRV32 reads `SQL_ATTR_CURSOR_TYPE`
  back as 1 (keyset-driven) after `SCROLLABLE` and 0 after `NONSCROLLABLE`;
  flex implies static and forward-only, and the capture cannot assert those
  values.
- `set_cursor_sensitivity_sensitive` — SQLSRV32 accepts the value; flex returns
  `HYC00` because sensitive cursors are out of scope.
- `set_concurrency_values`, `set_concurrency_lock` — SQLSRV32 supports the
  native concurrency; flex substitutes read-only with `01S02`.
- `rows_size_alias` — SQLSRV32 keeps `SQL_ROWSET_SIZE` and
  `SQL_ATTR_ROW_ARRAY_SIZE` separate; flex aliases them (ADR 0010 decision 7),
  and the capture cannot assert the alias values.
- `get_cursor_attrs_defaults` — the capture's default
  `SQL_ATTR_CURSOR_SENSITIVITY` is 1 (`SQL_INSENSITIVE`); the reference's
  default is 0 (`SQL_UNSPECIFIED`).
- `get_info_scroll_options_and_limits`,
  `get_info_cursor_attributes_forward_static`,
  `get_info_cursor_attributes_keyset_dynamic`, `get_info_cursor_behavior` —
  SQLSRV32 reports its own capabilities; flex reports the connected sidecar's
  capability-gated values (ADR 0010 section 8).
- `fetch_scroll_rows_fetched_zero_no_data` — SQLSRV32 leaves the rows-fetched
  buffer at 2 on `SQL_NO_DATA`; the reference says 0.

### Replayed green after the Phase 9 implementation (golden set)

The capture agrees with flex and the Phase 9 implementation has landed; these
scenarios are in the expected replayable set (no-live sidecar expectations;
unchanged by ADR 0041):

- `set_cursor_type_static` — the host accepts `SQL_CURSOR_STATIC` with static
  support and reads the type back; the capture agrees.
- `set_cursor_sensitivity_insensitive` — the host accepts
  `SQL_SENSITIVITY_INSENSITIVE` with static support and implies the static
  type (the scenario starts from the default read-only concurrency), and reads
  back type 3 and concurrency 1; the capture agrees.
- `set_concurrency_read_only` — the host reads the implied sensitivity back as
  1 (`SQL_INSENSITIVE`); the capture agrees.
- `set_keyset_size_positive`, `set_keyset_size_zero` — `SQL_ATTR_KEYSET_SIZE`
  is host-owned: 0 is accepted and a positive value substitutes the effective
  0 with `01S02`, reading back 0; the capture agrees.

### Replayed green today (golden set)

- `fetch_scroll_row_bind_type` — `SQL_ATTR_ROW_BIND_TYPE` already accepts a
  positive row stride; the capture and the host both round-trip 0 and 64.
- `fetch_scroll_get_data_forward_only_rowset_two` — the capture and the host
  both return `SQL_ERROR`/`HY109` for block `SQLGetData` on a forward-only
  rowset (`SQL_GD_BLOCK` advertised; the forward-only rule is unchanged).
- `fetch_scroll_get_data_scrollable_rowset_two` — the capture and the host
  both return `SQL_SUCCESS` with indicator 4 and hex `01000000` for block
  `SQLGetData` on a scrollable rowset, reading the positioned row (ADR
  decision 15).
- `set_cursor_type_invalid` — `HY024` on both.
- `set_use_bookmarks_invalid` — `HY024` on both.
- `set_cursor_attr_state_gates` — `24000` for all three open-cursor sets.
- `set_cursor_type_prepared` — `HY011` on the prepared statement.

Their names are added to the expected replayable set in
`test-harness/src/function_baseline_replay.rs`.

## Deviations to record in `docs/archive/deferred.md`

1. `get_cursor_attrs_defaults`: SQLSRV32's default
   `SQL_ATTR_CURSOR_SENSITIVITY` is 1; the reference says
   `SQL_UNSPECIFIED` (0). Host follows the reference. `PENDING_REPLAY`
   permanent.
2. `fetch_scroll_rows_fetched_zero_no_data`: SQLSRV32 leaves the rows-fetched
   buffer at 2 on `SQL_NO_DATA`; the reference says it is set to 0.
   `PENDING_REPLAY` permanent.
3. `set_cursor_type_keyset` / `set_cursor_type_dynamic`,
   `set_concurrency_values` / `set_concurrency_lock`,
   `set_cursor_scrollable_consistency`, `set_cursor_sensitivity_sensitive`:
   SQLSRV32 natively supports keyset and dynamic cursors, updatable
   concurrency, and both sensitivity values; flex is capability-limited to an
   insensitive static cursor and returns `01S02`/`HYC00` as ADR 0010 requires.
   `PENDING_REPLAY` permanent; the scrollable-consistency capture cannot assert
   flex's implied type values. Bookmarks are no longer permanently unasserted:
   decision 12 accepts them on a capable sidecar, and the bookmark capture
   deviations are recorded in the bookmark section's replay plan.
4. `rows_size_alias`: SQLSRV32 keeps `SQL_ROWSET_SIZE` and
   `SQL_ATTR_ROW_ARRAY_SIZE` separate; ADR 0010 decision 7 aliases them.
   `PENDING_REPLAY` permanent; the capture cannot assert the alias values.
5. `get_info_*`: the SQL Server values are that driver's capabilities
   (scroll options 23, concurrency 15, fetch direction 191, static sensitivity
   10517887, keyset/dynamic masks nonzero, commit/rollback 1); flex reports
   the capability-gated values in ADR 0010 section 8 as amended by ADR 0041
   section 7. `PENDING_REPLAY` permanent.
6. `SQL_ATTR_CONCURRENCY` substitution: the reference orders
   `VALUES` -> `ROWVER` and `LOCK` -> `ROWVER`/`VALUES` when the requested
   concurrency is unsupported, while ADR 0010 substitutes read-only because
   flex supports neither. ADR 0041 section 2 amends the fallback chain for a
   no-live sidecar: `LOCK` when 6 + 11, else `READ_ONLY`, with `01S02`;
   `ROWVER`/`VALUES` substitute `LOCK` when 6 + 11 (unchanged from ADR 0010
   decision 13), else `READ_ONLY`. With `supports_live_cursors = 26` and
   6 + 11, `ROWVER`/`VALUES` are accepted natively. The deviation from the
   reference's partner-first order remains open in `docs/archive/deferred.md`; the
   no-live expected values above are unchanged.

## Coverage gaps (host-only, no capture)

- `supports_static_cursor = false` (ADR 0010 decisions 1-2): no SQL Server
  capture can produce a sidecar that does not advertise static cursors.
  Deferred host-only coverage in `docs/archive/deferred.md`; do not invent a capture.
- The bound `customer_id` read-back pins the first row of each rowset. For a
  rowset above 1 the capture helper records one column-wise buffer, so the
  remaining rows are asserted by `rowsFetched`/`rowStatus`, not by id.

---

## ADR 0041 live cursors, optimistic concurrency, and SQL_ATTR_SIMULATE_CURSOR (capability-gated, NOT YET IMPLEMENTED)

> **Status: NOT YET IMPLEMENTED — implementation follow-up (ADR 0041 section
> 10, Slices 1-4).** This section specifies the capability-gated behavior
> decided by ADR 0041. No host, proto, mock, sample, or test behavior is
> implemented by this spec change. The scenarios below are host-only SDK
> conformance scenarios: no SQL Server capture, no `ScenarioDefinition`, no
> `REQUIRED_SCENARIOS` entry, no `function-baselines.json` or
> `query-baselines.json` change, and no new or changed `PENDING_REPLAY` entry.
> The ADR 0041 amendment is: ADR 0010 decisions 1, 2, 3, 5, 8, 10, and 13 are
> amended, and ADR 0012's `SQL_ATTR_SIMULATE_CURSOR` pass-through is removed
> (the attribute becomes host-owned). The capability is absent until Slices
> 1-2 land; the no-live sidecar behavior of the existing scenarios above is
> unchanged except the four corrections in "No-live corrections" below.

### Capability negotiation

- `HelloRequest.supports_live_cursors = 19` (the host can send the new
  execute, fetch, and set-pos fields) and
  `HelloResponse.supports_live_cursors = 26` (the sidecar serves them).
- `positioned_operations = supports_static_cursor && supports_set_pos`
  (bits 6 and 11), the existing LOCK gate. A sidecar advertising
  `supports_set_pos` without `supports_static_cursor` has no positioned
  operations (`SQLSetPos` on a forward-only cursor is `HY109`) and stays
  read-only.
- **26 requires 6.** A sidecar that advertises 26 without
  `supports_static_cursor = 6` is treated as not live-capable; all no-live
  behavior applies.
- **Sidecar contract when 26 is set:** (1) advertise `supports_static_cursor =
  6`; (2) serve keyset-driven (including mixed via `keyset_size > 0`) and
  dynamic cursors for every result set it materializes, honoring `cursor` and
  `keyset_size` on execute and the `FetchRequest` anchor fields, with no
  per-result-set cursor-type substitution (a resource failure is
  `HY001`/`HY000`, below); (3) assign every row of every scrollable cursor
  (static included) an opaque non-empty `Row.key` and `Row.version` and report
  `Row.change` on every row returned from a live cursor; (4) honor the
  conditional `SetPosRequest` fields (`row_key`, `row_number` fallback,
  `concurrency`, `expected_version`, `expected_values`) on every cursor type
  when `positioned_operations` holds, return the updated row as a one-row
  `Page` on `SQL_UPDATE`, and report an optimistic conflict as
  `OperationStatus::SUCCESS_WITH_INFO`, `success = true`,
  `sql_state = "01001"`, `affected_rows = 0`; (5) when it advertises 26
  without `positioned_operations`, serve live cursors read-only:
  `SQLSetPos` `REFRESH`/`UPDATE`/`DELETE` stays `HYC00` and the host
  substitutes updatable concurrencies with `SQL_CONCUR_READ_ONLY` (`01S02`).
- **Without 26.** Keyset/dynamic substitute static or forward-only with
  `01S02`; `SQL_SENSITIVITY_SENSITIVE` is `HYC00`; positive keyset sizes
  substitute 0 with `01S02`; concurrency substitution follows ADR 0010
  decision 13; the host never sends a new field. The section 11 corrections
  apply to no-live sidecars too.
- The wire changes are additive (no `PROTOCOL_VERSION` bump, no new envelope
  entry, no new attribute id): `Row.key = 3`, `Row.version = 4`,
  `Row.change = 5`; `ExecuteRequest.cursor = 8`/`keyset_size = 9`;
  `ExecDirectRequest.cursor = 9`/`keyset_size = 10`; `FetchRequest.anchor_key
  = 8`/`anchor = 9`/`offset = 10`; `SetPosRequest.row_key = 7`/`concurrency
  = 8`/`expected_version = 9`/`expected_values = 10`. The host sends every new
  field only to a sidecar that advertised 26 (and `supports_set_pos = 11`
  where conditional); a sidecar without 26 never receives one.

### No-live corrections (ADR 0041 section 11, applied in implementation Slices 1/3)

These host-side corrections apply regardless of `supports_live_cursors = 26`.
Existing tests and spec expectations that change are updated in Slices 1 and
3 (including phase-5 `sql-attributes.md` and phase-11
`server-sdk-router.md` expectations); within this spec the only existing
expected-outcome row changed is `get_info_cursor_attributes_forward_static`
(`SQL_CA1_POS_POSITION`, corrected above).

1. A static cursor with `SQL_CONCUR_LOCK` reads back
   `SQL_SENSITIVITY_UNSPECIFIED`, not `INSENSITIVE`, where the sidecar keeps
   LOCK (static + 6 + 11, or live + 11). Incapable sidecars keep `INSENSITIVE`
   on the read-only substitute (`SQL_CONCUR_READ_ONLY` with `01S02`).
2. `SQL_ATTR_CURSOR_SENSITIVITY = INSENSITIVE` sets concurrency to
   `SQL_CONCUR_READ_ONLY` (it previously left a prior LOCK in place, an
   invalid insensitive/updatable pair).
3. `SQL_ATTR_CURSOR_SCROLLABLE = SCROLLABLE` from forward-only picks
   `DYNAMIC` if sensitivity is `SENSITIVE` else `STATIC`, and no longer forces
   `INSENSITIVE` over an updatable concurrency.
4. `SQL_STATIC_CURSOR_ATTRIBUTES1` includes `SQL_CA1_POS_POSITION` whenever
   static is supported (6), even without `supports_set_pos` (the host-local
   `SQL_POSITION` works without 11); the standard `POS_UPDATE`/`POS_DELETE`/
   `POS_REFRESH`/`LOCK_NO_CHANGE`/`LOCK_EXCLUSIVE`/`LOCK_UNLOCK` bits require
   6 + 11.
5. A sidecar advertising 6 + 11 gets the host-owned
   `SQL_ATTR_SIMULATE_CURSOR` behavior (below: UNIQUE `SQL_SUCCESS`, relaxed
   levels `SQL_SUCCESS_WITH_INFO`/`01S02` with UNIQUE read-back) instead of
   the forwarded `HYC00`.

Everything else for a no-live sidecar is unchanged: keyset/dynamic substitute
static or forward-only (`01S02`); `SENSITIVE` is `HYC00`; positive keyset
sizes substitute 0 (`01S02`); `ROWVER`/`VALUES` substitute `LOCK` (6 + 11) or
`READ_ONLY` (`01S02`); keyset/dynamic `SQLGetInfo` masks stay 0;
`SQL_STATIC_SENSITIVITY` stays 0 and `SQL_ROW_UPDATES` stays `"N"` without
positioned updates (with static + 11 the merged task reports sensitivity `0x6`
and `"Y"`); bookmarks stay static-only.

### Attribute consistency (ADR 0041 section 2)

The host's effective cursor model gains `KeysetDriven` and `Dynamic` (mixed is
`KeysetDriven` with an effective keyset size greater than 0; the reference has
no `SQL_CURSOR_MIXED` value — mixed is requested as `SQL_ATTR_CURSOR_TYPE =
SQL_CURSOR_KEYSET_DRIVEN` with `SQL_ATTR_KEYSET_SIZE > 0`).

Two mechanisms are distinct:

- An **implied change** updates the stored (requested) attribute state, reads
  back immediately, and **persists across cursor close** (it is the
  application's attribute state, not a substitute); no warning.
- A **substitution** replaces an unsupported value with a supported one with
  `SQL_SUCCESS_WITH_INFO`/`01S02`; the substitute is valid until the cursor
  closes and the previous requested value is restored then. Only `01S02`
  substitutes restore on close.

`SQL_ATTR_CURSOR_TYPE`:

| Requested | Live-capable sidecar (26) | No live capability |
|---|---|---|
| `SQL_CURSOR_FORWARD_ONLY` | forward-only, non-scrollable; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` | same |
| `SQL_CURSOR_STATIC` | static (requires 6), scrollable; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` | same (requires 6) |
| `SQL_CURSOR_KEYSET_DRIVEN` | keyset-driven (mixed if keyset size > 0), scrollable; sensitivity `UNSPECIFIED` | static if 6 else forward-only, `01S02` |
| `SQL_CURSOR_DYNAMIC` | dynamic, scrollable; sensitivity `SENSITIVE` if concurrency is not read-only else `UNSPECIFIED` | static if 6 else forward-only, `01S02` |

Implied-change rules (last set wins; no warning):

| Set | Implied changes |
|---|---|
| `CURSOR_SENSITIVITY = INSENSITIVE` (requires 6; else `HYC00`) | type `STATIC`; concurrency `READ_ONLY`; sensitivity `INSENSITIVE` |
| `CURSOR_SENSITIVITY = SENSITIVE` (requires 26 + 6 + 11; else `HYC00`) | type `DYNAMIC`; concurrency `LOCK` if it was `READ_ONLY`; sensitivity `SENSITIVE` |
| `CURSOR_SENSITIVITY = UNSPECIFIED` | sensitivity `UNSPECIFIED` only |
| `CURSOR_TYPE = FORWARD_ONLY` | scrollable `NONSCROLLABLE`; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` |
| `CURSOR_TYPE = STATIC` | scrollable `SCROLLABLE`; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` |
| `CURSOR_TYPE = KEYSET_DRIVEN` | scrollable `SCROLLABLE`; sensitivity `UNSPECIFIED` |
| `CURSOR_TYPE = DYNAMIC` | scrollable `SCROLLABLE`; sensitivity `SENSITIVE` if updatable else `UNSPECIFIED` |
| `CURSOR_SCROLLABLE = NONSCROLLABLE` | type `FORWARD_ONLY`; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` |
| `CURSOR_SCROLLABLE = SCROLLABLE` (requires 6; else `HYC00`) | from forward-only: type `DYNAMIC` if sensitivity is `SENSITIVE` else `STATIC`; already scrollable: unchanged |
| `CONCURRENCY = READ_ONLY` | sensitivity `INSENSITIVE` for forward-only/static; `UNSPECIFIED` for keyset/dynamic |
| effective concurrency `LOCK`/`ROWVER`/`VALUES` | sensitivity `SENSITIVE` for dynamic; `UNSPECIFIED` for forward-only/static/keyset |

No set sequence can leave an insensitive cursor updatable or a sensitive
cursor read-only: `SENSITIVE` implies an updatable concurrency and `DYNAMIC`;
setting `STATIC`/`FORWARD_ONLY` afterwards moves sensitivity to `UNSPECIFIED`;
setting `READ_ONLY` moves a dynamic cursor to `UNSPECIFIED`.

Sensitivity matrix (effective read-back):

| Cursor type | `READ_ONLY` | `LOCK` | `ROWVER` | `VALUES` |
|---|---|---|---|---|
| forward-only | `INSENSITIVE` | not kept: at prepare/execute type becomes static (`01S02`) or concurrency becomes read-only | same | same |
| static | `INSENSITIVE` | `UNSPECIFIED` | `UNSPECIFIED` | `UNSPECIFIED` |
| keyset-driven / mixed | `UNSPECIFIED` | `UNSPECIFIED` | `UNSPECIFIED` | `UNSPECIFIED` |
| dynamic | `UNSPECIFIED` | `SENSITIVE` | `SENSITIVE` | `SENSITIVE` |

Never `INSENSITIVE` with an updatable concurrency. Read-only keyset-driven,
mixed, and dynamic cursors read back `UNSPECIFIED`, not `INSENSITIVE`: the
reference's consistency table says `READ_ONLY` implies `INSENSITIVE`, but its
`SQL_INSENSITIVE` definition ("without reflecting any changes made to it by
any other cursor") conflicts with live keyset/dynamic cursors. Recorded as a
documented reference conflict (below).

Setting an updatable concurrency while the effective type is forward-only
leaves the type forward-only at set time; at `SQLPrepare` or `SQLExecDirect`
the driver changes the effective type to static (requires 6) and warns
`01S02` from that call (a substitution, restored on close). Without 6 it
substitutes the concurrency to `READ_ONLY` and sensitivity to `INSENSITIVE`
with `01S02` from the same call. The host resolves the effective type at
prepare and execute. State gates are unchanged: setting
`SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_SIMULATE_CURSOR`, or
`SQL_ATTR_USE_BOOKMARKS` on an open cursor is `24000`, on a prepared statement
`HY011`, both before the value check. Unknown concurrency/sensitivity/type
values are `HY024`; `SQL_ATTR_CURSOR_SCROLLABLE` other values `HY024`;
`SENSITIVE` without 26 + 6 + 11 and `INSENSITIVE` without 6 are `HYC00`.

### Concurrency (ADR 0041 section 2)

- `SQL_CONCUR_READ_ONLY`: stored; implied sensitivity as above.
- `SQL_CONCUR_LOCK`: accepted when `positioned_operations` (6 + 11) on any
  cursor type (static, keyset, dynamic); otherwise substitutes read-only with
  `01S02` (restored on close). Sensitivity `SENSITIVE` for dynamic, else
  `UNSPECIFIED`; never `INSENSITIVE` (corrects ADR 0010 decision 13).
- `SQL_CONCUR_ROWVER` / `SQL_CONCUR_VALUES`: accepted natively when
  26 + `positioned_operations`; otherwise the driver-defined fallback chain
  applies: without 26, substitute `LOCK` with `01S02` when
  `positioned_operations`, else substitute `READ_ONLY` with `01S02`; with 26
  but without `positioned_operations`, substitute `READ_ONLY` with `01S02`.
  The requested value is restored on close. Sensitivity `SENSITIVE` for
  dynamic, else `UNSPECIFIED`.
- Unknown value `HY024`; open cursor `24000`; prepared `HY011` (unchanged).

### SQL_ATTR_KEYSET_SIZE (ADR 0041 section 2)

- Without 26: unchanged (0 accepted; a positive value stores the request,
  substitutes the effective 0 with `01S02`; a negative value is `HY024`).
- With 26: 0 is accepted (fully keyset-driven); a value in
  `1..=MAX_KEYSET_SIZE` (`MAX_KEYSET_SIZE = 65_535`) is accepted and read
  back; any value above 65_535, including the all-ones `SQLULEN` bit pattern,
  substitutes 65_535 with `01S02` (restored on close). Under 26 the host reads
  the `SQLULEN` value unsigned, so the all-ones pattern is above the maximum,
  not a negative `HY024`; the signed negative check stays without 26.
- An open cursor keeps the keyset size it was installed with: both the 0 and
  the positive branch guard on the open cursor (today's 0 branch stores the
  effective 0 while a cursor is open — corrected in Slice 1); the request
  applies to the next cursor and is restored on close. The set on an open
  cursor returns `SQL_SUCCESS_WITH_INFO`/`01S02` with the installed value
  still read back.
- `SQLFetch`, `SQLFetchScroll`, and `SQLExtendedFetch` return
  `SQL_ERROR`/`HY107` when the effective cursor type is keyset-driven, the
  effective keyset size is greater than 0, and it is less than the rowset
  size.
- The attribute is stored and read back for static/dynamic cursors and has no
  wire effect there.

### SQL_ATTR_SIMULATE_CURSOR (host-owned, ADR 0041 section 6)

`SQL_ATTR_SIMULATE_CURSOR` becomes host-owned (ADR 0012's pass-through list
loses it; it joins `StatementAttributes::owns()`). State gates are unchanged:
open cursor `24000`, prepared `HY011`, both before the value check. Values are
`SQL_SC_NON_UNIQUE` (0), `SQL_SC_TRY_UNIQUE` (1), and `SQL_SC_UNIQUE` (2, the
default); any other value is `HY024`.

This driver executes no positioned SQL statements (`WHERE CURRENT OF`); its
positioned update/delete path is `SQLSetPos`, applied natively by row identity,
and it treats `SQLSetPos`-native positioned operations as the reference's
"native support for positioned update and delete statements" condition (a
driver-defined equivalence). The capability gate is `positioned_operations`
(6 + 11), the same gate as `SQL_CONCUR_LOCK`:

- **With `positioned_operations`:** `SQL_SC_UNIQUE` succeeds as-is
  (`SQL_SUCCESS`, read back `SQL_SC_UNIQUE`); `SQL_SC_TRY_UNIQUE` or
  `SQL_SC_NON_UNIQUE` returns `SQL_SUCCESS_WITH_INFO`/`01S02` and substitutes
  `SQL_SC_UNIQUE` (read back `SQL_SC_UNIQUE`), restored on cursor close.
- **Without `positioned_operations`:** any set is `SQL_ERROR`/`HYC00`
  (today's behavior).
- `SQL_CA2_SIMULATE_UNIQUE`, `SQL_CA2_SIMULATE_TRY_UNIQUE`, and
  `SQL_CA2_SIMULATE_NON_UNIQUE` stay clear (the driver never simulates
  positioned statements).
- A no-live sidecar advertising 6 + 11 changes from the forwarded `HYC00` to
  the host-owned behavior above (section 11); sidecars without 11 are
  unchanged.

### Live fetch semantics (ADR 0041 sections 3, 4, 8)

- **Anchors.** `AFTER` returns the next up-to-`max_rows` rows strictly after
  `anchor_key` in the current result order (an empty anchor starts at the
  first row; holes occupy positions for keyset/mixed; deleted rows are absent
  for dynamic). `BEFORE` returns the up-to-`max_rows` rows immediately before
  `anchor_key`, in result order (an empty anchor starts at the last row).
  `FIRST`/`LAST` return the first rowset or the last complete rowset (the
  reference's `LastResultRow - RowsetSize + 1`); a result shorter than one
  rowset starts at row 1.
  `ABSOLUTE` with `start_row > 0` selects that 1-based row (holes count for
  keyset); `offset < 0` selects the `|offset|`-th row from the end;
  `SQL_FETCH_ABSOLUTE 0` is host-local before-start (unchanged). `RELATIVE`
  moves `offset` rows from the row identified by `anchor_key`; offset 0
  refetches the rowset starting at the anchor row. Static cursors keep the
  existing `start_row`/`bookmark` fetch path.
- **Anchor key per orientation.** The host sets `anchor_key` to the key of a
  row in its buffered page: `AFTER` sends the last row's key (empty before the
  first fetch, which starts at the first row); `BEFORE` and `RELATIVE` send
  the first row's key (empty before the first fetch: `BEFORE` starts at the
  last row, `RELATIVE` from the first row). `FIRST`, `LAST`, and `ABSOLUTE`
  send no anchor key; `ABSOLUTE` uses `start_row` or a negative `offset`.
- **Keyset holes.** A keyset/mixed key whose row no longer exists or whose key
  values changed is a hole: returned with `change = ROW_CHANGE_DELETED`, empty
  cells, and its key, keeping its position; the status is `SQL_ROW_DELETED`,
  `SQLGetData` on it is `HY109`, and it counts toward rows fetched. Own
  deletes keep the key and are reported this way (`SQL_SS_UPDATES` and
  `SQL_SS_DELETIONS`).
- **Dynamic absent rows.** Deleted rows are absent; `ROW_CHANGE_DELETED` is
  never returned for a dynamic row.
- **Mixed window.** Inside the keyset window the keyset rules apply (holes,
  `UPDATED`, `DELETED`); outside it the dynamic rules apply (absent rows, no
  holes, `UPDATED` for changed values, no `DELETED`). Requesting a position
  outside the current mixed keyset window re-anchors dynamically and builds a
  new keyset window at the requested position.
- **Dynamic/mixed `ABSOLUTE` is not atomic:** the sidecar resolves it as
  fetch-first then relative, as the reference allows. Positions are exact only
  inside the current keyset window (mixed); `first_row`/`row_count` are
  reported `0` (unknown) outside it, and the host treats an unknown position
  as `SQL_ATTR_ROW_NUMBER` 0. For a full keyset both are exact.
- **Absent dynamic anchor.** When the anchor row was deleted, the sidecar
  resolves it by its former order position (from the key or retained ordered
  keys): `offset >= 0` starts at the first row after it (offset 0 included),
  `offset < 0` starts at the last row before it; past either end is an empty
  page.
- **Unknown anchor key.** An anchor key not in the retained current/last
  delivered rowset is a protocol error: `SQL_ERROR`/`HY000`.
- **Live bookmarks.** Bookmarks stay static-only; live cursors behave like
  forward-only: column 0 fetch writes `SQL_NULL_DATA`, `SQL_FETCH_BOOKMARK` is
  `HY106`, `Row.bookmark` is 0, `SQL_CA1_BOOKMARK` stays clear, and
  `SQL_BOOKMARK_PERSISTENCE` is 0.
- **`SQL_ATTR_MAX_ROWS`.** `row_limit` is sent at execute and caps every
  cursor type; dynamic and mixed re-evaluation considers only the first
  `row_limit` rows of the underlying order, so membership never exceeds the
  limit.

### Change detection and status mapping (ADR 0041 section 4)

For each row of a fetched rowset the host maps `Row.change`:

| `Row.change` | Row status | Bound buffers / `SQLGetData` |
|---|---|---|
| `UNSPECIFIED` (or absent) | `SQL_ROW_SUCCESS`, or `SQL_ROW_SUCCESS_WITH_INFO` on a bound-conversion warning | written as today |
| `ROW_CHANGE_UPDATED` | `SQL_ROW_UPDATED` | written with the current cells |
| `ROW_CHANGE_DELETED` | `SQL_ROW_DELETED` | not written; `SQLGetData` is `HY109`; counts toward rows fetched |
| `ROW_CHANGE_ADDED` | `SQL_ROW_ADDED` | written with the current cells |
| conversion/fetch failure | `SQL_ROW_ERROR` | existing warning/error diagnostics |

- **Keyset/mixed:** a key whose current version differs from the version last
  delivered for that key is `UPDATED` with the current cells and version; a
  matching version is `UNSPECIFIED`. The baseline at keyset creation is the
  version at creation, so an update between open and the first fetch is
  reported `UPDATED` on first fetch (driver-defined choice: the reference
  defines `SQL_ROW_UPDATED` relative to the last fetch, not a never-fetched
  row). Own updates and deletes through `SQLSetPos` change the underlying row
  while the keyset keeps the key, so a later fetch reports `UPDATED` or
  `DELETED` (own changes detected).
- **Dynamic:** a returned row whose key was previously delivered with a
  different version is `UPDATED`; a row not previously delivered is
  `UNSPECIFIED`/`SQL_ROW_SUCCESS` (the reference does not report another
  cursor's insert as `SQL_ROW_ADDED`). Deleted rows are absent.
- **`SQL_ROW_ADDED`:** reserved for an own insert through `SQLSetPos SQL_ADD`
  or `SQLBulkOperations` (ADR 0040). The reference conflicts on this status
  (the keyset-driven page says a keyset cursor returns `SQL_ROW_ADDED` for
  rows it detects as inserted, while the `SQLFetch` footnote says only
  `SQLBulkOperations` returns it); the fetch status for own inserts is
  deferred to ADR 0040's implementation and recorded as a reference conflict.
- A hole with status `SQL_ROW_DELETED` that a later `SQLSetPos` targets is
  `HY109` and its status becomes `SQL_ROW_ERROR`. The existing per-row
  diagnostic rules (`01S01` first record for `SQLExtendedFetch`,
  `SQL_SUCCESS_WITH_INFO` when a row warns or errors) are unchanged. Static
  own-change status detection is implemented by the merged task
  `static-cursor-self-update-detection`: a static fetch reports
  `SQL_ROW_UPDATED` for the cursor's own positioned update (current cells
  written) and `SQL_ROW_DELETED` for its own delete (buffer untouched,
  `SQLGetData` `HY109`, counts toward rows fetched); a conversion warning or
  error keeps `SUCCESS_WITH_INFO`/`ERROR`; `SQL_ROW_ADDED` stays call-status
  only because inserted rows do not join the snapshot (ADR 0040). See
  `static-cursor-self-update-detection.md`.

### Optimistic concurrency via SQLSetPos (ADR 0041 section 5)

The validation order of ADR 0010 decision 13 is kept, with the merged task
`static-cursor-self-update-detection` amendments: state `HY010`; unknown
operation/lock `HY092`; `SQL_ADD` `HYC00` without bulk write (ADR 0040);
`SQL_LOCK_EXCLUSIVE`/`UNLOCK` are valid when `supports_set_pos` is advertised
and `HYC00` without it; forward-only `HY109`; no positioned rowset `24000`;
`RowNumber = 0` `HY109` (`SQL_POSITION`) or `HYC00` (other operations);
`RowNumber` past the rowset `HY107`; deleted/unfetched target `HY109`;
`UPDATE`/`DELETE` at read-only `HY092`; REFRESH/UPDATE/DELETE or a
non-`SQL_LOCK_NO_CHANGE` lock without `supports_set_pos` `HYC00`; no updatable
column `21S02`; per-column length/indicator `HY090`/`HYC00`. Multirow
`RowNumber = 0` and `SQL_ADD` remain ADR 0040's scope.

- **Addressing.** `SQL_POSITION` with `SQL_LOCK_NO_CHANGE` stays host-local;
  with `SQL_LOCK_EXCLUSIVE` or `SQL_LOCK_UNLOCK` it sends `SetPosRequest` when
  the sidecar advertises 11. `SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE`
  send `SetPosRequest` when the sidecar advertises 11 (static
  or live). The host addresses the target row by its 1-based rowset position
  (`RowNumber`): static sends `row_number` = absolute snapshot row; live sends
  `row_key` when the target row is in the buffered page, else `row_number`
  resolved by the sidecar. Expected version/values come from the target row of
  the buffered page when present, else the sidecar's last-delivered record for
  that row in the current rowset; the host keeps no rowset map.
- **`SQL_CONCUR_LOCK`:** the request carries `concurrency = UNSPECIFIED` and no
  expected fields; the sidecar locks the row and applies the operation
  unconditionally. A row that is gone or a keyset hole is `HY109`; a lock
  failure is `42000`; the row status becomes `SQL_ROW_ERROR`.
- **`SQL_CONCUR_ROWVER`** (requires 26 + 6 + 11): `concurrency = ROWVER` and
  `expected_version` = the `Row.version` last delivered for the target row.
  The sidecar compares it with the current row's version in the same
  operation; a mismatch or a missing row performs no change and replies
  `SUCCESS_WITH_INFO`/`01001`/`affected_rows = 0`. For a static cursor the
  expected version is the snapshot row's version and the sidecar compares it
  with the underlying row's current version; the snapshot's cached version and
  cells are updated by `SQL_REFRESH`.
- **`SQL_CONCUR_VALUES`** (requires 26 + 6 + 11): `concurrency = VALUES` and
  `expected_values` = every result column's cell from the last delivered row
  (the values last delivered to the application, not the application's
  modified bound buffers). Comparison is driver-defined in the typed `Value`
  representation: NULL equals NULL; integer and bit by value; decimal by
  numeric value (`1.0` equals `1.00`); approximate by IEEE-754 bit pattern;
  text, binary, and timestamp by exact bytes (trailing spaces significant).
  Any mismatch or a missing row performs no change and replies
  `SUCCESS_WITH_INFO`/`01001`/`affected_rows = 0`.
- **Oversize request.** If the encoded request would exceed `MAX_MESSAGE_SIZE`,
  the host returns `SQL_ERROR`/`HY000` without sending (the existing
  host-built oversize rule), leaving the session usable.
- **`01001` conflict.** The host returns `SQL_SUCCESS_WITH_INFO` with
  `01001`, sets the target row's status to `SQL_ROW_ERROR`, sets
  `SQL_DIAG_ROW_NUMBER`, and leaves the buffered row and the sidecar row
  unchanged.
- **Live `SQL_UPDATE`.** The reply carries a one-row `Page` with the updated
  row (new cells, key, and version); the host splices that row into the target
  row's slot of the buffered page (`replace_rowset_row`) so a following
  `SQL_CONCUR_ROWVER`/`VALUES` operation uses the fresh token, leaving the
  page metadata (`first_row`/`row_count`/`has_more`) and the current position
  unchanged. Installing the fresh token after `SQL_UPDATE` is driver-defined
  (the reference says `SQLFetchScroll` updates optimistic values on each
  fetch/refetch and `SQL_REFRESH` might update them). A static-only reply
  keeps the existing shape (`affected_rows = 1`, no page). On success the row
  status is `SQL_ROW_UPDATED`; on `SQL_DELETE` it is `SQL_ROW_DELETED` (a
  keyset cursor keeps the key, so the next fetch shows the hole).
- **`SQL_REFRESH`.** The sidecar returns the current row as a one-row `Page`
  (cells, key, version, change); the host splices it into the target row's
  slot, writes bound buffers, sets status `SQL_ROW_SUCCESS` (or
  `SQL_ROW_SUCCESS_WITH_INFO` on a conversion warning), and updates its cached
  version/values for optimistic concurrency. A deleted/missing row is `HY109`
  and status `SQL_ROW_ERROR`; for a keyset hole validation rejects it with
  `HY109` before any request. For a dynamic cursor a refresh of a row no
  longer in the result set is `HY109`. For a static cursor the refresh
  replaces the snapshot row and its cached version/cells.
- **Static snapshot ROWVER/VALUES.** Static snapshot rows carry key and
  version; `ROWVER` compares the snapshot version with the underlying row's
  current version and `VALUES` compares the snapshot cells, with `SQL_REFRESH`
  updating the snapshot row and its cached version/cells.
- A sidecar rejection is mapped through the reply (`21S02`, `42000`, `HY107`,
  `HY109`, `HY092`, `HYC00`), an unexpected reply is `HY000`, and a transport
  failure is `08S01` with the sidecar shut down.

### SQLGetInfo with supports_live_cursors = 26 (ADR 0041 section 7)

The values stay host-local and connection-scoped, derived from the hello
capabilities. Without 26 they are ADR 0010 section 8 except the
`SQL_CA1_POS_POSITION` correction above. With 26 (which implies 6):

| InfoType | Value |
|---|---|
| `SQL_SCROLL_OPTIONS` | `SQL_SO_FORWARD_ONLY \| SQL_SO_STATIC \| SQL_SO_KEYSET_DRIVEN \| SQL_SO_DYNAMIC \| SQL_SO_MIXED` (`0x1F`) |
| `SQL_SCROLL_CONCURRENCY` | `SQL_SCCO_READ_ONLY`, plus `SQL_SCCO_LOCK` when 6 + 11, plus `SQL_SCCO_OPT_ROWVER \| SQL_SCCO_OPT_VALUES` when 26 + 6 + 11 (`0xF` with positioned operations, `0x1` without) |
| `SQL_FETCH_DIRECTION` | unchanged (static's `0x3F` plus `SQL_FD_FETCH_BOOKMARK` when bookmarks; live adds no orientation bit) |
| `SQL_STATIC_SENSITIVITY` | `SQL_SS_UPDATES \| SQL_SS_DELETIONS` (`0x6`) when 6 + 11 (static own updates/deletes detected; live keyset holes keep the key), else `0`; `SQL_SS_ADDITIONS` clear until own inserts join fetch order |
| `SQL_ROW_UPDATES` | `"Y"` when 6 + 11 (static own updates and keyset/mixed updates since last fetch), else `"N"` |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1` | `SQL_CA1_NEXT` (unchanged) |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2` | unchanged (`READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG`) |
| `SQL_STATIC_CURSOR_ATTRIBUTES1` | `NEXT \| ABSOLUTE \| RELATIVE \| POS_POSITION`, plus `BOOKMARK` with bookmarks, plus `POS_UPDATE \| POS_DELETE \| POS_REFRESH \| LOCK_NO_CHANGE \| LOCK_EXCLUSIVE \| LOCK_UNLOCK` when 6 + 11 |
| `SQL_STATIC_CURSOR_ATTRIBUTES2` | `READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG \| CRC_EXACT`, plus `LOCK_CONCURRENCY \| SENSITIVITY_UPDATES \| SENSITIVITY_DELETIONS` when 6 + 11, plus `OPT_ROWVER_CONCURRENCY \| OPT_VALUES_CONCURRENCY` when 26 + 6 + 11; no `SIMULATE_*` |
| `SQL_KEYSET_CURSOR_ATTRIBUTES1` | `0` without 26; otherwise `NEXT \| ABSOLUTE \| RELATIVE \| POS_POSITION`, plus `POS_UPDATE \| POS_DELETE \| POS_REFRESH \| LOCK_NO_CHANGE` when 6 + 11; never `BOOKMARK` or `SELECT_FOR_UPDATE` |
| `SQL_KEYSET_CURSOR_ATTRIBUTES2` | `0` without 26; otherwise `READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG \| SENSITIVITY_UPDATES`, plus `LOCK_CONCURRENCY` when 6 + 11, plus `OPT_ROWVER_CONCURRENCY \| OPT_VALUES_CONCURRENCY` when 26 + 6 + 11; no `SENSITIVITY_DELETIONS` (holes are kept), no `SENSITIVITY_ADDITIONS`, no CRC, no `SIMULATE_*` |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES1` | `0` without 26; otherwise `NEXT \| ABSOLUTE \| RELATIVE \| POS_POSITION`, plus the `POS_*`/`LOCK_NO_CHANGE` bits when 6 + 11; never `BOOKMARK` or `SELECT_FOR_UPDATE` |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES2` | `0` without 26; otherwise `READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG \| SENSITIVITY_UPDATES \| SENSITIVITY_DELETIONS \| SENSITIVITY_ADDITIONS`, plus `LOCK_CONCURRENCY` when 6 + 11, plus `OPT_ROWVER_CONCURRENCY \| OPT_VALUES_CONCURRENCY` when 26 + 6 + 11; no CRC, no `SIMULATE_*` |
| `SQL_BOOKMARK_PERSISTENCE` | `0` (bookmarks remain static-only) |
| `SQL_CURSOR_COMMIT_BEHAVIOR` / `SQL_CURSOR_ROLLBACK_BEHAVIOR` | `SQL_CB_PRESERVE` (unchanged) |

A sidecar advertising 26 without `positioned_operations` reports the live
cursor types read-only (no `LOCK_CONCURRENCY`, no `OPT_*_CONCURRENCY`, no
`SQL_SCCO_LOCK`/`OPT_*`, `SQL_STATIC_SENSITIVITY` 0). No cursor attribute pair
sets `SQL_CA2_SIMULATE_UNIQUE`/`TRY_UNIQUE`/`NON_UNIQUE`.

### Recorded deviations and reference conflicts (ADR 0041 section 11)

- **Read-only keyset/dynamic `UNSPECIFIED`.** The reference's consistency
  table's `READ_ONLY` row says `INSENSITIVE`, but a keyset/dynamic cursor
  observes live changes, contradicting the `SQL_INSENSITIVE` definition; the
  driver reads back `UNSPECIFIED`.
- **Per-result-set live failure `HY001`/`HY000`.** A 26 sidecar serves
  keyset/dynamic for every result set it materializes; a resource failure
  (keyset memory, no deterministic order) is `HY001` at execute (malformed
  reply `HY000`), not a `01S02` cursor-type substitution (substituting at
  execute would require re-executing a possibly side-effecting statement).
- **`01S06` not emitted for unknown `row_count`.** The host emits `01S06` only
  when `first_row`/`row_count` are reported; for mixed/dynamic cursors whose
  count is unknown the sidecar returns a partial page at row 1 or an empty
  page (`SQL_NO_DATA`).
- **`SQL_ROW_ADDED` fetch status deferred to ADR 0040.** The reference
  contradicts itself on the keyset page versus the `SQLFetch` footnote; the
  fetch status for own inserts is deferred to ADR 0040.
- **`SQL_FETCH_BOOKMARK` `HY106` on live cursors.** The reference's `HY106`
  row names forward-only/non-scrollable cursors; live cursors behave like
  forward-only for bookmarks and return `HY106`.
- **Static own-change statuses.** Implemented by
  `static-cursor-self-update-detection`: static fetch reports
  `SQL_ROW_UPDATED`/`SQL_ROW_DELETED` for the cursor's own positioned changes;
  `SQL_ROW_ADDED` stays call-status only (own inserts do not join the snapshot,
  ADR 0040).
- **Driver-defined choices:** the post-`SQL_UPDATE` fresh-token splice, the
  open-to-first-fetch `SQL_ROW_UPDATED` baseline, and the
  `SQL_ATTR_SIMULATE_CURSOR` `SQL_SC_UNIQUE` read-back.

### Scenarios (host-only SDK conformance, NOT YET IMPLEMENTED)

All are host-only SDK conformance tests (no capture, no `ScenarioDefinition`,
not in `REQUIRED_SCENARIOS` or any baseline, no `PENDING_REPLAY` change).
Names follow the entrypoint without the `SQL` prefix. One line per scenario;
the live scenarios are added in implementation Slice 1.

Capability negotiation and no-live:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `live_hello_26_without_6_is_ignored` | 26 without 6: treated no-live; keyset/dynamic `01S02` static (or forward-only without 6); `SENSITIVE` `HYC00`; `SQLGetInfo` no-live values |
| `live_26_without_11_serves_read_only` | 26 + 6 without 11: keyset/dynamic accepted; `LOCK`/`ROWVER`/`VALUES` `01S02`/`READ_ONLY`; `SQLSetPos` REFRESH/UPDATE/DELETE `HYC00`; `SQL_SCROLL_CONCURRENCY` `0x1`; `SQL_STATIC_SENSITIVITY` 0; `SIMULATE_CURSOR` `HYC00` |
| `live_no_26_keeps_existing_behavior` | without 26: existing substitutions/`HYC00`/masks unchanged; only the four section 11 corrections |
| `live_26_with_6_11_serves_live` | 26 + 6 + 11: keyset/dynamic accepted; updatable concurrency native; host-owned `SIMULATE_CURSOR`; live `SQLGetInfo` values |

Attribute consistency:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_cursor_sensitivity_sensitive_live` | 26 + 6 + 11: `SQL_SUCCESS`; type `DYNAMIC`, concurrency `LOCK` if it was `READ_ONLY`, sensitivity `SENSITIVE`; persists across close |
| `set_cursor_sensitivity_insensitive_implied` | `SQL_SUCCESS`; type `STATIC`, concurrency `READ_ONLY` (resets a prior `LOCK`), sensitivity `INSENSITIVE`; persists across close |
| `set_cursor_type_implied_changes_live` | `FORWARD_ONLY`/`STATIC`/`KEYSET`/`DYNAMIC`: scrollable and sensitivity per the implied-change table (e.g. `KEYSET` -> `SCROLLABLE` + `UNSPECIFIED`; `DYNAMIC` updatable -> `SENSITIVE`; `DYNAMIC` read-only -> `UNSPECIFIED`; `STATIC` read-only -> `INSENSITIVE` else `UNSPECIFIED`) |
| `set_cursor_scrollable_implied_changes_live` | `SCROLLABLE` from forward-only -> `DYNAMIC` if `SENSITIVE` else `STATIC`; `NONSCROLLABLE` -> `FORWARD_ONLY`; no `INSENSITIVE` forced over an updatable concurrency |
| `set_concurrency_read_only_implied_sensitivity_live` | `READ_ONLY`: sensitivity `INSENSITIVE` for forward-only/static, `UNSPECIFIED` for keyset/dynamic |
| `set_concurrency_updatable_implied_sensitivity_live` | updatable concurrency: sensitivity `SENSITIVE` for dynamic, `UNSPECIFIED` otherwise; never `INSENSITIVE` |
| `set_cursor_implied_persist_substitute_restores_on_close` | implied changes persist across close, last set wins; only `01S02` substitutes restore on close |
| `set_concurrency_forward_only_resolves_at_prepare_execute` | forward-only + updatable: set time leaves forward-only; `SQLPrepare`/`SQLExecDirect` -> static with `01S02` from that call (restored on close); without 6 -> `READ_ONLY` + `INSENSITIVE` with `01S02` from the same call |
| `set_cursor_readonly_keyset_dynamic_reads_unspecified` | `READ_ONLY` keyset/dynamic read back `UNSPECIFIED` (documented reference conflict) |
| `set_cursor_never_insensitive_with_updatable` | no set sequence leaves `INSENSITIVE` with an updatable concurrency (`SENSITIVE` -> `DYNAMIC`; `STATIC`/`FORWARD_ONLY` after updatable -> `UNSPECIFIED`; `READ_ONLY` on dynamic -> `UNSPECIFIED`) |
| `set_cursor_state_gates_live` | open cursor `CURSOR_TYPE`/`CONCURRENCY`/`SIMULATE_CURSOR`/`USE_BOOKMARKS` `SQL_ERROR`/`24000`; prepared `HY011`; both before the value check |
| `set_cursor_unknown_values_hy024` | unknown cursor type, concurrency, sensitivity, or scrollable value, and (without 26) a negative `SQL_ATTR_KEYSET_SIZE` -> `SQL_ERROR`/`HY024`; with 26 the value is read unsigned and the all-ones pattern substitutes 65_535 with `01S02` |

Concurrency and keyset size:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_concurrency_lock_live_any_cursor` | 6 + 11: `LOCK` `SQL_SUCCESS` on static/keyset/dynamic; read back `LOCK`; sensitivity `SENSITIVE` for dynamic else `UNSPECIFIED` |
| `set_concurrency_rowver_values_live_native` | 26 + 6 + 11: `ROWVER`/`VALUES` `SQL_SUCCESS`; read back requested; sensitivity `SENSITIVE` for dynamic else `UNSPECIFIED` |
| `set_concurrency_fallback_chain` | 26 without 11 -> `READ_ONLY`/`01S02`; no 26 + 6 + 11 -> `LOCK`/`01S02`; no 6 + 11 -> `READ_ONLY`/`01S02`; restored on close |
| `set_keyset_size_zero_live` | 26: `0` `SQL_SUCCESS`; reads back 0 |
| `set_keyset_size_in_range_live` | 26: `1..=65535` `SQL_SUCCESS`; reads back the requested value |
| `set_keyset_size_above_max_live` | 26: `65536` and the all-ones `SQLULEN` bit pattern -> `SQL_SUCCESS_WITH_INFO`/`01S02`, reads back `65535`; restored on close |
| `set_keyset_size_open_cursor_keeps_installed` | open cursor, `0` and positive requests -> `SQL_SUCCESS_WITH_INFO`/`01S02`; reads back the installed size; applies to the next cursor |
| `fetch_scroll_keyset_size_below_rowset_hy107` | keyset-driven with `0 < keyset size < rowset size`: `SQLFetch`, `SQLFetchScroll`, `SQLExtendedFetch` each `SQL_ERROR`/`HY107` |

`SQL_ATTR_SIMULATE_CURSOR`:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_simulate_cursor_unique_live` | 6 + 11: `SQL_SC_UNIQUE` `SQL_SUCCESS`; reads back `SQL_SC_UNIQUE` |
| `set_simulate_cursor_relaxed_live` | 6 + 11: `SQL_SC_TRY_UNIQUE` and `SQL_SC_NON_UNIQUE` `SQL_SUCCESS_WITH_INFO`/`01S02`; read back `SQL_SC_UNIQUE`; restored on close |
| `set_simulate_cursor_without_positioned_operations_hyc00` | no 6 + 11: any set `SQL_ERROR`/`HYC00` |
| `set_simulate_cursor_state_gates_and_invalid` | open cursor `24000`, prepared `HY011` before the value check; invalid value `HY024` |
| `get_info_simulate_cursor_bits_clear` | `SQL_CA2_SIMULATE_UNIQUE`/`TRY_UNIQUE`/`NON_UNIQUE` clear for static, keyset, and dynamic |

Live fetch semantics:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `fetch_scroll_live_anchors_after_before_first_last` | `AFTER`/`BEFORE` (empty anchor = first/last row) and `FIRST`/`LAST` return the expected pages in result order; holes occupy positions for keyset/mixed |
| `fetch_scroll_live_absolute_relative` | `ABSOLUTE` positive/negative and `RELATIVE` offset (0 refetches from the anchor row); `SQL_FETCH_ABSOLUTE 0` host-local before-start (`SQL_NO_DATA`) |
| `fetch_scroll_live_keyset_holes` | deleted/changed-key rows returned as holes: `SQL_ROW_DELETED`, empty cells, key retained, position kept; `SQLGetData` `HY109`; counts toward rows fetched |
| `fetch_scroll_live_dynamic_absent_rows` | deleted rows absent; `SQL_ROW_DELETED` never returned for a dynamic row |
| `fetch_scroll_live_mixed_window_reanchor` | inside the keyset window keyset rules (holes, `UPDATED`/`DELETED`); outside it dynamic rules and a new keyset window at the requested position |
| `fetch_scroll_live_dynamic_absolute_non_atomic` | mixed/dynamic `ABSOLUTE` resolves fetch-first then relative; positions exact only inside the current keyset window |
| `fetch_scroll_live_unknown_positions` | `first_row`/`row_count` 0 when unknown and `SQL_ATTR_ROW_NUMBER` 0; exact for a full keyset |
| `fetch_scroll_live_absent_anchor_resolution` | deleted dynamic anchor: `offset >= 0` starts at the first row after it (offset 0 included), `offset < 0` at the last row before it; past either end an empty page |
| `fetch_scroll_live_unknown_anchor_key_hy000` | anchor key not in the retained current/last-delivered rowset -> `SQL_ERROR`/`HY000` |
| `fetch_scroll_live_max_rows_caps_reevaluation` | `SQL_ATTR_MAX_ROWS` caps dynamic/mixed re-evaluation to the first `row_limit` rows |
| `fetch_scroll_live_bookmarks_static_only` | live cursor: column 0 fetch `SQL_NULL_DATA`; `SQL_FETCH_BOOKMARK` `SQL_ERROR`/`HY106`; `Row.bookmark` 0; `SQL_CA1_BOOKMARK` clear; `SQL_BOOKMARK_PERSISTENCE` 0 |

Change detection and status mapping:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `fetch_scroll_live_change_status_mapping` | `Row.change` -> `SQL_ROW_UPDATED`/`SQL_ROW_DELETED`/`SQL_ROW_ADDED`/`SQL_ROW_SUCCESS`; bound buffers written for live cells, not for holes; failure `SQL_ROW_ERROR` |
| `fetch_scroll_live_keyset_own_changes_detected` | own `SQLSetPos` update -> later fetch `SQL_ROW_UPDATED`; own delete -> `SQL_ROW_DELETED` hole (key kept) |
| `fetch_scroll_live_open_to_first_fetch_updated` | update between cursor open and first fetch -> `SQL_ROW_UPDATED` on first fetch (driver-defined baseline) |
| `fetch_scroll_live_dynamic_new_rows_success` | row not previously delivered -> `SQL_ROW_SUCCESS` (`UNSPECIFIED`), not `SQL_ROW_ADDED` |
| `fetch_scroll_live_added_only_own_insert` | `SQL_ROW_ADDED` reserved for own insert (`SQLSetPos SQL_ADD`/`SQLBulkOperations`); fetch status deferred to ADR 0040; reference conflict recorded |
| `fetch_scroll_live_01s01_first_record_unchanged` | `SQLExtendedFetch` per-row warning/error opens its diagnostic group with `01S01`; `SQL_SUCCESS_WITH_INFO` when a row warns or errors (unchanged) |
| `fetch_scroll_live_static_own_change_statuses_deferred` | static statuses stay `SUCCESS`/`SUCCESS_WITH_INFO`/`ERROR`/`NOROW`; no `UPDATED`/`DELETED` |

Optimistic concurrency via `SQLSetPos`:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `set_pos_live_lock_unconditional` | `LOCK`: request carries `concurrency = UNSPECIFIED` and no expected fields; UPDATE/DELETE applied unconditionally; gone/hole `HY109`; lock failure `42000`; status `SQL_ROW_ERROR` on failure |
| `set_pos_live_rowver_compare` | `ROWVER`: `expected_version` = last-delivered version; match applies; mismatch or missing row -> `SQL_SUCCESS_WITH_INFO`/`01001`, no change |
| `set_pos_live_values_compare` | `VALUES`: `expected_values` compare per typed rules (NULL = NULL; integer/bit by value; decimal numerically `1.0` = `1.00`; approximate IEEE-754 bits; text/binary/timestamp exact bytes, trailing spaces significant) |
| `set_pos_live_conflict_01001` | conflict -> `SQL_SUCCESS_WITH_INFO`/`01001`, target status `SQL_ROW_ERROR`, `SQL_DIAG_ROW_NUMBER` set, buffered row and sidecar row unchanged |
| `set_pos_live_update_splices_one_row_page` | live UPDATE reply one-row `Page` spliced into the target slot (fresh key/version); `first_row`/`row_count`/`has_more` and position unchanged; status `SQL_ROW_UPDATED`; static-only reply keeps `affected_rows = 1`, no page |
| `set_pos_live_refresh_updates_token` | REFRESH one-row `Page` spliced; cached version/cells updated; status `SQL_ROW_SUCCESS` (or `SQL_ROW_SUCCESS_WITH_INFO`); deleted/missing `HY109`/`SQL_ROW_ERROR`; dynamic absent `HY109`; static replaces snapshot row |
| `set_pos_live_static_snapshot_rowver_values` | static snapshot `ROWVER`/`VALUES` compare snapshot version/cells with the underlying row; REFRESH updates cached version/cells |
| `set_pos_live_values_oversize_hy000` | encoded request over `MAX_MESSAGE_SIZE` -> `SQL_ERROR`/`HY000` without sending; session usable |
| `set_pos_live_validation_order_unchanged` | existing order kept: `21S02`, `42000`, `HY107`, `HY109`, `HY092`, `HYC00`; key addressing uses `row_key` in the buffered page, `row_number` outside it |

`SQLGetInfo` with 26:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `get_info_live_scroll_options` | `SQL_SCROLL_OPTIONS` = `0x1F` |
| `get_info_live_scroll_concurrency` | `SQL_SCROLL_CONCURRENCY` = `0x1` without 11, `0xF` with 6 + 11 |
| `get_info_live_static_sensitivity` | `SQL_STATIC_SENSITIVITY` = `SQL_SS_UPDATES \| SQL_SS_DELETIONS` (`0x6`) with 6 + 11 (static + positioned updates), else 0 |
| `get_info_live_row_updates` | `SQL_ROW_UPDATES` = `"Y"` with 6 + 11, else `"N"` |
| `get_info_live_static_attributes` | static A1 = `NEXT\|ABSOLUTE\|RELATIVE\|POS_POSITION` (+`BOOKMARK` with bookmarks) (+`POS_UPDATE\|POS_DELETE\|POS_REFRESH\|LOCK_NO_CHANGE\|LOCK_EXCLUSIVE\|LOCK_UNLOCK` with 6 + 11); A2 = `READ_ONLY_CONCURRENCY\|MAX_ROWS_SELECT\|MAX_ROWS_CATALOG\|CRC_EXACT` (+`LOCK_CONCURRENCY\|SENSITIVITY_UPDATES\|SENSITIVITY_DELETIONS` with 6 + 11) (+`OPT_ROWVER_CONCURRENCY\|OPT_VALUES_CONCURRENCY` with 26 + 6 + 11) |
| `get_info_live_keyset_attributes` | keyset A1 = `NEXT\|ABSOLUTE\|RELATIVE\|POS_POSITION` (+`POS_*`/`LOCK_NO_CHANGE` with 6 + 11); A2 = `READ_ONLY_CONCURRENCY\|MAX_ROWS_SELECT\|MAX_ROWS_CATALOG\|SENSITIVITY_UPDATES` (+`LOCK_CONCURRENCY` with 6 + 11) (+`OPT_ROWVER_CONCURRENCY\|OPT_VALUES_CONCURRENCY` with 26 + 6 + 11); no `SENSITIVITY_DELETIONS`/`ADDITIONS`, no CRC |
| `get_info_live_dynamic_attributes` | dynamic A1 = `NEXT\|ABSOLUTE\|RELATIVE\|POS_POSITION` (+`POS_*`/`LOCK_NO_CHANGE` with 6 + 11); A2 = `READ_ONLY_CONCURRENCY\|MAX_ROWS_SELECT\|MAX_ROWS_CATALOG\|SENSITIVITY_UPDATES\|SENSITIVITY_DELETIONS\|SENSITIVITY_ADDITIONS` (+`LOCK_CONCURRENCY` with 6 + 11) (+`OPT_ROWVER_CONCURRENCY\|OPT_VALUES_CONCURRENCY` with 26 + 6 + 11); no CRC |
| `get_info_live_no_simulate_bits_bookmark_persistence` | no `SQL_CA2_SIMULATE_*` bit in any cursor attribute pair; `SQL_BOOKMARK_PERSISTENCE` 0 |

Recorded deviations:

| Scenario | Expected outcome (flex) |
| --- | --- |
| `execute_live_per_result_set_failure_hy001` | resource failure (keyset memory, no deterministic order) -> `SQL_ERROR`/`HY001` at execute; malformed reply `HY000`; never a `01S02` cursor-type substitution |
| `fetch_scroll_live_no_01s06_unknown_count` | unknown `row_count`: no `01S06`; partial page at row 1 or empty page -> `SQL_NO_DATA` |

### Replay plan (ADR 0041 section)

- **Class:** every scenario in this section is host-only, no capture, and is
  not yet implemented. It is not a `ScenarioDefinition`, carries no
  `replay`/`portability` field, and is not added to `REQUIRED_SCENARIOS`,
  `function-baselines.json`, or `query-baselines.json`.
- **Replay location:** SDK conformance tests under `test-harness/tests/`
  (Slice 1), using the mock sidecar's live mode; no SQL Server capture and no
  `function_baseline_replay.rs` change.
- **`PENDING_REPLAY`:** none added or removed by this spec revision. The
  existing `PENDING_REPLAY` reasons and the permanent-deviation list above
  remain valid for a no-live sidecar.
- **Per-scenario outcome:** not runnable until implementation Slice 1 lands
  the host, wire, mock, and conformance tests. When Slice 1 lands, every
  scenario is expected green in the SDK conformance tier; no scenario is a
  baseline replay entry.

### Implementation follow-up (ADR 0041 section 10)

This spec revision is the task's **fixture commit**; the ADR, the grill notes,
and the `docs/archive/deferred/` DEF resolution land in the task's implemented commit.
No behavior is implemented by this change. Implementation is separate queued
work in four slices:

1. **Slice 1 — host + wire + mock.** Proto fields and enums; the two hello
   bits; capability plumbing in the server (`capability.rs`, `router.rs`,
   `tests.rs`) and exhaustive hello literals in `sdk/src/sidecar.rs`,
   `sdk/src/ipc/grpc.rs`, and test/helper literals; new ODBC constants;
   `CursorType`/`CursorCapabilities`/`StatementAttributes` (types, implied
   changes, substitution, `MAX_KEYSET_SIZE`, `HY107`, host-owned
   `SQL_ATTR_SIMULATE_CURSOR`, the static+LOCK sensitivity correction,
   `INSENSITIVE` setting `READ_ONLY`, the `keyset_size == 0` open-cursor
   guard); the live fetch engine and status mapping; `SetPosRequest` key
   addressing and conditional concurrency (`01001`); `SQLGetInfo` values; the
   mock sidecar's live mode and capability literal; conformance tests and the
   phase-9 spec scenarios; the phase-5 `sql-attributes.md` and phase-11
   `server-sdk-router.md` expectations affected by the corrections.
2. **Slice 2 — samples.** Rust, C#, and Java sample sidecars: row keys and
   versions, keyset/dynamic/mixed over their in-memory data, conditional
   `SetPos`, and the new hello bit; cross-implementation tests.
3. **Slice 3 — existing-test corrections.** Update every existing test and
   spec expectation that changes: `INSENSITIVE` with `SQL_CONCUR_LOCK` reads
   back `UNSPECIFIED` where LOCK is kept (static + 6 + 11 or live + 11;
   incapable sidecars keep `INSENSITIVE` on the read-only substitute);
   `SQL_ATTR_CURSOR_SENSITIVITY = INSENSITIVE` resets concurrency to
   `READ_ONLY`; static `ATTRIBUTES1` includes `SQL_CA1_POS_POSITION` with
   static support; `SQL_ATTR_SIMULATE_CURSOR` succeeds on 6 + 11 sidecars;
   `SQL_ATTR_KEYSET_SIZE = 0` on an open cursor keeps the installed size.
4. **Slice 4 — docs.** `docs/developer/sidecar-guide.md` capability table and
   cursor sections, `docs/developer/odbc-support.md`,
   `docs/developer/conformance-matrix.md`, and the phase-9 permanent-deviation
   notes once the capability is implemented. Lanes cannot edit `.claude/`;
   Slice 4 prepares operator-applied drafts under `docs/archive/agent-changes/` for
   the wire rule (new capability bits and field shapes) and the ODBC behavior
   rule (cursor attributes, sensitivity matrix, `SQLGetInfo` values),
   following `docs/archive/agent-changes/bulk-operations-wire-rule.md`.

---

## SQL_ATTR_RETRIEVE_DATA = SQL_RD_OFF

Host-only Phase 9 follow-up to the scrollable-cursor design (ADR 0010). This
section specifies how the fetch path honors `SQL_ATTR_RETRIEVE_DATA`. The
attribute is already accepted and read back by `SQLSetStmtAttr`; today the
fetch path ignores it. There is **no SQL Server capture for this behavior**:
SQLSRV32 has no scenario here, and the fixture is this spec only. Do not add a
`tools/sqlserver-baseline` scenario, a `REQUIRED_SCENARIOS` name, or a
`function-baselines.json` entry for any scenario below. Every scenario is
host-only, no capture.

This section specifies the behavior behind the open `docs/archive/deferred.md` entry
"2026-12-07 — `SQL_ATTR_RETRIEVE_DATA = SQL_RD_OFF` is accepted but not
honored".

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scrolling-and-fetching-rows-odbc?view=sql-server-ver17

The `SQLSetStmtAttr` Returns and full SQLSTATE table are digested earlier in
this spec; the rows this section relies on are repeated verbatim here. The
`SQLFetchScroll` and `SQLExtendedFetch` Returns/SQLSTATE tables are also
digested earlier in this spec.

### SQLSetStmtAttr reference digest (verbatim, this attribute)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

SQLSTATE rows used here:

> | 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) The substitute value is valid for the *StatementHandle* until the cursor is closed, at which point the statement attribute reverts to its previous value. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY SQL\_ATTR\_CURSOR\_TYPE SQL\_ATTR\_KEYSET\_SIZE SQL\_ATTR\_MAX\_LENGTH SQL\_ATTR\_MAX\_ROWS SQL\_ATTR\_QUERY\_TIMEOUT SQL\_ATTR\_ROW\_ARRAY\_SIZE SQL\_ATTR\_SIMULATE\_CURSOR (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
> | 24000 | Invalid cursor state | The *Attribute* was SQL\_ATTR\_CONCURRENCY, SQL\_ATTR\_CURSOR\_TYPE, SQL\_ATTR\_SIMULATE\_CURSOR, or SQL\_ATTR\_USE\_BOOKMARKS, and the cursor was open. |
> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL\_ATTR\_ACCESS\_MODE or SQL\_ ATTR\_ASYNC\_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL\_ATTR\_APP\_ROW\_DESC or SQL\_ATTR\_APP\_PARAM\_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |

Attribute rule (verbatim):

> **SQL\_ATTR\_RETRIEVE\_DATA** (ODBC 2.0) An SQLULEN value: SQL\_RD\_ON =
> **SQLFetchScroll** and, in ODBC *3.x*, **SQLFetch** retrieve data after it
> positions the cursor to the specified location. This is the default.
> SQL\_RD\_OFF = **SQLFetchScroll** and, in ODBC *3.x*, **SQLFetch** do not
> retrieve data after it positions the cursor. By setting
> SQL\_RETRIEVE\_DATA to SQL\_RD\_OFF, an application can verify that a row
> exists or retrieve a bookmark for the row without incurring the overhead of
> retrieving rows. For more information, see [Scrolling and Fetching
> Rows](../develop-app/scrolling-and-fetching-rows-odbc). The value of this
> attribute can be set on an open cursor; however, the setting might not take
> effect immediately, in which case the driver will return SQLSTATE 01S02
> (Option value changed) and reset the attribute to its original value.

Argument rule (verbatim):

> *StringLength* [Input] If *Attribute* is an ODBC-defined attribute and
> *ValuePtr* is an integer, *StringLength* is ignored.

### SQLFetch reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Comments used here:

> If no columns are bound, **SQLFetch** returns no data but does move the block
> cursor forward. The data can still be retrieved by using **SQLGetData**. If
> the cursor is a multirow cursor (that is, the SQL\_ATTR\_ROW\_ARRAY\_SIZE is
> greater than 1), **SQLGetData** can be called only if SQL\_GD\_BLOCK is
> returned when **SQLGetInfo** is called with an *InfoType* of
> SQL\_GETDATA\_EXTENSIONS.

> After **SQLFetch** returns, the current row is the first row of the rowset.

> The contents of the bound data buffer and the length/indicator buffer are
> undefined if **SQLFetch** or **SQLFetchScroll** does not return SQL\_SUCCESS
> or SQL\_SUCCESS\_WITH\_INFO.

### SQLFetchScroll reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Comments used here:

> After **SQLFetchScroll** returns, the current row is the first row of the
> rowset.

> If no columns are bound, **SQLFetchScroll** does not return data but does
> move the block cursor to the specified position. Whether data can be
> retrieved from unbound columns of a block cursor with **SQLGetData** depends
> on the driver. This capability is supported if a call to **SQLGetInfo**
> returns the SQL\_GD\_BLOCK bit for the SQL\_GETDATA\_EXTENSIONS information
> type.

Error handling (verbatim), the `01S01` rule:

> In each group of status records that applies to an individual row, the first
> status record returned by SQLExtendedFetch must contain SQLSTATE 01S01 (Error
> in row); **SQLFetchScroll** does not return this SQLSTATE.

### SQLExtendedFetch reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Arguments used here:

> *RowCountPtr* [Output] Pointer to a buffer in which to return the number of
> rows actually fetched. This buffer is used in the same manner as the buffer
> specified by the SQL\_ATTR\_ROWS\_FETCHED\_PTR statement attribute. This
> buffer is used only by **SQLExtendedFetch**. It is not used by **SQLFetch**
> or **SQLFetchScroll**.

> *RowStatusArray* [Output] Pointer to an array in which to return the status
> of each row. This array is used in the same manner as the array specified by
> the SQL\_ATTR\_ROW\_STATUS\_PTR statement attribute.

Comment used here:

> **SQLExtendedFetch** and **SQLFetchScroll** use different rowset sizes.
> **SQLExtendedFetch** uses the value of the SQL\_ROWSET\_SIZE statement
> attribute, and **SQLFetchScroll** uses the value of the
> SQL\_ATTR\_ROW\_ARRAY\_SIZE statement attribute.

### SQLGetData reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Comments used here:

> **SQLGetData** returns the data in a specified column. **SQLGetData** can be
> called only after one or more rows have been fetched from the result set by
> **SQLFetch**, **SQLFetchScroll**, or **SQLExtendedFetch**.

> First, **SQLGetData** should never be called for a forward-only cursor when
> the rowset size is greater than 1.

> **SQL_GD_BLOCK.** If this option is returned by **SQLGetInfo** for the
> SQL\_GETDATA\_EXTENSIONS InfoType, the driver supports calls to
> **SQLGetData** when the rowset size is greater than 1 and the application can
> call **SQLSetPos** with the SQL\_POSITION option to position the cursor on
> the correct row before calling **SQLGetData**.

SQLSTATE rows used here:

> | 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
> | HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |
> | HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL\_GD\_BLOCK bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. |

### Scrolling and Fetching Rows reference digest (verbatim)

> In some cases, the application might want to position the cursor without
> retrieving any data. For example, it might want to test whether a row exists
> or just get the bookmark for the row without bringing other data across the
> network. To do this, it sets the SQL\_ATTR\_RETRIEVE\_DATA statement
> attribute to SQL\_RD\_OFF. The variable bound to the bookmark column (if
> any) is always updated, regardless of the setting of this statement
> attribute.

### Reference decisions for this section

- `SQL_RD_OFF` suppresses **data retrieval by `SQLFetch`/`SQLFetchScroll`
  only**. Neither the attribute rule nor the `SQLGetData` page defines an
  error or SQLSTATE for `SQLGetData` on a row positioned by a `SQL_RD_OFF`
  fetch. The reference is silent, so the host behavior is driver-defined:
  **`SQLGetData` still reads the positioned row** (scenario 7). Do not invent
  an SQLSTATE for this case.
- The open-cursor caveat is conditional ("might not take effect
  immediately"). Flex can apply the setting immediately, so the set is
  `SQL_SUCCESS` with no `01S02` substitution (scenario 5).
- `SQL_RD_ON` remains the default and keeps today's behavior exactly. Row
  status, rows fetched, and `SQL_ATTR_ROW_NUMBER` semantics are unchanged for
  both values; `SQL_RD_OFF` only skips bound-column conversion and writes.
- `SQL_ATTR_ROW_NUMBER` reports the positioned row; the reference says "the
  current row is the first row of the rowset", so after a `SQL_RD_OFF` fetch
  it is the rowset's first row.
- `SQLExtendedFetch`'s `RowCountPtr`/`RowStatusArray` are call outputs, not
  the 3.x statement attributes. With no conversion there is no row error, so
  no per-row `01S01` diagnostic group is produced (the `01S01` rule applies
  only when a row has a status record).

### Scenarios

Names are after the ODBC entrypoints without the `SQL` prefix (`fetch`,
`fetch_scroll`, `extended_fetch`, `get_data`, `set_stmt_attr`, `get_stmt_attr`).

- `retrieve_data_off_fetch_single_row` - `SQLFetch` with `SQL_RD_OFF` set
  before execute positions the row without writing bound buffers.
- `retrieve_data_on_default_fetch` - the default `SQL_RD_ON` keeps today's
  bound-buffer writes.
- `retrieve_data_off_fetch_scroll` - `SQLFetchScroll` with `SQL_RD_OFF`
  updates row status and rows fetched, skips bound writes, and reports the
  rowset's first row in `SQL_ATTR_ROW_NUMBER`.
- `retrieve_data_off_extended_fetch` - `SQLExtendedFetch` with `SQL_RD_OFF`
  updates `RowCountPtr`/`RowStatusArray`, skips bound writes, and produces no
  per-row `01S01`.
- `retrieve_data_off_open_cursor_toggle` - setting `SQL_RD_OFF` on an open
  cursor is `SQL_SUCCESS` (no `01S02`), the next fetch honors it, and setting
  `SQL_RD_ON` restores retrieval.
- `retrieve_data_off_read_back` - the value set before execute reads back
  through `SQLGetStmtAttr`.
- `retrieve_data_off_get_data` - `SQLGetData` on a row positioned by a
  `SQL_RD_OFF` fetch still reads the cell even though the column is bound
  (reference-silent, driver-defined).
- `retrieve_data_invalid_value` - a value other than `SQL_RD_ON`/`SQL_RD_OFF`
  stays `SQL_ERROR`/`HY024`.

### Expected outcomes

All rows are host-only, no capture. Result set:
`select customer_id from customers order by customer_id` (six rows, ids 1-6).

| Scenario | Expected outcome (flex) | Reference basis |
| --- | --- | --- |
| `retrieve_data_off_fetch_single_row` | set `SQL_RD_OFF` before execute; `SQLFetch` -> `SQL_SUCCESS`; cursor at row 1; the bound data buffer and indicator buffer keep sentinel values (untouched); `SQL_ATTR_ROW_NUMBER` = 1 | `SQL_RD_OFF` positions without retrieving; current row is the first row of the rowset |
| `retrieve_data_on_default_fetch` | `SQL_RD_ON` default; `SQLFetch` -> `SQL_SUCCESS`; bound data buffer holds 1 and the indicator holds its converted length, as today | `SQL_RD_ON` is the default |
| `retrieve_data_off_fetch_scroll` | static cursor, rowset 2, `SQL_RD_OFF`: `NEXT` -> `SQL_SUCCESS`, statuses `[SUCCESS, SUCCESS]`, rows fetched 2, bound buffer untouched, `ROW_NUMBER` = 1; `ABSOLUTE 3` -> `SQL_SUCCESS`, statuses `[SUCCESS, SUCCESS]`, rows fetched 2, bound buffer still untouched, `ROW_NUMBER` = 3 | `SQL_RD_OFF` applies to `SQLFetchScroll`; current row is the rowset's first row |
| `retrieve_data_off_extended_fetch` | `SQL_ROWSET_SIZE` 2, `SQL_RD_OFF`: `SQLExtendedFetch(NEXT, 0, ...)` -> `SQL_SUCCESS`; `*RowCountPtr` = 2; `RowStatusArray` `[SQL_ROW_SUCCESS, SQL_ROW_SUCCESS]`; bound-column buffer untouched; no `01S01` diagnostic group (the function posts no row-level diagnostic) | `RowCountPtr`/`RowStatusArray` are the 2.x outputs; `01S01` opens only a row's status-record group |
| `retrieve_data_off_open_cursor_toggle` | after `SQLFetch` positions row 1, `SQLSetStmtAttr(SQL_RD_OFF)` -> `SQL_SUCCESS` (no `01S02`); the next `SQLFetch` advances to row 2 with the bound buffer untouched and `SQL_ATTR_ROW_NUMBER` = 2; `SQLSetStmtAttr(SQL_RD_ON)` -> `SQL_SUCCESS`; the next `SQLFetch` advances to row 3 and writes the bound buffer (3) | the `01S02` caveat is conditional; flex honors the value immediately; an OFF fetch still consumes the row |
| `retrieve_data_off_read_back` | `SQLSetStmtAttr(SQL_RD_OFF)` before execute -> `SQL_SUCCESS`; `SQLGetStmtAttr(SQL_ATTR_RETRIEVE_DATA)` -> `SQL_SUCCESS` and reads back `SQL_RD_OFF` (0) | the attribute value is set and retrievable |
| `retrieve_data_off_get_data` | rowset 1, column 1 bound with a sentinel data buffer and indicator; `SQL_RD_OFF` set before execute; `SQLFetch` -> `SQL_SUCCESS` with the bound data buffer and indicator keeping their sentinels (untouched); `SQLGetData(1, SQL_C_CHAR, ...)` -> `SQL_SUCCESS` with `customer_id` (1) | `SQL_RD_OFF` suppresses bound-column writes only; `SQLGetData` still reads the positioned row; reference silent on an error, host behavior is driver-defined |
| `retrieve_data_invalid_value` | `SQLSetStmtAttr(SQL_ATTR_RETRIEVE_DATA, 2)` -> `SQL_ERROR`/`HY024`; the attribute still reads `SQL_RD_ON` (unchanged today) | `HY024` invalid attribute value |

Invariant: `SQL_RD_ON` and every existing row-status, rows-fetched, and
`SQL_ATTR_ROW_NUMBER` semantic stay exactly as today. `SQL_RD_OFF` changes only
whether bound-column data conversion/writes happen after positioning.

### Replay plan

- `DriverApi` methods needed: `fetch`, `fetch_scroll`, `extended_fetch`,
  `get_data`, and the existing `set_stmt_attr_handle` /
  `get_stmt_attr_handle`.
- Classification: this section adds no `ScenarioDefinition`, so the scenarios
  carry no `replay` / `portability` field and are **not** added to
  `REQUIRED_SCENARIOS` or `function-baselines.json`. Were they baseline
  scenarios, each would be `replay: "flex"` / `portability: "portable"`.
  They are host-only, no capture; there is no capture oracle.
- Replay test location and scenario filter: the coder implements the scenarios
  as test-harness conformance tests, named `retrieve_data_*`, in
  `test-harness/tests/statement_fetch.rs` (1, 2, 5, 6, 7),
  `statement_static_cursor.rs` (3), `statement_extended_fetch.rs` (4), and
  `statement_attributes.rs` (8). No `function_baseline_replay.rs` filter or
  scenario set changes.
- `PENDING_REPLAY` entries this spec adds or removes: **none**. There is no
  baseline scenario and no capture deviation, so no entry is added and no
  golden-list name changes.
- Assertions: direct conformance assertions; `step_matches` does not apply.
- Per-scenario outcome: all eight are implemented and expected green once the
  fetch path honors the attribute; none is pending.

### Conflicts / pending

- The open `docs/archive/deferred.md` entry (2026-12-07) says "suppress bound-column
  writes and `SQLGetData` read state for `SQL_RD_OFF`". The reference
  suppresses only `SQLFetch`/`SQLFetchScroll` data retrieval and is silent on
  `SQLGetData`, so this spec pins `SQLGetData` as still reading the positioned
  row. The architect should reconcile the deferred entry's wording when it is
  closed.
- No capture deviation and no `PENDING_REPLAY` entry. If a future SQL Server
  capture contradicts the reference, record it in `docs/archive/deferred.md` and keep
  this spec's host expectation.

---

## SQL_DIAG_CURSOR_ROW_COUNT and the CRC availability bits

This section specifies the `SQL_DIAG_CURSOR_ROW_COUNT` header field of
`SQLGetDiagField`/`SQLGetDiagFieldW` and the `SQL_CA2_CRC_EXACT`/
`SQL_CA2_CRC_APPROXIMATE` bits in `SQL_STATIC_CURSOR_ATTRIBUTES2` and
`SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2` (ADR 0010 section 8). The field is
host-local: a static snapshot's exact count is already the execute reply's
`Page.row_count`, and the statement's open static `Cursor` holds the effective
count (clamped by `SQL_ATTR_MAX_ROWS`). No protocol frame is added and the
sidecar is unaware of the field.

The reference types the field `SQLLEN` (the queue goal's `SQLULEN` has the same
8-byte width on Win64; the reference's type wins). The Windows SDK value is
`SQL_DIAG_CURSOR_ROW_COUNT = -1249` (`um/sqlext.h`); `SQL_CA2_CRC_EXACT =
0x00002000` and `SQL_CA2_CRC_APPROXIMATE = 0x00004000` (`um/sqlext.h`; the
earlier host constants 0x1000/0x2000 were non-standard and corrected by
`static-cursor-self-update-detection`).

### Reference

- [SQLGetDiagField function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17)
  (fetched 2026-12-11; the page has no SQLSTATE table)
- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (fetched 2026-12-11; the fetched text was truncated inside the alphabetical
  information-type table before `SQL_STATIC_CURSOR_ATTRIBUTES2`, so the CRC
  bit definitions are quoted from `SQL_DYNAMIC_CURSOR_ATTRIBUTES2`, which the
  forward-only entry directs the reader to)

### SQLGetDiagField reference digest (verbatim)

Syntax:

```cpp
SQLRETURN SQLGetDiagField(  
     SQLSMALLINT     HandleType,  
     SQLHANDLE       Handle,  
     SQLSMALLINT     RecNumber,  
     SQLSMALLINT     DiagIdentifier,  
     SQLPOINTER      DiagInfoPtr,  
     SQLSMALLINT     BufferLength,  
     SQLSMALLINT *   StringLengthPtr);  
```

Argument rules:

> *HandleType* [Input] A handle type identifier that describes the type of
> handle for which diagnostics are required. Must be one of the following:
>
> - SQL\_HANDLE\_DBC
> - SQL\_HANDLE\_DBC\_INFO\_TOKEN
> - SQL\_HANDLE\_DESC
> - SQL\_HANDLE\_ENV
> - SQL\_HANDLE\_STMT
>
> SQL\_HANDLE\_DBC\_INFO\_TOKEN handle is used only by the Driver Manager and
> driver. Applications should not use this handle type. ...
>
> *Handle* [Input] A handle for the diagnostic data structure, of the type
> indicated by *HandleType*. If *HandleType* is SQL\_HANDLE\_ENV, *Handle* can
> be either a shared or an unshared environment handle.
>
> *RecNumber* [Input] Indicates the status record from which the application
> seeks information. Status records are numbered from 1. If the
> *DiagIdentifier* argument indicates any field of the diagnostics header,
> *RecNumber* is ignored. If not, it should be more than 0.
>
> *DiagIdentifier* [Input] Indicates the field of the diagnostic whose value is
> to be returned. For more information, see the "*DiagIdentifier* Argument"
> section in "Comments."
>
> *DiagInfoPtr* [Output] Pointer to a buffer in which to return the diagnostic
> information. The data type depends on the value of *DiagIdentifier*. If
> *DiagInfoPtr* is an integer type, applications should use a buffer of SQLULEN
> and initialize the value to 0 before calling this function, as some drivers
> may only write the lower 32-bit or 16-bit of a buffer and leave the
> higher-order bit unchanged.
>
> If *DiagInfoPtr* is NULL, *StringLengthPtr* will still return the total number
> of bytes (excluding the null-termination character for character data)
> available to return in the buffer pointed to by *DiagInfoPtr*.
>
> *BufferLength* [Input] If *DiagIdentifier* is an ODBC-defined diagnostic and
> *DiagInfoPtr* points to a character string or a binary buffer, this argument
> should be the length of \**DiagInfoPtr*. If *DiagIdentifier* is an ODBC-defined
> field and \**DiagInfoPtr* is an integer, *BufferLength* is ignored. If the
> value in *\*DiagInfoPtr* is a Unicode string (when calling
> **SQLGetDiagFieldW**), the *BufferLength* argument must be an even number.
>
> *StringLengthPtr* [Output] Pointer to a buffer in which to return the total
> number of bytes (excluding the number of bytes required for the
> null-termination character) available to return in \**DiagInfoPtr*, for
> character data. ...

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or
> SQL\_NO\_DATA.

SQLSTATE: the function page has no SQLSTATE table. Its Diagnostics section
(verbatim):

**SQLGetDiagField** does not post diagnostic records for itself. It uses the
following return values to report the outcome of its own execution:

- SQL\_SUCCESS: The function successfully returned diagnostic information.
- SQL\_SUCCESS\_WITH\_INFO: \**DiagInfoPtr* was too small to hold the requested
  diagnostic field. Therefore, the data in the diagnostic field was truncated.
  To determine that a truncation occurred, the application must compare
  *BufferLength* to the actual number of bytes available, which is written to
  \**StringLengthPtr*.
- SQL\_INVALID\_HANDLE: The handle indicated by *HandleType* and *Handle* was
  not a valid handle.
- SQL\_ERROR: One of the following occurred:

    - *The DiagIdentifier* argument was not one of the valid values.
    - *The DiagIdentifier* argument was SQL\_DIAG\_CURSOR\_ROW\_COUNT,
      SQL\_DIAG\_DYNAMIC\_FUNCTION, SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE, or
      SQL\_DIAG\_ROW\_COUNT, but *Handle* was not a statement handle. (The
      Driver Manager returns this diagnostic.)
    - *The RecNumber* argument was negative or 0 when *DiagIdentifier* indicated
      a field from a diagnostic record. *RecNumber* is ignored for header
      fields.
    - The value requested was a character string and *BufferLength* was less
      than zero.
    - When using asynchronous notification, the asynchronous operation on the
      handle was not complete.
- SQL\_NO\_DATA: *RecNumber* was greater than the number of diagnostic records
  that existed for the handle specified in *Handle.* The function also returns
  SQL\_NO\_DATA for any positive *RecNumber* if there are no diagnostic records
  for *Handle*.

Header Fields table (verbatim):

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL\_DIAG\_CURSOR\_ROW\_COUNT | SQLLEN | This field contains the count of rows in the cursor. Its semantics depend on the **SQLGetInfo** information types SQL\_DYNAMIC\_CURSOR\_ATTRIBUTES2, SQL\_FORWARD\_ONLY\_CURSOR\_ATTRIBUTES2, SQL\_KEYSET\_CURSOR\_ATTRIBUTES2, and SQL\_STATIC\_CURSOR\_ATTRIBUTES2, which indicate which row counts are available for each cursor type (in the SQL\_CA2\_CRC\_EXACT and SQL\_CA2\_CRC\_APPROXIMATE bits). The contents of this field are defined only for statement handles and only after **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** has been called. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL\_DIAG\_CURSOR\_ROW\_COUNT on other than a statement handle will return SQL\_ERROR. |
| SQL\_DIAG\_DYNAMIC\_FUNCTION | SQLCHAR \* | This is a string that describes the SQL statement that the underlying function executed. ... |
| SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE | SQLINTEGER | This is a numeric code that describes the SQL statement that was executed by the underlying function. ... |
| SQL\_DIAG\_NUMBER | SQLINTEGER | The number of status records that are available for the specified handle. |
| SQL\_DIAG\_RETURNCODE | SQLRETURN | Return code returned by the function. ... If no function has yet been called on the *Handle*, SQL\_SUCCESS will be returned for SQL\_DIAG\_RETURNCODE. |
| SQL\_DIAG\_ROW\_COUNT | SQLLEN | The number of rows affected by an insert, delete, or update performed by **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos**. ... |

Comments (verbatim, the paragraphs this section relies on):

> An application can call **SQLGetDiagField** to return any diagnostic field at
> any time, except for SQL\_DIAG\_CURSOR\_ROW\_COUNT or SQL\_DIAG\_ROW\_COUNT,
> which will return SQL\_ERROR if *Handle* is not a statement handle. If any
> other diagnostic field is undefined, the call to **SQLGetDiagField** will
> return SQL\_SUCCESS (provided no other diagnostic is encountered) and an
> undefined value is returned for the field.

> The only diagnostic header fields that are defined for a descriptor handle
> are SQL\_DIAG\_NUMBER and SQL\_DIAG\_RETURNCODE.

### SQLGetInfo reference digest (verbatim)

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
> SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \**StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL\_ODBC\_VER can be returned without an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | (DM) The *InfoType* argument was SQL\_DRIVER\_HSTMT, and the value pointed to by *InfoValuePtr* was not a valid statement handle. (DM) The *InfoType* argument was SQL\_DRIVER\_HDESC, and the value pointed to by *InfoValuePtr* was not a valid descriptor handle. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and *\*InfoValuePtr* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

Argument rules (verbatim):

> *ConnectionHandle* [Input] Connection handle.
>
> *InfoType* [Input] Type of information.
>
> *InfoValuePtr* [Output] Pointer to a buffer in which to return the
> information. Depending on the *InfoType* requested, the information returned
> will be one of the following: a null-terminated character string, an
> SQLUSMALLINT value, an SQLUINTEGER bitmask, an SQLUINTEGER flag, an
> SQLUINTEGER binary value, or a SQLULEN value.
>
> If *InfoValuePtr* is NULL, *StringLengthPtr* will still return the total
> number of bytes (excluding the null-termination character for character
> data) available to return in the buffer pointed to by *InfoValuePtr*.
>
> *BufferLength* [Input] Length of the \**InfoValuePtr* buffer. If the value in
> \*InfoValuePtr* is not a character string or if *InfoValuePtr* is a null
> pointer, the *BufferLength* argument is ignored. The driver assumes that the
> size of \*InfoValuePtr is SQLUSMALLINT or SQLUINTEGER, based on the
> *InfoType*. ...
>
> For all other types of data, the value of *BufferLength* is ignored and the
> driver assumes the size of \**InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER,
> depending on the *InfoType*.

`SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2` (verbatim):

> An SQLUINTEGER bitmask that describes the attributes of a forward-only
> cursor that are supported by the driver. This bitmask contains the second
> subset of attributes; for the first subset, see
> SQL\_FORWARD\_ONLY\_CURSOR\_ATTRIBUTES1.
>
> The following bitmasks are used to determine which attributes are supported:
> ... SQL\_CA2\_CRC\_EXACT SQL\_CA2\_CRC\_APPROXIMATE ...
>
> For descriptions of these bitmasks, see SQL\_DYNAMIC\_CURSOR\_ATTRIBUTES2
> (and substitute "forward-only cursor" for "dynamic cursor" in the
> descriptions).

CRC bit definitions (verbatim, from `SQL_DYNAMIC_CURSOR_ATTRIBUTES2`):

> SQL\_CA2\_CRC\_EXACT = The exact row count is available in the
> SQL\_DIAG\_CURSOR\_ROW\_COUNT diagnostic field when the cursor is a dynamic
> cursor.
>
> SQL\_CA2\_CRC\_APPROXIMATE = An approximate row count is available in the
> SQL\_DIAG\_CURSOR\_ROW\_COUNT diagnostic field when the cursor is a dynamic
> cursor.

The fetched page text was truncated before the `SQL_STATIC_CURSOR_ATTRIBUTES2`
entry, so its own paragraph and bit list could not be quoted; the entry's name
appears in the page's information-type lists. The CRC-bit meanings above are
the definitions both the forward-only and static entries reference.

### Resolved decisions

1. **Type and width.** `SQL_DIAG_CURSOR_ROW_COUNT` is `SQLLEN` per the Header
   Fields table. The Windows SDK defines it as `-1249`; the host defines the
   same value. A `SQLULEN` caller is the same 8-byte width on Win64, so the
   boundary writes 8 bytes either way.
2. **Header field.** `RecNumber` is ignored for every value (0, negative, or
   past the record count) and `BufferLength` is ignored. Both are read before
   the record-number check. This does not change `SQL_DIAG_NUMBER`/
   `SQL_DIAG_RETURNCODE`, whose null integer pointer stays `SQL_ERROR`.
3. **Statement handles only.** ENV, DBC, and DESC handles return `SQL_ERROR`
   (verbatim SQL\_ERROR condition). The Driver Manager usually screens the
   call, but direct-FFI callers reach the driver, so the host enforces it. The
   existing `SQL_INVALID_HANDLE` checks for a null, stale, freed, or
   type-mismatched token still come first.
4. **Value semantics.** A static cursor reports the exact effective count:
   the static snapshot's `row_count` after `SQL_ATTR_MAX_ROWS` clamping (6 for
   `select customer_id from customers order by customer_id`, 3 with
   `SQL_ATTR_MAX_ROWS` 3). A forward-only cursor reports `-1`; a statement
   before execute and a closed cursor also report `-1`. The reference defines
   the field's contents only after `SQLExecute`/`SQLExecDirect`, so the
   forward-only/no-cursor/after-close value is driver-defined; the SQL Server
   capture is the oracle there (`SQL_SUCCESS`, `-1` in all four cases).
5. **CRC bits.** When the sidecar advertises `supports_static_cursor`,
   `SQL_STATIC_CURSOR_ATTRIBUTES2` sets `SQL_CA2_CRC_EXACT` and leaves
   `SQL_CA2_CRC_APPROXIMATE` clear; `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2`
   leaves both bits clear. Without static-cursor support the static mask stays
   `0`. This is ADR 0010 section 8's driver choice; the reference only defines
   what the bits mean.
6. **No protocol change.** The count comes from the statement's buffered
   static `Cursor`; the sidecar is not asked for it.
7. **Both widths.** `SQLGetDiagFieldW` mirrors the ANSI form; its
   `BufferLength` is ignored for this integer field, and the value is written
   as a native-endian `SQLLEN`.

### Scenarios

Baseline `ScenarioDefinition`s (appended to `Scenarios.Fetch`):

- `diag_cursor_row_count_static_exec_direct` - a static cursor after
  `SQLExecDirect` reports the exact six-row count.
- `diag_cursor_row_count_static_execute` - the `SQLPrepare` + `SQLExecute`
  path reports the same count.
- `diag_cursor_row_count_forward_only` - a forward-only cursor after execute
  reports the driver-defined `-1`.
- `diag_cursor_row_count_before_execute` - a statement that was never executed
  reports `-1`.
- `diag_cursor_row_count_after_close` - a static cursor closed with
  `SQLCloseCursor` reports `-1`.
- `get_info_cursor_attributes2_crc_bits` - `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2`
  and `SQL_STATIC_CURSOR_ATTRIBUTES2` expose the CRC availability bits.

Host-only SDK conformance scenarios (no `ScenarioDefinition`; the direct-FFI
tests are the oracle for the host behavior):

- `diag_cursor_row_count_static_ansi_wide` - static exact count through both
  entrypoints.
- `diag_cursor_row_count_max_rows_clamp` - `SQL_ATTR_MAX_ROWS` bounds the
  static count.
- `diag_cursor_row_count_forward_only_ansi_wide` - `-1`.
- `diag_cursor_row_count_before_execute_ansi_wide` - `-1`.
- `diag_cursor_row_count_after_close_ansi_wide` - `-1`.
- `diag_cursor_row_count_non_statement_handle` - ENV/DBC/DESC ->
  `SQL_ERROR`.
- `diag_cursor_row_count_rec_number_ignored` - `RecNumber` 0/1/-5/99 all
  succeed with the same value.
- `diag_cursor_row_count_buffer_length_ignored` - ANSI and wide
  `BufferLength` -1/3/8 all succeed.
- `diag_cursor_row_count_null_pointer` - a null integer pointer is
  `SQL_ERROR` in both forms; `SQL_DIAG_NUMBER` keeps the same rule.
- `info_crc_bits_with_static_capability` - static sets `CRC_EXACT` only;
  forward-only sets neither.
- `info_crc_bits_without_static_capability` - the static mask is `0`.

### Expected outcomes

The flex column is the host expectation from the reference plus ADR 0010. The
capture column records SQLSRV32. `SelectCustomerIds` returns six rows (1-6).

| Scenario | Flex | Capture (SQLSRV32) |
| --- | --- | --- |
| `diag_cursor_row_count_static_exec_direct` | `SQL_SUCCESS`; `6` | same |
| `diag_cursor_row_count_static_execute` | `SQL_SUCCESS`; `6` | same |
| `diag_cursor_row_count_forward_only` | `SQL_SUCCESS`; `-1` (driver-defined) | `SQL_SUCCESS`; `-1` |
| `diag_cursor_row_count_before_execute` | `SQL_SUCCESS`; `-1` (driver-defined) | `SQL_SUCCESS`; `-1` |
| `diag_cursor_row_count_after_close` | `SQL_SUCCESS`; `-1` (driver-defined) | `SQL_SUCCESS`; `-1` |
| `get_info_cursor_attributes2_crc_bits` (forward-only) | `SQL_SUCCESS`; `0x881` (both CRC bits clear) | `SQL_SUCCESS`; `3983` (`0xF8F`; both CRC bits clear) |
| `get_info_cursor_attributes2_crc_bits` (static) | `SQL_SUCCESS`; `0x1881` (`CRC_EXACT` set, `CRC_APPROXIMATE` clear) | `SQL_SUCCESS`; `8065` (`0x1F81`; `CRC_EXACT` set, `CRC_APPROXIMATE` clear) |

The two mask values differ in the non-CRC capability bits (SQLSRV32 reports
its own server cursors; flex reports ADR 0010 section 8's capability-gated
set). The CRC bits themselves agree. The baseline scenario matches only the
call return, following the existing `get_info_cursor_attributes_*` precedent;
the flex mask values are pinned by the SDK test.

### Replay plan

- `DriverApi` methods needed: none new. The replay runner's `SQLGetDiagField`
  arm maps `SQL_DIAG_CURSOR_ROW_COUNT` to a read of the SQLLEN value.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs`
  over `test-data/expected/function-baselines.json`; the SDK tests are in
  `test-harness/tests/statement_diag_cursor_row_count.rs`.
- `PENDING_REPLAY` entries: none. The Phase 9 implementation has landed and all
  six scenarios are in the expected replayable set:
  `diag_cursor_row_count_static_exec_direct`,
  `diag_cursor_row_count_static_execute`,
  `diag_cursor_row_count_forward_only`,
  `diag_cursor_row_count_before_execute`,
  `diag_cursor_row_count_after_close`, and
  `get_info_cursor_attributes2_crc_bits` (return-only match).
- `REQUIRED_SCENARIOS` includes the six names; `function-baselines.json`
  includes the six captured records.
- Assertions: `step_matches` compares the captured return and, for the five
  diagnostic scenarios, the `result.value`; the SDK tests assert the values
  directly.

### Conflicts / pending

- **Driver-defined values.** The reference does not define
  `SQL_DIAG_CURSOR_ROW_COUNT` before execute, for a forward-only cursor, or
  after the cursor closes. The capture is the oracle there: `SQL_SUCCESS`
  with `-1`. This is not a deviation; the host follows the capture.
- **Static mask non-CRC bits.** SQLSRV32's static attributes-2 mask is
  `0x1F81`; flex's is `0x1881`. This is the existing capability-gated
  difference recorded in "Deviations to record in `docs/archive/deferred.md`" item 6,
  not a new deviation. The CRC bits agree (`CRC_EXACT` set, `CRC_APPROXIMATE`
  clear for static; both clear for forward-only).
- **Non-statement handle is reference-only through the DM.** The Driver
  Manager screens a non-statement handle before the driver, so no capture is
  possible; the direct-FFI SDK test pins `SQL_ERROR` per the verbatim SQL_ERROR
  condition.
- **Existing `SQL_DIAG_NUMBER`/`SQL_DIAG_RETURNCODE` behavior is unchanged.**
  Their header short-circuit and null-integer-pointer `SQL_ERROR` rule stay as
  they are; the new field joins that short-circuit before the record-number
  check.
- **`SQLLEN` vs `SQLULEN`.** The queue goal typed the field `SQLULEN`; the
  reference's Header Fields table types it `SQLLEN`. The host follows the
  reference. Both are 8 bytes on Win64, so no boundary difference exists.

---

## Bookmarks (ADR 0010 decision 12)

Bookmarks are supported on a static (scrollable) cursor only, gated by the
sidecar's `supports_bookmarks` hello bit (with `supports_static_cursor`). A
bookmark is the row's 1-based position in the static snapshot; the variable
form is 8 bytes little-endian, the fixed form the low 4 bytes. The section
covers column 0 (`SQLBindCol`/`SQLGetData`), `SQL_ATTR_USE_BOOKMARKS`,
`SQL_ATTR_FETCH_BOOKMARK_PTR`, `SQL_FETCH_BOOKMARK` in `SQLFetchScroll` and
`SQLExtendedFetch`, and the bookmark `SQLGetInfo` bits. The bookmark descriptor
record (column 0 in the IRD, `SQLDescribeCol(0)`, `SQLColAttribute(0)`, and the
implicit/explicit ARD record 0) is specified in "Bookmark descriptor record"
below. This is the section 10 deferral closed by task
`9-bookmark-descriptor-record`; it adds no SQL Server scenario and no capture
(the record is host-local and the wire already carries `Row.bookmark`).

**Phase 10 note.** Record 0 keeps the decision-12 single-cell binding:
`SQLBindCol(0)` stores one pointer that serves as both the indicator and the
octet-length cell, and the fetch writes the bookmark at the mode's width. The
per-record binding synthesis added for application columns (`SQL_DESC_DATA_PTR`
plus independent `SQL_DESC_INDICATOR_PTR`/`SQL_DESC_OCTET_LENGTH_PTR` overrides)
does not change record 0; the bookmark surface remains the mode's single C
target (`SQL_C_VARBOOKMARK` or `SQL_C_BOOKMARK`).

### Bookmark descriptor record

This subsection replaces the decision 10 deferral: the record is no longer
`07009` and is no longer deferred. It is host-only, so there is no new
`ScenarioDefinition` in `tools/sqlserver-baseline/Scenarios/`, no
`REQUIRED_SCENARIOS` entry, and no baseline row.

Reference (fetched once for this subsection; do not refetch):

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescrec-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17

#### Reference digest (verbatim)

**SQLDescribeCol**

> Returns: SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING,
> SQL\_ERROR, or SQL\_INVALID\_HANDLE.

> *ColumnNumber* [Input] Column number of result data, ordered sequentially in
> increasing column order, starting at 1. The *ColumnNumber* argument can also
> be set to 0 to describe the bookmark column.

> *ColumnName* [Output] ... This value is read from the SQL\_DESC\_NAME field
> of the IRD. If the column is unnamed or the column name cannot be determined,
> the driver returns an empty string.

> When *ColumnNumber* is equal to 0 (for a bookmark column), SQL\_BINARY is
> returned in *\*DataTypePtr* for variable-length bookmarks. (SQL\_INTEGER is
> returned if bookmarks are used by an ODBC 3.*x* application working with an
> ODBC 2.*x* driver or by an ODBC 2.*x* application working with an ODBC 3.*x*
> driver.)

> *ColumnSizePtr* [Output] ... the size (in characters) of the column on the
> data source. If the column size cannot be determined, the driver returns 0.

> *DecimalDigitsPtr* [Output] ... If the number of decimal digits cannot be
> determined or is not applicable, the driver returns 0.

> *NullablePtr* [Output] ... This value is read from the SQL\_DESC\_NULLABLE
> field of the IRD. The value is one of the following: SQL\_NO\_NULLS ...
> SQL\_NULLABLE ... SQL\_NULLABLE\_UNKNOWN ...

SQLSTATE rows that name column 0 or the result set:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07005 | Prepared statement not a *cursor-specification* | The statement associated with the *StatementHandle* did not return a result set. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ColumnNumber* was equal to 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement option was SQL\_UB\_OFF. The value specified for the argument *ColumnNumber* was greater than the number of columns in the result set. |
| HY010 | Function sequence error | (DM) ... The function was called prior to calling **SQLPrepare**, **SQLExecute**, or a catalog function on the statement handle. ... |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. |

**SQLColAttribute**

> *ColumnNumber* [Input] The number of the record in the IRD from which the
> field value is to be retrieved. ... Column 0 can be specified in this
> argument, but all values except SQL\_DESC\_TYPE and SQL\_DESC\_OCTET\_LENGTH
> will return undefined values.

> SQL\_DESC\_TYPE (ODBC 3.0) [*NumericAttributePtr*] ... When *ColumnNumber* is
> equal to 0, SQL\_BINARY is returned for variable-length bookmarks and
> SQL\_INTEGER is returned for fixed-length bookmarks.

> SQL\_DESC\_COUNT (ODBC 1.0) [*NumericAttributePtr*] The number of columns
> available in the result set. This returns 0 if there are no columns in the
> result set. The value in the *ColumnNumber* argument is ignored. This
> information is returned from the SQL\_DESC\_COUNT header field of the IRD.

> Returns: SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING,
> SQL\_ERROR, or SQL\_INVALID\_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07005 | Prepared statement not a *cursor-specification* | The statement associated with the *StatementHandle* did not return a result set and *FieldIdentifier* was not SQL\_DESC\_COUNT. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for *ColumnNumber* was equal to 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was SQL\_UB\_OFF. The value specified for the argument *ColumnNumber* was greater than the number of columns in the result set. |
| HY010 | Function sequence error | (DM) ... The function was called prior to calling **SQLPrepare**, **SQLExecDirect**, or a catalog function for the *StatementHandle*. ... |

**SQLGetDescField / SQLGetDescRec**

> *RecNumber* [Input] ... Descriptor records are numbered from 0, with record
> number 0 being the bookmark record. If the *FieldIdentifier* argument
> indicates a header field, *RecNumber* is ignored. If *RecNumber* is less than
> or equal to SQL\_DESC\_COUNT but the row does not contain data for a column or
> parameter, a call to **SQLGetDescField** will return the default values of the
> fields. (SQLGetDescField)

> *RecNumber* [Input] ... Descriptor records are numbered from 1, with record
> number 0 being the bookmark record. The *RecNumber* argument must be less
> than or equal to the value of SQL\_DESC\_COUNT. If *RecNumber* is less than
> or equal to SQL\_DESC\_COUNT but the row does not contain data for a column or
> parameter, a call to **SQLGetDescRec** will return the default values of the
> fields. (SQLGetDescRec)

> Returns (SQLGetDescField): SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO,
> SQL\_ERROR, SQL\_NO\_DATA, or SQL\_INVALID\_HANDLE.
>
> SQL\_NO\_DATA is returned if *RecNumber* is greater than the current number
> of descriptor records.
>
> SQL\_NO\_DATA is returned if *DescriptorHandle* is an IRD handle and the
> statement is in the prepared or executed state but there was no open cursor
> associated with it.

> Returns (SQLGetDescRec): SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO,
> SQL\_ERROR, SQL\_NO\_DATA, or SQL\_INVALID\_HANDLE. (The same two
> SQL\_NO\_DATA rows apply.)

> A call to **SQLGetDescField** can return the setting of any field in any
> descriptor type, including header fields, record fields, and bookmark fields.

SQLSTATE rows that name record 0:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | SQLGetDescField: (DM) The *RecNumber* argument was equal to 0, the SQL\_ATTR\_USE\_BOOKMARK statement attribute was SQL\_UB\_OFF, and the *DescriptorHandle* argument was an IRD handle. (This error can be returned for an explicitly allocated descriptor only if the descriptor is associated with a statement handle.) The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument was an IPD handle. The *RecNumber* argument was less than 0. |
| 07009 | Invalid descriptor index | SQLGetDescRec: The *FieldIdentifier* argument was a record field, the *RecNumber* argument was set to 0, and the *DescriptorHandle* argument was an IPD handle. (DM) The *RecNumber* argument was set to 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF, and the *DescriptorHandle* argument was an IRD handle. The *RecNumber* argument was less than 0. |
| HY007 | Associated statement is not prepared | *DescriptorHandle* was associated with a *StatementHandle* as an IRD, and the associated statement handle had not been prepared or executed. |

**SQLSetDescField / SQLSetDescRec**

> *RecNumber* [Input] ... Descriptor records are numbered from 0, with record
> number 0 being the bookmark record. The *RecNumber* argument is ignored for
> header fields. (SQLSetDescField)

> *RecNumber* [Input] ... Descriptor records are numbered from 0, with record
> number 0 being the bookmark record. This argument must be equal to or greater
> than 0. If *RecNumber* is greater than the value of SQL\_DESC\_COUNT,
> SQL\_DESC\_COUNT is changed to the value of *RecNumber*. (SQLSetDescRec)

> A *RecNumber* of 0 is used to set bookmark fields.

> The statement attribute SQL\_ATTR\_USE\_BOOKMARKS should always be set before
> calling **SQLSetDescField** to set bookmark fields. While this is not
> mandatory, it is strongly recommended.

> If the value in SQL\_DESC\_COUNT is explicitly set to 0 and the field is in an
> ARD, all data buffers except a bound bookmark column are released.

> The record count in this field of an ARD does not include a bound bookmark
> column. The only way to unbind a bookmark column is to set the
> SQL\_DESC\_DATA\_PTR field to a null pointer.

> The *DataPtr* argument can be set to a null pointer to set the
> SQL\_DESC\_DATA\_PTR field to a null pointer. If the handle in the
> *DescriptorHandle* argument is associated with an ARD, this unbinds the
> column. (SQLSetDescRec)

> After one of the fields listed in step 1 has been set, and data type
> attributes have been set, the application can set SQL\_DESC\_DATA\_PTR. This
> prompts a consistency check of descriptor fields. If the application changes
> the data type or attributes after setting the SQL\_DESC\_DATA\_PTR field, the
> driver sets SQL\_DESC\_DATA\_PTR to a null pointer, unbinding the record.

Returns (both): SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

The `07009` row (verbatim, both pages):

> The *RecNumber* argument was set to 0, and the *DescriptorHandle* referred to
> an IPD handle. The *RecNumber* argument was less than 0. The *RecNumber*
> argument was greater than the maximum number of columns or parameters that the
> data source can support, and the *DescriptorHandle* argument was an APD, IPD,
> or ARD. The *RecNumber* argument was equal to 0, and the *DescriptorHandle*
> argument referred to an implicitly allocated APD. (This error does not occur
> with an explicitly allocated application descriptor because it is not known
> whether an explicitly allocated application descriptor is an APD or ARD until
> execute time.)

`SQLSetDescField`'s `HY016` row:

> The *DescriptorHandle* argument was associated with an IRD, and the
> *FieldIdentifier* argument was not SQL\_DESC\_ARRAY\_STATUS\_PTR or
> SQL\_DESC\_ROWS\_PROCESSED\_PTR.

**SQLBindCol argument mappings (the ARD record 0 write path)**

Verbatim from the SQLBindCol page (fetched for the bookmark section above; do
not refetch), "Argument Mappings":

> Sets the SQL\_DESC\_DATA\_PTR field to the value of *TargetValuePtr*.

> Sets the SQL\_DESC\_OCTET\_LENGTH field to the value of *BufferLength*.

> Sets the SQL\_DESC\_INDICATOR\_PTR field to the value of
> *StrLen\_or\_IndPtr*.

> Sets the SQL\_DESC\_OCTET\_LENGTH\_PTR field to the value of
> *StrLen\_or\_IndPtr*.

So `SQLBindCol(0)` sets both pointer fields to `StrLen_or_IndPtr` (the same
address, or both null when the application passes a null indicator pointer),
and a direct `SQLSetDescField`/`SQLSetDescRec` record-0 write sets them from its
own `StringLengthPtr` and `IndicatorPtr` arguments independently. The record
must expose the two pointer fields separately.

#### Frozen record shape

The reference fixes the bookmark column's type and name/unnamed state; it
leaves the metadata values and the ARD record defaults to the driver. Those are
driver-defined below (ADR 0010 decision 12: variable is 8 bytes, fixed is 4).

**IRD column 0 (read-only; `SQLDescribeCol(0)`, `SQLColAttribute(0)`,
`SQLGetDescField`/`SQLGetDescRec(IRD, 0)`):**

| Field | Variable (`SQL_UB_VARIABLE`) | Fixed (`SQL_UB_FIXED`/`SQL_UB_ON`) | Basis |
| --- | --- | --- | --- |
| `SQL_DESC_NAME` | `""` (empty) | `""` (empty) | reference: unnamed column returns an empty string |
| `SQL_DESC_UNNAMED` | `SQL_UNNAMED` (1) | `SQL_UNNAMED` (1) | reference: no name/alias -> `SQL_UNNAMED` |
| `SQL_DESC_LABEL` | `""` (empty) | `""` (empty) | reference: unlabeled and unnamed -> empty string |
| `SQL_DESC_TYPE` | `SQL_BINARY` (-2) | `SQL_INTEGER` (4) | reference (SQLColAttribute `SQL_DESC_TYPE`) |
| `SQL_DESC_CONCISE_TYPE` | `SQL_BINARY` (-2) | `SQL_INTEGER` (4) | non-datetime: TYPE == CONCISE_TYPE |
| `SQL_DESC_OCTET_LENGTH` | 8 | 4 | driver-defined: decision 12 protocol maximum / fixed width |
| `SQL_DESC_PRECISION` | 0 | 10 | driver-defined: binary precision 0; integer column size 10 |
| `SQL_DESC_SCALE` | 0 | 0 | reference: undefined for non-numeric -> 0 |
| `SQL_DESC_NULLABLE` | `SQL_NULLABLE` (1) | `SQL_NULLABLE` (1) | driver-defined (reference silent) |
| `SQL_DESC_DISPLAY_SIZE` | 16 | 11 | driver-defined: 2 hex digits per byte; integer 11 |
| `SQL_DESC_COUNT` (header) | N | N | reference: the count excludes the bookmark record |

`SQLDescribeCol(0)` outputs: `ColumnName` `""`, `NameLengthPtr` 0,
`DataTypePtr` = `SQL_DESC_CONCISE_TYPE` (-2 variable / 4 fixed),
`ColumnSizePtr` 8 variable / 10 fixed, `DecimalDigitsPtr` 0, `NullablePtr` 1.
`ColumnSizePtr` is the character size, not the octet length: binary 8 bytes is
8 characters; integer 10 digits is 10. `SQLColAttribute(0)` defines only
`SQL_DESC_TYPE` and `SQL_DESC_OCTET_LENGTH`; `SQL_DESC_COUNT` ignores
`ColumnNumber` and reports N; every other field is "undefined" per the
reference, so the host may return the values above but the tests do not assert
them through `SQLColAttribute` (they are asserted through `SQLGetDescField`).
The ODBC 2.x aliases follow the existing mapping: the Driver Manager maps
`SQL_COLUMN_COUNT`/`SQL_COLUMN_NAME`/`SQL_COLUMN_NULLABLE` to
`SQL_DESC_COUNT`/`SQL_DESC_NAME`/`SQL_DESC_NULLABLE`, and an ODBC 3.x driver
must accept the distinct `SQL_COLUMN_LENGTH` (3), `SQL_COLUMN_PRECISION` (4),
and `SQL_COLUMN_SCALE` (5) identifiers; for column 0 they read the same
driver-defined record fields as their `SQL_DESC_*` counterparts. The
informational fields (`SQL_DESC_TYPE_NAME`, `SQL_DESC_LITERAL_PREFIX`/
`SUFFIX`, `SQL_DESC_LOCAL_TYPE_NAME`, the table/schema/catalog names, and the
searchable/updatable/case-sensitive family) are undefined for column 0 and are
not asserted.

**ARD record 0 (the column-0 bookmark binding; implicit or explicit
application descriptor, after `SQLBindCol(0)` or a record-0 write):**

Before any bind or record-0 write, the record reads the generic
application-record defaults, not a mode-shaped record: `SQL_DESC_TYPE`/
`SQL_DESC_CONCISE_TYPE` `SQL_C_DEFAULT` (99), `SQL_DESC_OCTET_LENGTH` 0, and
`SQL_DESC_DATA_PTR`/`SQL_DESC_INDICATOR_PTR`/`SQL_DESC_OCTET_LENGTH_PTR` null.
The bookmark mode decides the C target and length that `SQLBindCol(0)` writes,
not the unbound defaults.

| Field | Variable | Fixed | Basis |
| --- | --- | --- | --- |
| `SQL_DESC_TYPE` | `SQL_C_VARBOOKMARK` = `SQL_C_BINARY` (-2) | `SQL_C_BOOKMARK` = `SQL_C_ULONG` (-18) | decision 12 / `SQLBindCol(0)` target contract |
| `SQL_DESC_CONCISE_TYPE` | -2 | -18 | non-datetime: TYPE == CONCISE_TYPE |
| `SQL_DESC_OCTET_LENGTH` | 8 | 4 | decision 12; SQLBindCol mapping ("Sets the SQL_DESC_OCTET_LENGTH field to the value of BufferLength") |
| `SQL_DESC_PRECISION` | 0 | 0 | not applicable to the C binding |
| `SQL_DESC_SCALE` | 0 | 0 | not applicable |
| `SQL_DESC_DATA_PTR` | `TargetValuePtr` | `TargetValuePtr` | SQLBindCol mapping; direct record-0 write sets it from `DataPtr` |
| `SQL_DESC_INDICATOR_PTR` | `StrLen_or_IndPtr` | `StrLen_or_IndPtr` | SQLBindCol mapping; direct record-0 write sets it from `IndicatorPtr` |
| `SQL_DESC_OCTET_LENGTH_PTR` | `StrLen_or_IndPtr` | `StrLen_or_IndPtr` | SQLBindCol mapping; direct record-0 write sets it from `StringLengthPtr` |
| `SQL_DESC_COUNT` (header) | N (unchanged) | N (unchanged) | reference: ARD count excludes the bookmark |

After `SQLBindCol(0)` the two pointer fields hold the same address
(`StrLen_or_IndPtr`), or both are null when the application passed a null
indicator pointer. A direct `SQLSetDescField`/`SQLSetDescRec` record-0 write
sets them independently from `StringLengthPtr` and `IndicatorPtr`, so the
record exposes them separately; the decision-12 fetch uses the indicator
pointer as its one length/indicator cell (the existing single-`indicator`
binding), and when both were set by `SQLBindCol` they are the same address.
`SQLSetDescField`/`SQLSetDescRec` record 0 on the implicit ARD and on an
explicitly allocated application descriptor write these fields; a non-null
`SQL_DESC_DATA_PTR` installs/replaces the bookmark binding and a null one
unbinds it, and `SQL_DESC_COUNT` never changes. `SQLBindCol(0)` and the ARD
record 0 are one binding: after `SQLBindCol(0)` the record reads the buffer,
indicator, and length pointer the bind supplied, and a record-0 write updates
the buffer the fetch fills. The fixed/variable type and length follow the
effective `SQL_ATTR_USE_BOOKMARKS` mode; the reference recommends setting the
attribute before a record-0 write, and the host accepts the write either way.

#### Accessibility, gating, and SQLSTATE matrix

The IRD record is virtual: it never counts in `SQL_DESC_COUNT` (which stays N)
and never changes `SQLNumResultCols` (N result columns; the bookmark is not
counted). The tests open a bookmark-capable static cursor (the sidecar
advertised both `supports_static_cursor` and `supports_bookmarks`); the record
values follow the mode snapshotted at cursor open.

| Operation | `SQL_UB_OFF` | bookmarks on, no open cursor | bookmarks on, open cursor | Driver-defined? |
| --- | --- | --- | --- | --- |
| `SQLDescribeCol(0)` | `SQL_ERROR`/07009 | `SQL_SUCCESS` (metadata known after prepare/execute) | `SQL_SUCCESS` | reference gates on USE_BOOKMARKS only |
| `SQLColAttribute(0, SQL_DESC_COUNT)` | `SQL_SUCCESS`, N | `SQL_SUCCESS`, N | `SQL_SUCCESS`, N | no (reference) |
| `SQLColAttribute(0, SQL_DESC_TYPE/OCTET_LENGTH)` | `SQL_ERROR`/07009 | `SQL_SUCCESS`, shape | `SQL_SUCCESS`, shape | no |
| `SQLColAttribute(0, other field)` | `SQL_ERROR`/07009 | `SQL_SUCCESS`, undefined | `SQL_SUCCESS`, undefined | value driver-defined |
| `SQLGetDescField`/`SQLGetDescRec(IRD, 0)` | `SQL_ERROR`/07009 | `SQL_NO_DATA` | `SQL_SUCCESS`, shape | no |
| `SQLSetDescField`/`SQLSetDescRec(IRD, 0)` | `SQL_ERROR`/HY016 | `SQL_ERROR`/HY016 | `SQL_ERROR`/HY016 | no |
| `SQLGetDescField`/`SQLGetDescRec(implicit ARD, 0)` | `SQL_SUCCESS` | `SQL_SUCCESS` | `SQL_SUCCESS` | reference (no 07009 row) |
| `SQLSetDescField`/`SQLSetDescRec(implicit ARD, 0)` | `SQL_SUCCESS` | `SQL_SUCCESS` | `SQL_SUCCESS` | reference (no 07009 row) |
| `SQLGet`/`SQLSetDesc*(explicit descriptor, 0)` | `SQL_SUCCESS` | `SQL_SUCCESS` | `SQL_SUCCESS` | reference (exempt from 07009) |
| `SQLGet`/`SQLSetDesc*(APD or IPD, 0)` | `SQL_ERROR`/07009 | `SQL_ERROR`/07009 | `SQL_ERROR`/07009 | no |
| any record field with a negative `RecNumber` | `SQL_ERROR`/07009 | `SQL_ERROR`/07009 | `SQL_ERROR`/07009 | no |

Precedence is the existing one: a stale or disconnected handle is
`SQL_INVALID_HANDLE`; `HY010` before prepare/execute; a non-query is `07005`
before the column index (except `SQL_DESC_COUNT`, which succeeds with 0); then
the column-0/bookmarks gate. The `SQLDescribeCol`/`SQLColAttribute` column-0
07009 applies only when `SQL_ATTR_USE_BOOKMARKS` is `SQL_UB_OFF`; a bookmark
mode cannot be non-OFF without the sidecar's bookmark capability (`HYC00`).

**Bookmarks off (the ARD record 0 still exists).** The implicit and explicit
ARD record 0 is readable and writable with `SQL_UB_OFF`; the mode only decides
the shape that `SQLBindCol(0)` and the descriptor defaults use, not whether the
record exists or is accessible. Never-written fields read the generic
application-record defaults stated above (`SQL_C_DEFAULT` 99, OCTET_LENGTH 0,
all three pointers null). A `SQL_DESC_DATA_PTR` written while OFF is stored and
read back, but it is not an active fetch binding while the effective mode is
OFF: the fetch writes no column-0 cell and does not error. This preserves the
decision-12 invariant that a column-0 binding never reaches an OFF-mode fetch.
If the application later opens the cursor with a non-OFF mode, the stored
record-0 `SQL_DESC_DATA_PTR` is the bookmark binding the fetch fills.

**Out of scope / unchanged (architect decision).** The generic reference rule
that setting `SQL_DESC_TYPE` or a type attribute after `SQL_DESC_DATA_PTR`
clears `SQL_DESC_DATA_PTR` and unbinds the record (SQLSetDescField "Sequence of
Setting Descriptor Fields" step 3) is not implemented by this slice. It is
pre-existing generic descriptor behavior and applies to every ARD record, not
just the bookmark; this task leaves it unchanged. The architect records it in
`docs/archive/deferred.md`.

#### Host-only coverage

No SQL Server scenario or capture exists for this record (SQLSRV32 has no
bookmark descriptor record to capture, and the host is the oracle). Proven by
these tests; the implementation commit adds them and moves nothing else.

Unit tests in `sdk/src/odbc/descriptor/mod.rs`:

- `bookmark_record_shape_follows_the_use_bookmarks_mode` - the IRD record 0 for
  variable reads TYPE/CONCISE_TYPE `SQL_BINARY` (-2), OCTET_LENGTH 8,
  PRECISION 0, SCALE 0, NULLABLE 1, UNNAMED 1, NAME `""`, LABEL `""`,
  DISPLAY_SIZE 16; for fixed reads TYPE/CONCISE_TYPE `SQL_INTEGER` (4),
  OCTET_LENGTH 4, PRECISION 10, SCALE 0, NULLABLE 1, DISPLAY_SIZE 11.
- `bookmark_record_does_not_change_the_descriptor_count` - materialize two
  result columns (`SQL_DESC_COUNT` 2); write record 0 on the ARD and read
  record 0 on the IRD, and assert the count is still 2 and the record 1/2
  metadata is untouched. The IRD record-0 write is `HY016`, so the test only
  reads record 0 on the IRD.
- `ard_bookmark_record_reflects_the_bind_col_binding` - bind a variable
  bookmark (`bookmark_binding`) and read the ARD record 0: TYPE/CONCISE_TYPE
  `SQL_C_BINARY` (-2), OCTET_LENGTH 8, DATA_PTR the buffer, INDICATOR_PTR the
  indicator, OCTET_LENGTH_PTR the indicator (the same address, because
  `SQLBindCol` sets both pointer fields from `StrLen_or_IndPtr`); a null
  `SQL_DESC_DATA_PTR` write unbinds and the count is unchanged. Repeat for a
  fixed binding: TYPE `SQL_C_ULONG` (-18), OCTET_LENGTH 4.
- `ard_bookmark_record_zero_data_ptr_written_while_off_is_stored_but_inactive` -
  with `SQL_UB_OFF`, an unbound ARD record 0 reads TYPE/CONCISE
  `SQL_C_DEFAULT` (99), OCTET_LENGTH 0, and the three pointers null; a
  record-0 `SQL_DESC_DATA_PTR`/`SQL_DESC_INDICATOR_PTR` write succeeds, is read
  back, and does not change the count; the record is not an active fetch
  binding while the mode is OFF (the host stores the pointers but the OFF-mode
  fetch writes no column-0 cell and does not error).
- `ird_bookmark_record_write_is_rejected` - a record-0 write on the IRD is
  `DescriptorSetError::ImplementationRow` (HY016) for every field.
- `explicit_descriptor_accepts_a_bookmark_record_while_apd_and_ipd_reject_it` -
  `Descriptor::explicit` accepts a record-0 OCTET_LENGTH/TYPE write and reads it
  back; an implicit APD and an implicit IPD reject record 0 with
  `InvalidIndex` (07009); a negative record number is `InvalidIndex`.

ABI tests in `sdk/abi-tests/tests/statement_descriptor.rs` (through the DLL):

- `describe_col_bookmark_record_through_the_dll` - open the mock static cursor
  with `SQL_UB_VARIABLE`; `SQLDescribeCol(0)` is `SQL_SUCCESS` with `ColumnName`
  `""`, `NameLengthPtr` 0, `DataTypePtr` -2, `ColumnSizePtr` 8,
  `DecimalDigitsPtr` 0, `NullablePtr` 1; `SQLNumResultCols` is still 1. A second
  statement with `SQL_UB_ON` reads `DataTypePtr` 4, `ColumnSizePtr` 10.
- `col_attribute_bookmark_record_through_the_dll` - `SQLColAttribute(0,
  SQL_DESC_TYPE)` -2 (variable) / 4 (fixed), `SQL_DESC_OCTET_LENGTH` 8 / 4, and
  `SQL_DESC_COUNT` 1.
- `get_desc_bookmark_record_through_the_dll` - obtain the IRD and ARD via
  `SQLGetStmtAttr`; `SQLGetDescField(IRD, 0, OCTET_LENGTH/TYPE/PRECISION/
  SCALE/NULLABLE/UNNAMED)` and `SQLGetDescRec(IRD, 0)` return the frozen shape;
  after `SQLBindCol(0)`, `SQLGetDescField(ARD, 0, SQL_DESC_DATA_PTR/
  INDICATOR_PTR/OCTET_LENGTH_PTR)` reports non-null/non-null/non-null
  (`INDICATOR_PTR` and `OCTET_LENGTH_PTR` are both the bind's
  `StrLen_or_IndPtr`) and `SQL_DESC_TYPE`/`OCTET_LENGTH` -2/8.
- `set_desc_bookmark_record_through_the_dll` - `SQLSetDescRec(ARD, 0,
  SQL_C_BINARY, 0, 8, 0, 0, buffer, null, indicator)` and `SQLSetDescField(ARD,
  0, SQL_DESC_OCTET_LENGTH, 8)` return `SQL_SUCCESS` and read back; the write
  sets the two pointer fields independently, so `SQL_DESC_INDICATOR_PTR` is the
  indicator and `SQL_DESC_OCTET_LENGTH_PTR` is null for that call; a null
  `SQL_DESC_DATA_PTR` unbinds; an explicit descriptor record 0 is accepted; an
  implicit APD and the IPD record 0 are `07009`; an IRD record 0 write is
  `HY016`; `SQL_DESC_COUNT` stays 1.

Harness tests in `test-harness/tests/statement_bookmarks.rs` (mock sidecar):

- `bookmark_descriptor_record_is_exposed_on_the_static_cursor` - set
  `SQL_ATTR_CURSOR_TYPE` to `SQL_CURSOR_STATIC` and `SQL_ATTR_USE_BOOKMARKS` to
  `SQL_UB_VARIABLE`, execute `STATIC_QUERY`, then read the metadata (the
  `SQLDescribeCol(0)`/`SQLColAttribute(0)`/IRD values use the executed
  statement). Assert `SQLNumResultCols` 1; `describe_col(0)` SQL_SUCCESS with
  the variable shape above; `col_attribute_numeric(0,
  SQL_DESC_TYPE/OCTET_LENGTH/COUNT)` = -2 / 8 / 1;
  `get_desc_field_numeric(ird, 0, SQL_DESC_OCTET_LENGTH)` 8 and
  `get_desc_field_numeric(ird, 0, SQL_DESC_TYPE)` -2; `get_desc_rec(ird, 0)`
  TYPE -2, SUBTYPE 0, LENGTH 8, PRECISION 0, SCALE 0, NULLABLE 1, NAME `""`.
- `bookmark_descriptor_record_bind_and_fetch_still_work` - in order: set
  `SQL_ATTR_CURSOR_TYPE` to `SQL_CURSOR_STATIC` and `SQL_ATTR_USE_BOOKMARKS` to
  `SQL_UB_VARIABLE`, call `SQLBindCol(0, SQL_C_VARBOOKMARK, buffer, 8,
  &indicator)`, execute, then read the ARD record 0 (TYPE -2, OCTET_LENGTH 8,
  DATA_PTR non-null, INDICATOR_PTR non-null, OCTET_LENGTH_PTR non-null - the
  same address as the indicator, `SQL_DESC_COUNT` 1), then fetch.
  `SQLFetchScroll(SQL_FETCH_NEXT)` writes the row-1 bookmark (indicator 8,
  bytes 1 little-endian) and `SQLFetch` writes row 2. A separate fixed-mode
  statement (`SQL_UB_ON`, `SQL_C_BOOKMARK`) reads TYPE -18, OCTET_LENGTH 4 and
  fetches indicator 4. This test uses only the 3.x fetches; it does not mix
  `SQLExtendedFetch` with them.
- `bookmark_record_zero_data_ptr_written_while_off_does_not_fetch` - with
  `SQL_UB_OFF`, write `SQL_DESC_DATA_PTR`/`SQL_DESC_INDICATOR_PTR` on the
  implicit ARD record 0, read them back, execute and `SQLFetchScroll`, and
  assert the fetch succeeds and writes no column-0 cell (the buffer and
  indicator are unchanged); the count is unchanged.

Closeout `DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit` (record 0,
reference-first per ADR 0010 decision 14). SQLSRV32 returns `07009` for the
populated implicit ARD record 0 with bookmarks off; the host accepts it with
`SQL_SUCCESS` and rejects implicit APD/IPD record 0 with `07009`. Both
phase-5 scenarios (`get_desc_rec_bookmark_rec_number_application` and
`get_desc_rec_w_bookmark_rec_number_application`) keep the capture as a
documented deviation and stay explicit `PENDING_REPLAY`; no scenario, capture,
or baseline changes. In addition to the existing ABI tests listed above
(`describe_col_bookmark_record_through_the_dll`,
`col_attribute_bookmark_record_through_the_dll`,
`get_desc_bookmark_record_through_the_dll`,
`set_desc_bookmark_record_through_the_dll`), `get_desc_rec_through_the_dll` and
`get_desc_rec_w_through_the_dll` in the same file cover explicit-descriptor and
IRD record 0; the coder adds
`get_desc_rec_bookmark_record_through_the_dll` in
`sdk/abi-tests/tests/statement_descriptor.rs` pinning, for both
`SQLGetDescRec` and `SQLGetDescRecW` on a statement with `SQLBindCol(1)` and
bookmarks off: implicit ARD record 0 `SQL_SUCCESS` (default TYPE
`SQL_C_DEFAULT` 99, OCTET_LENGTH 0), implicit APD/IPD record 0
`SQL_ERROR`/`07009` (SQLSTATE on `SQL_HANDLE_DESC`), explicit descriptor
record 0 `SQL_SUCCESS`, and IRD record 0 `SQL_ERROR`/`07009`.

Reference (fetched for this section):

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17 (attributes; the Returns/SQLSTATE tables are in the digest above)
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17 (the full digest above already carries the bookmark SQLSTATEs)

### SQLBindCol reference digest (verbatim)

Signature:

```c
SQLRETURN SQLBindCol(
     SQLHSTMT       StatementHandle,
     SQLUSMALLINT   ColumnNumber,
     SQLSMALLINT    TargetType,
     SQLPOINTER     TargetValuePtr,
     SQLLEN         BufferLength,
     SQLLEN *       StrLen_or_IndPtr);
```

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL\_C\_BOOKMARK or SQL\_C\_VARBOOKMARK. |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL\_C\_DEFAULT. |
| HY010 | Function sequence error | (DM) ... |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) ... |
| HYC00 | Optional feature not implemented | ... The argument *ColumnNumber* was 0 and the driver does not support bookmarks. ... |
| HYT01 | Connection timeout expired | ... |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |

Argument rules (verbatim, the parts this spec relies on):

> *ColumnNumber* [Input] Number of the result set column to bind. Columns are
> numbered in increasing column order starting at 0, where column 0 is the
> bookmark column. If bookmarks are not used - that is, the
> SQL\_ATTR\_USE\_BOOKMARKS statement attribute is set to SQL\_UB\_OFF - then
> column numbers start at 1.

> *BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. ...
> **SQLBindCol** returns SQLSTATE HY090 (Invalid string or buffer length) when
> *BufferLength* is less than 0 but not when *BufferLength* is 0. ...

> Note
>
> The statement attribute SQL\_ATTR\_USE\_BOOKMARKS should always be set before
> binding a column to column 0. This is not required but is strongly
> recommended.

### SQLGetData reference digest (verbatim)

Signature:

```c
SQLRETURN SQLGetData(
      SQLHSTMT       StatementHandle,
      SQLUSMALLINT   Col_or_Param_Num,
      SQLSMALLINT    TargetType,
      SQLPOINTER     TargetValuePtr,
      SQLLEN         BufferLength,
      SQLLEN *       StrLen_or_IndPtr);
```

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim, the rows this section relies on):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col\_or\_Param\_Num*, could be retrieved in a single call ... (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col\_or\_Param\_Num* was 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. The value specified for the argument *Col\_or\_Param\_Num* was greater than the number of columns in the result set. ... |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. ... |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL\_C\_DEFAULT, SQL\_ARD\_TYPE (in case of retrieving column data), or SQL\_APD\_TYPE (in case of retrieving parameter data). (DM) The argument *Col\_or\_Param\_Num* was 0, and the argument *TargetType* was not SQL\_C\_BOOKMARK for a fixed-length bookmark or SQL\_C\_VARBOOKMARK for a variable-length bookmark. |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. ... |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col\_or\_Param\_Num* argument was set to 0, and the driver was an ODBC 2.*x* driver. |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. ... |

Comments (verbatim, the parts this spec relies on):

> The bookmark column is column number 0; this can be specified only if
> bookmarks are enabled.

> ... if a driver supports bookmarks, it must always support the ability to
> call **SQLGetData** for column 0, even if it does not allow applications to
> call **SQLGetData** for other columns before the last bound column. ...

> Variable-length bookmarks can be returned in parts by **SQLGetData**. As with
> other data, a call to **SQLGetData** to return variable-length bookmarks in
> parts will return SQLSTATE 01004 (String data, right truncated) and
> SQL\_SUCCESS\_WITH\_INFO when there is more data to be returned. This is
> different than the case when a variable-length bookmark is truncated by a
> call to **SQLFetch** or **SQLFetchScroll**, which returns SQL\_ERROR and
> SQLSTATE 22001 (String data, right truncated).

### SQLExtendedFetch reference digest (verbatim)

Signature:

```c
SQLRETURN SQLExtendedFetch(
      SQLHSTMT         StatementHandle,
      SQLUSMALLINT     FetchOrientation,
      SQLLEN           FetchOffset,
      SQLULEN *        RowCountPtr,
      SQLUSMALLINT *   RowStatusArray);
```

Returns:

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NO\_DATA,
> SQL\_STILL\_EXECUTING, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

Diagnostics SQLSTATE table (verbatim, the rows this section relies on):

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | A data value could not be converted to the C data type specified by *TargetType* in **SQLBindCol**. |
| 07009 | Invalid descriptor index | Column 0 was bound with **SQLBindCol**, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. |
| 24000 | Invalid cursor state | The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. |
| HY010 | Function sequence error | (DM) ... (DM) **SQLExtendedFetch** was called for the *StatementHandle* after **SQLFetch** or **SQLFetchScroll** was called and before **SQLFreeStmt** was called with the SQL\_CLOSE option. ... |
| HY106 | Fetch type out of range | (DM) The value specified for the argument *FetchOrientation* was invalid. ... The argument *FetchOrientation* was SQL\_FETCH\_BOOKMARK, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_OFF. The value of the SQL\_CURSOR\_TYPE statement option was SQL\_CURSOR\_FORWARD\_ONLY, and the value of argument *FetchOrientation* was not SQL\_FETCH\_NEXT. The argument *FetchOrientation* was SQL\_FETCH\_RESUME. |
| HY111 | Invalid bookmark value | The argument *FetchOrientation* was SQL\_FETCH\_BOOKMARK, and the bookmark specified in the *FetchOffset* argument was not valid. |
| HYC00 | Optional feature not implemented | Driver or data source does not support the specified fetch type. ... |

Argument rules (verbatim):

> *FetchOffset* [Input] Number of the row to fetch. This is the same as
> *FetchOffset* in **SQLFetchScroll**, with one exception. When
> *FetchOrientation* is SQL\_FETCH\_BOOKMARK, *FetchOffset* is a fixed-length
> bookmark, not an offset from a bookmark. In other words,
> **SQLExtendedFetch** retrieves the bookmark from this argument, not the
> SQL\_ATTR\_FETCH\_BOOKMARK\_PTR statement attribute. It does not support
> variable-length bookmarks and does not support fetching a rowset at an offset
> (other than 0) from a bookmark.

Comments (verbatim):

> **SQLExtendedFetch** and **SQLFetchScroll** use different methods to retrieve
> the bookmark when *FetchOrientation* is SQL\_FETCH\_BOOKMARK.
> **SQLExtendedFetch** does not support variable-length bookmarks or fetching
> rowsets at an offset other than 0 from a bookmark.

### SQL_ATTR_FETCH_BOOKMARK_PTR and SQL_ATTR_USE_BOOKMARKS (verbatim)

> **SQL\_ATTR\_FETCH\_BOOKMARK\_PTR** (ODBC 3.0) A SQLLEN \* that points to a
> binary bookmark value. When **SQLFetchScroll** is called with
> *fFetchOrientation* equal to SQL\_FETCH\_BOOKMARK, the driver picks up the
> bookmark value from this field. This field defaults to a null pointer. ...

> **SQL\_ATTR\_USE\_BOOKMARKS** (ODBC 2.0) An SQLULEN value that specifies
> whether an application will use bookmarks with a cursor: SQL\_UB\_OFF = Off
> (the default) SQL\_UB\_VARIABLE = An application will use bookmarks with a
> cursor, and the driver will provide variable-length bookmarks if they are
> supported. SQL\_UB\_FIXED is deprecated in ODBC *3.x*. ... To use bookmarks
> with a cursor, the application must specify this attribute with the
> SQL\_UB\_VARIABLE value before opening the cursor.

The open-cursor `24000`, prepared-statement `HY011`, and `HY024` rows are in
the SQLSetStmtAttr digest above. ADR 0010 decision 12 orders the open-cursor
gate before the value check (`24000` for any value, including an undefined
one).

### SQLGetInfo bookmark bits (verbatim)

> SQL\_CA1\_BOOKMARK = A *FetchOrientation* argument of SQL\_FETCH\_BOOKMARK is
> supported in a call to **SQLFetchScroll** when the cursor is a dynamic
> cursor.

> **SQL\_BOOKMARK\_PERSISTENCE** (ODBC Version 2.0) An SQLUINTEGER bitmask
> enumerating the operations through which bookmarks persist. The following
> bitmasks are used together with the flag to determine through which options
> bookmarks persist: SQL\_BP\_CLOSE = Bookmarks are valid after an application
> calls **SQLFreeStmt** with the SQL\_CLOSE option, or **SQLCloseCursor** to
> close the cursor associated with a statement. SQL\_BP\_DELETE = The bookmark
> for a row is valid after that row has been deleted. SQL\_BP\_DROP = Bookmarks
> are valid after an application calls **SQLFreeHandle** with a *HandleType* of
> SQL\_HANDLE\_STMT to drop a statement. SQL\_BP\_TRANSACTION = Bookmarks are
> valid after an application commits or rolls back a transaction.
> SQL\_BP\_UPDATE = The bookmark for a row is valid after any column in that
> row has been updated, including key columns. SQL\_BP\_OTHER\_HSTMT = A
> bookmark associated with one statement can be used with another statement.
> Unless SQL\_BP\_CLOSE or SQL\_BP\_DROP is specified, the cursor on the first
> statement must be open.

The SQLGetInfo page truncates inside the alphabetical table before the
`SQL_FETCH_DIRECTION` description; `SQL_FD_FETCH_BOOKMARK` is `0x80` in the
Windows SDK header (`SQL_FD_FETCH_RESUME` is `0x40`), following the orientation
order (`SQL_FETCH_RESUME` = 7, `SQL_FETCH_BOOKMARK` = 8; the bit is
`1 << (orientation - 1)`, as the existing NEXT/RELATIVE constants do). ADR 0010
section 8 is the driver's normative choice: FETCH_DIRECTION is 0x3F without
bookmark support and 0xBF (191) when the sidecar advertises bookmarks, with the
RESUME bit clear. `SQL_CA1_BOOKMARK` is `0x00000008` (8), and
BOOKMARK_PERSISTENCE is `0` because a bookmark is valid only while the
snapshot cursor is open.

### Scenarios

All are appended to `FetchScenarios.cs`, are `flex` / `portable`, and use
`SelectCustomerIds` (six rows, ids 1-6). One line per scenario:

| Scenario | What it proves | Expected outcome (flex) | Capture (SQLSRV32) |
| --- | --- | --- | --- |
| `set_use_bookmarks_on` | VARIABLE (2) is accepted and read back when the sidecar advertises bookmarks | `SQL_SUCCESS`; reads back 2 | `SQL_SUCCESS`; reads back 2 |
| `set_use_bookmarks_fixed` | FIXED/ON (1) is accepted and read back | `SQL_SUCCESS`; reads back 1 | `SQL_SUCCESS`; reads back 1 |
| `set_use_bookmarks_open_cursor` | The open-cursor gate precedes the value check: VARIABLE and an undefined 99 both `24000` | `SQL_ERROR`/`24000` twice | VARIABLE `24000`; 99 `HY024` (deviation) |
| `set_use_bookmarks_prepared` | A prepared statement is `HY011` | `SQL_ERROR`/`HY011` | same |
| `bind_bookmark_off` | Column 0 with bookmarks off is `07009` | `SQL_ERROR`/`07009` | `SQL_SUCCESS` (deviation) |
| `bind_bookmark_variable_target_mismatch` | VARIABLE requires `SQL_C_VARBOOKMARK`; a fixed target is `07006` | `SQL_ERROR`/`07006` | `SQL_ERROR`/`HY003` (deviation) |
| `bind_bookmark_fixed_target_mismatch` | FIXED requires `SQL_C_BOOKMARK`; a variable target is `07006` | `SQL_ERROR`/`07006` | `SQL_ERROR`/`HY003` (deviation) |
| `bind_bookmark_variable_short_length` | A VARIABLE bookmark buffer other than 8 bytes is `HY090` | `SQL_ERROR`/`HY090` at bind | bind `SQL_SUCCESS`; fetch `22001` (deviation) |
| `bind_bookmark_variable_forward_only` | A forward-only cursor has no bookmark: the bound cell is `SQL_NULL_DATA` | `SQL_SUCCESS`; indicator `SQL_NULL_DATA` | `SQL_ERROR`/`07009` (deviation) |
| `fetch_scroll_static_bookmark_roundtrip` | Bind column 0, fetch row 1 for its bookmark, point `FETCH_BOOKMARK_PTR` at it, fetch by bookmark, get row 1 | `SQL_SUCCESS` twice; `SQLGetData(1)` = "1" | same |
| `fetch_scroll_static_bookmark_offset` | Bookmark row 1 + offset 1 starts row 2 (rowset 2); block `SQLGetData(1)` reads the positioned row (ADR decision 15) | `SQL_SUCCESS`; `SQLGetData(1)` = "2" | same |
| `fetch_scroll_static_bookmark_null_ptr` | A null `FETCH_BOOKMARK_PTR` is `HY111` | `SQL_ERROR`/`HY111` | same |
| `fetch_scroll_static_bookmark_zero` | Bookmark 0 is `HY111` | `SQL_ERROR`/`HY111` | same |
| `fetch_scroll_static_bookmark_out_of_range` | Bookmark 99 is `HY111` | `SQL_ERROR`/`HY111` | same |
| `fetch_scroll_static_bookmark_forward_only` | BOOKMARK on a forward-only cursor is `HY106` even with bookmarks on | `SQL_ERROR`/`HY106` | `SQL_ERROR`/`HY111` (deviation) |
| `get_data_bookmark_variable` | `SQLGetData(0)` with `SQL_C_VARBOOKMARK` reads the row's bookmark | `SQL_SUCCESS`; indicator 8 | same (bytes driver-defined) |
| `get_data_bookmark_wrong_target` | A non-bookmark target for column 0 is `HY003` | `SQL_ERROR`/`HY003` | `SQL_ERROR`/`07006` (deviation) |
| `get_data_bookmark_off` | `SQLGetData(0)` with bookmarks off is `07009` | `SQL_ERROR`/`07009` | same |
| `extended_fetch_bookmark_invalid` | The 2.x entrypoint takes the fixed bookmark by value; 0 is `HY111` | `SQL_ERROR`/`HY111` | same |
| `get_info_bookmark_support` | The bookmark bits are supported | three times `SQL_SUCCESS` | same (values driver-specific) |

### Replay plan

Policy: every scenario is `flex` / `portable`. The replay needs
`DriverApi::set_stmt_attr_fetch_bookmark_ptr` (a `FetchBookmarkSource::Column`
reads the retained binding buffer; `Value` writes an 8-byte little-endian
cell). The capture and the replay record only `{column, indicator}` for a
column-0 binding, because the bookmark bytes and length are driver-defined.
`set_use_bookmarks_on` was widened to set VARIABLE and read the value back.

Replayed (12). These match the capture and run green:

- `set_use_bookmarks_prepared` — `HY011` on both.
- `get_data_bookmark_off` — `07009` on both.
- `get_info_bookmark_support` — all three calls succeed on both; the values
  are driver-specific and are not matched.
- `set_use_bookmarks_on`, `set_use_bookmarks_fixed`,
  `fetch_scroll_static_bookmark_roundtrip`, `fetch_scroll_static_bookmark_null_ptr`,
  `fetch_scroll_static_bookmark_zero`, `fetch_scroll_static_bookmark_out_of_range`,
  `fetch_scroll_static_bookmark_offset`, `get_data_bookmark_variable`,
  `extended_fetch_bookmark_invalid` — the capture agrees with the flex
  expectation in each. The offset scenario's block `SQLGetData(1)` reads the
  positioned row (ADR decision 15).

`PENDING_REPLAY` (8), each a capture deviation because the capture is never
the host expectation:

| Scenario | Flex outcome | Capture outcome |
| --- | --- | --- |
| `set_use_bookmarks_open_cursor` | `24000` for VARIABLE and 99 (gate before the value check) | VARIABLE `24000`; 99 `HY024` |
| `bind_bookmark_off` | `07009` | `SQL_SUCCESS` |
| `bind_bookmark_variable_target_mismatch` | `07006` | `HY003` |
| `bind_bookmark_fixed_target_mismatch` | `07006` | `HY003` |
| `bind_bookmark_variable_short_length` | bind `HY090` | bind `SQL_SUCCESS`, fetch `22001` |
| `bind_bookmark_variable_forward_only` | fetch writes `SQL_NULL_DATA` | fetch `07009` |
| `fetch_scroll_static_bookmark_forward_only` | `HY106` | `HY111` |
| `get_data_bookmark_wrong_target` | `HY003` | `07006` |

`PENDING_REPLAY` is checked before the call-mapping and capture policy, so
these stay pending deliberately; none is an expected-outcome change to make
code pass.

- **Bookmark descriptor record closeout
  (`DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit`).** No scenario
  or capture exists for the record; the reference-first record-0 contract and
  its host-only tests are in "Bookmark descriptor record" -> "Host-only
  coverage" above (existing ABI tests plus the new
  `get_desc_rec_bookmark_record_through_the_dll`). This replay plan's golden
  and `PENDING_REPLAY` sets, and the phase-5 `get_desc_rec_bookmark_rec_number_application`
  / `get_desc_rec_w_bookmark_rec_number_application` entries, are unchanged.

### Conflicts and coverage gaps

- **`SQLBindCol(0)` with bookmarks off.** The SQLBindCol table defines `07009`
  only for a column past the result set (and `HYC00` when the driver does not
  support bookmarks). SQLGetData and SQLExtendedFetch define `07009` for a
  column-0 binding with `SQL_UB_OFF`. Decision 12 uses `07009`; SQLSRV32
  accepts the bind. Recorded in `docs/archive/deferred.md`.
- **Wrong column-0 C target.** The SQLBindCol `07006` row is `(DM)`; decision
  12 returns `07006` at bind, while SQLSRV32 returns `HY003`. SQLGetData
  defines `HY003` for a non-bookmark target on column 0; SQLSRV32 returns
  `07006` there. Flex follows the SQLGetData row (`HY003`) and decision 12
  (`07006` at bind).
- **VARIABLE buffer length.** The reference's SQLBindCol `HY090` covers a
  negative length (and, for an ODBC 2.x driver, a fixed column-0 length other
  than 4); SQLFetchScroll's `HY090` is the variable-mode "buffer length not
  equal to the maximum bookmark length" rule. Decision 12 applies it at bind;
  SQLSRV32 accepts the short bind and then truncates at fetch with `22001`.
  Flex follows decision 12.
- **Forward-only bound column 0.** Decision 12 writes `SQL_NULL_DATA`;
  SQLSRV32 returns `07009` at fetch.
- **Forward-only BOOKMARK.** The reference lists `HY106` for a non-NEXT
  orientation on a forward-only cursor and `HY111` for an invalid bookmark.
  SQLSRV32 validates the literal bookmark first and returns `HY111`; flex
  returns `HY106` (orientation gate before the pointer), per decision 12.
- **Broader variable-bookmark truncation.** The SQLGetData comment says a
  variable bookmark truncated by `SQLGetData` warns `01004`, while one
  truncated by `SQLFetch`/`SQLFetchScroll` is `SQL_ERROR`/`22001`. No scenario
  binds a max-length bookmark and then truncates a longer one, because the
  bookmark is the protocol's 8-byte maximum; host-only coverage is in
  `test-harness/tests/statement_bookmarks.rs`.
- **Fixed-bookmark success and `SQLExtendedFetch` success.** SQLSRV32 rejects
  every fixed-bookmark bind (both `SQL_C_ULONG` and `SQL_C_BINARY` in fixed
  mode return `HY003`), so neither a fixed roundtrip nor the 2.x
  fixed-bookmark success path can be captured. `extended_fetch_bookmark_invalid`
  covers only the invalid `HY111` path. Host-only coverage is in
  `test-harness/tests/statement_bookmarks.rs` (fixed bind and fetch,
  `SQLExtendedFetch` by value, forward-only `SQL_NULL_DATA`, truncation).
- **Host-local catalog bookmarks.** `SQLGetTypeInfo` builds its result in the
  host. A static cursor over it resolves `SQL_FETCH_BOOKMARK` from the
  buffered page without a request, and its rows carry their 1-based position
  as the bookmark. No capture covers a catalog cursor; host-only coverage is
  in `test-harness/tests/statement_bookmarks.rs`.
- **Bookmark bytes and length.** The captured indicator is 8 for VARIABLE and
  the SQLGetData bytes are the row id little-endian (`0100000000000000` for row
  1), but flex's bytes are driver-defined protocol values. No scenario asserts
  bytes or an exact bookmark value; row positioning is proven by
  `SQLGetData(1)`.
- **Fixed bookmark described type.** `SQLColAttribute`'s `SQL_DESC_TYPE` row
  says "SQL_INTEGER is returned for fixed-length bookmarks", but
  `SQLDescribeCol`'s page names `SQL_INTEGER` only for the ODBC 2.x/3.x
  cross-version mapping and names `SQL_BINARY` only for variable-length
  bookmarks. The host describes the fixed record as `SQL_INTEGER` (4) so
  `SQLDescribeCol(0)` and `SQLColAttribute(0, SQL_DESC_TYPE)` agree (both read
  the IRD's concise type); the fixed `SQLDescribeCol` type is therefore
  driver-defined.
- **Bookmark metadata defaults.** `SQL_DESC_PRECISION` (0 binary / 10
  integer), `SQL_DESC_NULLABLE` (`SQL_NULLABLE` 1), `SQL_DESC_DISPLAY_SIZE`
  (16 variable / 11 fixed), and `SQLDescribeCol`'s `ColumnSizePtr` (8 / 10) are
  not fixed by the reference. They are the frozen driver-defined choice in
  "Frozen record shape" above; only `SQL_DESC_TYPE`/`SQL_DESC_OCTET_LENGTH`,
  the empty/unnamed name state, and `SQL_DESC_COUNT` ignoring `ColumnNumber` are
  reference-backed.

## Per-row diagnostic ordering, row numbers, and the fetch record cap

Task `per-row-diagnostic-ordering-beyond-01s01` (Phase 9). This section
operationalizes the reference's cross-row diagnostic ordering, the per-row
`SQL_DIAG_ROW_NUMBER` a fetch reports, and a fetch-scoped raise of the
diagnostic record cap. It resolves
`DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01` (the archive entry
becomes resolved and the item leaves `docs/archive/deferred/open.md`).

This is a **reference-derived, host-local** change: no protocol field, no
`ScenarioDefinition`, no SQL Server capture, and no change to
`REQUIRED_SCENARIOS`, `test-data/expected/*`, or the replay golden set. The
tests of record are the unit tests in `sdk/src/odbc/diag.rs` (and
`sdk/src/odbc/ffi/statement/fetch.rs`), the SDK conformance tests in
`test-harness/tests/statement_extended_fetch.rs` (and
`statement_parameter_arrays.rs`), and the direct-FFI ABI tests in
`sdk/abi-tests/tests/diagnostics.rs`.

### Reference

- [SQLFetchScroll function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
- [SQLExtendedFetch function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17)
- [SQLGetDiagField function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17)
- [SQLGetDiagRec function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17)
- [SQLFetch function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17)

All five pages were fetched once on 2026-12-23 for this section.

### Reference digest (verbatim)

#### SQLFetchScroll

Signature:

```c
SQLRETURN SQLFetchScroll(
    SQLHSTMT      StatementHandle,
    SQLSMALLINT   FetchOrientation,
    SQLLEN        FetchOffset);
```

Argument rules:

> *FetchOrientation* [Input] Type of fetch: SQL_FETCH_NEXT,
> SQL_FETCH_PRIOR, SQL_FETCH_FIRST, SQL_FETCH_LAST, SQL_FETCH_ABSOLUTE,
> SQL_FETCH_RELATIVE, SQL_FETCH_BOOKMARK.
>
> *FetchOffset* [Input] Number of the row to fetch. The interpretation of this
> argument depends on the value of the *FetchOrientation* argument.

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
> SQL_ERROR, or SQL_INVALID_HANDLE.

Diagnostics intro (verbatim):

> If an error occurs on a single column, SQLGetDiagField can be called with a
> DiagIdentifier of SQL_DIAG_COLUMN_NUMBER to determine the column the error
> occurred on; and SQLGetDiagField can be called with a DiagIdentifier of
> SQL_DIAG_ROW_NUMBER to determine the row containing that column.

Error Handling (verbatim):

> For all those SQLSTATEs that can return SQL_SUCCESS_WITH_INFO or SQL_ERROR
> (except 01xxx SQLSTATEs), SQL_SUCCESS_WITH_INFO is returned if an error
> occurs on one or more, but not all, rows of a multirow operation, and
> SQL_ERROR is returned if an error occurs on a single-row operation.

> If errors occur in every row in the rowset, SQLFetchScroll returns SQL_ERROR.

> In each group of status records that applies to an individual row, the first
> status record returned by SQLExtendedFetch must contain SQLSTATE 01S01 (Error
> in row); SQLFetchScroll does not return this SQLSTATE. If SQLExtendedFetch
> is unable to return additional SQLSTATEs, it still must return this
> SQLSTATE.

SQLSTATE table: the full verbatim table is in "SQLFetchScroll reference
digest (verbatim)" above. The rows this section relies on are `01004`, `01S01`,
`07006`, `07009`, `22001`, `22002`, `22003`, `24000`, `HY010`, `HY090`, `HY106`,
`HY111`, `HYC00`, `HYT00`, and `HYT01`.

#### SQLExtendedFetch

Signature:

```c
SQLRETURN SQLExtendedFetch(
    SQLHSTMT         StatementHandle,
    SQLUSMALLINT     FetchOrientation,
    SQLLEN           FetchOffset,
    SQLULEN *        RowCountPtr,
    SQLUSMALLINT *   RowStatusArray);
```

Argument rules (verbatim excerpts):

> *FetchOrientation* [Input] Type of fetch. This is the same as
> *FetchOrientation* in **SQLFetchScroll**.
>
> *FetchOffset* [Input] Number of the row to fetch. This is the same as
> *FetchOffset* in **SQLFetchScroll**, with one exception. When
> *FetchOrientation* is SQL_FETCH_BOOKMARK, *FetchOffset* is a fixed-length
> bookmark, not an offset from a bookmark. In other words, **SQLExtendedFetch**
> retrieves the bookmark from this argument, not the
> SQL_ATTR_FETCH_BOOKMARK_PTR statement attribute. It does not support
> variable-length bookmarks and does not support fetching a rowset at an offset
> (other than 0) from a bookmark.
>
> *RowCountPtr* [Output] Pointer to a buffer in which to return the number of
> rows actually fetched. This buffer is used in the same manner as the buffer
> specified by the SQL_ATTR_ROWS_FETCHED_PTR statement attribute. This buffer
> is used only by **SQLExtendedFetch**. It is not used by **SQLFetch** or
> **SQLFetchScroll**.
>
> *RowStatusArray* [Output] Pointer to an array in which to return the status
> of each row. This array is used in the same manner as the array specified by
> the SQL_ATTR_ROW_STATUS_PTR statement attribute.

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
> SQL_ERROR, or SQL_INVALID_HANDLE.

Error Handling (verbatim, from the SQLFetchScroll page's Error Handling
section):

> When a warning occurs that applies to a particular row in the rowset,
> SQLExtendedFetch sets the corresponding entry in the row status array to
> SQL_ROW_SUCCESS, not SQL_ROW_SUCCESS_WITH_INFO.
>
> If errors occur in every row in the rowset, SQLExtendedFetch returns
> SQL_SUCCESS_WITH_INFO, not SQL_ERROR.
>
> In each group of status records that applies to an individual row, the first
> status record returned by SQLExtendedFetch must contain SQLSTATE 01S01 (Error
> in row); **SQLFetchScroll** does not return this SQLSTATE. If
> SQLExtendedFetch is unable to return additional SQLSTATEs, it still must
> return this SQLSTATE.

SQLSTATE table: the full verbatim table is in
`docs/test-specs/phase-9/sql-extended-fetch.md`; the rows this section relies on
are `01004`, `01S01`, `07006`, `22002`, `22003`, `24000`, `HY010`, `HY106`, and
`HY111`.

#### SQLFetch

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
> SQL_ERROR, or SQL_INVALID_HANDLE.

Positioning (verbatim):

> When the result set is created, the cursor is positioned before the start of
> the result set. **SQLFetch** fetches the next rowset. It is equivalent to
> calling **SQLFetchScroll** with *FetchOrientation* set to SQL_FETCH_NEXT.

Error Handling (verbatim):

> **SQLFetch** continues fetching rows until it has fetched all the rows in the
> rowset. It returns SQL_SUCCESS_WITH_INFO unless an error occurs in every row
> of the rowset (not including rows with status SQL_ROW_NOROW), in which case
> it returns SQL_ERROR. In particular, if the rowset size is 1 and an error
> occurs in that row, **SQLFetch** returns SQL_ERROR.

Errors and Warnings in Individual Rows (verbatim):

> Sets the row and column number fields in the status records. If **SQLFetch**
> cannot determine a row or column number, it sets that number to
> SQL_ROW_NUMBER_UNKNOWN or SQL_COLUMN_NUMBER_UNKNOWN, respectively. If the
> status record does not apply to a particular column, **SQLFetch** sets the
> column number to SQL_NO_COLUMN_NUMBER.

> **SQLFetch** returns the status records in row number order. That is, it
> returns all status records for unknown rows (if any); next it returns all
> status records for the first row (if any), and then it returns all status
> records for the second row (if any), and so on. The status records for each
> row are ordered according to the normal rules for ordering status records; for
> more information, see "Sequence of Status Records" in SQLGetDiagField.

> status records for warnings that apply to the entire function are returned
> before the status records that apply to individual rows

SQLSTATE table: the SQLFetch page's table carries the same rows as
SQLFetchScroll's for `01004`, `01S01`, `07006`, `22002`, `22003`, `24000`, and
`HY010` (its `01S01` row returns `SQL_SUCCESS_WITH_INFO`); the full verbatim
shared table is in the SQLFetchScroll digest above.

#### SQLGetDiagRec

Signature:

```c
SQLRETURN SQLGetDiagRec(
     SQLSMALLINT     HandleType,
     SQLHANDLE       Handle,
     SQLSMALLINT     RecNumber,
     SQLCHAR *       SQLState,
     SQLINTEGER *    NativeErrorPtr,
     SQLCHAR *       MessageText,
     SQLSMALLINT     BufferLength,
     SQLSMALLINT *   TextLengthPtr);
```

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or
> SQL_INVALID_HANDLE.

Diagnostics (verbatim):

**SQLGetDiagRec** does not post diagnostic records for itself. It uses the
following return values to report the outcome of its own execution:

- SQL_SUCCESS: The function successfully returned diagnostic information.
- SQL_SUCCESS_WITH_INFO: The \**MessageText* buffer was too small to hold the
  requested diagnostic message. No diagnostic records were generated. To
  determine that a truncation occurred, the application must compare
  *BufferLength* to the actual number of bytes available, which is written to
  \**TextLengthPtr*.
- SQL_INVALID_HANDLE: The handle indicated by *HandleType* and *Handle* was not
  a valid handle.
- SQL_ERROR: One of the following occurred:
  - *RecNumber* was negative or 0.
  - *BufferLength* was less than zero.
  - When using asynchronous notification, the asynchronous operation on the
    handle was not complete.
- SQL_NO_DATA: *RecNumber* was greater than the number of diagnostic records
  that existed for the handle specified in *Handle.* The function also returns
  SQL_NO_DATA for any positive *RecNumber* if there are no diagnostic records
  for *Handle*.

There is no SQLSTATE table on the SQLGetDiagRec page.

Argument rules (verbatim):

> *RecNumber* [Input] Indicates the status record from which the application
> seeks information. Status records are numbered from 1.
>
> *SQLState* [Output] Pointer to a buffer in which to return a five-character
> SQLSTATE code (and terminating NULL) for the diagnostic record *RecNumber*.
> The first two characters indicate the class; the next three indicate the
> subclass. This information is contained in the SQL_DIAG_SQLSTATE diagnostic
> field.
>
> *NativeErrorPtr* [Output] Pointer to a buffer in which to return the native
> error code, specific to the data source. The SQLSTATE code is in the
> *SQLState* argument; the native error code and the SQLSTATE are not the same.
>
> *MessageText* [Output] Pointer to a buffer in which to return the diagnostic
> message text string. This information is contained in the
> SQL_DIAG_MESSAGE_TEXT diagnostic field. For the format of the string, see
> [Diagnostic Messages](../develop-app/diagnostic-messages).
>
> If *MessageText* is NULL, *TextLengthPtr* will still return the total number
> of characters (excluding the null-termination character for character data)
> available to return in the buffer pointed to by *MessageText*.
>
> *BufferLength* [Input] Length of the \**MessageText* buffer in characters.
> There is no maximum length of the diagnostic message text.
>
> *TextLengthPtr* [Output] Pointer to a buffer in which to return the total
> number of characters (excluding the number of characters required for the
> null-termination character) available to return in *\*MessageText*. If the
> number of characters available to return is greater than *BufferLength*, the
> diagnostic message text in *\*MessageText* is truncated to *BufferLength*
> minus the length of a null-termination character.

#### SQLGetDiagField

Signature:

```c
SQLRETURN SQLGetDiagField(
     SQLSMALLINT     HandleType,
     SQLHANDLE       Handle,
     SQLSMALLINT     RecNumber,
     SQLSMALLINT     DiagIdentifier,
     SQLPOINTER      DiagInfoPtr,
     SQLSMALLINT     BufferLength,
     SQLSMALLINT *   StringLengthPtr);
```

Argument rules (verbatim):

> *RecNumber* [Input] Indicates the status record from which the application
> seeks information. Status records are numbered from 1. If the
> *DiagIdentifier* argument indicates any field of the diagnostics header,
> *RecNumber* is ignored. If not, it should be more than 0.
>
> *DiagIdentifier* [Input] Indicates the field of the diagnostic whose value is
> to be returned. For more information, see the "*DiagIdentifier* Argument"
> section in "Comments."
>
> *DiagInfoPtr* [Output] Pointer to a buffer in which to return the diagnostic
> information. The data type depends on the value of *DiagIdentifier*. If
> *DiagInfoPtr* is an integer type, applications should use a buffer of SQLULEN
> and initialize the value to 0 before calling this function, as some drivers
> may only write the lower 32-bit or 16-bit of a buffer and leave the
> higher-order bit unchanged.
>
> If *DiagInfoPtr* is NULL, *StringLengthPtr* will still return the total number
> of bytes (excluding the null-termination character for character data)
> available to return in the buffer pointed to by *DiagInfoPtr*.
>
> *BufferLength* [Input] If *DiagIdentifier* is an ODBC-defined diagnostic and
> *DiagInfoPtr* points to a character string or a binary buffer, this argument
> should be the length of \**DiagInfoPtr*. If *DiagIdentifier* is an ODBC-defined
> field and \**DiagInfoPtr* is an integer, *BufferLength* is ignored. If the
> value in *\*DiagInfoPtr* is a Unicode string (when calling
> **SQLGetDiagFieldW**), the *BufferLength* argument must be an even number.
>
> *StringLengthPtr* [Output] Pointer to a buffer in which to return the total
> number of bytes (excluding the number of bytes required for the
> null-termination character) available to return in \**DiagInfoPtr*, for
> character data. ...

Returns:

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or
> SQL_NO_DATA.

Diagnostics (verbatim):

**SQLGetDiagField** does not post diagnostic records for itself. It uses the
following return values to report the outcome of its own execution:

- SQL_SUCCESS: The function successfully returned diagnostic information.
- SQL_SUCCESS_WITH_INFO: \**DiagInfoPtr* was too small to hold the requested
  diagnostic field. Therefore, the data in the diagnostic field was truncated.
  To determine that a truncation occurred, the application must compare
  *BufferLength* to the actual number of bytes available, which is written to
  \**StringLengthPtr*.
- SQL_INVALID_HANDLE: The handle indicated by *HandleType* and *Handle* was
  not a valid handle.
- SQL_ERROR: One of the following occurred:
  - *The DiagIdentifier* argument was not one of the valid values.
  - *The DiagIdentifier* argument was SQL_DIAG_CURSOR_ROW_COUNT,
    SQL_DIAG_DYNAMIC_FUNCTION, SQL_DIAG_DYNAMIC_FUNCTION_CODE, or
    SQL_DIAG_ROW_COUNT, but *Handle* was not a statement handle. (The Driver
    Manager returns this diagnostic.)
  - *The RecNumber* argument was negative or 0 when *DiagIdentifier* indicated
    a field from a diagnostic record. *RecNumber* is ignored for header fields.
  - The value requested was a character string and *BufferLength* was less than
    zero.
  - When using asynchronous notification, the asynchronous operation on the
    handle was not complete.
- SQL_NO_DATA: *RecNumber* was greater than the number of diagnostic records
  that existed for the handle specified in *Handle.* The function also returns
  SQL_NO_DATA for any positive *RecNumber* if there are no diagnostic records
  for *Handle*.

There is no SQLSTATE table on the SQLGetDiagField page.

Record Fields (verbatim rows this section relies on):

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL\_DIAG\_COLUMN\_NUMBER | SQLINTEGER | This field contains the column number in the result set, or the parameter number in the set of parameters, with which the status record is associated. Column numbers start with 1. A bookmark column is 0. Parameter numbers start with 1. This field has the value SQL\_NO\_COLUMN\_NUMBER if this status record is not associated with a column or parameter number. If the driver cannot determine the column number or parameter number that this record is associated with, this field has the value SQL\_COLUMN\_NUMBER\_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL\_DIAG\_ROW\_NUMBER | SQLLEN | This field contains the row number in the rowset, or the parameter number in the set of parameters, with which the status record is associated. Row numbers and parameter numbers start with 1. This field has the value SQL\_NO\_ROW\_NUMBER if this status record is not associated with a row number or parameter number. If the driver cannot determine the row number or parameter number that this record is associated with, this field has the value SQL\_ROW\_NUMBER\_UNKNOWN. The contents of this field are defined only for statement handles. |

Sequence of Status Records (verbatim):

> Status records are positioned in a sequence based on row number and the type
> of the diagnostic. The Driver Manager determines the final order in which to
> return status records that it generates. The driver determines the final
> order in which to return status records that it generates.
>
> If diagnostic records are posted by both the Driver Manager and the driver,
> the Driver Manager is responsible for ordering them.
>
> If there are two or more status records, the sequence of the records is
> determined first by row number. The following rules apply to determining the
> sequence of diagnostic records by row:
>
> - Records that do not correspond to any row appear in front of records that
>   correspond to a particular row, because SQL_NO_ROW_NUMBER is defined to be
>   -1.
> - Records for which the row number is unknown appear in front of all other
>   records, because SQL_ROW_NUMBER_UNKNOWN is defined to be -2.
> - For all records that pertain to specific rows, records are sorted by the
>   value in the SQL_DIAG_ROW_NUMBER field. All errors and warnings of the first
>   row affected are listed, and then all errors and warnings of the next row
>   affected, and so on.

The page adds that the Driver Manager does not order the `01S01` (Error in row)
records for ODBC 2.x drivers, `SQLExtendedFetch`, and `SQLSetPos`; the driver
orders them.

Within a row, the page ranks records **errors first, class 02 second,
warnings last**, with the first record the highest rank (the authority cited by
agreed finding C4-10). Verbatim excerpts:

> Every error record has a higher rank than every warning record.

> SQLSTATEs defined by the Open Group CLI specification (classes 03 through HZ)
> outrank ODBC- and driver-defined SQLSTATEs.

> After the first record, the order of the other records affecting a row is
> undefined. An application cannot assume that errors precede warnings after
> the first record.

### Decisions

1. **Cross-row ordering is global in `DiagSink::insert_record`.** The relative
   order of two records is their **row key** first, then their within-row rank
   (unchanged: error rank 0, class `02` rank 1, warning rank 2), stable within
   equal keys. The row key orders:
   - `SQL_ROW_NUMBER_UNKNOWN` (-2): first;
   - unset (`0`) or `SQL_NO_ROW_NUMBER` (-1): next (a record not associated
     with a row; key order treats stored `0` and `-1` as the same no-row
     group);
   - specific rows: positive row numbers ascending.
   Concretely, insertion finds the first existing record whose
   `(row_group, row_number_value, rank)` is greater than the new record's and
   inserts before it (after all existing records with an equal or smaller key),
   so same-row errors, class `02`, and warnings keep their relative insertion
   order and the first record of a row is its highest rank. Because the rule
   lives in `insert_record`, parameter-array, bulk, and `SQLSetPos` records that
   already carry row/set numbers sort the same way, with no per-caller sort.
   `SQL_DIAG_ROW_NUMBER` reads stored `0` as `SQL_NO_ROW_NUMBER` (-1) as today;
   a stored `-2` reads back as `SQL_ROW_NUMBER_UNKNOWN` (-2).
2. **Fetch records carry the 1-based rowset element.** `write_row`
   (`sdk/src/odbc/ffi/statement/fetch.rs`) sets `row_number = (row_index + 1)
   as i64` on every **per-row** record of the row, including the synthesized
   `01S01` "Error in row" record of `SQLExtendedFetch`. The row number must be
   stamped **before** the record reaches `insert_record` (insertion order is
   fixed at insert): collect the row's records in a per-row scratch sink,
   stamp each record and push it into the statement sink (as `bulk.rs` already
   does), or pass the row number into `write_bound_row`/the conversion path;
   stamping records after they were inserted into the statement sink is not
   sufficient. `row_index` is the 0-based element in the fetched rowset, so a
   fetch returning rows from the middle of a result set still reports rowset
   elements 1..=rowset_size on each call (the reference's "row number in the
   rowset"), and a later rowset starts at 1 again. Whole-function errors,
   page-level records, and records not associated with a row keep
   `SQL_NO_ROW_NUMBER` (-1) (stored `0`). This is the same 1-based rowset
   element `SQLSetPos` REFRESH receives through `set_pos_refresh_row` (which
   shares `write_row`); `bulk.rs` and `array.rs` keep their existing row/set
   numbering. `SQL_DIAG_COLUMN_NUMBER` stays `SQL_NO_COLUMN_NUMBER` (-1) for
   fetch per-column records; mapping it to the bound column is deferred and not
   changed by this task.
3. **Configurable cap, default 16, raised for a fetch.** The diagnostic sink
   keeps `MAX_RECORDS = 16` as its default cap for non-fetch operations
   (preserving the ADR 0029/0040 contracts and the existing 16-record
   parameter-array tests). Add a per-sink/per-operation cap that `clear()`
   resets to `MAX_RECORDS = 16` (along with the records and return code). The
   fetch path raises the cap **after the last diagnostics clear** to:
   `min(rowset_size * (2 * bound_columns + 2), MAX_FETCH_RECORDS)` clamped to at
   least 16, where
   - `rowset_size` is the fetch's effective rowset size (`FetchPlan.rowset_size`,
     the ARD `SQL_ATTR_ROW_ARRAY_SIZE`/`SQL_ROWSET_SIZE` value, at least 1),
   - `bound_columns = plan.bindings.len() + usize::from(plan.bookmark_binding.is_some())`,
   - `MAX_FETCH_RECORDS = 1_024` (fixed hard ceiling; beyond it the existing
     eviction rule applies, and per-row status stays in the row status array).
   The eviction rule is unchanged at every cap: when full, remove the **last
   (newest) class `01` warning in the current record order**, else remove the
   **first (oldest) record**; then insert at the row-number/rank position.
   `fetch_rowset` clears diagnostics before dispatch and `fetch_forward_only`
   currently clears them a second time; the coder removes the duplicate clear
   (or otherwise ensures the cap is set after the last clear — the former is
   preferred because `fetch_rowset` is the only caller of
   `fetch_forward_only`).
4. **Per-row scratch sink holds a row's records.** The per-row scratch
   `DiagSink` in `write_row` (used by both the extended and 3.x paths so the
   row number can be stamped before insertion) must hold at least
   `2 * bound_columns + 1` records (at least
   `max(MAX_RECORDS, 2 * bound_columns + 1)`), set before `write_bound_row`,
   so a row's conversion records are not evicted before they are copied into
   the statement sink (which then adds `01S01` for the extended path). The
   extended path copies the row's error records, then `01S01`, then its warning
   records, all with the same row number; the 3.x path copies the row's records
   in their collected order with that row number. The statement sink's
   row-number ordering keeps each row's group together and orders its error
   records before its warnings.
5. **Unchanged behavior.** The row status array and its values (`SQL_ROW_SUCCESS`
   for a 2.x per-row warning, `SQL_ROW_ERROR` per failed row, `SQL_ROW_NOROW`),
   the return-code rules (`SQLExtendedFetch` returns `SQL_SUCCESS_WITH_INFO`
   when every row errors; 3.x `SQLFetch`/`SQLFetchScroll` return `SQL_ERROR`
   per the reference), the within-row rank rule, and the `01S01` row-group rule
   are unchanged. `extended_fetch_all_rows_error` stays in `PENDING_REPLAY`: it
   is a capture deviation (SQLSRV32 returns `01S01` first for each failed row;
   flex groups each row as `[22002, 01S01]`), never the host expectation.
   `DiagSink::associate_row` (`SQLMoreResults`) is unchanged: its current
   callers associate only the freshly cleared sink's unassociated records with
   one row number, so their insertion order already matches the row order.
6. **Existing tests updated with reference basis.** The reference's row-number
   ordering and the rowset-element row numbers change these existing host tests:
   - `test-harness/tests/statement_extended_fetch.rs::extended_fetch_row_error_record_precedes_01s01`:
     two failed rows now yield `["22002", "01S01", "22002", "01S01"]` (row 1
     error then row 1 `01S01`, then row 2 error then row 2 `01S01`), with
     `SQL_DIAG_ROW_NUMBER` `[1, 1, 2, 2]`, instead of
     `["22002", "22002", "01S01", "01S01"]` (the old global rank order).
   - `test-harness/tests/statement_parameter_arrays.rs::parameter_array_continue_after_error_reports_success_with_info`:
     record 1 is the no-row top-level SWI fallback warning (`01000` with the
     rejected raw `HY000` suffix, `SQL_DIAG_ROW_NUMBER` -1,
     `SQL_DIAG_COLUMN_NUMBER` -1) and record 2 is the row-2 error (`HY000`,
     `SQL_DIAG_ROW_NUMBER` 2, `SQL_DIAG_COLUMN_NUMBER` 1); the old order put
     the row-2 error first by rank.
   - `parameter_array_diagnostics_cap_at_sixteen_records` stays unchanged in
     value: the no-row `01S02` top-level warning is still record 1 (no-row group
     precedes row 2), row-2 warnings 1-14 and 16 follow, and the cap is 16 for a
     non-fetch operation.
   - `extended_fetch_warning_group_starts_with_01s01` keeps
     `["01S01", "01004"]` (only row 1 truncates) now with row numbers `[1, 1]`.
   - `parameter_array_per_row_diagnostics_report_the_original_set_number` stays
     unchanged (no-row error first, then row-2 error).
   - `test-harness/src/lib.rs`/`function_baseline_replay.rs`: no scenario added
     or removed; `extended_fetch_all_rows_error` remains the only related
     `PENDING_REPLAY` entry.

### Scenarios

All are host-only (no `ScenarioDefinition`, no capture). One line per scenario:

| Scenario | What it proves | Expected outcome | Test |
| --- | --- | --- | --- |
| `diag_orders_records_by_row_number_first` | Cross-row ordering: `SQL_ROW_NUMBER_UNKNOWN` (-2) first, then no-row (`SQL_NO_ROW_NUMBER` -1/unset 0), then specific rows ascending; equal row numbers keep within-row rank and stable insertion order. | Push `(row 2, 22003 error)`, `(row 0, 01004 warning)`, `(row 1, 22002 error)`, `(row -2, 01004 warning)`, `(row 2, 01004 warning)`, `(row 1, 02000)`: records in order `[-2:01004, no-row:01004, 1:22002, 1:02000, 2:22003, 2:01004]`. | Unit `sdk/src/odbc/diag.rs` (`insert_orders_by_row_number_then_rank`) |
| `diag_orders_within_row_by_rank_stable` | Same-row ranking is unchanged: error, class `02`, warning, stable within each rank. | Same-row records pushed warning, class 02, error → `[error, 02000, warning]`; two same-rank records keep insertion order. | Unit `sdk/src/odbc/diag.rs` (`push_inserts_errors_before_warnings`, `push_orders_class_02_between_error_and_warning` extended with row numbers) |
| `diag_sink_cap_configurable_and_clear_resets` | Default cap 16 for non-fetch; a raised cap retains up to that cap; `clear()` resets cap to 16 and empties the sink. | Set cap 40, push 20 → 20 retained; push 21 more → 40 retained; `clear()`; push 17 → 16 retained. Default sink: 17 pushes → 16 retained. | Unit `sdk/src/odbc/diag.rs` (`record_cap_is_configurable_and_clear_resets_it`; `sink_is_bounded` unchanged) |
| `diag_sink_raised_cap_eviction_unchanged` | Eviction at a raised cap keeps the rule: newest warning first, else oldest error (FIFO). | Cap 32 with 31 warnings + 1 error, push error → newest warning removed, 32 records; cap 32 all errors + push → oldest removed. | Unit `sdk/src/odbc/diag.rs` (`raised_cap_evicts_newest_warning_before_errors`) |
| `fetch_record_cap_formula_and_ceiling` | Fetch cap formula, minimum 16, and hard ceiling `MAX_FETCH_RECORDS = 1_024`. | Rowset 20, 1 bound column → 80; rowset 1, 0 bound columns → 16; rowset 10, 3 bound columns (2 + bookmark) → 10 * 8 = 80; rowset 65_535, 1 bound column → `min(262_140, 1_024)` = 1_024; rowset 65_535, 3 bound columns → capped at 1_024; rowset 100, 5 bound columns → `min(1_200, 1_024)` = 1_024. | Unit `fetch_record_cap_clamps_to_16_and_1024` (helper in `fetch.rs` or `diag.rs`) |
| `extended_fetch_large_rowset_groups_retained` | `SQLExtendedFetch` rowset 20 over 1250 rows with `SQL_C_TYPE_DATE` on integer column `n` (`07006` per row) retains all 40 records with row numbers and order. | `SQL_SUCCESS_WITH_INFO`; RowCount 20; statuses 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 40; records `[07006@i, 01S01@i]` for i = 1..20 in ascending row order; `SQL_DIAG_COLUMN_NUMBER` -1. | SDK conformance `test-harness/tests/statement_extended_fetch.rs` (`extended_fetch_large_rowset_groups_retained`) |
| `extended_fetch_second_rowset_restarts_row_numbers` | `SQL_DIAG_ROW_NUMBER` is the rowset element, not the absolute result row: a second `SQLExtendedFetch` over rows 21-40 reports row numbers 1..20 again. | Second call: `SQL_SUCCESS_WITH_INFO`; RowCount 20; statuses 20 × `SQL_ROW_ERROR`; 40 records with row numbers `[1,1,2,2,...,20,20]`; columns -1. | SDK conformance `test-harness/tests/statement_extended_fetch.rs` (`extended_fetch_second_rowset_restarts_row_numbers`) |
| `fetch_scroll_large_rowset_retains_row_error_records` | 3.x `SQLFetchScroll` rowset 20 with per-row `07006` errors retains all 20 records beyond the old 16 cap, with no `01S01`. | `SQL_ERROR` (every row errors); rows fetched 20; statuses 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 20; records `07006` for rows 1..20 ascending, each row number i, column -1. | SDK conformance `test-harness/tests/statement_extended_fetch.rs` (or `statement_fetch_scroll.rs`) (`fetch_scroll_large_rowset_retains_row_error_records`) |
| `fetch_scroll_large_rowset_mixed_outcomes` | Mixed row outcomes over `many_rows` with `SQL_C_CHAR` BufferLength 2 (rows 1-9 fit, rows 10-20 are `22003` whole-part loss): return code `SQL_SUCCESS_WITH_INFO`, only failed rows have records, row numbers start at 10. | `SQL_SUCCESS_WITH_INFO`; rows fetched 20; statuses `[SQL_ROW_SUCCESS × 9, SQL_ROW_ERROR × 11]`; `SQL_DIAG_NUMBER` 11; records `22003` rows 10..20 ascending, row numbers 10..20, columns -1. | SDK conformance `test-harness/tests/statement_extended_fetch.rs` (`fetch_scroll_large_rowset_mixed_outcomes`) |
| `diag_fetch_scroll_row_numbers_through_the_dll` | ABI: `SQL_DIAG_NUMBER`, `SQLGetDiagRec` loop to `SQL_NO_DATA`, `SQL_DIAG_ROW_NUMBER`, and status array through `flex_odbc.dll`. | Rowset 20 `SQLFetchScroll` over `many_rows` with `SQL_C_TYPE_DATE`: `SQL_ERROR`; status array 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 20; `SQLGetDiagRec` 1..=20 returns `SQL_SUCCESS`/`07006` with row number 1..20; record 21 is `SQL_NO_DATA`; `SQL_DIAG_COLUMN_NUMBER` -1. | ABI `sdk/abi-tests/tests/diagnostics.rs` (`diag_fetch_scroll_row_numbers_through_the_dll`) |
| `diag_extended_fetch_row_numbers_through_the_dll` | ABI: 2.x entrypoint exposes the grouped records and row numbers through the DLL. | Rowset 20 `SQLExtendedFetch`: `SQL_SUCCESS_WITH_INFO`; status array 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 40; records 1..=40 alternate `07006`/`01S01` with row numbers 1,1,2,2,...,20,20; isolated `[i: 07006, 01S01]` per row. | ABI `sdk/abi-tests/tests/diagnostics.rs` (`diag_extended_fetch_row_numbers_through_the_dll`) |
| `parameter_array_no_row_warning_precedes_row_error` | Existing parameter-array `FAIL_CONTINUE` test reflects the cross-row rule: the top-level no-row warning precedes the row-2 error. | `SQL_SUCCESS_WITH_INFO`; statuses `[SUCCESS, ERROR, SUCCESS]`; processed 3; 2 records: record 1 `01000` (raw `HY000` suffix) row -1 column -1, record 2 `HY000` row 2 column 1. | SDK conformance `test-harness/tests/statement_parameter_arrays.rs` (`parameter_array_continue_after_error_reports_success_with_info`, updated) |
| `diag_sink_cap_stays_16` | Non-fetch cap remains 16 (`parameter_array_diagnostics_cap_at_sixteen_records` unchanged). | 16 records retained; record 1 `01S02` no-row; record 2 row 2 "(1)"; record 16 row 2 "(16)". | Unit `sink_is_bounded`; SDK conformance `parameter_array_diagnostics_cap_at_sixteen_records` |

### Expected outcomes

| Case | Return | Statuses / outputs | Records (state @ row, column) |
| --- | --- | --- | --- |
| Ordering unit example above | n/a | — | `[01004@-2, 01004@no-row, 22002@1, 02000@1, 22003@2, 01004@2]` |
| Row 2 warning then row 1 error (same/no row) | n/a | — | no-row warning first, then row 1 error |
| Row -2 unknown vs no-row vs positive rows | n/a | — | `-2` group, then no-row group, then increasing positive row numbers |
| `SQLFetchScroll` rowset 20, `many_rows`, column 1 `SQL_C_TYPE_DATE` | `SQL_ERROR` | rows fetched 20; 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 20 | `07006` @ row i = 1..20, column -1; no `01S01` |
| `SQLExtendedFetch` rowset 20, same binding | `SQL_SUCCESS_WITH_INFO` | RowCount 20; 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 40 | per row i = 1..20: `07006@i, 01S01@i`; column -1; order row 1 group, row 2 group, ..., row 20 group |
| `SQLExtendedFetch` second rowset (rows 21-40) | `SQL_SUCCESS_WITH_INFO` | RowCount 20; 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 40 | same row numbers 1..20, not 21..40 |
| `SQLFetchScroll` rowset 20, `many_rows`, column 1 `SQL_C_CHAR` BufferLength 2 | `SQL_SUCCESS_WITH_INFO` | rows fetched 20; statuses 1-9 `SQL_ROW_SUCCESS`, 10-20 `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 11 | `22003@10` .. `22003@20` ascending, column -1 |
| Fetch cap: rowset 20, 1 bound column | n/a | — | 80 (`20 * (2*1 + 2)`) |
| Fetch cap: rowset 1, 0 bound columns / after `clear()` | n/a | — | 16 (minimum/default) |
| Fetch cap: rowset 65_535, >= 1 bound column | n/a | — | 1_024 (`MAX_FETCH_RECORDS = 1_024`) |
| Fetch cap: raised cap 32, mixed warnings/errors, push error | n/a | — | newest warning evicted; length 32; errors preserved |
| Fetch cap: raised cap 32, all errors, push error | n/a | — | oldest error evicted; length 32 |
| Extended scratch: `bound_columns = 20` | n/a | — | scratch cap at least 41 (`2*20 + 1`); one row's 20 records plus `01S01` copied without pre-copy eviction |
| `parameter_array_continue_after_error` (updated) | `SQL_SUCCESS_WITH_INFO` | statuses `[SUCCESS, ERROR, SUCCESS]`; processed 3 | record 1 `01000` (raw `HY000`) row -1 col -1; record 2 `HY000` row 2 col 1 |
| `parameter_array_diagnostics_cap_at_sixteen_records` | `SQL_SUCCESS_WITH_INFO` | processed 2; statuses `[SUCCESS, SUCCESS_WITH_INFO]` | record 1 `01S02` row -1 col -1; records 2-15 `(1)`..`(14)` row 2 col 1; record 16 `(16)` row 2 col 1 |
| `extended_fetch_row_error_record_precedes_01s01` (updated) | `SQL_SUCCESS_WITH_INFO` | RowCount 2; `[ERROR, ERROR]` | `[22002@1, 01S01@1, 22002@2, 01S01@2]` |
| `extended_fetch_warning_group_starts_with_01s01` | `SQL_SUCCESS_WITH_INFO` | RowCount 2; `[SUCCESS, SUCCESS]` | `[01S01@1, 01004@1]` (only row 1 truncates) |
| `extended_fetch_all_rows_error` | `SQL_SUCCESS_WITH_INFO` (capture agrees) | `[ERROR, ERROR]` | host `[22002@1, 01S01@1, 22002@2, 01S01@2]`; SQLSRV32 capture returns `01S01` first per row (`PENDING_REPLAY`) |

### Replay plan

- No `DriverApi` method, `SUPPORTED_CALLS`, `KNOWN_CALLS`, `REQUIRED_SCENARIOS`,
  or baseline JSON changes. The host unit/conformance tests and direct-FFI ABI
  tests are the oracle; no SQL Server capture exists for row-number ordering or
  the fetch cap and CI has no SQL Server.
- Golden list and `PENDING_REPLAY` table are unchanged. No scenario is added or
  removed by this task. `extended_fetch_all_rows_error` stays an explicit
  `PENDING_REPLAY` capture deviation (SQLSRV32 returns `01S01` first for each
  failed row; flex's row-number order is `[22002, 01S01]` per failed row); its
  reason string in `test-harness/src/function_baseline_replay.rs` already states
  the within-row `22002` vs `01S01` rank rule and remains valid.
- All scenarios in this section are host-local (`none / portable`) and have no
  `ScenarioDefinition`. Outcomes once the coder implements this contract:
  - `diag_orders_records_by_row_number_first`, `diag_orders_within_row_by_rank_stable`,
    `diag_sink_cap_configurable_and_clear_resets`,
    `diag_sink_raised_cap_eviction_unchanged`,
    `fetch_record_cap_formula_and_ceiling`: green in the named unit tests in
    `sdk/src/odbc/diag.rs` / `fetch.rs`.
  - `extended_fetch_large_rowset_groups_retained`,
    `extended_fetch_second_rowset_restarts_row_numbers`,
    `fetch_scroll_large_rowset_retains_row_error_records`,
    `fetch_scroll_large_rowset_mixed_outcomes`: green in the named SDK
    conformance tests (mock sidecar; `select n from many_rows` is already served
    with 1250 rows and `MANY_ROW_COUNT` is unchanged).
  - `diag_fetch_scroll_row_numbers_through_the_dll` and
    `diag_extended_fetch_row_numbers_through_the_dll`: green in the named ABI
    tests through `flex_odbc.dll`.
  - `parameter_array_no_row_warning_precedes_row_error`: the updated existing
    SDK conformance test goes green; `diag_sink_cap_stays_16` and
    `parameter_array_diagnostics_cap_at_sixteen_records` stay green unchanged.
  - `extended_fetch_row_error_record_precedes_01s01` is updated to the new
    order and goes green with the implementation commit; the other affected
    test names above are updated in that commit.
- Existing replay scenarios whose first-record assertion could change: none in
  the golden set. The only capture scenario with a conflicting first-record
  expectation is `extended_fetch_all_rows_error`, already pending; the other
  extended-fetch captures use the first record `01S01` for a warning-only row
  (still first in its row group) or a single record.

### Conflicts and pending

- **`01S01` first vs error-first within a row.** The SQLFetchScroll/
  SQLExtendedFetch Error Handling text says the first status record of a row's
  group must be `01S01`, while SQLGetDiagField "Sequence of Status Records"
  ranks an error record above a class `01` warning. Agreed finding C4-10
  resolves this: within a row push the row error record before `01S01` (a
  warning-only row still opens with `01S01`). This task adds the reference's
  row-number order across rows; the `extended_fetch_all_rows_error` capture
  (SQLSRV32 returns `01S01` first per failed row) remains the documented
  `PENDING_REPLAY` deviation.
- **No capture for row numbers or the fetch cap.** The reference defines the
  rowset-element row number and the SQLFetch/SQLFetchScroll row order; the
  record cap is a host bound, not a reference constant. `MAX_RECORDS = 16`
  remains the default contract outside fetch, and the fetch formula/ceiling is
  the settled host choice above. No baseline scenario is fabricated.
- **`SQL_DIAG_COLUMN_NUMBER` stays -1 for fetch records.** The reference's
  `SQL_DIAG_COLUMN_NUMBER` associates a status record with the result-set
  column; mapping fetch conversion records to the bound column is deferred and
  is not part of this task. `SQL_DIAG_ROW_NUMBER` is implemented now.
- **`SQL_C_CHAR` on the integer `many_rows` column yields `22003`, not
  `01004`.** A short character buffer truncating the whole digits of an integer
  is numeric whole-part loss (`22003`, row error), while `01004` needs a
  character source truncated at its tail. The large-rowset tests therefore use
  `SQL_C_TYPE_DATE` for plain per-row `07006` errors, `SQL_C_CHAR` BufferLength
  2 for the mixed 1-9 success / 10-20 `22003` rowset, and the existing 6-row
  `select name from customers` text query for `01004` (`extended_fetch_warning_group_starts_with_01s01`,
  now with row number 1).
- **Rowset element, not absolute row.** `SQL_DIAG_ROW_NUMBER` for fetch is the
  1-based element in the rowset, so the second rowset restarts at 1. The
  reference's SQL_DIAG_ROW_NUMBER definition says "row number in the rowset";
  this is not `SQL_ATTR_ROW_NUMBER` (the absolute positioned row).
