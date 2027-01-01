# SQLGetData C data-type conversions (Phase 2)

This spec covers `SQLGetData` with C target types beyond `SQL_C_CHAR` for the
fixture SQL types: `INTEGER`, `DECIMAL`, `FLOAT` (double precision), `BIT`,
`VARCHAR`, `WVARCHAR`, and `TYPE_TIMESTAMP`. It builds on the typed result
values on the wire (PR 1) and the existing `SQL_C_CHAR` slice
(`docs/test-specs/phase-2/sql-get-data.md`). Captured from the SQL Server driver
`SQLSRV32.DLL` 10.00.26100 against SQL Server 16.00.4245.

The 2026-12-11 fixture (section "Remaining SQL-to-C targets" below) adds the
rest of the matrix: `SQL_C_DEFAULT`, `SQL_C_NUMERIC`/`SQL_NUMERIC_STRUCT`,
`SQL_C_BINARY`, `SQL_C_GUID`/`SQLGUID`, every `SQL_C_INTERVAL_*`/
`SQL_INTERVAL_STRUCT` target (D1: a character source parses the interval literal
with `01S07`/`22015`/`22018` per the SQL to C: Character table; D2: an interval
SQL source's non-NULL cell carries the canonical interval literal text; an
exact numeric source is `HYC00` per D3 and an approximate/bit source is `07006`),
character-to-numeric and character-to-temporal parsing,
numeric/temporal-to-character rendering, and the shared `SQLBindCol` bound-fetch
conversion. Still out of scope: `SQLBindParameter`, the `SQL...W` entrypoints,
and any wire change (the conversion is host-local).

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
  optional feature (the reference limits its conversion clause to
  driver-specific SQL types; flex-odbc also uses it for the declined
  exact-numeric-to-single-field-interval policy, 2026-12-15).
- A NULL cell sets the indicator to `SQL_NULL_DATA` (`-1`) and returns
  `SQL_SUCCESS`.
- `SQL_C_CHAR` timestamp text is `yyyy-mm-dd hh:mm:ss[.f...]`; bit text is
  `"0"` or `"1"`. The format is not affected by the Windows country/region
  setting.
- `SQL_C_TYPE_TIMESTAMP` is a 16-byte `TIMESTAMP_STRUCT`
  (`year, month, day, hour, minute, second, fraction` where fraction is
  nanoseconds); `SQL_C_TYPE_DATE` is a 6-byte `DATE_STRUCT`. `SQL_C_TYPE_DATE`
  from a timestamp with a nonzero time is `01S07`. The ODBC 2.x identifiers
  `SQL_C_DATE` (9), `SQL_C_TIME` (10), and `SQL_C_TIMESTAMP` (11) name the same
  structs and convert identically; see "ODBC 2.x datetime C identifiers" below.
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
`SQL_C_FLOAT` 4, `SQL_C_DOUBLE` 8, `SQL_C_TYPE_DATE`/`SQL_C_DATE` 6,
`SQL_C_TYPE_TIME`/`SQL_C_TIME` 6, `SQL_C_TYPE_TIMESTAMP`/`SQL_C_TIMESTAMP` 16.
Type identifiers were verified against the Windows SDK `um/sql.h`,
`um/sqlext.h`, and `um/sqlucode.h`. The ODBC 2.x identifiers 9/10/11 are
supported output targets with the identical layouts and conversion rows (see
"ODBC 2.x datetime C identifiers" below); the capture table above lists only
the 3.x identifiers because that is what the fixture's scenarios use.

## SQL_C_WCHAR part-read pair safety (Phase 5)

Resolves the `docs/archive/deferred.md` item of 2026-12-02, "SQL_C_WCHAR part reads can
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
  `docs/archive/deferred.md`).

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
| `get_data_null_repeated` | flex / portable | auto-pending on `SQL_C_SLONG` | **green**; the follow-up fix consumes the NULL column and the scenario is in the golden set (`docs/archive/deferred.md`) |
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
  Recorded in `docs/archive/deferred.md`; the fixture records the captured value and
  matches only the return. **Decision (architect): bytes**, matching
  `SQLGetData`'s byte-oriented `BufferLength` and the SQL Server capture; the
  appendix "characters" wording is not adopted.
- **Approximate-numeric-to-character text.** The capture of `4.5` is `"4.5"`,
  and during iteration the second row (`3.8`) produced
  `"3.7999999999999998"`; the format is SQL Server-specific and is not the
  shortest round-trip form. The SQL-to-C Numeric table defines range and
  truncation but not the text format. Recorded in `docs/archive/deferred.md`; the
  fixture records the text but matches only the return.
- **Repeated NULL read.** `get_data_null_repeated` shows SQL Server returns
  `SQL_NO_DATA` on the second read (reference steps 1-2). The current host
  returns `SQL_NULL_DATA` again; `docs/archive/deferred.md` tracks the fix. The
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
  task decision. It resolves the `docs/archive/deferred.md` 2026-12-02 item
  "SQL_C_WCHAR part reads can split a surrogate pair — open"; the architect
  updates `docs/archive/deferred.md`. The baseline, CSVs, `REQUIRED_SCENARIOS`, the
  golden replay set, and `PENDING_REPLAY` are unchanged.
- **Invalid temporal text: SQLGetData `22007` vs SQL-to-C Character `22018`.**
  The SQLGetData SQLSTATE table's `22007` covers a character column returned to
  a date, time, or timestamp structure with an invalid value; the [SQL to C:
  Character](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17)
  appendix names `22018` for the same case. The two pages conflict; the
  SQLGetData-specific `22007` is kept (malformed or out-of-range text is
  `22007`; a valid literal of the wrong temporal kind is `22018`). Recorded as
  a resolved reference conflict in `docs/archive/deferred.md`; no behavior change
  unless the reference is clarified.
- **ODBC 2.x datetime C targets — resolved by contract.** The dated
  `docs/archive/deferred.md` 2026-12-15 entry "ODBC 2.x C identifiers bind but the
  SQL-to-C output path does not alias them" is resolved by the "ODBC 2.x
  datetime C identifiers" section below: the output path aliases 9/10/11 to
  91/92/93 with identical layouts and conversion rows, and `is_known_c_type`
  is unchanged. The architect closes the entry.

## Remaining SQL-to-C targets (2026-12-11 fixture)

This fixture completes the C-target matrix and the shared `SQLBindCol`
bound-fetch conversion. The conversion is host-local; there is no proto or wire
change. The SQLGetData reference digest above is normative; the appendix pages
below define the conversion tables and the C structure layouts. Where the
reference and the SQL Server capture disagree, the reference wins and the
capture is a documented deviation (see Conflicts / pending).

### Additional reference

- [Default C data types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/default-c-data-types?view=sql-server-ver17)
- [SQL to C: Numeric](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17)
- [SQL to C: Character](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17)
- [SQL to C: Binary](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-binary?view=sql-server-ver17)
- [SQL to C: GUID](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-guid?view=sql-server-ver17)
- [SQL to C: Year-Month Intervals](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-year-month-intervals?view=sql-server-ver17)
- [SQL to C: Day-Time Intervals](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-day-time-intervals?view=sql-server-ver17)
- [C data types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17)
- [SQLBindCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17)

#### SQL to C: GUID (verbatim)

The [SQL to C: GUID](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-guid?view=sql-server-ver17)
page has no separate Returns or SQLSTATE section; its conversion table's
`SQLSTATE` column is the reference table for this conversion:

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length | Data | 36 | n/a |
|  | *BufferLength* < 37 | Undefined | Undefined | 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length | Data | 36 | n/a |
|  | *BufferLength* < 37 | Undefined | Undefined | 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* | Data | Length of data in bytes | n/a |
|  | Byte length of data > *BufferLength* | Undefined | Undefined | 22003 |
| SQL\_C\_GUID | None[a] | Data | 16[b] | n/a |

[a] The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

[b] This is the size of the corresponding C data type.

Applicable rules (from the pages above and the SQLGetData digest):

- `SQL_C_DEFAULT` asks the driver to choose the default C type from the column's
  concise SQL type. For the captured sources: `INTEGER` → `SQL_C_SLONG`,
  `DECIMAL` → `SQL_C_CHAR`, `FLOAT` → `SQL_C_DOUBLE`, `BIT` → `SQL_C_BIT`,
  `VARCHAR` → `SQL_C_CHAR`, `WVARCHAR` → `SQL_C_WCHAR`, `BINARY` →
  `SQL_C_BINARY`, `TYPE_TIMESTAMP` → `SQL_C_TYPE_TIMESTAMP`, `GUID` →
  `SQL_C_GUID`, and an interval type → the matching interval C type.
- `SQL_NUMERIC_STRUCT` is 19 bytes: precision (1, driver-defined; this driver
  writes the default 38), signed scale (1), sign (1: 1 positive, 0 negative),
  and a 16-byte little-endian scaled integer. A target that does not specify a
  scale uses 0, so a source fraction truncates (`01S07`); a value whose whole
  part does not fit is `22003`.
- `SQL_C_BINARY` is variable length: at most `BufferLength` bytes, no NUL
  terminator, right truncation `01004` with the available length in the
  indicator. Binary data converted to a character target renders as uppercase
  hexadecimal text.
- `SQLGUID` is 16 bytes. A GUID source renders to character as the 36-character
  canonical text and to `SQL_C_BINARY` as the 16 raw bytes. A GUID source has a
  fixed target size for every conversion: the canonical character form is 36
  characters plus the NUL terminator, and the raw form is 16 bytes. A GUID
  source converted to a character target must fit the 36-character form plus
  the terminator: 37 ANSI bytes for `SQL_C_CHAR`, and 37 `SQLWCHAR` units for
  `SQL_C_WCHAR`. `BufferLength` is bytes, and `SQL_C_WCHAR` text is UTF-16LE
  counted in 16-bit `SQLWCHAR` units, so 37 units is 74 bytes of
  `BufferLength`. Below that (37 bytes for `SQL_C_CHAR`, 74 bytes for
  `SQL_C_WCHAR`), or below 16 bytes for `SQL_C_BINARY`, the call is
  `SQL_ERROR`/`22003` and the target and indicator are undefined. `SQL_C_GUID`
  ignores `BufferLength` and writes the 16-byte structure. The exact-fit
  success forms stay: 36-character text and 16 raw bytes. This is the
  GUID-source rule only; non-GUID binary-to-`SQL_C_BINARY` truncation remains
  `01004` with the available length in the indicator (entrypoint-owned).
