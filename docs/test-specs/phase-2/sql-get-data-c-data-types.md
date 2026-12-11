# SQLGetData C data-type conversions (Phase 2)

This spec covers `SQLGetData` with C target types beyond `SQL_C_CHAR` for the
fixture SQL types: `INTEGER`, `DECIMAL`, `FLOAT` (double precision), `BIT`,
`VARCHAR`, `WVARCHAR`, and `TYPE_TIMESTAMP`. It builds on the typed result
values on the wire (PR 1) and the existing `SQL_C_CHAR` slice
(`docs/test-specs/phase-2/sql-get-data.md`). Captured from the SQL Server driver
`SQLSRV32.DLL` 10.00.26100 against SQL Server 16.00.4245.

Out of scope and unchanged by this fixture: `SQLBindCol`, `SQLBindParameter`,
the `SQL...W` entrypoints, `SQL_C_NUMERIC`, `SQL_C_BINARY`, `SQL_C_GUID`, the
interval C types, character-to-numeric/temporal conversions, and
`SQL_C_DEFAULT`.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-bit?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17

Key points used here (the [SQLGetData
reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)):

- `SQLGetData(StatementHandle, Col_or_Param_Num, TargetType, TargetValuePtr,
  BufferLength, StrLen_or_IndPtr)`; columns are numbered from 1; the buffer
  cannot be NULL (`HY009`); `BufferLength < 0` is `HY090`, 0 is legal.
- Fixed-length C targets (integers, floating point, `SQL_C_BIT`, the date/time
  structs) **ignore `BufferLength`**; the driver writes the size of the C type
  and sets the indicator to that size. Character targets use `BufferLength`
  bytes, NUL-terminate, and report the converted length before truncation.