- `SQL_INTERVAL_STRUCT` is 28 bytes: interval type enum (4), interval sign (2),
  and a 20-byte union of leading/trailing fields. `SQLGetData` uses the default
  leading precision 2 and seconds precision 6 for a supported interval
  conversion. A character source that is not a valid interval literal is
  `22018`; a valid literal whose leading field loses significant digits at the
  target precision is `22015`; a valid literal whose trailing field or seconds
  fraction is truncated is `SQL_SUCCESS_WITH_INFO`/`01S07` (see "Character and
  interval SQL sources → interval C targets (D1, D2)" below). An exact numeric
  source is `HYC00` for the six single-field targets (D3) and `07006` for the
  multi-field targets, in "Exact numeric source → single-field interval C
  targets" below.
- A character source converted to an exact/approximate numeric target parses the
  text: invalid text is `22018`, fractional loss is `01S07`, whole-part range
  loss is `22003`. A character source converted to a date/time/timestamp
  structure parses the text: text that is not a valid date, time, or timestamp
  literal at all is `22007`, while a valid literal of a different temporal kind
  (time-only text to `SQL_C_TYPE_DATE`, date-only text to `SQL_C_TYPE_TIME`) is
  `22018` (see "Character source → temporal targets: mismatched kinds" below).
- Numeric and temporal sources rendered to character use the canonical forms in
  the earlier fixture: exact scale for DECIMAL, the shortest round-trip form for
  FLOAT/DOUBLE, and `YYYY-MM-DD HH:MM:SS[.f...]` at the column's fractional
  digits for timestamps.
- `SQLBindCol`'s fetch uses the same conversion. Bind-time acceptance of the
  known-but-deferred targets is unchanged; the fetch conversion is what this
  fixture covers. A NULL cell sets `SQL_NULL_DATA` before any conversion and
  leaves the data buffer untouched.
- Error precedence is unchanged: unknown C identifier `HY003`; a target the
  reference defines but this driver still cannot convert `HYC00`; an undefined
  source/target pair `07006`; whole-part loss `22003`; fractional truncation
  `01S07`; right truncation `01004`; negative `BufferLength` `HY090`; null
  target `HY009`.

### Scenarios

Appended to the end of the `Fetch` and `Bind` domain lists; the catalog order
stays insertion-only. One line per scenario:

- `get_data_default_targets` — `SQL_C_DEFAULT` over INTEGER, DECIMAL, FLOAT,
  BIT, VARCHAR, BINARY, and TIMESTAMP sources; each resolves to the appendix's
  default C type.
- `get_data_default_wvarchar_deviation` — `SQL_C_DEFAULT` over `WVARCHAR`; the
  reference default is `SQL_C_WCHAR`, the capture returns ANSI `SQL_C_CHAR`.
- `get_data_default_guid_deviation` — `SQL_C_DEFAULT` over `uniqueidentifier`;
  the reference default is `SQL_C_GUID`, the capture returns 36-character text.
- `get_data_numeric_target` — DECIMAL → `SQL_C_NUMERIC`: exact at default scale
  0, then the fractional row truncates with `01S07`.
- `get_data_binary_target` — BINARY(3) → `SQL_C_BINARY` in an 8-byte buffer
  (full value) and a 2-byte buffer (`01004`).
- `get_data_binary_to_character` — BINARY(3) → `SQL_C_CHAR` and `SQL_C_WCHAR`
  uppercase hexadecimal text.
- `get_data_guid_target` — GUID → `SQL_C_GUID`, `SQL_C_CHAR` (canonical text),
  and `SQL_C_BINARY` (raw 16 bytes).
- `get_data_interval_targets` — one `SQL_C_INTERVAL_*` target per matching
  interval literal column, thirteen reads; each writes a 28-byte
  `SQL_INTERVAL_STRUCT`.
- `get_data_interval_overflow` — character `INTERVAL '163' YEAR` to
  `SQL_C_INTERVAL_YEAR`: `22018` (an unspecified leading precision defaults to
  2, so the 3-digit field makes the literal invalid); the capture returns
  `22018`, matching the reference.
- `get_data_interval_invalid` — character `INTERVAL 'abc' YEAR` to
  `SQL_C_INTERVAL_YEAR`: `22018`.
- `get_data_char_to_numeric` — character `'1234.56'` → `SQL_C_DOUBLE`,
  `SQL_C_SLONG` (`01S07`), and `SQL_C_STINYINT` (`22003`).
- `get_data_char_to_numeric_invalid` — character `'12x'` → `SQL_C_SLONG`:
  `22018`.
- `get_data_char_to_temporal` — character date/time/timestamp text → the date,
  time, and timestamp structs; a timestamp source to `SQL_C_TYPE_DATE` is
  `01S07`.
- `get_data_char_to_temporal_invalid` — character `'2023-13-45'` →
  `SQL_C_TYPE_TIMESTAMP`: `22007`.
- `get_data_null_new_targets` — a NULL cell read with `SQL_C_BINARY`,
  `SQL_C_NUMERIC`, `SQL_C_GUID`, and an interval target; each sets
  `SQL_NULL_DATA`.
- `get_data_read_state_fixed` — a fixed target consumes the column; a second
  read with a different fixed target is `SQL_NO_DATA`.
- `get_data_read_state_column_switch` — read column 1, column 2, then column 1;
  the reference resets on the switch, SQLSRV32 returns `07009`.
- `get_data_read_state_character_targets` — character part read then a different
  character target; SQLSRV32 continues the part, the host restarts per
  (column, target).
- `get_data_unknown_target` — an unknown C identifier (`SQL_C(9999)`): `HY003`
  (DM).
- `get_data_negative_buffer` — negative `BufferLength`: `HY090` (DM).
- `bind_col_default_target` — `SQL_C_DEFAULT` bound on INTEGER.
- `bind_col_default_wvarchar_deviation` — `SQL_C_DEFAULT` bound on `WVARCHAR`
  (same deviation as the SQLGetData scenario).
- `bind_col_numeric_target` — DECIMAL bound to `SQL_C_NUMERIC`, default scale 0.
- `bind_col_binary_target` — BINARY(3) bound to `SQL_C_BINARY`.
- `bind_col_binary_to_char` — BINARY(3) bound to `SQL_C_CHAR`.
- `bind_col_guid_target` — GUID bound to `SQL_C_GUID`.
- `bind_col_interval_targets` — all thirteen interval targets bound to the
  matching interval literal columns; one fetch writes thirteen structs.
- `bind_col_char_to_numeric` — character `'1234.56'` bound to `SQL_C_DOUBLE`.
- `bind_col_char_to_temporal` — character `'2023-01-15'` bound to
  `SQL_C_TYPE_DATE`.
- `bind_col_decimal_to_char` — DECIMAL bound to `SQL_C_CHAR`, exact scale.
- `bind_col_null_new_targets` — a NULL cell bound to `SQL_C_BINARY` then
  `SQL_C_NUMERIC`; both set `SQL_NULL_DATA`.

### Expected outcomes

Captured values are from `test-data/expected/function-baselines.json` (31 new
scenarios). `hex` is the raw C value in native little-endian byte order; the
repositioning `close_cursor`/`exec_direct`/`fetch` steps are `SQL_SUCCESS` and
are omitted. A `SQL_C_NUMERIC` result reports `scale`, `sign`, and the 16-byte
`val`; the precision byte is driver-defined and not matched (SQLSRV32 writes
38; the driver default is 38).

| Scenario | Call | Return | SQLSTATE | Result |
|---|---|---|---|---|
| `get_data_default_targets` | INTEGER, DECIMAL, FLOAT, BIT, VARCHAR, BINARY, TIMESTAMP with `SQL_C_DEFAULT`, buffer 64 | `SQL_SUCCESS` | — | indicator 4 `hex 01000000`; 7 `hex "5000.00"`; 8 `hex 0000000000001240`; 1 `hex 01`; 2 `hex "US"`; 3 `hex 0001ff`; 16 `hex e70701000f000a001e00000000000000` |
| `get_data_default_wvarchar_deviation` | WVARCHAR `SQL_C_DEFAULT` | `SQL_SUCCESS` | — | indicator 5, `hex 416c696365` (deviation) |
| `get_data_default_guid_deviation` | GUID `SQL_C_DEFAULT` | `SQL_SUCCESS` | — | indicator 36, 36-character uppercase text (deviation) |
| `get_data_numeric_target` | DECIMAL → `SQL_C_NUMERIC` | `SQL_SUCCESS` | — | indicator 19, scale 0, sign 1, `val 88130000000000000000000000000000` |
| `get_data_numeric_target` | second row → `SQL_C_NUMERIC` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 19, scale 0, sign 1, `val c4090000000000000000000000000000` |
| `get_data_binary_target` | BINARY(3) → `SQL_C_BINARY`, buffer 8 | `SQL_SUCCESS` | — | indicator 3, `hex 0001ff` |
| `get_data_binary_target` | BINARY(3) → `SQL_C_BINARY`, buffer 2 | `SQL_SUCCESS_WITH_INFO` | `01004` | indicator 3, `hex 0001` |
| `get_data_binary_to_character` | BINARY(3) → `SQL_C_CHAR`, buffer 16 | `SQL_SUCCESS` | — | indicator 6, text `"0001FF"` |
| `get_data_binary_to_character` | BINARY(3) → `SQL_C_WCHAR`, buffer 16 | `SQL_SUCCESS` | — | indicator 12, text `"0001FF"` |
| `get_data_guid_target` | GUID → `SQL_C_GUID` | `SQL_SUCCESS` | — | indicator 16, `hex ff19966f868b11d0b42d00c04fc964ff` |
| `get_data_guid_target` | GUID → `SQL_C_CHAR`, buffer 40 | `SQL_SUCCESS` | — | indicator 36, text `"6F9619FF-8B86-D011-B42D-00C04FC964FF"` |
| `get_data_guid_target` | GUID → `SQL_C_BINARY`, buffer 16 | `SQL_SUCCESS` | — | indicator 16, `hex ff19966f868b11d0b42d00c04fc964ff` |
| `get_data_interval_targets` | thirteen matching interval targets | `SQL_SUCCESS` | — | indicator 28 each; structs below |
| `get_data_interval_overflow` | character `INTERVAL '163' YEAR` → `SQL_C_INTERVAL_YEAR` | `SQL_ERROR` | `22018` | indicator 0 |
| `get_data_interval_invalid` | character `INTERVAL 'abc' YEAR` → `SQL_C_INTERVAL_YEAR` | `SQL_ERROR` | `22018` | indicator 0 |
| `get_data_char_to_numeric` | `'1234.56'` → `SQL_C_DOUBLE` | `SQL_SUCCESS` | — | indicator 8, `hex 0ad7a3703d4a9340` |
| `get_data_char_to_numeric` | `'1234.56'` → `SQL_C_SLONG` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 4, `hex d2040000` |
| `get_data_char_to_numeric` | `'1234.56'` → `SQL_C_STINYINT` | `SQL_ERROR` | `22003` | indicator 0 |
| `get_data_char_to_numeric_invalid` | `'12x'` → `SQL_C_SLONG` | `SQL_ERROR` | `22018` | indicator 0 |
| `get_data_char_to_temporal` | `'2023-01-15'` → `SQL_C_TYPE_DATE` | `SQL_SUCCESS` | — | indicator 6, `hex e70701000f00` |
| `get_data_char_to_temporal` | `'10:30:00'` → `SQL_C_TYPE_TIME` | `SQL_SUCCESS` | — | indicator 6, `hex 0a001e000000` |
| `get_data_char_to_temporal` | `'2023-01-15 10:30:00'` → `SQL_C_TYPE_TIMESTAMP` | `SQL_SUCCESS` | — | indicator 16, `hex e70701000f000a001e00000000000000` |
| `get_data_char_to_temporal` | the same text → `SQL_C_TYPE_DATE` | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 6, `hex e70701000f00` |
| `get_data_char_to_temporal_invalid` | `'2023-13-45'` → `SQL_C_TYPE_TIMESTAMP` | `SQL_ERROR` | `22007` | indicator 0 |
| `get_data_null_new_targets` | NULL with `SQL_C_BINARY`/`NUMERIC`/`GUID`/interval | `SQL_SUCCESS`; GUID `SQL_ERROR` | —; GUID `07006` | indicator -1 for the success steps; GUID step is the deviation below |
| `get_data_read_state_fixed` | INTEGER → `SQL_C_SLONG`, then `SQL_C_DOUBLE` | `SQL_SUCCESS`, then `SQL_NO_DATA` | — | indicator 4 `hex 01000000`; second indicator 0 |
| `get_data_read_state_column_switch` | column 1, column 2, column 1 | success, success, `SQL_ERROR` | —, —, `07009` | 4 `hex 01000000`; text `"Alice"`; error (deviation) |
| `get_data_read_state_character_targets` | `SQL_C_CHAR` buffer 4, then `SQL_C_WCHAR` | `SQL_SUCCESS_WITH_INFO`, `SQL_SUCCESS` | `01004`, — | indicator 8 text `"Al"`; indicator 6 text `"ice"` (deviation) |
| `get_data_unknown_target` | `SQL_C(9999)` | `SQL_ERROR` | `HY003` | (DM) |
| `get_data_negative_buffer` | `SQL_C_CHAR`, buffer -1 | `SQL_ERROR` | `HY090` | (DM) |
| `bind_col_default_target` | INTEGER bound `SQL_C_DEFAULT` | `SQL_SUCCESS` | — | indicator 4, `hex 01000000` |
| `bind_col_default_wvarchar_deviation` | WVARCHAR bound `SQL_C_DEFAULT` | `SQL_SUCCESS` | — | indicator 5, `hex 416c696365` (deviation) |
| `bind_col_numeric_target` | DECIMAL bound `SQL_C_NUMERIC` | `SQL_SUCCESS` | — | indicator 19, scale 0, sign 1, `val 88130000000000000000000000000000` |
| `bind_col_binary_target` | BINARY(3) bound `SQL_C_BINARY` | `SQL_SUCCESS` | — | indicator 3, `hex 0001ff` |
| `bind_col_binary_to_char` | BINARY(3) bound `SQL_C_CHAR` | `SQL_SUCCESS` | — | indicator 6, text `"0001FF"` |
| `bind_col_guid_target` | GUID bound `SQL_C_GUID` | `SQL_SUCCESS` | — | indicator 16, `hex ff19966f868b11d0b42d00c04fc964ff` |
| `bind_col_interval_targets` | thirteen interval bindings | `SQL_SUCCESS` | — | indicator 28 each; structs below |
| `bind_col_char_to_numeric` | `'1234.56'` bound `SQL_C_DOUBLE` | `SQL_SUCCESS` | — | indicator 8, `hex 0ad7a3703d4a9340` |
| `bind_col_char_to_temporal` | `'2023-01-15'` bound `SQL_C_TYPE_DATE` | `SQL_SUCCESS` | — | indicator 6, `hex e70701000f00` |
| `bind_col_decimal_to_char` | DECIMAL bound `SQL_C_CHAR` | `SQL_SUCCESS` | — | indicator 7, text `"5000.00"` |
| `bind_col_null_new_targets` | NULL bound `SQL_C_BINARY`, then `SQL_C_NUMERIC` | `SQL_SUCCESS` | — | indicator -1 both |

Interval structs (28 bytes each, `interval_type` then `interval_sign` then the
union; the capture's type codes are YEAR 1, MONTH 2, DAY 3, HOUR 4, MINUTE 5,
SECOND 6, YEAR_TO_MONTH 7, DAY_TO_HOUR 8, DAY_TO_MINUTE 9, DAY_TO_SECOND 10,
HOUR_TO_MINUTE 11, HOUR_TO_SECOND 12, MINUTE_TO_SECOND 13):

| Target | `hex` (SQLGetData and bound fetch are identical) |
|---|---|
| `SQL_C_INTERVAL_YEAR` | `01000000000000003f00000000000000000000000000000000000000` |
| `SQL_C_INTERVAL_MONTH` | `0200000000000000000000000b000000000000000000000000000000` |
| `SQL_C_INTERVAL_DAY` | `03000000000000003f00000000000000000000000000000000000000` |
| `SQL_C_INTERVAL_HOUR` | `0400000000000000000000000c000000000000000000000000000000` |
| `SQL_C_INTERVAL_MINUTE` | `05000000000000000000000000000000270000000000000000000000` |
| `SQL_C_INTERVAL_SECOND` | `06000000000000000000000000000000000000003b000000c02eb709` |
| `SQL_C_INTERVAL_YEAR_TO_MONTH` | `07000000000000003f0000000b000000000000000000000000000000` |
| `SQL_C_INTERVAL_DAY_TO_HOUR` | `08000000000000003f0000000c000000000000000000000000000000` |
| `SQL_C_INTERVAL_DAY_TO_MINUTE` | `09000000000000003f0000000c000000270000000000000000000000` |
| `SQL_C_INTERVAL_DAY_TO_SECOND` | `0a000000000000003f0000000c000000270000003b000000c02eb709` |
| `SQL_C_INTERVAL_HOUR_TO_MINUTE` | `0b00000000000000000000000c000000270000000000000000000000` |
| `SQL_C_INTERVAL_HOUR_TO_SECOND` | `0c00000000000000000000000c000000270000003b000000c02eb709` |
| `SQL_C_INTERVAL_MINUTE_TO_SECOND` | `0d000000000000000000000000000000270000003b000000c02eb709` |

### Replay plan

- Harness mappings added in `test-harness/src/function_baseline_replay.rs`:
  `target_type_code` and `bind_target_type_code` accept `SQL_C_DEFAULT`,
  `SQL_C_BINARY`, `SQL_C_NUMERIC`, `SQL_C_GUID`, and all thirteen
  `SQL_C_INTERVAL_*` symbols; `KNOWN_TARGET_TYPES` lists them; an unknown
  `SQL_C(n)` parses as a bare identifier for the DM scenario.
  `get_data_result`/`bound_value_result` report the captured shapes:
  `SQL_C_NUMERIC` → `{indicator, scale, sign, val}` (precision omitted; SQLSRV32 writes 38 and the driver default is 38);
  `SQL_C_BINARY`/`SQL_C_DEFAULT` → `{indicator, hex}` with the indicator-bounded
  leading bytes; the other fixed targets keep the full-buffer `hex`.
- `REQUIRED_SCENARIOS` in `test-harness/src/function_baselines.rs` gains the 31
  names. The mock (`test-harness/src/bin/mock_sidecar.rs`) gains `REPLAY_CASES`
  for the new source queries: the binary, GUID, numeric-text, invalid-numeric,
  date/time/timestamp-text, invalid-temporal, interval-overflow, and
  interval-invalid one-column selects and the thirteen-column interval select.
- Replay test location and scenario filter: the golden replay is
  `test-harness/tests/function_baseline_replay.rs`; `cargo test -p
  flex-odbc-test-harness -- --test-threads=1` replays every green scenario and
  re-validates every explicit `PENDING_REPLAY` entry.

Per-scenario classification:

| Scenario | Classification | Fixture commit | After the matrix lands |
|---|---|---|---|
| `bind_col_decimal_to_char` | flex / portable | **green**; added to the golden set | stays green |
| `bind_col_null_new_targets` | flex / portable | **green**; added to the golden set | stays green |
| `get_data_read_state_fixed` | flex / portable | **green**; added to the golden set | stays green |
| `get_data_default_targets` | flex / portable | `PENDING_REPLAY` — `SQL_C_DEFAULT` conversion not implemented (HYC00) | **green**; remove the entry |
| `get_data_default_wvarchar_deviation` | flex / portable | `PENDING_REPLAY` — capture deviation (SQL_C_CHAR vs SQL_C_WCHAR) | stays `PENDING_REPLAY` with the deviation reason (`docs/archive/deferred.md`) |
| `get_data_default_guid_deviation` | flex / portable | dropped with the vendor-construct scenarios (phase-0 `sql-normalization.md`) | host-local row; the host follows the reference (`docs/archive/deferred.md`) |
| `get_data_numeric_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_NUMERIC` not implemented (HYC00) | **green**; remove the entry |
| `get_data_binary_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_BINARY` not implemented (HYC00) | **green**; remove the entry |
| `get_data_binary_to_character` | flex / portable | `PENDING_REPLAY` — BINARY → character not implemented | **green**; remove the entry |
| `get_data_guid_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_GUID`/GUID conversions not implemented | **green**; remove the entry |
| `get_data_interval_targets` | flex / portable | `PENDING_REPLAY` — interval targets not implemented (HYC00) | **green**; remove the entry |
| `get_data_interval_overflow` | flex / portable | golden and green at the fixture commit (the host returns `22018`, matching the capture); under D1 the reference's unspecified leading precision defaults to 2, so `INTERVAL '163' YEAR` is an invalid literal (`22018`), with no deviation | stays golden and green |
| `get_data_interval_invalid` | flex / portable | `PENDING_REPLAY` — character → interval not implemented | **green**; remove the entry |
| `get_data_char_to_numeric` | flex / portable | `PENDING_REPLAY` — character → numeric not implemented | **green**; remove the entry |
| `get_data_char_to_numeric_invalid` | flex / portable | `PENDING_REPLAY` — character → numeric not implemented | **green**; remove the entry |
| `get_data_char_to_temporal` | flex / portable | `PENDING_REPLAY` — character → temporal not implemented | **green**; remove the entry |
| `get_data_char_to_temporal_invalid` | flex / portable | `PENDING_REPLAY` — character → temporal not implemented | **green**; remove the entry |
| `get_data_null_new_targets` | flex / portable | `PENDING_REPLAY` — capture deviation: SQLSRV32 validates `SQL_C_GUID` against the INTEGER source before the NULL check and returns `07006`; the host handles NULL first and returns `SQL_SUCCESS` | stays `PENDING_REPLAY` with the deviation reason (`docs/archive/deferred.md`) |
| `get_data_read_state_column_switch` | flex / portable | `PENDING_REPLAY` — capture deviation (SQLSRV32 07009 vs ANY_ORDER reset) | stays `PENDING_REPLAY` with the deviation reason (`docs/archive/deferred.md`) |
| `get_data_read_state_character_targets` | flex / portable | `PENDING_REPLAY` — capture deviation (cross-target continuation) | stays `PENDING_REPLAY` with the deviation reason (`docs/archive/deferred.md`) |
| `bind_col_default_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_DEFAULT` fetch conversion not implemented | **green**; remove the entry |
| `bind_col_default_wvarchar_deviation` | flex / portable | `PENDING_REPLAY` — capture deviation | stays `PENDING_REPLAY` with the deviation reason (`docs/archive/deferred.md`) |
| `bind_col_numeric_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_NUMERIC` fetch conversion not implemented | **green**; remove the entry |
| `bind_col_binary_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_BINARY` fetch conversion not implemented | **green**; remove the entry |
| `bind_col_binary_to_char` | flex / portable | `PENDING_REPLAY` — BINARY → character not implemented | **green**; remove the entry |
| `bind_col_guid_target` | flex / portable | `PENDING_REPLAY` — `SQL_C_GUID` fetch conversion not implemented | **green**; remove the entry |
| `bind_col_interval_targets` | flex / portable | `PENDING_REPLAY` — interval fetch conversion not implemented | **green**; remove the entry |
| `bind_col_char_to_numeric` | flex / portable | `PENDING_REPLAY` — character → numeric not implemented | **green**; remove the entry |
| `bind_col_char_to_temporal` | flex / portable | `PENDING_REPLAY` — character → temporal not implemented | **green**; remove the entry |
| `get_data_unknown_target` | flex / dm | not replayed (DM) | stays reference-only |
| `get_data_negative_buffer` | flex / dm | not replayed (DM) | stays reference-only |

The coder moves each `PENDING_REPLAY` entry out in the commit that makes it
green; the staleness test names any entry that is no longer red. Do not delete a
`match` field to make a deviation pass.

D1/D2 classification: `get_data_interval_overflow` stays in the golden list
and is green under the D1 parser: the reference's unspecified leading precision
defaults to 2, so `INTERVAL '163' YEAR` is an invalid literal (`22018`), which
matches the capture; there is no deviation and no `PENDING_REPLAY` entry.
`get_data_interval_invalid` and `get_data_interval_targets` remain golden and
green under the D1 parser (`22018` invalid; valid literals unchanged);
`bind_col_interval_targets` remains golden and green. The D1/D2 host-local
cases in "Character and interval SQL sources → interval C targets" have no
`ScenarioDefinition` and are replayed
green through the host unit tests and mock-sidecar wire tests; the interval SQL
text-cell cases use the mock `REPLACE_CASES`/reply text cell with no proto
change.

### Coverage note — GUID-source truncation

The reference's GUID-source truncation (`22003`) is host-local conversion
behavior with no meaningful capture: SQLSRV32 cannot be made to exercise a
short GUID buffer (the reference leaves the target undefined below the full
form), and a grep of `tools/sqlserver-baseline/Scenarios/` and this spec finds
no captured scenario that uses a short GUID buffer. `get_data_guid_target`
reads `SQL_C_CHAR` with `BufferLength = 40` and `SQL_C_BINARY` with
`BufferLength = 16` (both at or above the exact fit; `SQL_C_GUID` ignores
`BufferLength`), `get_data_default_guid_deviation` uses 64,
`bind_col_guid_target` binds `SQL_C_GUID` with an ignored `BufferLength`, and
`bind_col_deferred_c_types` binds `SQL_C_GUID` with 64 against a non-GUID
source. There is therefore no baseline, `function-baselines.json`,
`REQUIRED_SCENARIOS`, or `PENDING_REPLAY` change; coverage is Rust unit tests
in `sdk/src/odbc/convert/to_c.rs` (added by the coder).

### Conflicts / pending

- **`SQL_WVARCHAR` default C type.** The appendix maps `SQL_WVARCHAR` to
  `SQL_C_WCHAR`; SQLSRV32 resolves `SQL_C_DEFAULT` to ANSI `SQL_C_CHAR`
  (`get_data_default_wvarchar_deviation`, `bind_col_default_wvarchar_deviation`).
  The host follows the reference; accepted as a permanent documented deviation
  in `docs/archive/deferred.md`.
- **`uniqueidentifier` default C type.** The appendix maps `SQL_GUID` to
  `SQL_C_GUID`; SQLSRV32 resolves `SQL_C_DEFAULT` to the 36-character
  `SQL_C_CHAR` text. The former `get_data_default_guid_deviation` scenario was
  dropped with the vendor-construct scenarios (phase-0 `sql-normalization.md`),
  so the row is host-local; the host follows the reference and the deviation is
  accepted as permanent in `docs/archive/deferred.md`.
- **Character part read across targets.** SQLSRV32 continues a `SQL_C_CHAR`
  part read when the next call uses `SQL_C_WCHAR` (`get_data_read_state_character_targets`
  returns `"ice"`); the reference keys the unread part by the call's
  `TargetType`, and the host restarts per (column, target). Accepted as a
  permanent documented deviation in `docs/archive/deferred.md`.
- **Returning to an earlier column.** SQLSRV32 returns `07009` on a return to
  column 1 after reading column 2 (it does not advertise `SQL_GD_ANY_ORDER`);
  the host advertises `SQL_GD_ANY_ORDER` and follows the reference's
  column-switch reset (`get_data_read_state_column_switch`). Accepted as a
  permanent documented deviation in `docs/archive/deferred.md`.
- **NULL with `SQL_C_GUID` on a non-GUID source.** SQLSRV32 validates the
  `SQL_C_GUID` target against the INTEGER source before the NULL check and
  returns `07006` (`get_data_null_new_targets`); the reference handles NULL
  data first, so the host returns `SQL_SUCCESS` with `SQL_NULL_DATA`. Accepted
  as a permanent documented deviation in `docs/archive/deferred.md`.

## Character source → SQL_C_NUMERIC full precision (Phase 2, host-local)

Resolves the `docs/archive/deferred.md` item of 2026-12-11, "Character to
SQL_C_NUMERIC rejects more than 19 digits — open". This is a host-local
conversion fix with a unit-test-only contract. No baseline scenario exercises a
character magnitude longer than 19 digits, so the SQL Server capture is not the
oracle and this task adds none; the reference below defines the behavior. No
`tools/sqlserver-baseline` scenario, `REQUIRED_SCENARIOS` name, capture,
`PENDING_REPLAY` entry, golden replay-set entry, `test-data/expected/*`, proto,
wire, export, or sample changes.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
  (Returns, SQLSTATE, and argument rules are already digested above)

### Reference digest

Verbatim from
[SQL to C: Numeric](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17).
The page has no separate Returns or SQLSTATE section; its conversion table's
`SQLSTATE` column is the reference table for this conversion. Do not
paraphrase.

The identifiers for the numeric ODBC SQL data types are the following:

- SQL\_DECIMAL
- SQL\_BIGINT
- SQL\_NUMERIC
- SQL\_REAL
- SQL\_TINYINT
- SQL\_FLOAT
- SQL\_SMALLINT
- SQL\_DOUBLE SQL\_INTEGER

The following table shows the ODBC C data types to which numeric SQL data may
be converted. For an explanation of the columns and terms in the table, see
[Converting Data from SQL to C Data Types](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17).

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | Character byte length < *BufferLength* Number of whole (as opposed to fractional) digits < *BufferLength* Number of whole (as opposed to fractional) digits >= *BufferLength* | Data Truncated data Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | Character length < *BufferLength* Number of whole (as opposed to fractional) digits < *BufferLength* Number of whole (as opposed to fractional) digits >= *BufferLength* | Data Truncated data Undefined | Length of data in characters Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_STINYINT SQL\_C\_UTINYINT SQL\_C\_TINYINT SQL\_C\_SBIGINT SQL\_C\_UBIGINT SQL\_C\_SSHORT SQL\_C\_USHORT SQL\_C\_SHORT SQL\_C\_SLONG SQL\_C\_ULONG SQL\_C\_LONG SQL\_C\_NUMERIC | Data converted without truncation[a] Data converted with truncation of fractional digits[a] Conversion of data would result in loss of whole (as opposed to fractional) digits[a] | Data Truncated data Undefined | Size of the C data type Size of the C data type Undefined | n/a 01S07 22003 |
| SQL\_C\_FLOAT SQL\_C\_DOUBLE | Data is within the range of the data type to which the number is being converted[a] Data is outside the range of the data type to which the number is being converted[a] | Data Undefined | Size of the C data type Undefined | n/a 22003 |
| SQL\_C\_BIT | Data is 0 or 1[a] Data is greater than 0, less than 2, and not equal to 1[a] Data is less than 0 or greater than or equal to 2[a] | Data Truncated data Undefined | 1[b] 1[b] Undefined | n/a 01S07 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data Undefined | n/a 22003 |
| SQL\_C\_INTERVAL\_MONTH[c] SQL\_C\_INTERVAL\_YEAR[c] SQL\_C\_INTERVAL\_DAY[c] SQL\_C\_INTERVAL\_HOUR[c] SQL\_C\_INTERVAL\_MINUTE[c] SQL\_C\_INTERVAL\_SECOND[c] | Data not truncated Fractional seconds portion truncated Whole part of number truncated | Data Truncated data Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01S07 22015 |
| SQL\_C\_INTERVAL\_YEAR\_TO\_MONTH SQL\_C\_INTERVAL\_DAY\_TO\_HOUR SQL\_C\_INTERVAL\_DAY\_TO\_MINUTE SQL\_C\_INTERVAL\_DAY\_TO\_SECOND SQL\_C\_INTERVAL\_HOUR\_TO\_MINUTE SQL\_C\_INTERVAL\_HOUR\_TO\_SECOND | Whole part of number truncated | Undefined | Undefined | 22015 |

[a] The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

[b] This is the size of the corresponding C data type.

[c] This conversion is supported only for the exact numeric data types
(SQL\_DECIMAL, SQL\_NUMERIC, SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, and
SQL\_BIGINT). It is not supported for the approximate numeric data types
(SQL\_REAL, SQL\_FLOAT, or SQL\_DOUBLE).

#### SQL_C_NUMERIC and SQLSetDescField

Verbatim from the same page:

> The [SQLSetDescField Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17)
> is required to perform manual binding with SQL\_C\_NUMERIC values. (Note that
> SQLSetDescField was added in ODBC 3.0.) To perform manual binding, you must
> first get the descriptor handle.

The page's code sample then sets `SQL_DESC_TYPE` to `SQL_C_NUMERIC`,
`SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and `SQL_DESC_DATA_PTR` through
`SQLSetDescField`, with the comment "special processing required for NUMERIC
to get right scale & precision". `SQLGetData` supplies no target precision or
scale, so the host writes the driver default precision 38 and scale 0.

Applicable argument rules (from the table, its footnotes, and the SQLGetData
digest above): `SQL_C_NUMERIC` is in the table's integer-target row;
`BufferLength` is ignored for it; the indicator is the size of the C data type
(`SQL_NUMERIC_STRUCT`, 19 bytes); untruncated data is n/a, a discarded fraction
is `01S07`, and loss of whole digits is `22003`. The struct layout is the one
already digested above: precision (1, driver-defined; the driver writes 38),
signed scale (1), sign (1: 1 positive, 0 negative), and a 16-byte little-endian
scaled integer. A
character source that is not a valid numeric literal is `22018` (SQLGetData
digest).

### Unit-test contract (host-local, no replay scenario)

This contract is implemented in the existing `mod tests` of
`sdk/src/odbc/convert/numeric.rs`, driving
`text_to_fixed(text, SQL_C_NUMERIC)` (and
`to_numeric_struct(&SqlValue::Text(..))`, which must reach the same path). It is
the whole fixture: there is no `ScenarioDefinition`, no capture, and no
`PENDING_REPLAY` entry. The reference, not SQL Server, defines the expected
values.

1. **Magnitude width.** `SQL_NUMERIC_STRUCT` is 19 bytes: precision (byte 0),
   signed scale (byte 1), sign (byte 2), and a 16-byte little-endian magnitude
   (bytes 3..19). It holds up to 38 decimal digits (`10^38 - 1`). The current
   character path routes through `parse_exact_decimal`, whose magnitude is
   bounded by `i64` (19 digits); that bound must not bound `SQL_C_NUMERIC`.
2. **Parse.** Parse the significant digits (leading zeros dropped; all-zero
   text is zero) into `u128`. The accepted literal shape is unchanged from the
   current character path: optional `+`/`-`, digits with an optional decimal
   point, and an optional decimal exponent. Only the magnitude width changes.
3. **Success shape.** A successful conversion returns exactly 19 bytes:
   precision byte = 38 (the driver default, matching the SQLSRV32 capture),
   signed scale byte 0 (SQLGetData supplies no target scale), sign byte 1 for
   non-negative and 0 for negative, and bytes 3..19 =
   `magnitude.to_le_bytes()`.
4. **Boundary.** 19-, 20-, and 38-digit magnitudes succeed, for example
   `1234567890123456789`, `12345678901234567890`, and
   `99999999999999999999999999999999999999` (`10^38 - 1`). Any significant
   magnitude greater than `10^38 - 1` — equivalently 39 or more digits, for
   example `100000000000000000000000000000000000000` (`10^38`) — is
   SQL_ERROR/`22003`, even though `10^38` also fits `u128`.
5. **Invalid text.** Non-numeric text stays SQL_ERROR/`22018`.
6. **Fraction.** The target scale is 0, so a discarded fraction returns the
   whole part with warning `01S07` (SQL_SUCCESS_WITH_INFO): `"1234.56"` →
   magnitude 1234, precision 38, sign 1, scale 0, warning `01S07`.
7. **Sign.** A negative value keeps the magnitude and sets the sign byte to 0:
   `"-1234.56"` → magnitude 1234, precision 38, sign 0, scale 0, warning
   `01S07`.
8. **Scope guard.** The `i64`-bounded exact-decimal path stays for the integer
   targets (`SQL_C_STINYINT` … `SQL_C_UBIGINT`) and the approximate targets
   (`SQL_C_FLOAT`, `SQL_C_DOUBLE`); only `SQL_C_NUMERIC` gets the `u128` parse.
   Existing expectations are unchanged: `"1234.56"` → `SQL_C_SLONG` 1234 with
   `01S07`, `"1234.56"` → `SQL_C_STINYINT` `22003`, `"12x"` → `22018`, and
   `character_numeric_text_handles_signs_and_exponents` keeps passing.

### Expected unit-test outcomes

Not replay scenarios: these are Rust `#[test]` cases. `val` below is the
16-byte magnitude in bytes 3..19; the assertion is
`encoded[3..19] == magnitude.to_le_bytes()`. Precision is byte 0, the signed
scale byte is 0 always, and sign is byte 2.

| Unit test | Input | Expected |
|---|---|---|
| `character_text_to_numeric_struct_keeps_full_precision` | `"1234567890123456789"` (19 digits) | SQL_SUCCESS; precision 38, sign 1, `val` = 1234567890123456789 |
| same | `"12345678901234567890"` (20 digits) | SQL_SUCCESS; precision 38, sign 1, `val` = 12345678901234567890 |
| same | `"99999999999999999999999999999999999999"` (`10^38 - 1`, 38 digits) | SQL_SUCCESS; precision 38, sign 1, `val` = 10^38 - 1 |
| same | `"0"` | SQL_SUCCESS; precision 38, sign 1, `val` = 0 |
| same | `"1234.56"` | SQL_SUCCESS_WITH_INFO/`01S07`; precision 38, sign 1, `val` = 1234 |
| same | `"-1234.56"` | SQL_SUCCESS_WITH_INFO/`01S07`; precision 38, sign 0, `val` = 1234 |
| `character_text_to_numeric_struct_rejects_more_than_38_digits` | `"100000000000000000000000000000000000000"` (`10^38`, 39 digits) | SQL_ERROR/`22003`; no output |
| same or existing invalid-text test | `"12x"`, `""` | SQL_ERROR/`22018`; no output |
| existing `character_numeric_text_parses_to_each_target` | `"1234.56"` → `SQL_C_SLONG`; → `SQL_C_STINYINT`; `"12x"` → `SQL_C_SLONG` | unchanged: 1234 + `01S07`; `22003`; `22018` |
| existing `character_numeric_text_handles_signs_and_exponents` | `" -42 "`, `"1.5e2"`, `"1e3"` | unchanged |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit test.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay (`cargo test -p flex-odbc-test-harness -- --test-threads=1` and
  `--replay`), the golden set pin, and `PENDING_REPLAY` are unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists for this contract.
- Validation: `cargo test -q -p flex-odbc --lib` (PowerShell) covers the
  `numeric` module tests.
- Close-out: the architect updates `docs/archive/deferred.md` to mark the 2026-12-11
  open item resolved; the tester does not edit it.

## Character source → temporal targets: mismatched kinds (Phase 2, host-local)

Resolves the `docs/archive/deferred.md` item of 2026-12-11, "Mismatched date/time text to
a temporal struct succeeds with defaults — open". This is a host-local
conversion fix with a unit-test-only contract. No baseline scenario exercises a
mismatched temporal literal, so a SQL Server capture is not the oracle and this
task adds none; the reference defines the behavior. No
`tools/sqlserver-baseline` scenario, `REQUIRED_SCENARIOS` name, capture,
`PENDING_REPLAY` entry, golden replay-set entry, `test-data/expected/*`, proto,
wire, export, or sample changes.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
  (Returns, SQLSTATE, and argument rules are already digested above; the
  `22007` and `22018` rows are not repeated here)

### Reference digest

Verbatim from
[SQL to C: Character](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17).
The page has no separate Returns or SQLSTATE section; its conversion table's
`SQLSTATE` column is the reference table for this conversion. Do not
paraphrase. Only the three temporal target rows and the page's footnotes are
copied; the character and numeric rows are already digested above and are not
repeated.

| C type identifier | Test | TargetValuePtr | StrLen\_or\_IndPtr | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_TYPE\_DATE | Data value is a valid *date-value*[a] Data value is a valid *timestamp-value*; time portion is zero[a] Data value is a valid *timestamp-value*; time portion is nonzero[a],[c] Data value is not a valid *date-value* or *timestamp-value*[a] | Data Data Truncated data Undefined | 6[b] 6[b] 6[b] Undefined | n/a n/a 01S07 22018 |
| SQL\_C\_TYPE\_TIME | Data value is a valid *time-value and the fractional seconds value is 0*[a] Data value is a valid *timestamp-value or a valid time-value*; fractional seconds portion is zero[a],[d] Data value is a valid *timestamp-value*; fractional seconds portion is nonzero[a],[d],[e] Data value is not a valid *time-value* or *timestamp-value*[a] | Data Data Truncated data Undefined | 6[b] 6[b] 6[b] Undefined | n/a n/a 01S07 22018 |
| SQL\_C\_TYPE\_TIMESTAMP | Data value is a valid *timestamp-value or a valid time-value*; fractional seconds portion not truncated[a] Data value is a valid *timestamp-value or a valid time-value*; fractional seconds portion truncated[a] Data value is a valid *date-value*[a] Data value is a valid *time-value*[a] Data value is not a valid *date-value*, *time-value*, or *timestamp-value*[a] | Data Truncated data Data[f] Data[g] Undefined | 16[b] 16[b] 16[b] 16[b] Undefined | n/a 01S07 n/a n/a 22018 |

[a] The value of *BufferLength* is ignored for this conversion. The driver assumes that the size of \**TargetValuePtr* is the size of the C data type.

[b] This is the size of the corresponding C data type.

[c] The time portion of the *timestamp-value* is truncated.

[d] The date portion of the *timestamp-value* is ignored.

[e] The fractional seconds portion of the timestamp is truncated.

[f] The time fields of the timestamp structure are set to zero.

[g] The date fields of the timestamp structure are set to the current date.

**Extra spaces**

Leading and trailing spaces are ignored when SQL character data is converted to any of the following types:

- date
- numeric
- time
- timestamp
- interval C data

Applicable rules (from the table, its footnotes, and the SQLGetData digest
above):

- The source is character text. `text_to_fixed` trims leading and trailing
  spaces ("Extra spaces"), then classifies the literal as date-only
  (`YYYY-MM-DD`), time-only (`HH:MM:SS[.f...]`, no date part), or full timestamp
  (`YYYY-MM-DD HH:MM:SS[.f...]`). Text whose date or time component is out of
  range (for example `2023-13-45`, `2023-02-29`, `25:00:00`) or that matches no
  shape (`not a date`) is not a valid literal of any kind.
- A value that is not a valid literal at all is the SQLGetData SQLSTATE table's
  "invalid date, time, or timestamp" case, `22007` (unchanged). A value that is
  a valid literal of a different temporal kind is the Character table's
  "not a valid ...-value" case, `22018`. See Conflicts / pending for the
  recorded `22007`-vs-`22018` reference conflict.
- Footnote [c]: a `SQL_C_TYPE_DATE` target truncates a timestamp with a nonzero
  time to its date and warns `01S07`.
- Footnotes [d] and [e]: a `SQL_C_TYPE_TIME` target ignores the date of a
  timestamp and truncates a nonzero fractional second, warning `01S07`.
- Footnote [f]: date-only text to `SQL_C_TYPE_TIMESTAMP` sets the time fields to
  zero, with no warning.
- Footnote [g]: time-only text to `SQL_C_TYPE_TIMESTAMP` sets the date fields to
  the current date, with no warning.

### Unit-test contract (host-local, no replay scenario)

This contract is implemented in the existing `mod tests` of
`sdk/src/odbc/convert/temporal.rs`, driving `text_to_fixed(text, target)` with
the `SQL_C_TYPE_DATE`, `SQL_C_TYPE_TIME`, and `SQL_C_TYPE_TIMESTAMP` targets. It
is the whole fixture: there is no `ScenarioDefinition`, no capture, and no
`PENDING_REPLAY` entry. The reference, not SQL Server, defines the expected
values.

1. **Literal kinds.** After trimming, classify the text into date-only
   (`YYYY-MM-DD`), time-only (`HH:MM:SS[.f...]`, no date part), or full
   timestamp (`YYYY-MM-DD HH:MM:SS[.f...]`). A literal whose date or time
   component is out of range (for example `2023-13-45`, `2023-02-29`,
   `25:00:00`) or that matches no shape (`not a date`) is an invalid literal
   of every kind.
2. **Invalid literal stays `22007`.** Text that is not a valid literal of any
   kind stays SQL_ERROR/`22007` for all three temporal targets. This is the
   SQLGetData SQLSTATE table's "invalid date, time, or timestamp" answer and is
   unchanged; the Character table's `22018` for the same case is the recorded
   reference conflict below.
3. **Wrong target kind is `22018`.** A valid literal of a different temporal
   kind is SQL_ERROR/`22018`: time-only text to `SQL_C_TYPE_DATE` (a time-value
   is not a valid date-value or timestamp-value) and date-only text to
   `SQL_C_TYPE_TIME` (a date-value is not a valid time-value or
   timestamp-value). The target is undefined on the error.
4. **Time-only text to `SQL_C_TYPE_TIMESTAMP` uses the current date.** It
   succeeds: the time fields come from the text and the date fields are the
   current date (footnote [g]), not 1970-01-01. The conversion takes the current
   date from one internal helper (the existing UTC `current_date()` in
   `parameter.rs`, reused or moved to a shared location, or an equivalent). The
   reference says only "the current date" and does not distinguish local from
   UTC; the task allows either, and the existing UTC helper is the consistent
   choice. The unit test derives the expected date prefix by calling that same
   helper — never a hardcoded date — so a midnight or time-zone boundary cannot
   make the expectation stale.
5. **Full timestamp to every temporal target.** A valid timestamp literal still
   converts to all three: `SQL_C_TYPE_TIMESTAMP` keeps every field,
   `SQL_C_TYPE_DATE` keeps the date and warns `01S07` only when the time is
   nonzero (footnote [c]), and `SQL_C_TYPE_TIME` ignores the date (footnote
   [d]) and keeps the time, warning `01S07` only when the fraction is nonzero
   (footnote [e]).
6. **Date-only text to `SQL_C_TYPE_TIMESTAMP` stays valid at midnight.** The
   time fields are zero and there is no warning (footnote [f]); unchanged.
7. **Every other target and conversion is unchanged.** A non-temporal target is
   still `07006`; `timestamp_to_fixed`, the numeric path, and the
   character/interval paths do not change.

### Required unit tests

One line per test, in the existing `mod tests` of
`sdk/src/odbc/convert/temporal.rs`:

- `character_text_mismatched_temporal_kind_is_22018` — `text_to_fixed("10:30:00",
  SQL_C_TYPE_DATE)` and `text_to_fixed("2023-01-15", SQL_C_TYPE_TIME)` each
  return SQL_ERROR/`22018`; the mismatch does not fall back to default fields.
- `character_timestamp_text_converts_to_every_temporal_target` — `"2023-01-15
  10:30:00"` converts to `SQL_C_TYPE_DATE` (`SQL_SUCCESS_WITH_INFO`/`01S07`),
  `SQL_C_TYPE_TIME` (`SQL_SUCCESS`), and `SQL_C_TYPE_TIMESTAMP` (`SQL_SUCCESS`)
  with the bytes below.
- `character_time_only_text_to_timestamp_uses_the_current_date` —
  `text_to_fixed("10:30:00", SQL_C_TYPE_TIMESTAMP)` succeeds; `bytes[0..6]`
  equals the date helper's `(year, month, day)` encoded little-endian and
  `bytes[6..12]` is the text's time with a zero fraction. Explicitly assert the
  date prefix is not 1970-01-01 (`b2 07 01 00 01 00`).
- `character_date_only_text_to_timestamp_is_midnight` — `"2023-01-15"` to
  `SQL_C_TYPE_TIMESTAMP` succeeds with no warning, the date `e70701000f00` and
  six zero time/fraction bytes.
- `invalid_character_datetime_text_is_22007` (existing) — stays green with
  `2023-13-45`, `2023-02-29`, `25:00:00`, and `not a date`; the SQLSTATE is
  `22007`, not `22018`.
- Existing `character_text_parses_to_each_structure` and the
  `timestamp_to_fixed` tests stay green unchanged (scope guard, contract 7).

### Expected unit-test outcomes

Not replay scenarios: these are Rust `#[test]` cases. Hex is the raw fixed
buffer in native little-endian byte order; DATE and TIME are 6 bytes, TIMESTAMP
is 16 bytes. The time-only timestamp's date prefix is compared against the
helper, not printed.

| Unit test | Input | Target | Expected |
|---|---|---|---|
| `character_text_mismatched_temporal_kind_is_22018` | `"10:30:00"` | `SQL_C_TYPE_DATE` | SQL_ERROR/`22018`; no output |
| same | `"2023-01-15"` | `SQL_C_TYPE_TIME` | SQL_ERROR/`22018`; no output |
| `character_timestamp_text_converts_to_every_temporal_target` | `"2023-01-15 10:30:00"` | `SQL_C_TYPE_DATE` | SQL_SUCCESS_WITH_INFO/`01S07`; `e70701000f00` |
| same | same | `SQL_C_TYPE_TIME` | SQL_SUCCESS; `0a001e000000` |
| same | same | `SQL_C_TYPE_TIMESTAMP` | SQL_SUCCESS; `e70701000f000a001e00000000000000` |
| `character_time_only_text_to_timestamp_uses_the_current_date` | `"10:30:00"` | `SQL_C_TYPE_TIMESTAMP` | SQL_SUCCESS; date prefix = helper date, time `0a001e000000`, fraction 0; not `b20701000100` |
| `character_date_only_text_to_timestamp_is_midnight` | `"2023-01-15"` | `SQL_C_TYPE_TIMESTAMP` | SQL_SUCCESS; `e70701000f00` then six zero bytes; no warning |
| `invalid_character_datetime_text_is_22007` | `"2023-13-45"`, `"2023-02-29"`, `"25:00:00"`, `"not a date"` | the three temporal targets | SQL_ERROR/`22007`; no output |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit test.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay (`cargo test -p flex-odbc-test-harness -- --test-threads=1` and
  `--replay`), the golden set pin, and `PENDING_REPLAY` are unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists for this contract.
- Validation: `cargo test -q -p flex-odbc --lib -- odbc::convert::temporal --
  --test-threads=1` (PowerShell) covers the `temporal` module tests.
- Close-out: the architect/coder updates `docs/archive/deferred.md` to mark the
  2026-12-11 "Mismatched date/time text ..." item resolved; the tester does not
  edit it.

### Conflicts / pending

- **Invalid temporal text: SQLGetData `22007` vs SQL-to-C Character `22018`.**
  The SQLGetData SQLSTATE table names `22007` (invalid datetime format) when a
  character column bound to a date, time, or timestamp structure holds an
  invalid value; the Character table names `22018` ("not a valid ...-value")
  for the same case. This is the existing `docs/archive/deferred.md` entry of
  2026-12-11. The contract keeps `22007` for a malformed literal (the
  SQLGetData-specific answer, unchanged) and uses `22018` for a valid literal
  of the wrong target kind (the Character table agrees on that case). No
  behavior change for the malformed case unless the reference is clarified; the
  coder/architect resolves the deferred entry, the tester does not edit it.
- No capture and no `PENDING_REPLAY` entry: the reference defines every value,
  and no SQL Server scenario exercises a mismatched temporal literal.

## Character and interval SQL sources → interval C targets (D1, D2, host-local)

D1 fixes the character SQL → interval C parser states from the SQL to C:
Character table (All C interval types row): a valid interval literal with no
truncation succeeds; a valid interval literal with one or more trailing fields
(or fractional seconds) truncated is `SQL_SUCCESS_WITH_INFO`/`01S07`; a valid
interval literal whose leading field significant precision is lost is
`SQL_ERROR`/`22015`; data that is not a valid interval literal is
`SQL_ERROR`/`22018`. Leading and trailing spaces are ignored. The target
leading precision is the `SQLGetData` default 2 and the seconds precision is 6
unless `TargetType` is `SQL_ARD_TYPE` with ARD `SQL_DESC_DATETIME_INTERVAL_PRECISION`/
`SQL_DESC_PRECISION` set. Per the Interval Literals rules the sign is outside
the quoted string, and an unspecified leading field precision defaults to 2
(seconds precision 6). A literal whose leading field has more digits than its
declared or implied precision is invalid (`22018`): `INTERVAL '163' YEAR` and
`INTERVAL '123' YEAR(2)` are invalid literals, as is
`INTERVAL '1.1234567' SECOND`. A valid literal whose declared precision
exceeds the target's leading precision (`INTERVAL '123' YEAR(3)` against the
target's default 2) is a valid literal that loses leading precision (`22015`).

D2 covers an interval SQL source: the wire `Value` has no interval variant, and
adding one would be a proto change. The documented text representation carries
a non-NULL interval SQL cell as the canonical ODBC interval literal text in
`Value.text`, with the column's `type_code` naming the interval SQL type. The
host parses that text with the same interval parser and returns the interval C
struct; malformed text is `22018`, leading-precision loss `22015`, and trailing
truncation `01S07`. There is no proto change, so the schema compatibility guard
(`PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test schema_compat`)
is unaffected; a future interval variant must remain additive and pass it.

| Case | Source cell | Target | Expected | Where |
| --- | --- | --- | --- | --- |
| `get_data_interval_overflow` | character `INTERVAL '163' YEAR` | `SQL_C_INTERVAL_YEAR` (precision 2) | `SQL_ERROR`/`22018` | captured golden (matches reference: implied leading precision 2 makes the literal invalid) |
| `get_data_interval_invalid` | character `INTERVAL 'abc' YEAR` | `SQL_C_INTERVAL_YEAR` | `SQL_ERROR`/`22018` | captured golden |
| `character_interval_valid_literal_succeeds` | `INTERVAL '63' YEAR` | `SQL_C_INTERVAL_YEAR` | `SQL_SUCCESS`; struct year 63, indicator 28 | host-local / mock |
| `character_interval_trailing_fraction_truncates_01s07` | `INTERVAL '59.163' SECOND(3)` | `SQL_C_INTERVAL_SECOND` seconds precision 2 (ARD) | `SQL_SUCCESS_WITH_INFO`/`01S07`; fraction truncated | host-local |
| `character_interval_declared_precision_too_small_is_22018` | `INTERVAL '123' YEAR(2)` | `SQL_C_INTERVAL_YEAR` | `SQL_ERROR`/`22018` | host-local |
| `interval_sql_text_cell_converts_to_interval_c` | interval SQL `YEAR_TO_MONTH`, text `INTERVAL '1-02' YEAR TO MONTH` | `SQL_C_INTERVAL_YEAR_TO_MONTH` | `SQL_SUCCESS`; struct 1 year 2 months | host-local / mock wire |
| `interval_sql_text_cell_overflow_is_22015` | interval SQL `YEAR`, text `INTERVAL '123' YEAR(3)` | `SQL_C_INTERVAL_YEAR` | `SQL_ERROR`/`22015` | host-local / mock wire (valid literal; declared precision 3 exceeds target default 2) |
| `interval_sql_text_cell_invalid_is_22018` | interval SQL `YEAR`, text `not-an-interval` | `SQL_C_INTERVAL_YEAR` | `SQL_ERROR`/`22018` | host-local / mock wire |

## Exact numeric source → single-field interval C targets (Phase 2, host-local)

Scope: the six single-field interval C targets (`SQL_C_INTERVAL_YEAR`,
`MONTH`, `DAY`, `HOUR`, `MINUTE`, `SECOND`) from the exact numeric SQL types
(`SQL_DECIMAL`, `SQL_NUMERIC`, `SQL_TINYINT`, `SQL_SMALLINT`, `SQL_INTEGER`,
`SQL_BIGINT`). SQL Server has no interval column, so no capture can exercise
this pair; the reference is the whole oracle. Policy (decided 2026-12-15):
interval conversions are character-only, so this pair is SQL_ERROR/`HYC00` in
every form. This is a host-local converter contract with unit tests only: no
`ScenarioDefinition`, `REQUIRED_SCENARIOS` name, baseline, CSV, golden-set, or
`PENDING_REPLAY` entry changes.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
  (Returns, SQLSTATE, and argument rules are digested above)
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-interval-structure?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-precision?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/overriding-default-leading-and-seconds-precision-for-interval-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-year-month-intervals?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-day-time-intervals?view=sql-server-ver17

### Reference digest

Verbatim from the pages above. Do not paraphrase. The SQL to C: Numeric table
defines the exact-numeric-to-single-field-interval conversion as supported; the
policy decision below declines it and returns the SQLGetData `HYC00` SQLSTATE,
so both are digested here.

Numeric conversion row (single-field targets), verbatim:

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_INTERVAL\_MONTH[c] SQL\_C\_INTERVAL\_YEAR[c] SQL\_C\_INTERVAL\_DAY[c] SQL\_C\_INTERVAL\_HOUR[c] SQL\_C\_INTERVAL\_MINUTE[c] SQL\_C\_INTERVAL\_SECOND[c] | Data not truncated Fractional seconds portion truncated Whole part of number truncated | Data Truncated data Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01S07 22015 |

Footnote [c] (SQL to C: Numeric), verbatim:

> This conversion is supported only for the exact numeric data types
> (SQL\_DECIMAL, SQL\_NUMERIC, SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, and
> SQL\_BIGINT). It is not supported for the approximate numeric data types
> (SQL\_REAL, SQL\_FLOAT, or SQL\_DOUBLE).

SQLSTATE `HYC00` (SQLGetData), verbatim:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL\_GD\_BLOCK bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2.*x*, and the argument *TargetType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and any of the interval C data types listed in C Data Types in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL\_C\_GUID. |

Unsupported pair (Converting Data from SQL to C Data Types), verbatim. The
numeric table *does* show the single-field row, so this `07006` rule is not the
disposition; the policy returns `HYC00` instead:

> If the *TargetType* argument in *SQLBindCol* or *SQLGetData* contains an
> identifier for an ODBC C data type not shown in the table for a given ODBC
> SQL data type, *SQLFetch*, *SQLFetchScroll*, or *SQLGetData* returns SQLSTATE
> 07006 (Restricted data type attribute violation).

C interval structure (C Interval Structure):

```
typedef struct tagSQL_INTERVAL_STRUCT
{
   SQLINTERVAL interval_type;
   SQLSMALLINT interval_sign;
   union {
         SQL_YEAR_MONTH_STRUCT   year_month;
         SQL_DAY_SECOND_STRUCT   day_second;
         } intval;
} SQL_INTERVAL_STRUCT;
typedef enum
{
   SQL_IS_YEAR = 1,
   SQL_IS_MONTH = 2,
   SQL_IS_DAY = 3,
   SQL_IS_HOUR = 4,
   SQL_IS_MINUTE = 5,
   SQL_IS_SECOND = 6,
   SQL_IS_YEAR_TO_MONTH = 7,
   SQL_IS_DAY_TO_HOUR = 8,
   SQL_IS_DAY_TO_MINUTE = 9,
   SQL_IS_DAY_TO_SECOND = 10,
   SQL_IS_HOUR_TO_MINUTE = 11,
   SQL_IS_HOUR_TO_SECOND = 12,
   SQL_IS_MINUTE_TO_SECOND = 13
} SQLINTERVAL;

typedef struct tagSQL_YEAR_MONTH
{
   SQLUINTEGER year;
   SQLUINTEGER month;
} SQL_YEAR_MONTH_STRUCT;

typedef struct tagSQL_DAY_SECOND
{
   SQLUINTEGER day;
   SQLUINTEGER hour;
   SQLUINTEGER minute;
   SQLUINTEGER second;
   SQLUINTEGER fraction;
} SQL_DAY_SECOND_STRUCT;
```

> The *interval\_type* field of the SQL\_INTERVAL\_STRUCT indicates to the
> application what structure is held in the union and also what members of the
> structure are relevant. The *interval\_sign* field has the value SQL\_FALSE
> if the interval leading field is unsigned; if it is SQL\_TRUE, the leading
> field is negative. The value in the leading field itself is always unsigned,
> regardless of the value of *interval\_sign*. The *interval\_sign* field acts
> as a sign bit.

### Unit-test contract (host-local, no replay scenario)

This contract extends the existing `mod tests` of
`sdk/src/odbc/convert/interval.rs` and the `convert_interval` dispatch in
`sdk/src/odbc/convert/to_c.rs`. It is the whole fixture: there is no
`ScenarioDefinition`, no capture, and no `PENDING_REPLAY` entry. The reference,
not SQL Server, defines the expected values.

Policy (decided 2026-12-15): interval conversions are character-only. The six
single-field interval C targets are not supported from any exact numeric SQL
source, in any form. This supersedes the 2026-12-12
`2-exact-numeric-interval-22015` resolution that had implemented
`numeric_to_fixed`; there is no magnitude, sign, or field computation.

1. **Sources.** Exact numeric sources are `SqlValue::Integer` (`SQL_TINYINT`,
   `SQL_SMALLINT`, `SQL_INTEGER`, `SQL_BIGINT`) and `SqlValue::Decimal`
   (`SQL_DECIMAL`, `SQL_NUMERIC`). Each of the six single-field interval C
   targets returns SQL_ERROR/`HYC00` with no output for every such value.
   There is no success path and no `22015` or `01S07` path.
2. **No output or indicator write.** `HYC00` writes no bytes to the 28-byte
   target and leaves \**StrLen\_or\_IndPtr* untouched (`Undefined` per the
   table). `BufferLength` is ignored.
3. **Approximate, bit, timestamp, and binary sources stay `07006`.** Footnote
   [c] excludes the approximate types (`SQL_REAL`, `SQL_FLOAT`, `SQL_DOUBLE`),
   and the table has no conversion for bit, timestamp, or binary sources, so
   `SQLGetData` returns the unsupported-pair `07006`. This is the existing
   behavior and unchanged; these families are not `HYC00`.
4. **NULL handling is unchanged.** A NULL cell sets the indicator to
   `SQL_NULL_DATA` before the source/target check and returns `SQL_SUCCESS`;
   the policy does not change it.
5. **Character sources keep the interval-literal parser.** `INTERVAL '...'`
   text converts as before: an invalid or mismatched literal is `22018`, and
   character interval literals are the only supported interval conversion.
6. **Scope guards.** Multi-field interval targets keep SQL_ERROR/`07006` (see
   the multi-field subsection below). Every other conversion (numeric,
   temporal, binary, GUID, character) is unchanged and its tests stay green.

### Required unit tests

One line per test, in the existing `mod tests` of
`sdk/src/odbc/convert/interval.rs`:

- `numeric_to_interval_single_field_targets_are_hyc00` — `Integer(63)` and
  `Integer(100)` to each of the six single-field targets return
  SQL_ERROR/`HYC00` with no `Conversion`.
- `numeric_to_interval_decimal_values_are_hyc00` — `Decimal { 6300, 2 }`
  (63.00), `Decimal { 9999, 2 }` (99.99), `Decimal { 10000, 2 }` (100.00),
  `Decimal { 123456, 2 }` (1234.56), `Decimal { 12345678, 7 }` (1.2345678), and
  `Decimal { -1234, 2 }` (-12.34) to each single-field target return `HYC00`.
- `numeric_to_interval_no_22015_or_01S07` — `Integer(100)`, `i64::MIN`, and
  `Decimal { 123456, 2 }` (1234.56) and `Decimal { 1234, 2 }` (12.34) return
  `HYC00`, never `22015` or `01S07`, for every single-field target.
- `numeric_to_interval_error_writes_nothing` — a sentinel-filled 28-byte target
  and a sentinel indicator are byte-for-byte unchanged after each `HYC00`.
- `numeric_to_interval_null_is_sql_null_data` — a NULL cell to each single-field
  target writes `SQL_NULL_DATA` and succeeds before the `HYC00` check.
- `numeric_to_interval_approximate_is_07006` — `Double(4.5)` and the bit,
  timestamp, and binary sources to each single-field target return `07006`, not
  `HYC00`.
- `numeric_to_interval_character_literal_still_parses` — the existing
  character-literal tests (`every_capture_struct_matches`,
  `a_three_digit_leading_field_is_invalid`,
  `unparsable_text_and_a_mismatched_qualifier_are_invalid`) stay green.
- `numeric_to_interval_scope_guards` — an exact numeric to a multi-field target
  stays `07006` (resolved in the multi-field subsection below), and the numeric,
  temporal, binary, and character conversion tests stay green.

### Expected unit-test outcomes

Not replay scenarios: these are Rust `#[test]` cases. A `HYC00` row means
SQL_ERROR/`HYC00` with no output; the target buffer and the indicator are
untouched. A `07006` row means SQL_ERROR/`07006` with no output.

| Unit test | Input | Target | Expected |
|---|---|---|---|
| `numeric_to_interval_single_field_targets_are_hyc00` | Integer 63, Integer 100 | each of the 6 | SQL_ERROR/`HYC00`; no output |
| `numeric_to_interval_decimal_values_are_hyc00` | Decimal 63.00, 99.99, 100.00, 1234.56, 1.2345678, -12.34 | each | `HYC00`; no output |
| `numeric_to_interval_no_22015_or_01S07` | Integer 100, `i64::MIN`, Decimal 1234.56, 12.34 | each | `HYC00` (never `22015`/`01S07`) |
| `numeric_to_interval_error_writes_nothing` | sentinel 28-byte target, sentinel indicator | each | buffer and indicator unchanged |
| `numeric_to_interval_null_is_sql_null_data` | NULL cell | each | `SQL_NULL_DATA`, SQL_SUCCESS |
| `numeric_to_interval_approximate_is_07006` | Double 4.5, bit, timestamp, binary | each | `07006`; no output |
| `numeric_to_interval_character_literal_still_parses` | interval literals | single-field | existing structs match |
| `numeric_to_interval_scope_guards` | exact numeric to a multi-field target; other paths | interval/others | multi-field `07006`; tests green |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit test.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay (`cargo test -p flex-odbc-test-harness -- --test-threads=1` and
  `--replay`), the golden set pin, `REQUIRED_SCENARIOS`, the baseline JSON, and
  the CSVs are unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists for this contract.
- Validation: `cargo test -q -p flex-odbc --lib -- odbc::convert::interval`
  (PowerShell), plus the existing `odbc::convert` tests.
- Close-out: the 2026-12-15 policy deviation (exact numeric to single-field
  interval C targets is `HYC00`) is recorded in `docs/archive/deferred.md`; no baseline
  or replay change.

### Conflicts / pending

- **Policy deviation: exact numeric to single-field interval is `HYC00`
  (decided 2026-12-15).** The SQL to C: Numeric table defines the conversion as
  supported (success, `01S07` fractional truncation, `22015` leading-field
  loss), and footnote [c] admits the six exact numeric SQL types. flex-odbc
  declines it by policy: interval conversions are character-only, so every
  exact numeric value to every single-field interval C target is
  SQL_ERROR/`HYC00` with no output. The `HYC00` SQLSTATE definition is qualified
  to "the SQL data type of the column was mapped to a driver-specific SQL data
  type", so this is a documented policy deviation, not a reference-mandated
  outcome. Recorded in `docs/archive/deferred.md` (2026-12-15); it supersedes the
  2026-12-12 `2-exact-numeric-interval-22015` resolution. SQL Server has no
  interval column, so the host-local unit-test contract is the whole oracle.
- **Multi-field targets.** Resolved in "Exact numeric source → multi-field
  interval C targets (Phase 2, host-local)" below: exact numeric to any
  multi-field interval C type is `SQL_ERROR`/`07006`. The SQL to C: Numeric
  table defines no successful conversion for these targets (its only
  multi-field row is a whole-part-truncation `22015` guard with no success
  row), and `SQL_C_INTERVAL_MINUTE_TO_SECOND` is not in that table at all. The
  single-field contract points at that subsection; no capture can exercise the
  pair.
- **Character literals remain supported.** `INTERVAL '...'` text keeps the
  existing parser and the `22018` invalid/mismatched rule; character interval
  literals are the only supported interval conversion. No single-field test
  asserts a magnitude, sign, field slot, fraction, or indicator write.

## Exact numeric source → multi-field interval C targets (Phase 2, host-local)

Scope: the seven multi-field interval C targets (`SQL_C_INTERVAL_YEAR_TO_MONTH`,
`SQL_C_INTERVAL_DAY_TO_HOUR`, `SQL_C_INTERVAL_DAY_TO_MINUTE`,
`SQL_C_INTERVAL_DAY_TO_SECOND`, `SQL_C_INTERVAL_HOUR_TO_MINUTE`,
`SQL_C_INTERVAL_HOUR_TO_SECOND`, `SQL_C_INTERVAL_MINUTE_TO_SECOND`) from the
exact numeric SQL types (`SQL_DECIMAL`, `SQL_NUMERIC`, `SQL_TINYINT`,
`SQL_SMALLINT`, `SQL_INTEGER`, `SQL_BIGINT`). SQL Server has no interval column,
so no capture can exercise this pair; the reference is the whole oracle. This is
a host-local converter contract with unit tests only: no `ScenarioDefinition`,
`REQUIRED_SCENARIOS` name, baseline, CSV, golden-set, or `PENDING_REPLAY` entry
changes. It resolves the "Multi-field targets" conflict in the single-field
section above.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-year-month-intervals?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-day-time-intervals?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-interval-structure?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-precision?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
  (the `07006` and `22015` definitions, digested above)
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/overriding-default-leading-and-seconds-precision-for-interval-data-types?view=sql-server-ver17

### Reference digest

Verbatim from the pages above. Do not paraphrase.

Multi-field row (SQL to C: Numeric). It lists **six** C types, not seven:
`SQL_C_INTERVAL_MINUTE_TO_SECOND` is absent from the page, and the row has no
"Data not truncated" success outcome:

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_INTERVAL\_YEAR\_TO\_MONTH SQL\_C\_INTERVAL\_DAY\_TO\_HOUR SQL\_C\_INTERVAL\_DAY\_TO\_MINUTE SQL\_C\_INTERVAL\_DAY\_TO\_SECOND SQL\_C\_INTERVAL\_HOUR\_TO\_MINUTE SQL\_C\_INTERVAL\_HOUR\_TO\_SECOND | Whole part of number truncated | Undefined | Undefined | 22015 |

Footnote [c] (SQL to C: Numeric), verbatim:

> This conversion is supported only for the exact numeric data types
> (SQL\_DECIMAL, SQL\_NUMERIC, SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, and
> SQL\_BIGINT). It is not supported for the approximate numeric data types
> (SQL\_REAL, SQL\_FLOAT, or SQL\_DOUBLE).

Required-support rule and unsupported pair (Converting Data from SQL to C Data
Types), verbatim:

> The tables in the following sections describe how the driver or data source
> converts data retrieved from the data source; drivers are required to support
> conversions to all ODBC C data types from the ODBC SQL data types that they
> support.

> If the *TargetType* argument in *SQLBindCol* or *SQLGetData* contains an
> identifier for an ODBC C data type not shown in the table for a given ODBC
> SQL data type, *SQLFetch*, *SQLFetchScroll*, or *SQLGetData* returns SQLSTATE
> 07006 (Restricted data type attribute violation).

SQLSTATE definitions (SQLGetData), verbatim:

> 07006 | Restricted data type attribute violation | The data value of a column
> in the result set cannot be converted to the C data type specified by the
> argument *TargetType*.

> 22015 | Interval field overflow | Assigning from an exact numeric or interval
> SQL type to an interval C type caused a loss of significant digits in the
> leading field. When returning data to an interval C type, there was no
> representation of the value of the SQL type in the interval C type.

Year-Month intervals (SQL to C: Year-Month Intervals). Its SQL data types are
interval types (`SQL_INTERVAL_MONTH`, `SQL_INTERVAL_YEAR`,
`SQL_INTERVAL_YEAR_TO_MONTH`); footnote [a] is:

> A year-month interval SQL type can be converted to any year-month interval C
> type.

Day-Time intervals (SQL to C: Day-Time Intervals) has the same shape; footnote
[a] is:

> A day-time interval SQL type can be converted to any day-time interval C
> type.

All day-time C interval types row, verbatim:

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| All day-time C interval types | Trailing fields portion not truncated Trailing fields portion truncated Leading precision of target is not big enough to hold data from source | Data Truncated data Undefined | Length of data Length of data Undefined | n/a 01S07 22015 |

Neither interval page defines a conversion from an exact numeric source; both
convert from an interval SQL type.

C interval structure (C Interval Structure). The multi-field type codes are
`SQL_IS_YEAR_TO_MONTH = 7` through `SQL_IS_MINUTE_TO_SECOND = 13`; the struct and
the `interval_sign` rule are digested in the single-field section above.
Relevant verbatim text:

> The *interval\_type* field of the SQL\_INTERVAL\_STRUCT indicates to the
> application what structure is held in the union and also what members of the
> structure are relevant.

Interval precision (Interval Data Type Precision), verbatim:

> The leading field of an interval is a signed numeric. The maximum number of
> digits for the leading field is determined by a quantity called *interval
> leading precision,* which is a part of the data type declaration. For
> example, the declaration: INTERVAL HOUR(5) TO MINUTE has an interval leading
> precision of 5; the HOUR field can take values from -99999 through 99999.

> The SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field is automatically set to the
> default interval leading precision of 2, and the SQL\_DESC\_PRECISION field is
> automatically set to the default interval seconds precision of 6.

`SQLGetData` defaults (Overriding Default Leading and Seconds Precision):

> If the application calls **SQLGetData** to return data into a datetime or
> interval C type, the default interval leading precision and interval seconds
> precision are used.

### Frozen decision

Exact numeric (`SQL_DECIMAL`, `SQL_NUMERIC`, `SQL_TINYINT`, `SQL_SMALLINT`,
`SQL_INTEGER`, `SQL_BIGINT`) → any of the seven multi-field interval C targets is
`SQL_ERROR`/`07006` (Restricted data type attribute violation) with no output:
no byte layout is written and `*StrLen\_or\_IndPtr*` is left untouched
(`Undefined` in the table). This is a fixed rule for every value; no scalar is
decomposed into fields. `SQL_C_INTERVAL_MINUTE_TO_SECOND` reaches the same answer
through a second, independent rule: it is not in the numeric conversion table at
all.

Reconciliation of the competing `22015` reading:

- The numeric table defines a supported conversion only where it lists a success
  outcome. The multi-field row lists one test only, "Whole part of number
  truncated", and no "Data not truncated" row, so the reference defines no
  successful conversion from a plain exact numeric to a multi-field interval C
  type. `07006` is the reference's SQLSTATE for a C target with no defined
  conversion from the SQL type.
- `22015` is defined as an *interval field overflow* — loss of significant
  digits *in the leading field*. That condition presupposes a conversion that
  maps the scalar into defined fields and identifies the leading one. The
  reference never states how a scalar splits across `YEAR`/`MONTH`,
  `DAY`/`HOUR`/..., or which field is leading; there is no decomposition to
  overflow. Inventing one is prohibited, so no `22015` attempt is reachable and
  the pair is reported as `07006`. `22015`'s "no representation" sentence
  describes a value that does not fit a *defined* interval conversion (for
  example an out-of-range interval literal); it does not declare the pair
  supported.
- This answer coincides with the host's existing behavior, but the agreement is
  not the justification — the absent success outcome and the undefined
  decomposition are.

Precedence:

1. A NULL cell writes `SQL_NULL_DATA` before the type-pair check.
2. A non-exact-numeric source (approximate `SQL_REAL`/`SQL_FLOAT`/`SQL_DOUBLE`,
   bit, timestamp, binary) is `07006` by footnote [c] and the unsupported-pair
   rule.
3. A character source keeps the interval-literal parser: a valid
   `INTERVAL '63-11' YEAR TO MONTH` literal succeeds, and an invalid or
   mismatched one is `22018`. Only the exact-numeric source is `07006` here.
4. Whole-part truncation (`22015`) and fractional truncation (`01S07`) are never
   reached for a multi-field target: with no defined conversion there is no
   attempt to overflow or truncate, so `07006` wins.
5. `BufferLength` is ignored and no indicator is written on the error. The
   fixed 28-byte, indicator-28 rule applies only to the character-literal
   interval path, not to this `07006` pair.

### Required unit tests

One line per test, in the existing `mod tests` of
`sdk/src/odbc/convert/interval.rs` (it reworks and extends
`numeric_to_interval_scope_guards`). The converter returns `Err`/`07006` and
produces no `Conversion`, so the caller writes nothing.

- `numeric_to_multifield_all_targets_are_07006` — `Integer(63)` to each of the
  seven multi-field targets returns `07006` with no `Conversion`.
- `numeric_to_multifield_exact_source_values_are_07006` — `Integer(0)`,
  `Integer(-63)`, `Integer(100)`, `i64::MIN`, `Decimal { 0, 0 }`,
  `Decimal { 202412, 0 }`, and `Decimal { 123456, 2 }` each to each multi-field
  target return `07006`; even a multi-field-shaped scalar is not decomposed.
- `numeric_to_multifield_22015_is_never_returned` — `Integer(100)` and
  `Decimal { 123456, 2 }` (whole-part-overflow values for a single-field target)
  to each multi-field target return `07006`, never `22015` or `01S07`.
- `numeric_to_multifield_approximate_is_07006` — `Double(4.5)` to each
  multi-field target returns `07006` (footnote [c]).
- `numeric_to_multifield_minute_to_second_absent_is_07006` — `Integer(63)` to
  `SQL_C_INTERVAL_MINUTE_TO_SECOND` returns `07006`; the type is absent from the
  numeric table, so the "not shown in the table" rule applies.
- `numeric_to_multifield_error_writes_nothing` — a sentinel-filled 28-byte target
  and a sentinel indicator are byte-for-byte unchanged after each `07006`
  (`Undefined` per the table).
- `numeric_to_multifield_character_literal_still_parses` —
  `text_to_fixed("INTERVAL '63-11' YEAR TO MONTH",
  SQL_C_INTERVAL_YEAR_TO_MONTH)` and the other multi-field literals still match
  their captured structs.
- `numeric_to_multifield_null_is_sql_null_data` — a NULL cell to each multi-field
  target writes `SQL_NULL_DATA` before the type-pair check.
- `numeric_to_multifield_single_field_tests_remain_green` — the single-field
  numeric tests (`numeric_to_interval_*`, which now assert `HYC00`) stay green.

### Expected unit-test outcomes

Not replay scenarios. A `07006` row means `SQL_ERROR`/`07006` and no output; the
target buffer and the indicator are untouched.

| Unit test | Input | Target | Expected |
|---|---|---|---|
| `numeric_to_multifield_all_targets_are_07006` | `Integer(63)` | each of the 7 | `07006`; no output |
| `numeric_to_multifield_exact_source_values_are_07006` | `Integer(0)`, `Integer(-63)`, `Integer(100)`, `i64::MIN`, `Decimal {0,0}`, `Decimal {202412,0}`, `Decimal {123456,2}` | each | `07006`; no output |
| `numeric_to_multifield_22015_is_never_returned` | `Integer(100)`, `Decimal {123456,2}` | each | `07006` (not `22015`) |
| `numeric_to_multifield_approximate_is_07006` | `Double(4.5)` | each | `07006` |
| `numeric_to_multifield_minute_to_second_absent_is_07006` | `Integer(63)` | `SQL_C_INTERVAL_MINUTE_TO_SECOND` | `07006` |
| `numeric_to_multifield_error_writes_nothing` | sentinels | each | buffer and indicator unchanged |
| `numeric_to_multifield_character_literal_still_parses` | interval literals | multi-field | existing structs match |
| `numeric_to_multifield_null_is_sql_null_data` | NULL cell | each | `SQL_NULL_DATA` |
| `numeric_to_multifield_single_field_tests_remain_green` | single-field values | single-field | `HYC00` (per the single-field section) |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit-test contract.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay, the golden-set pin, `REQUIRED_SCENARIOS`, the baseline JSON, and the
  CSVs are unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists.
- Validation: `cargo test -q -p flex-odbc --lib -- odbc::convert::interval`
  (PowerShell), plus the existing `odbc::convert` tests.
- Close-out: the architect records any `docs/archive/deferred.md` follow-up; the tester
  does not edit it.

### Conflicts / pending

- **Residual `22015` ambiguity (architect confirm).** A stricter reading of the
  numeric multi-field row returns `22015` for the six types it lists
  (`MINUTE_TO_SECOND` stays `07006`), because the pair *is* shown and the row
  names `22015`. The frozen decision returns `07006` for all seven: `22015` is a
  field-overflow outcome, and there is no defined field decomposition to
  overflow. No capture can disambiguate (there is no interval column). If the
  architect had ruled for `22015`, this subsection and its required tests would
  change together. **Architect decision (2026-12-15): `07006` stands for all
  seven.** The multi-field row has no success outcome and
  the reference defines no field decomposition, so the pair is undefined and
  `07006` is correct; the `22015` reading is recorded and rejected as above.
- **Six versus seven.** The SQL to C: Numeric table lists six multi-field
  targets; `SQL_C_INTERVAL_MINUTE_TO_SECOND` is not in it. The frozen answer is
  `07006` for all seven, so the code and tests stay uniform, but the rationales
  differ (no success outcome vs. not shown in the table).

## SQL_TYPE_DATE and SQL_TYPE_TIME result cells (Phase 2, wire and host carriage)

Scope: the wire and host carriage of `SQL_TYPE_DATE` (91) and `SQL_TYPE_TIME`
(92) result cells. This extends the SQL-to-C matrix above; it adds no new
entrypoint, no `SQL_TYPE_TIMESTAMP` (93) change, and no `SQLBindParameter` or
`SQLBindCol` change. The date and time structs, character forms, and error
paths are the existing converter's; the new part is the typed wire value that
carries them.

### Wire shape (architect, settled; not implemented by this fixture)

- Two new `Value` variants: `date = 8` (`DateValue { year, month, day }`) and
  `time = 9` (`TimeValue { hour, minute, second, nanosecond }`).
- `TimestampValue = 6` and every `SQL_TYPE_TIMESTAMP` (93) behavior stay
  exactly as they are.
- Family rule: `DateValue` belongs to `SQL_TYPE_DATE` (91), `TimeValue` to
  `SQL_TYPE_TIME` (92), `TimestampValue` to `SQL_TYPE_TIMESTAMP` (93). A cell
  whose variant is not the column's family is a protocol error
  (`SQL_ERROR`/`HY000`).
- Rationale for new variants instead of extending `TimestampValue`: a TIME has
  no date and `TimestampValue` requires valid calendar fields, so reuse would
  need a sentinel date.

### Reference

- [SQL to C: Date](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-date?view=sql-server-ver17)
- [SQL to C: Time](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-time?view=sql-server-ver17)
- [SQL to C: Timestamp](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17)
  (context only; timestamp behavior must stay unchanged)
- [SQLGetData Function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  (Returns, SQLSTATE, and argument rules are already digested above and are not
  repeated)

### Reference digest

Verbatim from the three SQL-to-C appendix pages. They have no separate Returns
or SQLSTATE sections; each conversion table's `SQLSTATE` column is the
reference table for that conversion. Do not paraphrase.

#### SQL to C: Date

The identifier for the date ODBC SQL data type is:

SQL\_TYPE\_DATE

The following table shows the ODBC C data types to which the driver can convert
date SQL data. For an explanation of the columns and terms in the table, see
[Converting Data from SQL to C Data Types](converting-data-from-sql-to-c-data-types).

Note

For character conversions, *BufferLength* must include space for the null
terminator. A date string is 10 characters long (yyyy-mm-dd), so *BufferLength*
must be at least 11 bytes to avoid truncation.

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length 11 <= *BufferLength* <= Character byte length*BufferLength* < 11 | Data Truncated data Undefined | 10 Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length 11 <= *BufferLength* <= Character length*BufferLength* < 11 | Data Truncated data Undefined | 10 Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL\_C\_TYPE\_DATE | None^1^ | Data | 6^3^ | n/a |
| SQL\_C\_TYPE\_TIMESTAMP | None^1^ | Data^2^ | 16^3^ | n/a |

^1^ The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

^2^ The driver sets the time fields of the timestamp structure to zero.

^3^ This is the size of the corresponding C data type.

When the driver converts date SQL data to character C data, the resulting
string is in the "*yyyy*-*mm*-*dd*" format. This format isn't affected by the
Windows country/region setting.

#### SQL to C: Time

The identifier for the time ODBC SQL data type is:

SQL\_TYPE\_TIME

The following table shows the ODBC C data types to which time SQL data may be
converted. For an explanation of the columns and terms in the table, see
[Converting Data from SQL to C Data Types](converting-data-from-sql-to-c-data-types).

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length*9* <= *BufferLength* <= Character byte length*BufferLength* < 9 | Data Truncated data[a] Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length*9* <= *BufferLength* <= Character length*BufferLength* < 9 | Data Truncated data[a] Undefined | Length of data in characters Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL\_C\_TYPE\_TIME | None[b] | Data | 6[d] | n/a |
| SQL\_C\_TYPE\_TIMESTAMP | None[b] | Data[c] | 16[d] | n/a |

[a] The fractional seconds of the time are truncated.

[b] The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

[c] The date fields of the timestamp structure are set to the current date, and
the fractional seconds field of the timestamp structure is set to zero.

[d] This is the size of the corresponding C data type.

When time SQL data is converted to character C data, the resulting string is in
the "*hh*:*mm*:*ss*" format. This format is not affected by the Windows
country/region setting.

#### SQL to C: Timestamp (context only)

The identifier for the timestamp ODBC SQL data type is the following:

- SQL\_TYPE\_TIMESTAMP

The following table shows the ODBC C data types to which timestamp SQL data can
be converted. For an explanation of the columns and terms in the table, see
[Converting Data from SQL to C Data Types](converting-data-from-sql-to-c-data-types).

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length 20 <= *BufferLength* <= Character byte length*BufferLength* < 20 | Data Truncated data[b] Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length 20 <= *BufferLength* <= Character length*BufferLength* < 20 | Data Truncated data[b] Undefined | Length of data in characters Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL\_C\_TYPE\_DATE | Time portion of timestamp is zero[a] Time portion of timestamp is nonzero[a] | Data Truncated data[c] | 6[f] 6[f] | n/a 01S07 |
| SQL\_C\_TYPE\_TIME | Fractional seconds portion of timestamp is zero[a] Fractional seconds portion of timestamp is nonzero[a] | Data[d] Truncated data[d], [e] | 6[f] 6[f] | n/a 01S07 |
| SQL\_C\_TYPE\_TIMESTAMP | Fractional seconds portion of timestamp is not truncated[a] Fractional seconds portion of timestamp is truncated[a] | Data[e] Truncated data[e] | 16[f] 16[f] | n/a 01S07 |

[a] The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

[b] The fractional seconds of the timestamp are truncated.

[c] The time portion of the timestamp is truncated.

[d] The date portion of the timestamp is ignored.

[e] The fractional seconds portion of the timestamp is truncated.

[f] This is the size of the corresponding C data type.

When timestamp SQL data is converted to character C data, the resulting string
is in the "*yyyy*-*mm*-*dd* *hh*:*mm*:*ss*[.*f...*]" format, where up to nine
digits can be used for fractional seconds. This format is not affected by the
Windows country/region setting. (Except for the decimal point and fractional
seconds, the entire format must be used, regardless of the precision of the
timestamp SQL data type.)

### Applicable rules

- The source family is the column's ODBC SQL type: `SQL_TYPE_DATE` (91),
  `SQL_TYPE_TIME` (92), or `SQL_TYPE_TIMESTAMP` (93). The wire `Value` variant
  must match it (the family rule above); a mismatch is `HY000`.
- `SQL_C_TYPE_DATE` is the 6-byte `DATE_STRUCT`; `SQL_C_TYPE_TIME` is the
  6-byte `TIME_STRUCT`; `SQL_C_TYPE_TIMESTAMP` is the 16-byte
  `TIMESTAMP_STRUCT`. All three ignore `BufferLength` and report their C size
  (6, 6, 16) as the indicator.
- Date source: `SQL_C_TYPE_DATE` succeeds with no warning; `SQL_C_TYPE_TIMESTAMP`
  sets the time fields to zero with no warning (footnote 2); `SQL_C_CHAR` /
  `SQL_C_WCHAR` render `yyyy-mm-dd` (10 characters), so a `BufferLength` below
  11 units is `22003` (the Date page's note and `BufferLength < 11` row);
  `SQL_C_TYPE_TIME` is not in the Date table and is `07006`; every numeric C
  target is `07006`.
- Time source: `SQL_C_TYPE_TIME` writes the 6-byte struct; a source with a
  nonzero fraction returns `SQL_SUCCESS_WITH_INFO`/`01S07` (fraction
  truncated), and a zero fraction returns `SQL_SUCCESS` with no warning (the
  Time page's n/a row is internally inconsistent with the general `01S07`
  definition, the Timestamp table's analogous fraction-loss warning, and the
  capture; see Conflicts / pending). `SQL_C_TYPE_TIMESTAMP` sets the date fields
  to the current date and the fraction to zero with no warning (footnote [c]).
  `SQL_C_CHAR` / `SQL_C_WCHAR` render `hh:mm:ss` plus fractional seconds at the
  column's declared precision (0..=9), mirroring the Timestamp
  `yyyy-mm-dd hh:mm:ss[.f...]` rule, so a `BufferLength` below 9 units is
  `22003` and a buffer that cuts the fraction is `01004`. `SQL_C_TYPE_DATE` is
  not in the Time table and is `07006`; every numeric C target is `07006`.
- Timestamp source: unchanged. See the digest above and the earlier matrix.
- `SQL_C_BINARY` is a deliberate `HYC00` for date, time, and timestamp sources:
  the reference defines the conversion pair but leaves the byte image
  driver-defined, and this driver implements none (the existing `SQL_C_BINARY`
  scope). It is host-local and is not captured, because a capture would
  contradict the deliberate driver behavior.
- Character and fixed-target conversion failures use the SQLGetData digest's
  `07006` (undefined pair), `22003` (whole-part/character length loss), `01004`
  (right truncation), and `01S07` (fractional truncation) rules.

### Scenarios

Appended to the end of the `Fetch` and `Metadata` domain lists; the catalog
order stays insertion-only. One line per scenario:

- `get_data_date_targets` — a genuine `SQL_TYPE_DATE` (91) source read with
  `SQL_C_TYPE_DATE` (no warning), `SQL_C_TYPE_TIMESTAMP` (zero time, no
  warning), `SQL_C_CHAR` (canonical `yyyy-mm-dd`), `SQL_C_CHAR` with
  `BufferLength` 10 (`22003`), `SQL_C_TYPE_TIME` (`07006`), and `SQL_C_SLONG`
  (`07006`).
- `get_data_time_targets` — a `TIME(0)` source read with `SQL_C_TYPE_TIME`
  (6-byte struct), `SQL_C_CHAR` (canonical `hh:mm:ss`), `SQL_C_CHAR` with
  `BufferLength` 8 (`22003`), `SQL_C_TYPE_DATE` (`07006`), and `SQL_C_SLONG`
  (`07006`).
- `get_data_time_fraction_targets` — a `TIME(7)` source read with
  `SQL_C_TYPE_TIME` (`SQL_SUCCESS_WITH_INFO`/`01S07`, fraction truncated) and
  `SQL_C_CHAR` (`hh:mm:ss.fffffff`); the host adopts this as the
  reference-consistent behavior (see Applicable rules).
- `describe_col_date` — the `DATE` source's reported type code, size, and
  scale (`SQL_TYPE_DATE` 91, size 10, scale 0, nullable 1).
- `describe_col_time` — the `TIME(0)` source's reported metadata. The capture
  records `SQL_TYPE_TIME` (92) with size 8, scale 0, and nullable 1: the
  capture tool normalizes SQL Server's driver-specific `SQL_SS_TIME2` (-154)
  describe code to the reference/ANSI code, so the scenario replays green in
  the golden set.

The queries are ANSI `CAST` expressions, which pass through the host normalizer
unchanged (docs/developer/sidecar-guide.md §5b):

- `select cast('2023-01-15' as date) as d`
- `select cast('10:30:00' as time(0)) as t`
- `select cast('10:30:00.1234567' as time(7)) as t`

The multi-conversion scenarios reposition with `SQLCloseCursor` + `SQLExecDirect`
+ `SQLFetch`, the same pattern as the earlier scenarios; those steps capture
`SQL_SUCCESS` and are omitted from the table below.

### Expected outcomes

From `test-data/expected/function-baselines.json` (5 new scenarios; 957 total).
`hex` is the raw C value in native little-endian byte order. The source type in
the `get_data_time_*` captures is SQL Server's driver-specific `SQL_SS_TIME2`
(-154); the conversion values are the reference's `SQL_TYPE_TIME` values and
are what the ANSI sidecar (92) must produce.

| Scenario | Step | Call | Return | SQLSTATE | Result |
|---|---|---|---|---|---|
| `describe_col_date` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `d` | `SQL_SUCCESS` | — | `SQL_TYPE_DATE` (91), size 10, scale 0, nullable 1 |
| `describe_col_time` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `t` | `SQL_SUCCESS` | — | `SQL_TYPE_TIME` (92), size 8, scale 0, nullable 1 |
| `get_data_date_targets` | `get_data` | `SQL_C_TYPE_DATE`, buffer 0 | `SQL_SUCCESS` | — | indicator 6, `hex e70701000f00` |
| `get_data_date_targets` | `get_data_2` | `SQL_C_TYPE_TIMESTAMP`, buffer 0 | `SQL_SUCCESS` | — | indicator 16, `hex e70701000f0000000000000000000000` |
| `get_data_date_targets` | `get_data_3` | `SQL_C_CHAR`, buffer 64 | `SQL_SUCCESS` | — | indicator 10, text `"2023-01-15"` |
| `get_data_date_targets` | `get_data_4` | `SQL_C_CHAR`, buffer 10 | `SQL_ERROR` | `22003` | indicator 0 (undefined) |
| `get_data_date_targets` | `get_data_5` | `SQL_C_TYPE_TIME`, buffer 0 | `SQL_ERROR` | `07006` | indicator 0 (undefined) |
| `get_data_date_targets` | `get_data_6` | `SQL_C_SLONG`, buffer 0 | `SQL_ERROR` | `07006` | indicator 0 (undefined) |
| `get_data_time_targets` | `get_data` | `SQL_C_TYPE_TIME`, buffer 0 | `SQL_SUCCESS` | — | indicator 6, `hex 0a001e000000` |
| `get_data_time_targets` | `get_data_2` | `SQL_C_CHAR`, buffer 64 | `SQL_SUCCESS` | — | indicator 8, text `"10:30:00"` |
| `get_data_time_targets` | `get_data_3` | `SQL_C_CHAR`, buffer 8 | `SQL_ERROR` | `22003` | indicator 0 (undefined) |
| `get_data_time_targets` | `get_data_4` | `SQL_C_TYPE_DATE`, buffer 0 | `SQL_ERROR` | `07006` | indicator 0 (undefined) |
| `get_data_time_targets` | `get_data_5` | `SQL_C_SLONG`, buffer 0 | `SQL_ERROR` | `07006` | indicator 0 (undefined) |
| `get_data_time_fraction_targets` | `get_data` | `SQL_C_TYPE_TIME`, buffer 0 | `SQL_SUCCESS_WITH_INFO` | `01S07` | indicator 6, `hex 0a001e000000` |
| `get_data_time_fraction_targets` | `get_data_2` | `SQL_C_CHAR`, buffer 64 | `SQL_SUCCESS` | — | indicator 16, text `"10:30:00.1234567"` |

The fixed-target bytes are `{2023, 1, 15}` (`e70701000f00`), the same date plus
ten zero time/fraction bytes, and `{10, 30, 0}` (`0a001e000000`). The `22003`
diagnostic text is the SQL Server driver's "Numeric value out of range" and is
recorded but never matched; the `07006` text is "Restricted data type attribute
violation" and is also unmatched. The `01S07` text is "Fractional truncation".

### Replay plan

- `DriverApi` methods needed: none new. `SQLGetData` and `SQLDescribeCol` are
  already mapped, and `SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME` are already in
  `KNOWN_TARGET_TYPES` and `target_type_code`.
- Replay test location and scenario filter: the golden replay is
  `test-harness/tests/function_baseline_replay.rs`;
  `cargo test -p flex-odbc-test-harness -- --test-threads=1` replays every
  green scenario and re-validates every explicit `PENDING_REPLAY` entry.
- Golden set (`replayable_scenarios_are_the_expected_set`): all five scenarios
  are pinned. `describe_col_date`, `get_data_date_targets`,
  `get_data_time_targets`, and `get_data_time_fraction_targets` joined it once
  the mock and the Java H2 sample served their queries;
  `describe_col_time` joins it now that the capture records the reference's
  `SQL_TYPE_TIME` (92), which the mock and the Java H2 sample also report
  (size 8, scale 0, nullable 1).
- `PENDING_REPLAY` entries added: none. `describe_col_time`'s former
  capture-deviation entry is removed, and the staleness test requires the
  scenario to replay green.
- Mock/Java replay dependency: the mock and the Java H2 sample serve the three
  normalized queries above with the column metadata and cells in "Mock sidecar
  data". The Java H2 sample models the `time(0)` metadata probe in its
  `QueryCatalog` so the column is `SQL_NULLABLE` (1), not H2's
  arbitrary-fallback `SQL_NULLABLE_UNKNOWN` (2).
- Assertions: `step_matches` over the fields named in each step's `match`
  list; setup steps are skipped.

Per-scenario classification and outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `get_data_date_targets` | flex / portable | **green** in the golden set |
| `get_data_time_targets` | flex / portable | **green** in the golden set |
| `describe_col_date` | flex / portable | **green** in the golden set |
| `describe_col_time` | flex / portable | **green** in the golden set — the capture records `SQL_TYPE_TIME` (92), size 8, scale 0, nullable 1; the mock and the Java H2 sample report the same |
| `get_data_time_fraction_targets` | flex / portable | **green** in the golden set |

### Mock sidecar data

The mock (`test-harness/src/bin/mock_sidecar.rs`) and the Java H2 sample must
serve these normalized queries (the host normalizer leaves the ANSI `CAST`
text unchanged; the mock keys on lowercase with collapsed whitespace):

| Normalized SQL | Column metadata | First-row cell |
|---|---|---|
| `select cast('2023-01-15' as date) as d` | `d`, `SQL_TYPE_DATE` (91), size 10, scale 0, nullable 1 | date 2023-01-15 (`DateValue`) |
| `select cast('10:30:00' as time(0)) as t` | `t`, `SQL_TYPE_TIME` (92), size 8, scale 0, nullable 1 | time 10:30:00, nanosecond 0 (`TimeValue`) |
| `select cast('10:30:00.1234567' as time(7)) as t` | `t`, `SQL_TYPE_TIME` (92), size 16, scale 7, nullable 1 | time 10:30:00, nanosecond 123456700 (`TimeValue`) |

The `get_data_time_targets` and `get_data_date_targets` conversions do not
describe the column, so the mock's metadata only supplies the conversion's
scale (0 for the `time(0)` and `date` queries). `describe_col_time` reports the
reference's `SQL_TYPE_TIME` (92), size 8, scale 0, nullable 1: the mock reports
92, and the capture tool normalizes SQL Server's `SQL_SS_TIME2` (-154) describe
code to 92, so the scenario replays green in the golden set.

### Conflicts / pending

- **ODBC escape literals capture as `SQL_TYPE_TIMESTAMP`.** The plan suggested
  `select {d '2023-01-15'} as d` / `select {t '10:30:00'} as t` so the host
  normalizer would emit `DATE '...'` / `TIME '...'` on the wire. On ODBC Driver
  18 for SQL Server those expressions describe as `SQL_TYPE_TIMESTAMP` (93):
  the date escape reads back `2023-01-15 00:00:00.000` and the time escape reads
  back a timestamp with a 1900-01-01 date, so they do not exercise the DATE
  (91) or TIME (92) source family. The scenarios therefore use the ANSI
  `CAST(... AS DATE)` / `CAST(... AS TIME(p))` forms, which describe as
  `SQL_TYPE_DATE` (91) and, on an ANSI sidecar, `SQL_TYPE_TIME` (92). This is a
  capture-oracle correction, not a reference conflict; the host normalizer's
  escape rewrite is unaffected and remains covered by its own tests.
- **SQL Server has no `SQL_TYPE_TIME` (92) describe code.** Its ANSI `time`
  type maps to the driver-specific `SQL_SS_TIME2` (-154) at the ODBC layer. The
  reference's SQL-to-C tables and the ANSI mock/H2 use `SQL_TYPE_TIME` (92).
  The capture tool therefore records the describe's data type as 92 (size 8 /
  scale 0 / nullable 1 unchanged), the same ANSI/ODBC-spelling conversion
  applied to a type code, so `describe_col_time` states the reference behavior
  and replays green. The `get_data_time_targets` conversion values (time
  struct, `hh:mm:ss`, `22003`, `07006`) are identical for the two source types,
  so that scenario replays green against the 92 sidecar as well.
- **Fractional TIME: `01S07` and the character form (decided).** The Time page
  is internally inconsistent: its `SQL_C_TYPE_TIME` row says SQLSTATE n/a, but
  the general `01S07` definition covers time fractional truncation, the SQL to
  C: Timestamp table warns `01S07` for the analogous Timestamp →
  `SQL_C_TYPE_TIME` fraction loss, and the SQL Server capture warns `01S07`.
  The architect adopts the capture: a Time source with a nonzero fraction to
  `SQL_C_TYPE_TIME` is `SQL_SUCCESS_WITH_INFO`/`01S07` (fraction truncated).
  The character form is the base `hh:mm:ss` plus fractional seconds at the
  column's declared precision (0..=9), mirroring the Timestamp
  `yyyy-mm-dd hh:mm:ss[.f...]` rule: the Time page's truncation boundary
  (`9 <= BufferLength <= Character byte length`) and footnote [a] ("fractional
  seconds of the time are truncated") only make sense when the character length
  can exceed 8, and the capture renders `10:30:00.1234567`. So `BufferLength` <
  9 units is `22003` and a buffer that cuts the fraction is `01004`.
  `get_data_time_fraction_targets` therefore expects the capture's results and
  replays green once the coder implements them; it stays `PENDING_REPLAY` at the
  fixture commit as awaited mock/Java data (the fixture stays green).
- **`TIME` → `SQL_C_TYPE_TIMESTAMP` is not captured.** The reference sets the
  date fields to the current date (Time footnote [c]), so the 16-byte value is
  non-deterministic and cannot be a byte-identical capture. The conversion is
  host-local and reference-defined; the coder covers it with a unit test that
  derives the expected date from the same current-date helper (the precedent is
  the character time-only → timestamp contract above). The date →
  `SQL_C_TYPE_TIMESTAMP` conversion is deterministic (zero time) and is
  captured.
- **`SQL_C_BINARY` is not captured.** The reference defines the conversion pair
  for all three source families but leaves the byte image driver-defined, and
  the driver deliberately returns `HYC00` (existing scope: no byte layout). A
  capture would contradict the deliberate behavior, so this pair is host-local;
  the coder adds a unit test.
- **No `SQL_TYPE_TIMESTAMP` change.** The timestamp scenarios and converter are
  unchanged; `get_data_timestamp_targets` and `describe_col_timestamp` are not
  re-captured and stay in the golden set.

## SQL_C_BINARY from non-binary sources (Phase 2, host-local)

Scope: the `SQL_C_BINARY` target from every non-binary SQL source family the
driver represents — character (`SQL_CHAR`/`VARCHAR`/`LONGVARCHAR`,
`SQL_WCHAR`/`WVARCHAR`/`WLONGVARCHAR`), exact numeric (`SQL_TINYINT`,
`SMALLINT`, `INTEGER`, `BIGINT`, `DECIMAL`, `NUMERIC`), approximate numeric
(`SQL_REAL`, `SQL_FLOAT`, `SQL_DOUBLE`), bit (`SQL_BIT`), and temporal
(`SQL_TYPE_DATE`, `SQL_TYPE_TIME`, `SQL_TYPE_TIMESTAMP`). The reference maps
each family to `SQL_C_BINARY` but leaves the byte layout driver-defined, so the
driver's canonical image is the contract below. SQL Server has no interval
column and `SqlValue` has no interval variant, so the interval SQL source is
unreachable and is documented for completeness, not tested. This is a
host-local converter contract with unit tests only: no `ScenarioDefinition`,
`REQUIRED_SCENARIOS` name, baseline, CSV, golden-set, or `PENDING_REPLAY`
entry changes.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-bit?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-date?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-time?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-year-month-intervals?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-day-time-intervals?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-sql-to-c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
  (Returns, SQLSTATE, and argument rules are digested above)

### Reference digest

Verbatim from the pages above. Do not paraphrase. The first column names the
source-family page; the remaining cells are the page's `SQL_C_BINARY` row
verbatim.

| Source page | C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- | --- |
| SQL to C: Character | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Truncated data | Length of data in bytes Length of data | n/a 01004 |
| SQL to C: Numeric | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data Undefined | n/a 22003 |
| SQL to C: Bit | SQL\_C\_BINARY | *BufferLength* >= 1 *BufferLength* < 1 | Data Undefined | 1 Undefined | n/a 22003 |
| SQL to C: Date | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL to C: Time | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL to C: Timestamp | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL to C: Year-Month Intervals | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL to C: Day-Time Intervals | SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data Undefined | n/a 22003 |

Byte length of data and the NULL rule (Converting Data from SQL to C Data
Types):

> **Byte length of data** is the number of bytes of C data available to return
> in *TargetValuePtr*, whether or not the data is truncated before it's
> returned to the application. For string data, this doesn't include the space
> for the null-termination character.

> Although it's not shown in the tables, the driver returns `SQL_NULL_DATA` in
> the buffer specified by the *StrLen\_or\_IndPtr* argument when the SQL data
> value is `NULL`.

Unsupported pair (same page):

> If the *TargetType* argument in *SQLBindCol* or *SQLGetData* contains an
> identifier for an ODBC C data type not shown in the table for a given ODBC
> SQL data type, *SQLFetch*, *SQLFetchScroll*, or *SQLGetData* returns SQLSTATE
> 07006 (Restricted data type attribute violation).

The SQL to C: Character page's temporal-target rows name `22018` for invalid
temporal text; the `22007`-vs-`22018` conflict is recorded in the main
Conflicts / pending section above.

### Unit-test contract (host-local, no replay scenario)

This contract extends the existing `mod tests` of
`sdk/src/odbc/convert/to_c.rs`. It supersedes the current
`non_binary_sources_to_binary_are_hyc00` test and the `SQL_C_BINARY` assertions
in `date_to_time_numeric_or_binary_follows_the_matrix` and
`time_to_date_numeric_or_binary_follows_the_matrix`. It is the whole fixture:
there is no `ScenarioDefinition`, no capture, and no `PENDING_REPLAY` entry.
The reference (the pair is defined; the byte layout is driver-defined) and the
architect's canonical-image decision define the expected values.

1. **Sources and images.** The canonical binary image is little-endian with no
   NUL terminator:

   | Source SQL type | `SQL_C_BINARY` image (little-endian, no NUL) | Image length |
   | --- | --- | --- |
   | `SQL_CHAR` / `VARCHAR` / `LONGVARCHAR` | the ANSI text bytes (active code page) | variable |
   | `SQL_WCHAR` / `WVARCHAR` / `WLONGVARCHAR` | the UTF-16LE bytes | 2 x code units |
   | `SQL_BIT` | `0x00` (false) / `0x01` (true) | 1 |
   | `SQL_TINYINT` | value as 1-byte unsigned LE (0..255) | 1 |
   | `SQL_SMALLINT` | value as 2-byte two's-complement LE | 2 |
   | `SQL_INTEGER` | value as 4-byte two's-complement LE | 4 |
   | `SQL_BIGINT` | value as 8-byte two's-complement LE | 8 |
   | `SQL_DECIMAL` / `NUMERIC` | canonical exact-scale decimal text bytes (e.g. `5000.00`) | variable |
   | `SQL_REAL` | 4-byte IEEE-754 single-precision LE (`(v as f32).to_le_bytes()`) | 4 |
   | `SQL_FLOAT` / `SQL_DOUBLE` | 8-byte IEEE-754 double-precision LE (`v.to_le_bytes()`) | 8 |
   | `SQL_TYPE_DATE` | 6-byte `DATE_STRUCT`: year i16 LE, month u16 LE, day u16 LE | 6 |
   | `SQL_TYPE_TIME` | 6-byte `TIME_STRUCT`: hour u16 LE, minute u16 LE, second u16 LE | 6 |
   | `SQL_TYPE_TIMESTAMP` | 16-byte `TIMESTAMP_STRUCT`: year i16 LE, month/day/hour/minute/second u16 LE, fraction u32 LE (nanoseconds) | 16 |
   | interval SQL source | UNREACHABLE: `SqlValue` has no interval variant and SQL Server has no interval type; if one is added, the 28-byte `SQL_INTERVAL_STRUCT` image with the interval section's overflow rule | 28 |

2. **Fits.** Image length <= `BufferLength`: SQL_SUCCESS, `TargetValuePtr` gets
   the full image, and the indicator is the image length in bytes.
3. **Character-source overflow.** SQL_SUCCESS_WITH_INFO/`01004`: the first
   `BufferLength` bytes, the indicator is the full remaining byte length, and
   this is the existing entrypoint binary part-read. `convert()` returns the
   full bytes; the entrypoint truncates.
4. **Every other family overflow.** SQL_ERROR/`22003`, output undefined, no
   part-read. `convert()` rejects an undersized buffer itself (the GUID-source
   pattern in `to_c.rs`). This matches the reference: the character
   `SQL_C_BINARY` row is `01004`, while the numeric, bit, date, time, timestamp,
   and interval rows are `22003` with Undefined output.
5. **NULL.** The entrypoint handles a NULL cell before conversion: the
   indicator is `SQL_NULL_DATA`, the buffer is untouched, and the return is
   SQL_SUCCESS, the same as every target.
6. **Indicator.** Always the untruncated image length in bytes; for a character
   source on a part read, the full remaining length.
7. **`SQLBindCol`.** The bound fetch uses the same `convert()`; the bound
   buffer's `BufferLength` follows the same rules (a character source part-reads
   with `01004`; the other families reject an undersized buffer with `22003`).
8. **Status line.** This is a frozen contract; the host still returns `HYC00`
   for these pairs until the implementation task lands (`docs/archive/deferred.md`
   2026-12-11 "SQL_C_BINARY accepts only the binary source family"). This
   section is the target behavior, not the current behavior.

### Required unit tests

One line per test, in the existing `mod tests` of
`sdk/src/odbc/convert/to_c.rs`:

- `binary_from_character_is_text_bytes` — VARCHAR "Alice" -> `Binary(b"Alice")`;
  WVARCHAR "Alice" -> `Binary(UTF-16LE bytes)`; a zero buffer still returns the
  full bytes (the entrypoint part-reads).
- `binary_from_integer_is_natural_width` — TINYINT 200 -> `c8`; SMALLINT -2 ->
  `feff`; INTEGER 5000 -> `88130000`; BIGINT -9 -> `f7ffffffffffffff`; an
  undersized buffer -> `22003`.
- `binary_from_decimal_is_exact_text` — DECIMAL(10,2) 5000.00 ->
  `Binary(b"5000.00")`; undersized -> `22003`.
- `binary_from_approximate_is_ieee` — REAL 4.5 -> `00009040` (f32 LE);
  DOUBLE 4.5 -> `0000000000001240` (f64 LE); undersized -> `22003`.
- `binary_from_bit_is_one_byte` — true -> `01`, false -> `00`; buffer 0 ->
  `22003`.
- `binary_from_temporal_is_c_struct` — DATE 2023-01-15 -> `e70701000f00`;
  TIME 10:30:00 -> `0a001e000000`; TIMESTAMP 2023-01-15 10:30:00.000 ->
  `e70701000f000a001e00000000000000`; undersized -> `22003`.
- `binary_from_binary_and_guid_are_unchanged` — a binary source keeps the
  full/part-read behavior and a GUID source keeps `22003` below 16 bytes.

### Expected unit-test outcomes

Not replay scenarios: these are Rust `#[test]` cases. Hex is the raw image in
native little-endian order. A successful conversion means SQL_SUCCESS with no
warning; the indicator is the image length in bytes.

| Unit test | Input | Target | Expected |
|---|---|---|---|
| `binary_from_character_is_text_bytes` | VARCHAR "Alice" | `SQL_C_BINARY` | `416c696365` (5 bytes) |
| same | WVARCHAR "Alice" | `SQL_C_BINARY` | `41006c00690063006500` (10 bytes) |
| same | VARCHAR "Alice", buffer 0 | `SQL_C_BINARY` | full bytes returned; entrypoint part-reads `01004` |
| `binary_from_integer_is_natural_width` | TINYINT 200 | `SQL_C_BINARY` | `c8` |
| same | SMALLINT -2 | `SQL_C_BINARY` | `feff` |
| same | INTEGER 5000 | `SQL_C_BINARY` | `88130000` |
| same | BIGINT -9 | `SQL_C_BINARY` | `f7ffffffffffffff` |
| same | INTEGER 5000, buffer 3 | `SQL_C_BINARY` | SQL_ERROR/`22003`; no output |
| `binary_from_decimal_is_exact_text` | DECIMAL(10,2) 5000.00 | `SQL_C_BINARY` | `353030302e3030` ("5000.00", 7 bytes) |
| same | DECIMAL(10,2) 5000.00, buffer 6 | `SQL_C_BINARY` | SQL_ERROR/`22003`; no output |
| `binary_from_approximate_is_ieee` | REAL 4.5 | `SQL_C_BINARY` | `00009040` |
| same | DOUBLE 4.5 | `SQL_C_BINARY` | `0000000000001240` |
| same | REAL 4.5, buffer 3 | `SQL_C_BINARY` | SQL_ERROR/`22003`; no output |
| `binary_from_bit_is_one_byte` | BIT true | `SQL_C_BINARY` | `01` |
| same | BIT false | `SQL_C_BINARY` | `00` |
| same | BIT true, buffer 0 | `SQL_C_BINARY` | SQL_ERROR/`22003`; no output |
| `binary_from_temporal_is_c_struct` | DATE 2023-01-15 | `SQL_C_BINARY` | `e70701000f00` |
| same | TIME 10:30:00 | `SQL_C_BINARY` | `0a001e000000` |
| same | TIMESTAMP 2023-01-15 10:30:00.000 | `SQL_C_BINARY` | `e70701000f000a001e00000000000000` |
| same | DATE 2023-01-15, buffer 5 | `SQL_C_BINARY` | SQL_ERROR/`22003`; no output |
| `binary_from_binary_and_guid_are_unchanged` | BINARY `00 01 ff` | `SQL_C_BINARY` | `0001ff`; buffer 0 part-reads `01004` |
| same | GUID 16-byte source | `SQL_C_BINARY` | 16-byte `SQLGUID`; buffer 15 -> `22003` |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit test.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay (`cargo test -p flex-odbc-test-harness -- --test-threads=1` and
  `--replay`), the golden set pin, `REQUIRED_SCENARIOS`, the baseline JSON, and
  the CSVs are unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists for this contract.
- Validation: `cargo test -q -p flex-odbc --lib -- odbc::convert::to_c`
  (PowerShell), plus the existing `odbc::convert` tests.
- Close-out: the architect records the `docs/archive/deferred.md` follow-up (the
  2026-12-11 "SQL_C_BINARY accepts only the binary source family" entry closes
  when the implementation lands); the tester does not edit it.

### Conflicts / pending

- **Byte layout is driver-defined.** The reference maps every source family to
  `SQL_C_BINARY` but does not define the byte image. The canonical images above
  are the architect's decision; no capture can contradict them (SQL Server has
  no interval type and the pair is host-local).
- **Interval SQL source unreachable.** `SqlValue` has no interval variant, so
  the 28-byte `SQL_INTERVAL_STRUCT` image is documented for completeness and
  not tested.
- **Current behavior is `HYC00`.** The host still returns `HYC00` for these
  pairs until the implementation task lands (`docs/archive/deferred.md` 2026-12-11).
  The unit tests above are the target contract; they are red until the coder
  implements it.
- **Character-source part read.** The character source returns the full bytes
  from `convert()` and the entrypoint applies `BufferLength` with `01004`; the
  non-character families reject an undersized buffer inside `convert()` with
  `22003` so the entrypoint never part-reads them. This mirrors the reference's
  row split (character `01004`; numeric/bit/temporal/interval `22003` with
  Undefined output) and the existing GUID-source pattern.

## ODBC 2.x datetime C identifiers (SQL_C_DATE/TIME/TIMESTAMP) (Phase 2, host-local)

Scope: the ODBC 2.x C identifiers `SQL_C_DATE` (9), `SQL_C_TIME` (10), and
`SQL_C_TIMESTAMP` (11) as output targets accepted by `SQLGetData`,
`SQLBindCol`, and the `SQLFetch` bound-fetch write-back. They are distinct
identifiers, not numeric aliases: a direct-FFI caller passes 9/10/11 and there
is no Driver Manager to rewrite them. This fixture freezes that the SQL-to-C
output path converts them exactly like `SQL_C_TYPE_DATE`/`SQL_C_TYPE_TIME`/
`SQL_C_TYPE_TIMESTAMP` (91/92/93): the same 6/6/16-byte fixed layouts, the same
conversion rows (including date-to-timestamp, time-to-timestamp,
timestamp-to-date/time, and text-to-date/time/timestamp), the same
`01S07`/`07006`/`22007`/`22018`/`HY003` behavior, and the same indicator
values.

Current defect: `is_known_c_type` already lists 9/10/11 (added by the phase-3
input-conversion slice), so `SQLBindCol` validation (`sdk/src/odbc/ffi/
statement.rs`), `SQLGetData` validation (`sdk/src/odbc/result_set.rs`), and
`SQLBindParameter` input accept them. The output path in
`sdk/src/odbc/convert/to_c.rs` (`convert`/`convert_fixed`) and
`sdk/src/odbc/convert/temporal.rs` (`date_to_fixed`, `time_to_fixed`,
`timestamp_to_fixed`, `text_to_fixed`) matches only 91/92/93, so a 9/10/11
output target reaches the undefined-pair arm and fails with `07006` at fetch or
output write-back. The implementation aliases 9->91, 10->92, 11->93 in the
output converter (or matches all six identifiers in every conversion arm); it
does not widen `is_known_c_type`, which stays the same shared set.

No `SQLBindParameter` input-conversion change in this slice: the input matrix
already aliases 9/10/11 through `is_known_c_type`, and the APD/descriptor field
set for these identifiers is owned by the lane-ordered
`3-sql-bind-parameter-2x-c-ids` slice. An identifier outside the supported set
stays `HY003` at the existing validation points (the converter's
`invalid_target` and the `SQLBindCol`/`SQLGetData` checks). This is a host-local
converter contract with unit tests only: no `ScenarioDefinition`,
`REQUIRED_SCENARIOS` name, baseline, CSV, golden-set, `PENDING_REPLAY`, or
wire/mock/sample/export change.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-date?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-time?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-timestamp?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17

### Reference digest

Verbatim from the pages above. Do not paraphrase. The full SQLGetData Returns
and SQLSTATE tables are digested in the top `## Reference digest` and apply
unchanged; the applicable rows and the ODBC 2.x note are repeated here.

#### SQLGetData

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows used by this contract**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 22007 | Invalid datetime format | The character column in the result set was bound to a C date, time, or timestamp structure, and the value in the column was an invalid date, time, or timestamp, respectively. For more information, see Appendix D: Data Types. |
| 22018 | Invalid character value for cast specification | A character column in the result set was returned to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). (DM) The argument *Col_or_Param_Num* was 0, and the argument *TargetType* was not SQL_C_BOOKMARK for a fixed-length bookmark or SQL_C_VARBOOKMARK for a variable-length bookmark. |

**Argument rules (fixed targets and the 2.x identifiers)**

When the driver returns fixed-length data, such as an integer or a date
structure, the driver ignores *BufferLength* and assumes the buffer is large
enough to hold the data. It is therefore important for the application to
allocate a large enough buffer for fixed-length data or the driver will write
past the end of the buffer.

> In ODBC 2.*x*, applications set *TargetType* to SQL_C_DATE, SQL_C_TIME, or
> SQL_C_TIMESTAMP to indicate that \**TargetValuePtr* is a date, time, or
> timestamp structure. In ODBC 3.*x*, applications set *TargetType* to
> SQL_C_TYPE_DATE, SQL_C_TYPE_TIME, or SQL_C_TYPE_TIMESTAMP. The Driver Manager
> makes appropriate mappings if necessary, based on the application and driver
> version.

**Length/indicator (fixed targets).** For all other data types, this is the
length of the data after conversion; that is, it is the size of the type to
which the data was converted.

#### SQLBindCol

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows used by this contract**

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | (DM) The *ColumnNumber* argument was 0, and the *TargetType* argument was not SQL_C_BOOKMARK or SQL_C_VARBOOKMARK. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.*x* driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |

**Argument rule (*TargetType*)**

*TargetType* [Input] The identifier of the C data type of the
\**TargetValuePtr* buffer. When it is retrieving data from the data source with
**SQLFetch**, **SQLFetchScroll**, **SQLBulkOperations**, or **SQLSetPos**, the
driver converts the data to this type; when it sends data to the data source
with **SQLBulkOperations** or **SQLSetPos**, the driver converts the data from
this type. For a list of valid C data types and type identifiers, see the [C
Data Types](../appendixes/c-data-types) section in Appendix D: Data Types.