- Errors and warnings: `01004` string data right truncated
  (`SQL_SUCCESS_WITH_INFO`); `01S07` fractional truncation
  (`SQL_SUCCESS_WITH_INFO`); `22003` numeric value out of range (whole part
  lost, `SQL_ERROR`); `07006` restricted data type attribute violation
  (`SQL_ERROR`, target type is not convertible from the source's family);
  `24000` invalid cursor state; `HY010` function sequence error; `HYC00`
  optional feature (only for driver-specific SQL types).
- A NULL cell sets the indicator to `SQL_NULL_DATA` (`-1`) and returns
  `SQL_SUCCESS`.
- `SQL_C_CHAR` timestamp text is `yyyy-mm-dd hh:mm:ss[.f...]`; bit text is
  `"0"` or `"1"`. The format is not affected by the Windows country/region
  setting.
- `SQL_C_TYPE_TIMESTAMP` is a 16-byte `TIMESTAMP_STRUCT`
  (`year, month, day, hour, minute, second, fraction` where fraction is
  nanoseconds); `SQL_C_TYPE_DATE` is a 6-byte `DATE_STRUCT`. `SQL_C_TYPE_DATE`
  from a timestamp with a nonzero time is `01S07`.
- `SQL_C_DEFAULT` asks the driver to pick the default C type from the source
  SQL type; the default is not captured and is out of scope.
- Once all data for a column has been returned, the next `SQLGetData` is
  `SQL_NO_DATA`, including after a NULL was returned.

## Reference digest

Verbatim from
[SQLGetData Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17).
Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLGetData(
     SQLHSTMT       StatementHandle,
     SQLUSMALLINT   Col_or_Param_Num,
     SQLSMALLINT    TargetType,
     SQLPOINTER     TargetValuePtr,
     SQLLEN         BufferLength,
     SQLLEN *       StrLen_or_IndPtr);
```

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLSTATE

When **SQLGetData** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
return code associated with each SQLSTATE value is SQL_ERROR, unless noted
otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. The *Col_or_Param_Num* value was not equal to the ordinal of the parameter that is available. (DM) The specified column was bound. This description does not apply to drivers that return the SQL_GD_BOUND bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The number of the specified column was less than or equal to the number of the highest bound column. This description does not apply to drivers that return the SQL_GD_ANY_COLUMN bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The application has already called **SQLGetData** for the current row; the number of the column specified in the current call was less than the number of the column specified in the preceding call; and the driver does not return the SQL_GD_ANY_ORDER bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the *Col_or_Param_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the value in the SQL_DESC_COUNT field of the ARD was less than the *Col_or_Param_Num* argument. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22002 | Indicator variable required but not supplied | *StrLen_or_IndPtr* was a null pointer and NULL data was retrieved. |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for the column would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see Appendix D: Data Types. |
| 22007 | Invalid datetime format | The character column in the result set was bound to a C date, time, or timestamp structure, and the value in the column was an invalid date, time, or timestamp, respectively. For more information, see Appendix D: Data Types. |
| 22012 | Division by zero | A value from an arithmetic expression that resulted in division by zero was returned. |
| 22015 | Interval field overflow | Assigning from an exact numeric or interval SQL type to an interval C type caused a loss of significant digits in the leading field. When returning data to an interval C type, there was no representation of the value of the SQL type in the interval C type. |
| 22018 | Invalid character value for cast specification | A character column in the result set was returned to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| 24000 | Invalid cursor state | (DM) The function was called without first calling **SQLFetch** or **SQLFetchScroll** to position the cursor on the row of data required. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A cursor was open on the *StatementHandle* and **SQLFetch** or **SQLFetchScroll** had been called, but the cursor was positioned before the start of the result set or after the end of the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). (DM) The argument *Col_or_Param_Num* was 0, and the argument *TargetType* was not SQL_C_BOOKMARK for a fixed-length bookmark or SQL_C_VARBOOKMARK for a variable-length bookmark. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application, and then the function was called again on the *StatementHandle*. |
| HY009 | Invalid use of null pointer | (DM) The argument *TargetValuePtr* was a null pointer. |
| HY010 | Function sequence error | (DM) The specified *StatementHandle* was not in an executed state. The function was called without first calling **SQLExecDirect**, **SQLExecute** or a catalog function. (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLGetData** function was called. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) The *StatementHandle* was in an executed state, but no result set was associated with the *StatementHandle*. A call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** returned SQL_PARAM_DATA_AVAILABLE, but **SQLGetData** was called, instead of **SQLParamData**. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col_or_Param_Num* argument was set to 0, and the driver was an ODBC 2.*x* driver. |
| HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL_GD_BLOCK bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2.*x*, and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in C Data Types in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### Argument rules

*Col_or_Param_Num* [Input] For retrieving column data, it is the number of the
column for which to return data. Result set columns are numbered in increasing
column order starting at 1. The bookmark column is column number 0; this can be
specified only if bookmarks are enabled.

*TargetValuePtr* [Output] Pointer to the buffer in which to return the data.

*TargetValuePtr* cannot be NULL.

*BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes.

The driver uses *BufferLength* to avoid writing past the end of the
\**TargetValuePtr* buffer when returning variable-length data, such as
character or binary data. Note that the driver counts the null-termination
character when returning character data to \**TargetValuePtr*.
\**TargetValuePtr* must therefore contain space for the null-termination
character, or the driver will truncate the data.

When the driver returns fixed-length data, such as an integer or a date
structure, the driver ignores *BufferLength* and assumes the buffer is large
enough to hold the data. It is therefore important for the application to
allocate a large enough buffer for fixed-length data or the driver will write
past the end of the buffer.

**SQLGetData** returns SQLSTATE HY090 (Invalid string or buffer length) when
*BufferLength* is less than 0 but not when *BufferLength* is 0.

*StrLen_or_IndPtr* [Output] Pointer to the buffer in which to return the length
or indicator value. If this is a null pointer, no length or indicator value is
returned. This returns an error when the data being fetched is NULL.

**SQLGetData** can return the following values in the length/indicator buffer:

- The length of the data available to return
- SQL_NO_TOTAL
- SQL_NULL_DATA

### Part reads and truncation

**SQLGetData** can be called multiple times to retrieve variable-length data in
parts.

To retrieve data from a column in parts, the application calls **SQLGetData**
multiple times in succession for the same column. On each call, **SQLGetData**
returns the next part of the data. It is up to the application to reassemble
the parts, taking care to remove the null-termination character from
intermediate parts of character data. If there is more data to return or not
enough buffer was allocated for the terminating character, **SQLGetData**
returns SQL_SUCCESS_WITH_INFO and SQLSTATE 01004 (Data truncated). When it
returns the last part of the data, **SQLGetData** returns SQL_SUCCESS. Neither
SQL_NO_TOTAL nor zero can be returned on the last valid call to retrieve data
from a column, because the application would then have no way of knowing how
much of the data in the application buffer is valid. If **SQLGetData** is
called after this, it returns SQL_NO_DATA.

**SQLGetData** cannot be used to return fixed-length data in parts. If
**SQLGetData** is called more than one time in a row for a column containing
fixed-length data, it returns SQL_NO_DATA for all calls after the first.

Steps 1, 5, 7, and 8 of "Retrieving Data with SQLGetData":

1. Returns SQL_NO_DATA if it has already returned all of the data for the
   column.

5. If the data was converted to a variable-length data type, such as character
   or binary, **SQLGetData** checks whether the length of the data exceeds
   *BufferLength*. If the length of character data (including the
   null-termination character) exceeds *BufferLength*, **SQLGetData** truncates
   the data to *BufferLength* less the length of a null-termination character.
   It then null-terminates the data. If the length of binary data exceeds the
   length of the data buffer, **SQLGetData** truncates it to *BufferLength*
   bytes.

   If the data buffer supplied is too small to hold the null-termination
   character, **SQLGetData** returns SQL_SUCCESS_WITH_INFO and SQLSTATE 01004.

   **SQLGetData** never truncates data converted to fixed-length data types; it
   always assumes that the length of \**TargetValuePtr* is the size of the
   data type.

7. Places the length of the data in \**StrLen_or_IndPtr*. If
   *StrLen_or_IndPtr* was a null pointer, **SQLGetData** does not return the
   length.

   - For character or binary data, this is the length of the data after
     conversion and before truncation due to *BufferLength*. If the driver
     cannot determine the length of the data after conversion, as is sometimes
     the case with long data, it returns SQL_SUCCESS_WITH_INFO and sets the
     length to SQL_NO_TOTAL. (The last call to **SQLGetData** must always
     return the length of the data, not zero or SQL_NO_TOTAL.) If data was
     truncated due to the SQL_ATTR_MAX_LENGTH statement attribute, the value of
     this attribute - as opposed to the actual length - is placed in
     \**StrLen_or_IndPtr*. This is because this attribute is designed to
     truncate data on the server before conversion, so the driver has no way of
     figuring out what the actual length is. When **SQLGetData** is called
     multiple times in succession for the same column, this is the length of
     the data available at the start of the current call; that is, the length
     decreases with each subsequent call.
   - For all other data types, this is the length of the data after conversion;
     that is, it is the size of the type to which the data was converted.

8. If the data is truncated without loss of significance during conversion
   (for example, the real number 1.234 is truncated when converted to the
   integer 1) or because *BufferLength* is too small (for example, the string
   "abcdef" is placed in a 4-byte buffer), **SQLGetData** returns SQLSTATE
   01004 (Data truncated) and SQL_SUCCESS_WITH_INFO. If data is truncated
   without loss of significance due to the SQL_ATTR_MAX_LENGTH statement
   attribute, **SQLGetData** returns SQL_SUCCESS and does not return SQLSTATE
   01004 (Data truncated).

The contents of the bound data buffer (if **SQLGetData** is called on a bound
column) and the length/indicator buffer are undefined if **SQLGetData** does
not return SQL_SUCCESS or SQL_SUCCESS_WITH_INFO.

## Scenarios

Appended to the end of the `Fetch` domain list (the catalog order stays
insertion-only) and the `Metadata` domain list:

- `get_data_integer_targets` — `INTEGER customer_id` (first row `1`) read with
  `SQL_C_SLONG`, `SQL_C_WCHAR`, and `SQL_C_CHAR` with `BufferLength = 0`. The
  fixed target proves `BufferLength` is ignored; the zero-length character
  target proves the numeric whole-part rule (`22003`).
- `get_data_decimal_targets` — `DECIMAL(10,2) credit_limit` (`5000.00`) read
  with `SQL_C_CHAR`, `SQL_C_DOUBLE`, and `SQL_C_SLONG`.
- `get_data_double_targets` — `FLOAT rating` (`4.5`) read with `SQL_C_DOUBLE`,
  `SQL_C_CHAR`, `SQL_C_CHAR` with `BufferLength = 1` (`22003`), and
  `SQL_C_SLONG` (fraction truncated, `01S07`).
- `get_data_bit_targets` — `BIT active` (`1`) read with `SQL_C_BIT` and
  `SQL_C_CHAR` (`"1"`).
- `get_data_varchar_to_wchar` — `VARCHAR(2) country` (`"US"`) read with
  `SQL_C_WCHAR`.
- `get_data_wvarchar_wchar_truncation` — `WVARCHAR(64) name` (`"Alice"`) read
  with `SQL_C_WCHAR` and a 4-byte buffer (one `SQLWCHAR` plus the terminator,
  `01004`).
- `get_data_timestamp_targets` — `TIMESTAMP created_at`
  (`2023-01-15 10:30:00.000`) read with `SQL_C_CHAR`, `SQL_C_TYPE_TIMESTAMP`,
  `SQL_C_TYPE_DATE` (time truncated, `01S07`), and `SQL_C_SLONG` (undefined
  conversion, `07006`).
- `get_data_null_targets` — the NULL integer column read with `SQL_C_SLONG` and
  `SQL_C_WCHAR`; both set the `SQL_NULL_DATA` indicator.
- `get_data_null_repeated` — the same NULL cell read twice with
  `SQL_C_SLONG`; the first call is `SQL_SUCCESS` with `SQL_NULL_DATA`, the
  second is `SQL_NO_DATA`.
- `describe_col_timestamp`, `describe_col_bit`, `describe_col_double` — the
  source types of the timestamp, bit, and approximate-numeric conversions,
  described with `SQLDescribeCol` over
  `select created_at, active, rating from customers order by customer_id`.

Each multi-conversion scenario reads the first row more than once. A complete
`SQLGetData` consumes the column, and the capture shows `SQLExecDirect` on an
open cursor returns `SQL_ERROR` / `24000`; the scenarios therefore call
`SQLCloseCursor` (captured `SQL_SUCCESS`), re-execute, and fetch before the next
conversion. The `close_cursor`, `exec_direct_2..4`, and `fetch_2..4` steps are
asserted `SQL_SUCCESS` and do not change the captured conversions.

## Target-type matrix

Captured by this fixture (`rating` is `SQL_FLOAT` per the server, not
`SQL_DOUBLE`; both are approximate numeric):

| Source SQL type | C target | Result |
|---|---|---|
| `SQL_INTEGER` | `SQL_C_SLONG` | success, 4-byte `1` |
| `SQL_INTEGER` | `SQL_C_WCHAR` | success, `"1"` |
| `SQL_INTEGER` | `SQL_C_CHAR`, buffer 0 | `22003` |
| `SQL_DECIMAL(10,2)` | `SQL_C_CHAR` | success, `"5000.00"` |
| `SQL_DECIMAL(10,2)` | `SQL_C_DOUBLE` | success, `5000.0` |
| `SQL_DECIMAL(10,2)` | `SQL_C_SLONG` | success, `5000` |
| `SQL_FLOAT` (6) | `SQL_C_DOUBLE` | success, `4.5` |
| `SQL_FLOAT` (6) | `SQL_C_CHAR`, buffer 64 | success, `"4.5"` (format not matched) |
| `SQL_FLOAT` (6) | `SQL_C_CHAR`, buffer 1 | `22003` |
| `SQL_FLOAT` (6) | `SQL_C_SLONG` | `01S07`, `4` |
| `SQL_BIT` | `SQL_C_BIT` | success, 1-byte `1` |
| `SQL_BIT` | `SQL_C_CHAR` | success, `"1"` |
| `SQL_VARCHAR(2)` | `SQL_C_WCHAR` | success, `"US"` |
| `SQL_WVARCHAR(64)` | `SQL_C_WCHAR`, buffer 4 | `01004`, `"A"` |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_CHAR` | success, `"2023-01-15 10:30:00.000"` |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_TYPE_TIMESTAMP` | success, 16-byte struct |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_TYPE_DATE` | `01S07`, 6-byte date |
| `SQL_TYPE_TIMESTAMP` | `SQL_C_SLONG` | `07006` |
| NULL integer | `SQL_C_SLONG` | `SQL_SUCCESS`, indicator `-1` |
| NULL integer | `SQL_C_WCHAR` | `SQL_SUCCESS`, indicator `-1` |
| NULL integer | `SQL_C_SLONG` twice | second call `SQL_NO_DATA` |

The implementation slice (from the approved plan) must also cover the family
members not individually captured; the fixture pins one representative per
source/target family, and the coder adds ABI/conformance coverage for the
rest:

| Source SQL type | C targets required by the slice |
|---|---|
| `INTEGER` | integer family (`STINYINT`…`UBIGINT`), `FLOAT`, `DOUBLE`, `BIT`, `CHAR`, `WCHAR` |
| `DECIMAL` | integer family (fraction `01S07`, whole-digit loss `22003`), `FLOAT`, `DOUBLE`, `BIT`, `CHAR`, `WCHAR` |
| `FLOAT`/`DOUBLE` | `FLOAT`, `DOUBLE` (`22003` out of range), integer family (`01S07`/`22003`), `BIT`, `CHAR`, `WCHAR` |
| `BIT` | `BIT`, integer family, `FLOAT`, `DOUBLE`, `CHAR`, `WCHAR` |
| `VARCHAR`/`WVARCHAR` | `CHAR`, `WCHAR` (encoding only; character-to-numeric/temporal deferred) |
| `TIMESTAMP` | `TYPE_TIMESTAMP`, `TYPE_DATE`, `TYPE_TIME` (`01S07` when truncating), `CHAR`, `WCHAR` |

Fixed-target C sizes used by the capture and the converter:
`SQL_C_CHAR` 1, `SQL_C_WCHAR` 2 (Windows `SQLWCHAR`), `SQL_C_BIT` 1,
`SQL_C_STINYINT`/`SQL_C_UTINYINT` 1, `SQL_C_SSHORT`/`SQL_C_USHORT` 2,
`SQL_C_SLONG`/`SQL_C_ULONG` 4, `SQL_C_SBIGINT`/`SQL_C_UBIGINT` 8,
`SQL_C_FLOAT` 4, `SQL_C_DOUBLE` 8, `SQL_C_TYPE_DATE` 6,
`SQL_C_TYPE_TIME` 6, `SQL_C_TYPE_TIMESTAMP` 16. Type identifiers were verified
against the Windows SDK `um/sql.h`, `um/sqlext.h`, and `um/sqlucode.h`.

## SQL_C_WCHAR part-read pair safety (Phase 5)

Resolves the `docs/deferred.md` item of 2026-12-02, "SQL_C_WCHAR part reads can
split a surrogate pair — open". The defect is that `get_data` encodes to
UTF-16LE and `write_character` copies whole 2-byte units, so a part-read buffer
boundary can end after the high surrogate of a non-BMP code point and the next
call starts mid-pair. The reference digest above defines truncation only in
bytes and is silent on surrogate boundaries, and no SQL Server capture covers a
non-BMP value; this task adds none. The contract below is therefore the task
decision, not a capture.

### Decided contract

1. On each `SQL_C_WCHAR` part-read call the driver copies whole UTF-16LE units
   up to `BufferLength - 2` bytes, rounded down to a whole unit (one 2-byte
   unit is reserved for the NUL terminator).
2. **Pair hold.** If the last unit the copy would include is a high surrogate
   (`0xD800`–`0xDBFF`) and the encoded value has at least one unit after it,
   the driver does not copy that unit: it copies two fewer bytes and leaves the
   high surrogate and the rest for the next call. The driver never writes a
   lone high surrogate. A high surrogate that is the last unit of the value (a
   lone unpaired surrogate in the source) is ordinary data and is copied.
3. The NUL terminator write is unchanged. It follows the copied units at
   buffer offset `copied`, whenever `BufferLength` is at least 2. When the hold
   leaves zero units copied (rule 6) and `BufferLength` is at least 2, the
   driver writes the 2-byte NUL at buffer offset 0 and leaves every byte after
   it untouched. Only when `BufferLength` is below 2 does it write nothing.
   The indicator and the `01004` rule do not change.
4. `StrLen_or_IndPtr` keeps its existing meaning: the number of encoded
   UTF-16LE bytes remaining at the start of the call (12, then 8, then 2 for
   `ab😀cd`), not the number copied this call.
5. `01004` / `SQL_SUCCESS_WITH_INFO` still fires whenever the value does not
   completely fit this call, including when the held pair leaves the copied
   count below capacity.
6. **Required consequence of pair safety.** A buffer whose whole-unit capacity
   is one unit (2 bytes: `BufferLength` 4 or 5) and whose next units are a pair
   copies zero data bytes and writes only the 2-byte NUL at buffer offset 0
   (again, nothing at all when `BufferLength` is below 2), keeps the remaining
   length in `StrLen_or_IndPtr`, and returns `SQL_SUCCESS_WITH_INFO` / `01004`.
   A later call with `BufferLength` at least 6 completes the pair.
7. **Scope.** Only the `SQL_C_WCHAR` part-read path changes. ANSI/`CP_ACP` DBCS
   part reads and the one-shot bound-column (`SQLFetch`/`SQLBindCol`)
   truncation keep their documented behavior.

Reference step 5 states an upper bound (truncate to `BufferLength` less the
null-termination character, then null-terminate). Copying one unit fewer to
avoid a lone high surrogate stays within that bound and is the only departure;
the reference does not define behavior across a surrogate boundary.

### Scenarios

One line per scenario, in `sdk/abi-tests/tests/statement.rs`:

- `get_data_wchar_pair_part_read` — `"ab😀cd"` (six units, 12 bytes) with
  `BufferLength` 8 across three calls; proves the boundary backs off the high
  surrogate, the indicator is the bytes remaining at each call, and `01004`
  fires until the last part.
- `get_data_wchar_pair_exact_fit` — `"😀"` (two units, 4 bytes) with
  `BufferLength` 6; proves a whole pair that exactly fills the capacity
  succeeds without a warning.
- `get_data_wchar_pair_insufficient_buffer` — `"😀"` with `BufferLength` 4
  then 6; proves an insufficient-for-pair buffer copies no data bytes and
  writes only the NUL terminator, keeps reporting the remaining length, and a
  later larger buffer completes it.
- ASCII continuation is unchanged: `get_data_wvarchar_wchar_truncation` and
  the existing BMP part reads keep their current behavior and are not modified.

The two queries the coder adds to the mock
(`test-harness/src/bin/mock_sidecar.rs`) are
`select 'ab😀cd' as pair_text` (one `pair_text` column, `SQL_WVARCHAR` -9,
`column_size` 6 UTF-16 units, `decimal_digits` 0, not nullable, one row) and
`select '😀' as pair_text` (same column, `column_size` 2, one row). The mock
normalizes SQL to lowercase with collapsed whitespace; the literal is the
UTF-8 text whose UTF-16LE encoding the host converts.

`"ab😀cd"` encodes to the six units `0061 0062 D83D DE00 0063 0064`, i.e. the
bytes `61 00 62 00 3d d8 00 de 63 00 64 00`. `"😀"` (U+1F600) encodes to
`D83D DE00`, i.e. `3d d8 00 de`. `[fill]` below means the test's initial fill
(0xFF) is left untouched.

### Expected outcomes

| Scenario | Call | `BufferLength` | Return | SQLSTATE | Indicator | Buffer after the call |
|---|---|---|---|---|---|---|
| `get_data_wchar_pair_part_read` | 1 | 8 | `SQL_SUCCESS_WITH_INFO` | `01004` | 12 | `61 00 62 00 00 00` then `[fill] [fill]` |
| `get_data_wchar_pair_part_read` | 2 | 8 | `SQL_SUCCESS_WITH_INFO` | `01004` | 8 | `3d d8 00 de 63 00 00 00` |
| `get_data_wchar_pair_part_read` | 3 | 8 | `SQL_SUCCESS` | — | 2 | `64 00 00 00` then `[fill] x4` |
| `get_data_wchar_pair_exact_fit` | 1 | 6 | `SQL_SUCCESS` | — | 4 | `3d d8 00 de 00 00` |
| `get_data_wchar_pair_insufficient_buffer` | 1 | 4 | `SQL_SUCCESS_WITH_INFO` | `01004` | 4 | `00 00 [fill] [fill]` |
| `get_data_wchar_pair_insufficient_buffer` | 2 | 6 | `SQL_SUCCESS` | — | 4 | `3d d8 00 de 00 00` |

Every call is `SQLGetData(stmt, 1, SQL_C_WCHAR, buffer, BufferLength,
&indicator)` on the first row. The three `part_read` calls continue the same
column; the `insufficient_buffer` pair continues the same column after the
zero-byte first call. Exact bytes and indicators are the contract; the coder
must not adjust them.

## Expected outcomes

From `test-data/expected/function-baselines.json` (87 scenarios; the 12 below
are new). `hex` is the raw C value in native little-endian byte order.
Repositioning `close_cursor`/`exec_direct`/`fetch` steps are omitted from the
table; they all capture `SQL_SUCCESS`.

| Scenario | Step | Call | Return | SQLSTATE | Result | Match |
|---|---|---|---|---|---|---|
| `describe_col_timestamp` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `created_at` | `SQL_SUCCESS` | — | `SQL_TYPE_TIMESTAMP` (93), size 23, scale 3, nullable 0 | return |
| `describe_col_bit` | `describe_col` | `SQLDescribeCol(stmt, 2)` on `active` | `SQL_SUCCESS` | — | `SQL_BIT` (-7), size 1, scale 0, nullable 0 | return |
| `describe_col_double` | `describe_col` | `SQLDescribeCol(stmt, 3)` on `rating` | `SQL_SUCCESS` | — | `SQL_FLOAT` (6), size 53, scale 0, nullable 0 | return |
| `get_data_integer_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator 4, `hex 01000000` | return, result |
| `get_data_integer_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 64)` | `SQL_SUCCESS` | — | indicator 2, text `"1"` | return |
| `get_data_integer_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_CHAR, 0)` | `SQL_ERROR` | `22003` | indicator 0, text `""` (undefined) | return, sql_state |
| `get_data_decimal_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | indicator 7, text `"5000.00"` | return, result |
| `get_data_decimal_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_DOUBLE, 0)` | `SQL_SUCCESS` | — | indicator 8, `hex 000000000088b340` | return, result |
| `get_data_decimal_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator 4, `hex 88130000` | return, result |
| `get_data_double_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_DOUBLE, 0)` | `SQL_SUCCESS` | — | indicator 8, `hex 0000000000001240` | return, result |
| `get_data_double_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | indicator 3, text `"4.5"` | return |
| `get_data_double_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_CHAR, 1)` | `SQL_ERROR` | `22003` | indicator 0, text `""` (undefined) | return, sql_state |
| `get_data_double_targets` | `get_data_4` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 4, `hex 04000000` | return, sql_state, result |
| `get_data_bit_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_BIT, 0)` | `SQL_SUCCESS` | — | indicator 1, `hex 01` | return, result |
| `get_data_bit_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_CHAR, 2)` | `SQL_SUCCESS` | — | indicator 1, text `"1"` | return, result |
| `get_data_varchar_to_wchar` | `get_data` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 64)` | `SQL_SUCCESS` | — | indicator 4, text `"US"` | return |
| `get_data_wvarchar_wchar_truncation` | `get_data` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 4)` | `SQL_SUCCESS_WITH_INFO` | `01004` | indicator 10, text `"A"` | return, sql_state |
| `get_data_timestamp_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_CHAR, 64)` | `SQL_SUCCESS` | — | indicator 23, text `"2023-01-15 10:30:00.000"` | return, result |
| `get_data_timestamp_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_TYPE_TIMESTAMP, 0)` | `SQL_SUCCESS` | — | indicator 16, `hex e70701000f000a001e00000000000000` | return, result |
| `get_data_timestamp_targets` | `get_data_3` | `SQLGetData(stmt, 1, SQL_C_TYPE_DATE, 0)` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 6, `hex e70701000f00` | return, sql_state, result |
| `get_data_timestamp_targets` | `get_data_4` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_ERROR` | `07006` | indicator 0 (undefined) | return, sql_state |
| `get_data_null_targets` | `get_data` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator -1 | return, result |
| `get_data_null_targets` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_WCHAR, 64)` | `SQL_SUCCESS` | — | indicator -1, text null | return, result |
| `get_data_null_repeated` | `get_data` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_SUCCESS` | — | indicator -1 | return, result |
| `get_data_null_repeated` | `get_data_2` | `SQLGetData(stmt, 1, SQL_C_SLONG, 0)` | `SQL_NO_DATA` | — | indicator 0 (undefined) | return |

Captured detail the coder needs:

- The diagnostics for the matched warning/error steps are the SQL Server
  driver's own (origin `driver`): `22003` "Numeric value out of range",
  `01S07` "Fractional truncation", `01004` "String data, right truncation",
  `07006` "Restricted data type attribute violation". They are recorded but
  never matched.
- The fixed-target hex values are decimal `1` (`01000000`), decimal `5000`
  (`88130000`), IEEE-754 `5000.0` (`000000000088b340`), IEEE-754 `4.5`
  (`0000000000001240`), `4` (`04000000`), bit `1` (`01`), and the timestamp
  struct `{2023, 1, 15, 10, 30, 0, 0}` (`e70701000f000a001e00000000000000`)
  and date struct `{2023, 1, 15}` (`e70701000f00`).
- `SQL_C_CHAR` on the `TIMESTAMP` column includes `.000` because the column's
  fractional precision is 3 (`describe_col_timestamp` scale 3); the character
  conversion must use the column's scale.
- The `SQL_C_WCHAR` indicators are byte counts in the capture: 2 for `"1"`, 4
  for `"US"`, 10 for `"Alice"`. The SQL-to-C Character table describes the
  `SQL_C_WCHAR` indicator as a character count (1, 2, 5). This is a
  reference-vs-capture conflict; the fixture records the captured indicator
  and matches only the return (see Conflicts / pending).
- `get_data_double_targets` reads `rating` as `SQL_FLOAT` (6), not
  `SQL_DOUBLE` (8). Both are approximate numeric, and the conversion matrix
  treats them the same. The existing mock's golden case advertises
  `SQL_DOUBLE` for `rating`; the coder should align the mock with the capture
  or document the difference because the replay uses the mock, not SQL Server.
- `get_data_null_repeated` confirms the second read is `SQL_NO_DATA`, matching
  the reference. The fixture-commit host returned `SQL_NULL_DATA` again; the
  follow-up fix consumes a NULL read and the scenario now replays green (see
  `docs/deferred.md`).

## Replay plan

- `DriverApi` methods needed:
  - Extend `get_data` (or add `get_data_typed`) so the replay passes the
    step's `targetType` symbol and gets back `{indicator, value}`. The runner
    allocates a buffer of `BufferLength` bytes for character targets and of the
    C type size for fixed targets (the record's `bufferLength` stays the
    authored value), then reports the captured shape:
    - fixed target: `{"indicator": n, "hex": "<lowercase native bytes>"}`;
    - `SQL_C_CHAR`/`SQL_C_WCHAR`: `{"indicator": n, "text": "..."}`;
    - NULL: `{"indicator": -1}` for fixed, `{"indicator": -1, "text": null}`
      for character.
    The runner must only report `hex`/`text` when the return is `SQL_SUCCESS`
    or `SQL_SUCCESS_WITH_INFO`; fixed buffers are undefined on error.
  - Existing mappings used by the green steps: `alloc_handle`, `set_env_attr`,
    `driver_connect`, `exec_direct`, `fetch`, `close_cursor`,
    `get_diag_rec`, `get_diag_field`.
  - The three metadata scenarios need a `SQLDescribeCol` mapping (and the mock
    must serve the columns); that entrypoint is Phase 1 and is not part of
    PR 2's conversion work.
- Replay test location and scenario filter:
  `function_baseline_replay::replay_document` is driven by
  `test-harness/tests/function_baseline_replay.rs`; the harness CLI runs the
  same replay with `--replay`. A focused conformance test can call
  `replay_scenario` for one scenario.
- Classification added by this fixture commit
  (`test-harness/src/function_baseline_replay.rs`): `KNOWN_TARGET_TYPES` lists
  every target type the catalog may contain. `classify_scenario` scans each
  `SQLGetData` step's `targetType`; an unknown symbol is a catalog error, and
  the implementation maps every known target type.
- `PENDING_REPLAY` entries this spec adds: one — `get_data_null_repeated`
  (the host does not consume a NULL column; see the repeated-NULL item). The
  three pre-existing explicit entries are unchanged. The golden set pin
  (`replayable_scenarios_are_the_expected_set`, 40 names) is unchanged at this
  fixture commit.
- Assertions: `step_matches` over the fields named in each step's `match`
  list; setup steps are skipped.
- Fixture-commit totals against the mock: **40 passed, 33 pending, 0 failed**
  (73 policy-admitted = 40 replayable + 29 auto-pending + the 4 explicit
  `PENDING_REPLAY` entries, including `get_data_null_repeated`). The baseline is deterministic: two
  captures are byte-identical and all 75 existing scenarios are unchanged
  (only the structural trailing comma before the new entries differs).

Per-scenario outcome:

| Scenario | Classification | Fixture commit | After the conversion slice lands |
|---|---|---|---|
| `get_data_integer_targets` | flex / portable | auto-pending on `SQL_C_SLONG`/`SQL_C_WCHAR` | **green** once the typed `get_data` mapping and the mock's typed cells land; enters the golden set |
| `get_data_decimal_targets` | flex / portable | auto-pending on `SQL_C_DOUBLE`/`SQL_C_SLONG` | **green**; enters the golden set |
| `get_data_double_targets` | flex / portable | auto-pending on `SQL_C_DOUBLE`/`SQL_C_SLONG` | **green**; enters the golden set |
| `get_data_bit_targets` | flex / portable | auto-pending on `SQL_C_BIT` | **green**; enters the golden set |
| `get_data_varchar_to_wchar` | flex / portable | auto-pending on `SQL_C_WCHAR` | **green**; enters the golden set |
| `get_data_wvarchar_wchar_truncation` | flex / portable | auto-pending on `SQL_C_WCHAR` | **green**; enters the golden set |
| `get_data_timestamp_targets` | flex / portable | auto-pending on `SQL_C_TYPE_TIMESTAMP`/`SQL_C_TYPE_DATE`/`SQL_C_SLONG` | **green**; enters the golden set |
| `get_data_null_targets` | flex / portable | auto-pending on `SQL_C_SLONG`/`SQL_C_WCHAR` | **green**; enters the golden set |
| `get_data_null_repeated` | flex / portable | auto-pending on `SQL_C_SLONG` | **green**; the follow-up fix consumes the NULL column and the scenario is in the golden set (`docs/deferred.md`) |
| `describe_col_timestamp` | flex / portable | auto-pending on the `SQLDescribeCol` call | stays pending until the Phase 1 metadata entrypoint replays |
| `describe_col_bit` | flex / portable | auto-pending on the `SQLDescribeCol` call | stays pending until the Phase 1 metadata entrypoint replays |
| `describe_col_double` | flex / portable | auto-pending on the `SQLDescribeCol` call | stays pending until the Phase 1 metadata entrypoint replays |

When a scenario goes green, the coder moves it into the golden pin in the same
commit; do not add golden entries for scenarios that still fail. The
`SQL_C_WCHAR` scenarios match only the return, so the indicator-unit conflict
does not block replay; the `SQL_C_CHAR` double scenario matches only the
return, so the driver-specific text format does not block replay.

### Phase 5 pair-safety outcomes

The three pair-safety scenarios are ABI-tier tests, not `ScenarioDefinition`
captures: they add no `tools/sqlserver-baseline/Scenarios/` entry, no
`REQUIRED_SCENARIOS` name, no baseline/CSV change, and no `PENDING_REPLAY`
entry. They run in `sdk/abi-tests/tests/statement.rs` against the mock query and
are the fixture the coder implements with the behavior.

| Scenario | Classification | Before the change | After the slice |
|---|---|---|---|
| `get_data_wchar_pair_part_read` | ABI, mock-backed, portable | red: call 1 copies `61 00 62 00 3d d8 00 00` (lone high surrogate) | **green** exactly as the expected-outcomes table |
| `get_data_wchar_pair_exact_fit` | ABI, mock-backed, portable | green if exact-fit copies whole units; stays green | **green** unchanged |
| `get_data_wchar_pair_insufficient_buffer` | ABI, mock-backed, portable | red: call 1 copies the lone high surrogate `3d d8 00 00` (plus a NUL) | **green** exactly as the expected-outcomes table |

Replay note: the mock query must exist before the ABI test runs; the coder adds
it in the same commit. The SQL Server baseline replay (`--replay`) is
unaffected, so the golden set pin and `PENDING_REPLAY` table do not change.

## Mock sidecar data

The mock (`test-harness/src/bin/mock_sidecar.rs`) must return typed cells for
the new one-column queries (first row shown; the remaining rows should mirror
the fixture CSVs so later scenarios do not need to change it):

| Query | Column metadata | First-row typed value |
|---|---|---|
| `select credit_limit from customers order by customer_id` | `credit_limit`, `SQL_DECIMAL` (3), size 10, scale 2 | decimal 5000.00 |
| `select rating from customers order by customer_id` | `rating`, `SQL_FLOAT` (6) per the capture, size 53, scale 0 | double 4.5 |
| `select active from customers order by customer_id` | `active`, `SQL_BIT` (-7), size 1, scale 0 | bit `1` |
| `select created_at from customers order by customer_id` | `created_at`, `SQL_TYPE_TIMESTAMP` (93), size 23, scale 3 | timestamp 2023-01-15 10:30:00 |
| `select country from customers order by customer_id` | `country`, `SQL_VARCHAR` (12), size 2, scale 0 | text `"US"` |
| `select created_at, active, rating from customers order by customer_id` | the three columns above, in order | the same first-row values |

The mock currently has golden data for the full seven-column `customers`
select and the query tier's cases; the one-column queries fall through to an
empty demo page. The replay needs the cells above. Either `SQL_FLOAT` and
`SQL_DOUBLE` is acceptable for the mock's `rating` conversion replay (the same
approximate-numeric family produces the same values); the metadata capture
pins `SQL_FLOAT` for the `select created_at, active, rating` query. The mock's
existing `rating` column is `SQL_DOUBLE` and `created_at` is scale 0; align
`created_at` with the capture (scale 3) when the metadata entrypoints and the
query oracle are migrated, because the canonical character text includes the
fractional digits.

## Conflicts / pending

- **`SQL_C_WCHAR` indicator units.** The SQL-to-C Character table says the
  `SQL_C_WCHAR` indicator is a length in characters; the SQL Server capture
  reports UTF-16 byte counts (2 for `"1"`, 4 for `"US"`, 10 for `"Alice"`).
  Recorded in `docs/deferred.md`; the fixture records the captured value and
  matches only the return. **Decision (architect): bytes**, matching
  `SQLGetData`'s byte-oriented `BufferLength` and the SQL Server capture; the
  appendix "characters" wording is not adopted.
- **Approximate-numeric-to-character text.** The capture of `4.5` is `"4.5"`,
  and during iteration the second row (`3.8`) produced
  `"3.7999999999999998"`; the format is SQL Server-specific and is not the
  shortest round-trip form. The SQL-to-C Numeric table defines range and
  truncation but not the text format. Recorded in `docs/deferred.md`; the
  fixture records the text but matches only the return.
- **Repeated NULL read.** `get_data_null_repeated` shows SQL Server returns
  `SQL_NO_DATA` on the second read (reference steps 1-2). The current host
  returns `SQL_NULL_DATA` again; `docs/deferred.md` tracks the fix. The
  fixture matches the second step's return only.
- **`rating` is `SQL_FLOAT` (6), not `SQL_DOUBLE` (8).** The fixture schema
  declares `FLOAT`; the SQL Server driver describes it as `SQL_FLOAT` with
  size 53 and scale 0. The conversion matrix treats `SQL_FLOAT` and
  `SQL_DOUBLE` as the same approximate-numeric family, and the source is
  captured in `describe_col_double`. The mock currently advertises
  `SQL_DOUBLE` for the same column; align it or document the difference.
- **`created_at` fractional precision.** The capture describes the `DATETIME`
  column with scale 3, and the canonical character text includes `.000`. The
  mock's full-select golden case currently advertises scale 0; the character
  formatter must use the column scale, and the mock needs the aligned scale
  when the query oracle is re-captured through `SQLGetData(SQL_C_CHAR)` (a
  later commit; the query baselines are not re-captured here).
- **Cursor reuse.** `SQLExecDirect` on an open cursor captures `24000`; the
  scenarios close the cursor first. This is captured behavior, not a
  deviation: `SQLCloseCursor` is mapped and all re-positioning steps are
  `SQL_SUCCESS`.
- **Deferred target types.** `SQL_C_NUMERIC`, `SQL_C_BINARY`, `SQL_C_GUID`,
  and the interval C types are not captured or implemented;
  character-to-numeric/temporal conversions and `SQL_C_DEFAULT` are also
  deferred. `SQLBindCol`/`SQLBindParameter` and the `SQL...W` entrypoints stay
  separate work. The conversion module is designed for these to reuse it.
- **No timeout/cancel test.** Per-request deadlines and cancellation remain
  deferred to #1 (ADR 0002).
- **`SQL_C_WCHAR` part-read surrogate split — resolved by contract.** The
  reference defines truncation only in bytes and is silent on surrogate
  boundaries; no SQL Server capture covers a non-BMP value and this task adds
  none. The "SQL_C_WCHAR part-read pair safety (Phase 5)" contract above is the
  task decision. It resolves the `docs/deferred.md` 2026-12-02 item
  "SQL_C_WCHAR part reads can split a surrogate pair — open"; the architect
  updates `docs/deferred.md`. The baseline, CSVs, `REQUIRED_SCENARIOS`, the
  golden replay set, and `PENDING_REPLAY` are unchanged.