#### SQL to C: Date (verbatim)

The identifier for the date ODBC SQL data type is: SQL\_TYPE\_DATE

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length 11 <= *BufferLength* <= Character byte length*BufferLength* < 11 | Data Truncated data Undefined | 10 Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length 11 <= *BufferLength* <= Character length*BufferLength* < 11 | Data Truncated data Undefined | 10 Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL\_C\_TYPE\_DATE | None^1^ | Data | 6^3^ | n/a |
| SQL\_C\_TYPE\_TIMESTAMP | None^1^ | Data^2^ | 16^3^ | n/a |

^1^ The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

^2^ The driver sets the time fields of the timestamp structure to zero.

^3^ This is the size of the corresponding C data type.

Note: For character conversions, *BufferLength* must include space for the null
terminator. A date string is 10 characters long (yyyy-mm-dd), so *BufferLength*
must be at least 11 bytes to avoid truncation.

When the driver converts date SQL data to character C data, the resulting
string is in the "*yyyy*-*mm*-*dd*" format. This format isn't affected by the
Windows country/region setting.

#### SQL to C: Time (verbatim)

The identifier for the time ODBC SQL data type is: SQL\_TYPE\_TIME

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length*9* <= *BufferLength* <= Character byte length*BufferLength* < 9 | Data Truncated data[a] Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length*9* <= *BufferLength* <= Character length*BufferLength* < 9 | Data Truncated data[a] Undefined | Length of data in characters Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL\_C\_TYPE\_TIME | None[b] | Data | 6[d] | n/a |
| SQL\_C\_TYPE\_TIMESTAMP | None[b] | Data[c] | 16[d] | n/a |

[a] The fractional seconds of the time are truncated.

[b] The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

[c] The date fields of the timestamp structure are set to the current date,
and the fractional seconds field of the timestamp structure is set to zero.

[d] This is the size of the corresponding C data type.

When time SQL data is converted to character C data, the resulting string is in
the "*hh*:*mm*:*ss*" format. This format is not affected by the Windows
country/region setting.

#### SQL to C: Timestamp (verbatim)

The identifier for the timestamp ODBC SQL data type is the following:
SQL\_TYPE\_TIMESTAMP

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | *BufferLength* > Character byte length 20 <= *BufferLength* <= Character byte length*BufferLength* < 20 | Data Truncated data[b] Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | *BufferLength* > Character length 20 <= *BufferLength* <= Character length*BufferLength* < 20 | Data Truncated data[b] Undefined | Length of data in characters Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_BINARY | Byte length of data <= *BufferLength* Byte length of data > *BufferLength* | Data Undefined | Length of data in bytes Undefined | n/a 22003 |
| SQL\_C\_TYPE\_DATE | Time portion of timestamp is zero[a] Time portion of timestamp is nonzero[a] | Data Truncated data[c] | 6[f] 6[f] | n/a 01S07 |
| SQL\_C\_TYPE\_TIME | Fractional seconds portion of timestamp is zero[a] Fractional seconds portion of timestamp is nonzero[a] | Data[d] Truncated data[d], [e] | 6[f] 6[f] | n/a 01S07 |
| SQL\_C\_TYPE\_TIMESTAMP | Fractional seconds portion of timestamp is not truncated[a] Fractional seconds portion of timestamp is truncated[a] | Data[e] Truncated data[e] | 16[f] 16[f] | n/a 01S07 |

[a] The value of *BufferLength* is ignored for this conversion. The driver
assumes that the size of \**TargetValuePtr* is the size of the C data type.

[b] The fractional seconds of the timestamp are truncated.

[c] The time portion of the timestamp is truncated.

[d] The date portion of the timestamp is ignored.

[e] The fractional seconds portion of the timestamp is truncated.

[f] This is the size of the corresponding C data type.

When timestamp SQL data is converted to character C data, the resulting string
is in the "*yyyy*-*mm*-*dd* *hh*:*mm*:*ss*[.*f...*]" format, where up to nine
digits can be used for fractional seconds. This format is not affected by the
Windows country/region setting. (Except for the decimal point and fractional
seconds, the entire format must be used, regardless of the precision of the
timestamp SQL data type.)

#### C Data Types (verbatim)

**C type identifier** SQL\_C\_TYPE\_DATE[c]

**ODBC C typedef** SQL\_DATE\_STRUCT

```
struct tagDATE_STRUCT {
   SQLSMALLINT year;
   SQLUSMALLINT month;
   SQLUSMALLINT day;
} DATE_STRUCT;[a]
```

**C type identifier** SQL\_C\_TYPE\_TIME[c]

**ODBC C typedef** SQL\_TIME\_STRUCT

```
struct tagTIME_STRUCT {
   SQLUSMALLINT hour;
   SQLUSMALLINT minute;
   SQLUSMALLINT second;
} TIME_STRUCT;[a]
```

**C type identifier** SQL\_C\_TYPE\_TIMESTAMP[c]

**ODBC C typedef** SQL\_TIMESTAMP\_STRUCT

```
struct tagTIMESTAMP_STRUCT {
   SQLSMALLINT year;
   SQLUSMALLINT month;
   SQLUSMALLINT day;
   SQLUSMALLINT hour;
   SQLUSMALLINT minute;
   SQLUSMALLINT second;
   SQLUINTEGER fraction;[b]
} TIMESTAMP_STRUCT;[a]
```

[a] The values of the year, month, day, hour, minute, and second fields in the
datetime C data types must conform to the constraints of the Gregorian
calendar.

[b] The value of the fraction field is the number of billionths of a second and
ranges from 0 through 999,999,999 (1 less than 1 billion).

[c] In ODBC 2.*x*, the C date, time, and timestamp data types are SQL\_C\_DATE,
SQL\_C\_TIME, and SQL\_C\_TIMESTAMP.

### Unit-test contract (host-local, no replay scenario)

This contract extends the existing `mod tests` of
`sdk/src/odbc/convert/to_c.rs` and `sdk/src/odbc/convert/temporal.rs`. It is
the whole fixture: there is no `ScenarioDefinition`, no capture, and no
`PENDING_REPLAY` entry. 9/10/11 are the same C types as 91/92/93, so every
expected value is the one the 91/92/93 row already produces.

1. **Aliasing.** For every represented source family and every conversion row,
   `convert(value, column, 9|10|11, buffer)` equals
   `convert(value, column, 91|92|93, buffer)`: byte-identical `TargetData`, the
   same `warning`, and the same error SQLSTATE.
2. **Date source (`SQL_TYPE_DATE`).** To 9: the 6-byte `DATE_STRUCT`. To 11:
   the 16-byte `TIMESTAMP_STRUCT` with the time fields (hour, minute, second,
   fraction) zero, no warning (SQL to C: Date footnote 2).
3. **Time source (`SQL_TYPE_TIME`).** To 10: the 6-byte `TIME_STRUCT`; a
   nonzero fraction is truncated with `01S07` (SQL to C: Time footnote a). To
   11: the 16-byte `TIMESTAMP_STRUCT` with the current date and a zero
   fraction, no warning (footnote c).
4. **Timestamp source (`SQL_TYPE_TIMESTAMP`).** To 11: the full 16-byte
   `TIMESTAMP_STRUCT` with the nanosecond fraction. To 9: the 6-byte
   `DATE_STRUCT`, with `01S07` when the time portion is nonzero. To 10: the
   6-byte `TIME_STRUCT` with the date ignored, with `01S07` when the fraction
   is nonzero. This is the SQL to C: Timestamp table row for all three.
5. **Text source.** A character date, time, or timestamp literal to 9/10/11
   parses exactly like 91/92/93 (a time literal to 11 uses the current date).
   Malformed or out-of-range text is `22007`; a valid literal of the wrong
   temporal kind (time text to a date target, date text to a time target) is
   `22018`, the same as 91/92/93.
6. **Undefined pair.** A source/target pair the appendix does not define is
   `07006` for 9/10/11 exactly as for 91/92/93: a date to `SQL_C_TIME`/10, a
   time to `SQL_C_DATE`/9, and an exact-numeric, approximate-numeric, or bit
   source to any of 9/10/11.
7. **Unknown identifier.** An id outside `is_known_c_type` is still `HY003`
   through `convert()` and at the `SQLBindCol`/`SQLGetData` validation points;
   `is_known_c_type(9|10|11)` stays true and the set is not widened.
8. **Fixed layout and indicator.** 9/10/11 ignore `BufferLength` (0 included)
   and write exactly 6/6/16 bytes; the indicator is 6/6/16. `c_type_size`
   already reports those sizes for 9/10/11, so the entrypoint's fixed-target
   write needs no change. `SQLBindCol` binds 9/10/11 through the unchanged
   `is_known_c_type`, and `SQLFetch`'s write-back calls the same `convert()`,
   so the bound-fetch path inherits every row above.

### Required unit tests

One line per test, in the existing `mod tests` of
`sdk/src/odbc/convert/to_c.rs` (the temporal helpers are exercised through
`convert`):

- `twodigit_date_target_aliases_type_date` — a `SQL_TYPE_DATE` value to
  `SQL_C_DATE` equals `SQL_C_TYPE_DATE` (`e70701000f00`, 6 bytes); a
  `SQL_TYPE_TIME` value to `SQL_C_DATE` is `07006` like target 91.
- `twodigit_time_target_aliases_type_time` — a `SQL_TYPE_TIME` value to
  `SQL_C_TIME` equals `SQL_C_TYPE_TIME` (`0a001e000000`); the fraction
  123456700 gives `01S07` and the same 6 bytes as target 92; a `SQL_TYPE_DATE`
  value to `SQL_C_TIME` is `07006` like target 92.
- `twodigit_timestamp_target_aliases_type_timestamp` — a `SQL_TYPE_TIMESTAMP`
  value to `SQL_C_TIMESTAMP` equals target 93 (16 bytes); a `SQL_TYPE_DATE`
  value to 11 is the zero-time 16-byte struct; a `SQL_TYPE_TIME` value to 11
  uses the current date and a zero fraction, equal to target 93.
- `twodigit_targets_from_timestamp_truncate_like_type_targets` — timestamp
  2023-01-15 10:30:00 to `SQL_C_DATE` warns `01S07` with the same 6 bytes as
  91; timestamp 2023-01-15 10:30:00.123456789 to `SQL_C_TIME` warns `01S07`
  with the same 6 bytes as 92; timestamp 2023-01-15 10:30:00 to
  `SQL_C_TIMESTAMP` equals 93 with no warning.
- `twodigit_targets_from_text_parse_like_type_targets` — VARCHAR
  "2023-01-15" to 9, "10:30:00" to 10, and "2023-01-15 10:30:00" to 11 each
  equal the 91/92/93 result; a malformed literal is `22007`; "10:30:00" to 9
  and "2023-01-15" to 10 are `22018`.
- `twodigit_targets_reject_undefined_pairs_with_07006` — date to 10, time to
  9, and an integer, approximate-numeric, or bit source to each of 9/10/11 are
  `07006`, exactly as the 91/92/93 counterpart is.
- `twodigit_fixed_targets_ignore_buffer_length` — 9/10/11 with
  `BufferLength` 0 still return 6/6/16 bytes; the indicator is 6/6/16.
- `twodigit_identifiers_stay_known_and_outside_id_is_hy003` —
  `is_known_c_type(9|10|11)` stays true; an id outside the set (the obsolete
  SQL_C_LONG 4, SQL_C_SHORT 5, or the undefined 94) is `HY003` through
  `convert`.

### Expected unit-test outcomes

Not replay scenarios: these are Rust `#[test]` cases. Hex is the raw fixed
image in native little-endian order, byte-identical to the 91/92/93 result.

| Unit test | Input | Target | Expected |
|---|---|---|---|
| `twodigit_date_target_aliases_type_date` | DATE 2023-01-15 | `SQL_C_DATE` (9) | `e70701000f00` (6 bytes), no warning |
| same | TIME 10:30:00 | `SQL_C_DATE` (9) | SQL_ERROR/`07006`, same as 91 |
| `twodigit_time_target_aliases_type_time` | TIME 10:30:00 | `SQL_C_TIME` (10) | `0a001e000000` (6 bytes), no warning |
| same | TIME 10:30:00.1234567 | `SQL_C_TIME` (10) | `0a001e000000`, `01S07`, same as 92 |
| same | DATE 2023-01-15 | `SQL_C_TIME` (10) | SQL_ERROR/`07006`, same as 92 |
| `twodigit_timestamp_target_aliases_type_timestamp` | TIMESTAMP 2023-01-15 10:30:00 | `SQL_C_TIMESTAMP` (11) | `e70701000f000a001e00000000000000` (16 bytes) |
| same | DATE 2023-01-15 | `SQL_C_TIMESTAMP` (11) | `e70701000f000000000000000000000000` (16 bytes), zero time |
| same | TIME 10:30:00 | `SQL_C_TIMESTAMP` (11) | 16 bytes with the current date and zero fraction, same as 93 |
| `twodigit_targets_from_timestamp_truncate_like_type_targets` | TIMESTAMP 2023-01-15 10:30:00 | `SQL_C_DATE` (9) | `01S07`, `e70701000f00` |
| same | TIMESTAMP 2023-01-15 10:30:00.123456789 | `SQL_C_TIME` (10) | `01S07`, `0a001e000000` |
| same | TIMESTAMP 2023-01-15 10:30:00 | `SQL_C_TIMESTAMP` (11) | 16 bytes, no warning, same as 93 |
| `twodigit_targets_from_text_parse_like_type_targets` | VARCHAR "2023-01-15" | `SQL_C_DATE` (9) | `e70701000f00`, same as 91 |
| same | VARCHAR "10:30:00" | `SQL_C_TIME` (10) | `0a001e000000`, same as 92 |
| same | VARCHAR "2023-01-15 10:30:00" | `SQL_C_TIMESTAMP` (11) | 16 bytes, same as 93 |
| same | VARCHAR "not a date" | 9/10/11 | SQL_ERROR/`22007` |
| same | VARCHAR "10:30:00" / "2023-01-15" | 9 / 10 | SQL_ERROR/`22018` |
| `twodigit_targets_reject_undefined_pairs_with_07006` | DATE | `SQL_C_TIME` (10) | SQL_ERROR/`07006` |
| same | TIME | `SQL_C_DATE` (9) | SQL_ERROR/`07006` |
| same | INTEGER/DOUBLE/BIT | 9/10/11 | SQL_ERROR/`07006` |
| `twodigit_fixed_targets_ignore_buffer_length` | DATE, `BufferLength` 0 | `SQL_C_DATE` (9) | 6 bytes; indicator 6 |
| same | TIME, `BufferLength` 0 | `SQL_C_TIME` (10) | 6 bytes; indicator 6 |
| same | TIMESTAMP, `BufferLength` 0 | `SQL_C_TIMESTAMP` (11) | 16 bytes; indicator 16 |
| `twodigit_identifiers_stay_known_and_outside_id_is_hy003` | ids 9/10/11 | `is_known_c_type` | true (unchanged) |
| same | id 4/5/94 | `convert` | SQL_ERROR/`HY003` |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit test.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay (`cargo test -p flex-odbc-test-harness -- --test-threads=1` and
  `--replay`), the golden set pin, `REQUIRED_SCENARIOS`, the baseline JSON, the
  CSVs, and every scenario's `replay`/`portability` classification are
  unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists for this contract.
- Validation: `cargo test -q -p flex-odbc --lib -- odbc::convert::to_c` and the
  existing `odbc::convert::temporal` tests (PowerShell).
- Close-out: this resolves the dated `docs/archive/deferred.md` 2026-12-15 entry "ODBC
  2.x C identifiers bind but the SQL-to-C output path does not alias them";
  the architect marks it resolved. The tester does not edit `docs/archive/deferred.md`.

### Conflicts / pending

- **Resolves the dated deferral.** The `docs/archive/deferred.md` 2026-12-15 entry
  "ODBC 2.x C identifiers bind but the SQL-to-C output path does not alias
  them" is resolved by this slice: the output path aliases 9/10/11 to 91/92/93
  and `is_known_c_type` is unchanged. The architect closes the entry.
- **Identifier values come from the Windows SDK, not the page.** The C Data
  Types footnote [c] names the ODBC 2.x C types but does not print 9/10/11 or
  91/92/93; those values are the Windows SDK `sql.h`/`sqlext.h`/`sqlucode.h`
  values already used by the "Fixed-target C sizes" table. The reference makes
  them the same typedefs, so sharing the conversion rows is its intent.
- **No capture or scenario.** The task is host-local; no SQL Server capture is
  taken and no scenario, baseline row, golden-set change, or `PENDING_REPLAY`
  entry is added. The replay runner has no distinct 2.x target parameter, so
  the contract is proven by the unit tests above.
- **`SQLBindParameter` input is out of scope.** The input matrix already
  accepts 9/10/11; the APD/descriptor field set is owned by the lane-ordered
  `3-sql-bind-parameter-2x-c-ids` slice. This section changes no input
  conversion.

## Conversion diagnostics redaction on the result-set path (Phase 2, host-local)

Resolves the result-set half of the `docs/archive/deferred.md` item
DEF-2026-12-15-conversion-error-messages-echo-the-bound (the parameter half
landed in #707). This is a host-local diagnostic fix with a unit-test-only
contract. No baseline scenario asserts a host diagnostic message, so a SQL
Server capture is not the oracle and this task adds none; the reference defines
the SQLSTATEs and leaves the message text driver-defined. No
`tools/sqlserver-baseline` scenario, `REQUIRED_SCENARIOS` name, capture,
`PENDING_REPLAY` entry, golden replay-set entry, `test-data/expected/*`, proto,
wire, export, or sample changes.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
  (Returns, SQLSTATE, and argument rules are already digested above)
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-character?view=sql-server-ver17
  (already digested above)
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
  (already digested above)

### Reference digest

No new page is fetched: this contract changes only the driver-defined
diagnostic text on conversion paths whose SQLSTATEs are already digested above.
The four SQLGetData SQLSTATE rows these paths return, verbatim from the table
above:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for the column would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see Appendix D: Data Types. |
| 22007 | Invalid datetime format | The character column in the result set was bound to a C date, time, or timestamp structure, and the value in the column was an invalid date, time, or timestamp, respectively. For more information, see Appendix D: Data Types. |
| 22018 | Invalid character value for cast specification | A character column in the result set was returned to a character C buffer, and the column contained a character for which there was no representation in the character set of the buffer. The C type was an exact or approximate numeric, a datetime, or an interval data type; the SQL type of the column was a character data type; and the value in the column was not a valid literal of the bound C type. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *MessageText* buffer describes the error and its cause. |

The reference does not prescribe the message wording, so the redaction rule
below is a host-local contract layered on the unchanged SQLSTATEs.

### Redaction contract (host-local, no replay scenario)

This contract is implemented in the existing `mod tests` of
`sdk/src/odbc/convert/interval.rs`, `sdk/src/odbc/convert/numeric.rs`,
`sdk/src/odbc/convert/temporal.rs`, and `sdk/src/odbc/convert/value.rs`. It is
the whole fixture: there is no `ScenarioDefinition`, no capture, and no
`PENDING_REPLAY` entry.

1. **No source value in the message.** A result-set conversion diagnostic
   describes the failure without reproducing the source value. The source value
   is the character text, the numeric value (integer, decimal unscaled/scale,
   double, or magnitude), or the wire integer. The message may still name the
   target type, the expected literal family, the column name, the column SQL
   type, the decimal scale, or a buffer size.
2. **Paths in scope.** The four result-set conversion modules that echo the
   source value today:
   - `interval.rs`: `invalid(text)` in `text_to_fixed` (unparsable literal,
     mismatched qualifier, or unknown interval target) — SQL_ERROR/`22018`.
   - `numeric.rs`: `invalid_number(text)` in `text_to_fixed` (invalid character
     literal) — SQL_ERROR/`22018`; `range_error(value)` in `integer_to_fixed`,
     `decimal_to_fixed`, `double_to_fixed`, `bit_from_number`,
     `decimal_to_bit`, `to_numeric_struct`, and `text_to_fixed`'s
     `DecimalParseError::Range` arm — SQL_ERROR/`22003`.
   - `temporal.rs`: `text_to_fixed`'s invalid-literal message — SQL_ERROR/`22007`;
     its mismatched-kind messages (time-only text to `SQL_C_TYPE_DATE`,
     date-only text to `SQL_C_TYPE_TIME`) — SQL_ERROR/`22018`.
   - `value.rs`: `validate_family`'s integer detail (`integer {integer} is out
     of range`) for an integer outside its column type's range or an integer
     for a non-integer column — SQL_ERROR/`HY000` (protocol error).
3. **SQLSTATEs unchanged.** Redaction changes only the message text. Every path
   keeps the SQLSTATE listed above.
4. **Scope guard.** The parameter conversion path is already redacted (#707;
   `conversion_diagnostics_do_not_echo_the_bound_text`, `_double`, and
   `_bit_or_binary_text` in `sdk/src/odbc/convert/parameter/mod.rs`) and its
   tests stay green. Messages that name only target types, buffer sizes, or
   metadata (for example `to_c.rs`'s "the buffer cannot hold ..." messages and
   the `07006`/`HYC00`/`HY003` messages) are unchanged. The `value.rs`
   decimal-scale mismatch detail names the scale metadata, not the source
   value, and is unchanged.
5. **Assertion shape.** Each test asserts the SQLSTATE and that the diagnostic
   message does not contain the sentinel value (or its decimal rendering). It
   does not pin an exact new sentence, so the coder may keep the existing
   wording with the interpolated value removed or replace it with a value-free
   phrase.

### Required unit tests

One line per test, in the existing `mod tests` of the named module:

- `conversion_diagnostics_do_not_echo_the_source_text` — in
  `sdk/src/odbc/convert/numeric.rs`. Sentinel text `"s3cr3t-value"` to
  `text_to_fixed(_, SQL_C_SLONG)` and `text_to_fixed(_, SQL_C_NUMERIC)` returns
  SQL_ERROR/`22018` and the message does not contain `"s3cr3t-value"`. Sentinel
  numeric text `"99999999999999999999"` (20 digits) to `SQL_C_SLONG` and
  `"100000000000000000000000000000000000000"` (`10^38`, 39 digits) to
  `SQL_C_NUMERIC` returns SQL_ERROR/`22003` and the message does not contain
  the sentinel text (nor its unscaled digits).
- `conversion_diagnostics_do_not_echo_the_source_double` — in `numeric.rs`.
  Sentinel `1.0e19` to `double_to_fixed(_, SQL_C_SLONG)` returns
  SQL_ERROR/`22003` and the message does not contain `1.0e19_f64.to_string()`
  (`"10000000000000000000"`); sentinel `2.5` to `double_to_fixed(_, SQL_C_BIT)`
  returns SQL_ERROR/`22003` and the message does not contain `"2.5"`; sentinel
  `2.0e38` to `to_numeric_struct(&SqlValue::Double(2.0e38))` returns
  SQL_ERROR/`22003` and the message does not contain
  `(2.0e38_f64 as u128).to_string()`.
- `conversion_diagnostics_do_not_echo_the_source_integer_or_decimal` — in
  `numeric.rs`. Sentinel integer `40_000` to `integer_to_fixed(_, SQL_C_SSHORT)`
  and `integer_to_fixed(_, SQL_C_BIT)` returns SQL_ERROR/`22003` and the message
  does not contain `"40000"`; sentinel decimal `500_000` at scale 2 to
  `decimal_to_fixed(_, 2, SQL_C_STINYINT)` and `decimal_to_fixed(_, 2,
  SQL_C_BIT)` returns SQL_ERROR/`22003` and the message does not contain
  `"500000"`; sentinel decimal `10^38` at scale 0 to `to_numeric_struct`
  returns SQL_ERROR/`22003` and the message does not contain
  `"100000000000000000000000000000000000000"`.
- `conversion_diagnostics_do_not_echo_the_source_interval` — in `interval.rs`.
  Sentinel `"s3cr3t-value"` to `text_to_fixed(_, SQL_C_INTERVAL_YEAR)` returns
  SQL_ERROR/`22018` and the message does not contain `"s3cr3t-value"`; the
  mismatched qualifier `"INTERVAL '11' MONTH"` to `SQL_C_INTERVAL_YEAR` returns
  SQL_ERROR/`22018` and the message does not contain `"INTERVAL '11' MONTH"`;
  an unknown target (for example `0`) with `"INTERVAL '63' YEAR"` returns
  SQL_ERROR/`22018` and the message does not contain `"INTERVAL '63' YEAR"`.
- `conversion_diagnostics_do_not_echo_the_source_temporal` — in `temporal.rs`.
  Sentinel `"s3cr3t-value"` to `text_to_fixed(_, SQL_C_TYPE_TIMESTAMP)` returns
  SQL_ERROR/`22007` and the message does not contain `"s3cr3t-value"`; the
  mismatched kinds `"10:30:00"` to `SQL_C_TYPE_DATE` and `"2023-01-15"` to
  `SQL_C_TYPE_TIME` return SQL_ERROR/`22018` and the message does not contain
  the input text.
- `conversion_diagnostics_do_not_echo_the_wire_integer` — in `value.rs`.
  Sentinel integer `9_007_199_254_740_993` in a `SQL_INTEGER` column
  (`value_from_cell(&column(SQL_INTEGER, 0), &cell(value::Kind::Integer(SENTINEL)))`)
  returns SQL_ERROR/`HY000` and the message does not contain
  `"9007199254740993"`; the same integer in a `SQL_VARCHAR` column returns
  SQL_ERROR/`HY000` and the message does not contain `"9007199254740993"`.

### Expected unit-test outcomes

Not replay scenarios: these are Rust `#[test]` cases. The assertion is the
SQLSTATE plus `!error.message.contains(sentinel)`; the message wording is not
pinned.

| Unit test | Module | Input / sentinel | Path | Expected |
|---|---|---|---|---|
| `conversion_diagnostics_do_not_echo_the_source_text` | `numeric.rs` | `"s3cr3t-value"` → `SQL_C_SLONG`, `SQL_C_NUMERIC` | invalid character literal | SQL_ERROR/`22018`; message lacks `"s3cr3t-value"` |
| same | `numeric.rs` | `"99999999999999999999"` → `SQL_C_SLONG`; `"100000000000000000000000000000000000000"` → `SQL_C_NUMERIC` | out-of-range character text | SQL_ERROR/`22003`; message lacks the sentinel text |
| `conversion_diagnostics_do_not_echo_the_source_double` | `numeric.rs` | `1.0e19` → `SQL_C_SLONG` | approximate out of integer range | SQL_ERROR/`22003`; message lacks `"10000000000000000000"` |
| same | `numeric.rs` | `2.5` → `SQL_C_BIT` | approximate out of bit range | SQL_ERROR/`22003`; message lacks `"2.5"` |
| same | `numeric.rs` | `SqlValue::Double(2.0e38)` → `to_numeric_struct` | magnitude above 38 digits | SQL_ERROR/`22003`; message lacks `(2.0e38_f64 as u128).to_string()` |
| `conversion_diagnostics_do_not_echo_the_source_integer_or_decimal` | `numeric.rs` | `40_000` → `SQL_C_SSHORT`, `SQL_C_BIT` | integer out of range | SQL_ERROR/`22003`; message lacks `"40000"` |
| same | `numeric.rs` | `500_000` scale 2 → `SQL_C_STINYINT`, `SQL_C_BIT` | decimal out of range | SQL_ERROR/`22003`; message lacks `"500000"` |
| same | `numeric.rs` | `SqlValue::Decimal { unscaled: 10^38, scale: 0 }` → `to_numeric_struct` | magnitude above 38 digits | SQL_ERROR/`22003`; message lacks `"100000000000000000000000000000000000000"` |
| `conversion_diagnostics_do_not_echo_the_source_interval` | `interval.rs` | `"s3cr3t-value"` → `SQL_C_INTERVAL_YEAR` | unparsable interval literal | SQL_ERROR/`22018`; message lacks `"s3cr3t-value"` |
| same | `interval.rs` | `"INTERVAL '11' MONTH"` → `SQL_C_INTERVAL_YEAR` | mismatched qualifier | SQL_ERROR/`22018`; message lacks `"INTERVAL '11' MONTH"` |
| same | `interval.rs` | `"INTERVAL '63' YEAR"` → target `0` | unknown interval target | SQL_ERROR/`22018`; message lacks `"INTERVAL '63' YEAR"` |
| `conversion_diagnostics_do_not_echo_the_source_temporal` | `temporal.rs` | `"s3cr3t-value"` → `SQL_C_TYPE_TIMESTAMP` | invalid datetime literal | SQL_ERROR/`22007`; message lacks `"s3cr3t-value"` |
| same | `temporal.rs` | `"10:30:00"` → `SQL_C_TYPE_DATE`; `"2023-01-15"` → `SQL_C_TYPE_TIME` | mismatched temporal kind | SQL_ERROR/`22018`; message lacks the input text |
| `conversion_diagnostics_do_not_echo_the_wire_integer` | `value.rs` | `9_007_199_254_740_993` in `SQL_INTEGER` column | wire integer out of range | SQL_ERROR/`HY000`; message lacks `"9007199254740993"` |
| same | `value.rs` | `9_007_199_254_740_993` in `SQL_VARCHAR` column | wire integer for non-integer column | SQL_ERROR/`HY000`; message lacks `"9007199254740993"` |

### Replay plan

- `DriverApi` methods needed: none new; this is a converter unit test.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay (`cargo test -p flex-odbc-test-harness -- --test-threads=1` and
  `--replay`), the golden set pin, `REQUIRED_SCENARIOS`, the baseline JSON, the
  CSVs, and every scenario's `replay`/`portability` classification are
  unaffected.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Classification: host-local unit-test-only; no `replay`/`portability` value is
  added because no `ScenarioDefinition` exists for this contract.
- Validation: `cargo test -q -p flex-odbc --lib -- odbc::convert` (PowerShell)
  covers the `interval`, `numeric`, `temporal`, and `value` module tests.
- Close-out: this resolves the result-set half of the dated `docs/archive/deferred.md`
  entry DEF-2026-12-15-conversion-error-messages-echo-the-bound; the architect
  marks it resolved. The tester does not edit `docs/archive/deferred.md`.

### Conflicts / pending

- **No existing spec pins the old message text.** The phase-2 spec records the
  SQL Server driver's captured diagnostic text ("Numeric value out of range",
  "Fractional truncation", "String data, right truncation", "Restricted data
  type attribute violation") as recorded-but-never-matched, and quotes the
  reference's SQLSTATE descriptions ("Invalid character value for cast
  specification", "Numeric value out of range") in the Reference digest; none
  is the host's message text. The phase-3 `sql-bind-parameter.md` mentions
  "not a numeric literal" as the parameter-path message shape (already redacted
  in #707) and `sql-bind-parameter-interval-scalar.md` quotes the reference's
  "not a valid interval literal" SQLSTATE description; neither pins the old
  result-set message text. `test-harness/tests/statement_parameter_conversions.rs`
  passes `"text {what} is not a numeric literal"` only as an assertion context
  label, not as a diagnostic assertion. No spec or test change is needed for
  the old wording.
- **No capture and no `PENDING_REPLAY` entry.** The reference defines the
  SQLSTATEs and leaves the message text driver-defined; no SQL Server scenario
  asserts a host diagnostic message.

## Block rowset SQLGetData (Phase 9, host-local)

This section records the `SQLGetData` contract on a block rowset (rowset size
greater than 1) after ADR 0010 decision 15 advertises `SQL_GD_BLOCK`. The
captured scenarios live in `docs/test-specs/phase-9/sql-fetch-scroll.md`
(`fetch_scroll_get_data_scrollable_rowset_two`,
`fetch_scroll_get_data_forward_only_rowset_two`, and
`fetch_scroll_static_bookmark_offset`); the host-local tests below cover the
positioning and state rules the capture does not reach.

### Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17

### Reference digest (verbatim)

From the SQLGetData page:

> First, **SQLGetData** should never be called for a forward-only cursor when
> the rowset size is greater than 1.

> **SQL_GD_BLOCK.** If this option is returned by **SQLGetInfo** for the
> SQL\_GETDATA\_EXTENSIONS InfoType, the driver supports calls to
> **SQLGetData** when the rowset size is greater than 1 and the application can
> call **SQLSetPos** with the SQL\_POSITION option to position the cursor on
> the correct row before calling **SQLGetData**.

> | HY109 | Invalid cursor position | The cursor was positioned (by **SQLSetPos**, **SQLFetch**, **SQLFetchScroll**, or **SQLBulkOperations**) on a row that had been deleted or could not be fetched. The cursor was a forward-only cursor, and the rowset size was greater than one. |

> | HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL\_GD\_BLOCK bitmask for the SQL\_GETDATA\_EXTENSIONS option in **SQLGetInfo**. |

From the SQLGetInfo page, `SQL_GETDATA_EXTENSIONS`:

> **SQL_GETDATA_EXTENSIONS** | **ODBC Version:** 2.0
>
> An SQLUINTEGER bitmask enumerating extensions to **SQLGetData**.
>
> The following bitmasks are used together with the flag to determine what
> common extensions the driver supports for **SQLGetData**:
>
> - **SQL_GD_ANY_COLUMN** = **SQLGetData** can be called for any unbound
>   column, including those before the last bound column. Note that the columns
>   must be called in order of ascending column number unless SQL_GD_ANY_ORDER
>   is also returned.
> - **SQL_GD_ANY_ORDER** = **SQLGetData** can be called for unbound columns in
>   any order. Note that **SQLGetData** can be called only for columns after
>   the last bound column unless SQL_GD_ANY_COLUMN is also returned.
> - **SQL_GD_BLOCK** = **SQLGetData** can be called for an unbound column in
>   any row in a block (where the rowset size is greater than 1) of data after
>   positioning to that row with **SQLSetPos**.
> - **SQL_GD_BOUND** = **SQLGetData** can be called for bound columns in
>   addition to unbound columns. A driver cannot return this value unless it
>   also returns SQL_GD_ANY_COLUMN.
> - **SQL_GD_OUTPUT_PARAMS** = **SQLGetData** can be called to return output
>   parameter values. For more information, see [Retrieving Output Parameters
>   Using SQLGetData](../develop-app/retrieving-output-parameters-using-sqlgetdata).
>
> **SQLGetData** is required to return data only from unbound columns that
> occur after the last bound column, are called in order of increasing column
> number, and are not in a row in a block of rows.
>
> If a driver supports bookmarks (either fixed-length or variable-length), it
> must support calling **SQLGetData** on column 0. This support is required
> regardless of what the driver returns for a call to **SQLGetInfo** with the
> SQL_GETDATA_EXTENSIONS *InfoType*.

### Contract

- `SQLGetInfo(SQL_GETDATA_EXTENSIONS)` returns
  `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK | SQL_GD_OUTPUT_PARAMS`
  = 23 (streamed output parameters; see
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`). The value is
  host-local and connection-scoped like the other host-owned `SQLGetInfo`
  values.
- With a scrollable (static) cursor and rowset size greater than 1,
  `SQLGetData` reads the positioned row of the current rowset: the first row
  of the rowset after a fetch, or the row named by
  `SQLSetPos(SQL_POSITION, RowNumber)` after positioning. A partial rowset
  reads its first fetched row.
- `SQL_ATTR_RETRIEVE_DATA = SQL_RD_OFF` does not change this: the fetch
  suppresses bound-column retrieval only, and `SQLGetData` still reads the
  positioned row.
- `SQLGetData(0)` reads the positioned row's bookmark in the effective
  bookmark mode.
- A forward-only cursor with rowset size greater than 1 stays
  `SQL_ERROR`/`HY109`. Rowset size 1 is unchanged.
- A positioned row that was deleted through `SQLSetPos` or could not be
  fetched is `SQL_ERROR`/`HY109` (reference HY109 row). Every `SQLSetPos`
  operation positions the cursor on `RowNumber` ("All operations position the
  cursor on the row specified by *RowNumber*"), so deleting or updating another
  row of the rowset makes that row the positioned row: after
  `SQLSetPos(SQL_DELETE, RowNumber)` the deleted row is positioned and
  `SQLGetData` is `SQL_ERROR`/`HY109`; after `SQLSetPos(SQL_UPDATE, RowNumber)`
  the updated row is positioned and `SQLGetData` reads its refreshed value.
- The consumed-column (`SQL_NO_DATA`), `24000` (before the first fetch or past
  the end), and `07009` rules are unchanged.

### Required host-local tests

In `test-harness/tests/connection_get_info.rs` and
`test-harness/tests/statement_get_data.rs` (no capture; the mock sidecar's
static snapshot returns six rows, ids 1-6, with 1-based bookmarks):

| Test | Setup | Expected outcome |
| --- | --- | --- |
| `connection_get_info` (existing test) | `SQLGetInfo(SQL_GETDATA_EXTENSIONS)` | `SQL_SUCCESS`; `SQL_GD_ANY_COLUMN \| SQL_GD_ANY_ORDER \| SQL_GD_BLOCK \| SQL_GD_OUTPUT_PARAMS` (23) |
| `get_data_block_rowset_reads_positioned_row` | static, rowset 2, `NEXT`; then `SQLSetPos(SQL_POSITION, 2)`; then `RELATIVE 2` | `SQLGetData(1)` = "1", then "2", then "3" |
| `get_data_block_rowset_partial_rowset_reads_first_row` | static, rowset 4, `NEXT`, `NEXT` (rows 5-6) | `SQLGetData(1)` = "5"; statuses [SUCCESS, SUCCESS, NOROW, NOROW]; rows fetched 2 |
| `get_data_block_rowset_retrieve_data_off_reads_positioned_row` | static, rowset 2, `SQL_RD_OFF`, `NEXT`, `SQL_POSITION 2` | `SQLGetData(1)` = "1", then "2" |
| `get_data_block_rowset_bookmark_reads_positioned_row` | static, rowset 2, `SQL_UB_VARIABLE`, `NEXT`, `SQL_POSITION 2` | `SQLGetData(0, SQL_C_VARBOOKMARK, 8)` = 8-byte little-endian 2 |
| `get_data_block_rowset_consumed_column_is_no_data` | static, rowset 2, `NEXT`, read column 1 twice | first `SQL_SUCCESS`; second `SQL_NO_DATA` |
| `get_data_block_rowset_forward_only_is_hy109` | forward-only, rowset 2, `SQLFetch` | `SQL_ERROR`/`HY109` |
| `get_data_block_rowset_deleted_row_is_hy109` | static, rowset 2, `NEXT`, `SQLSetPos(SQL_DELETE, 1)` | `SQLGetData(1)` = `SQL_ERROR`/`HY109` |
| `get_data_block_rowset_deleted_other_row_is_hy109` | static, rowset 2, `NEXT`, `SQLSetPos(SQL_DELETE, 2)` | `SQLGetData(1)` = `SQL_ERROR`/`HY109` (deleting row 2 positions the cursor on the deleted row 2) |
| `get_data_block_rowset_before_fetch_and_past_end_is_24000` | static, rowset 2, before first fetch; then fetch past the end | `SQL_ERROR`/`24000` both |

### Replay plan

- `DriverApi` methods needed: none new; these are host-local harness tests.
- Replay test location and scenario filter: none. The SQL Server baseline
  replay, the golden set pin, `REQUIRED_SCENARIOS`, the baseline JSON, the
  CSVs, and every scenario's `replay`/`portability` classification are
  unaffected by this section.
- `PENDING_REPLAY` entries this spec adds or removes: none (the two captured
  scenarios move to golden in `docs/test-specs/phase-9/sql-fetch-scroll.md`).
- Classification: host-local tests only; no `ScenarioDefinition` exists for
  this contract.
- Validation: `cargo test -p flex-odbc-test-harness -- --test-threads=1`
  (PowerShell).

### Conflicts / pending

- **No capture for the positioning rules.** The SQL Server capture covers
  only the first row of a scrollable block rowset
  (`fetch_scroll_get_data_scrollable_rowset_two`) and the forward-only
  `HY109` (`fetch_scroll_get_data_forward_only_rowset_two`). `SQL_POSITION`
  within a block, partial rowsets, `SQL_RD_OFF`, and bookmark column 0 on a
  block rowset are host-local tests; the reference defines them and no
  capture contradicts them.

