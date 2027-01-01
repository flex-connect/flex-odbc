# Wire evolution (phase-10)

Additive protocol-v1 evolution in one change set: DECIMAL(38) on the wire, a
byte budget on every page-carrying request with a non-fatal oversized reply,
multi-record diagnostics with native/row/column, a CI schema-compatibility
guard, and retained-page / sample-cursor memory intake.

There are no SQL Server baseline scenarios for this task. The wire contract and
the behavioral matrix below are the artifact; `test-data/expected/*`,
`tools/sqlserver-baseline/`, and `REQUIRED_SCENARIOS` are unchanged.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17
- C `SQL_NUMERIC_STRUCT` layout (precision, scale, sign, 16-byte little-endian
  magnitude) is the ODBC Appendix D "C Data Types" definition; the SQLGetData
  page above defines the default precision/scale used for the conversion.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### SQLGetData — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLGetData — SQLSTATE

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | Not all of the data for the specified column, *Col_or_Param_Num*, could be retrieved in a single call to the function. SQL_NO_TOTAL or the length of the data remaining in the specified column prior to the current call to **SQLGetData** is returned in \**StrLen_or_IndPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) For more information on using multiple calls to **SQLGetData** for a single column, see "Comments." |
| 01S07 | Fractional truncation | The data returned for one or more columns was truncated. For numeric data types, the fractional part of the number was truncated. For time, timestamp, and interval data types containing a time component, the fractional portion of the time was truncated. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07006 | Restricted data type attribute violation | The data value of a column in the result set cannot be converted to the C data type specified by the argument *TargetType*. |
| 07009 | Invalid descriptor index | The value specified for the argument *Col_or_Param_Num* was 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF. The value specified for the argument *Col_or_Param_Num* was greater than the number of columns in the result set. The *Col_or_Param_Num* value was not equal to the ordinal of the parameter that is available. (DM) The specified column was bound. This description does not apply to drivers that return the SQL_GD_BOUND bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The number of the specified column was less than or equal to the number of the highest bound column. This description does not apply to drivers that return the SQL_GD_ANY_COLUMN bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The application has already called **SQLGetData** for the current row; the number of the column specified in the current call was less than the number of the column specified in the preceding call; and the driver does not return the SQL_GD_ANY_ORDER bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the *Col_or_Param_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the value in the SQL_DESC_COUNT field of the ARD was less than the *Col_or_Param_Num* argument. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22002 | Indicator variable required but not supplied | *StrLen_or_IndPtr* was a null pointer and NULL data was retrieved. |
| 22003 | Numeric value out of range | Returning the numeric value (as numeric or string) for the column would have caused the whole (as opposed to fractional) part of the number to be truncated. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types). |
| 22007 | Invalid datetime format | The character column in the result set was bound to a C date, time, or timestamp structure, and the value in the column was an invalid date, time, or timestamp, respectively. For more information, see [Appendix D: Data Types](../appendixes/appendix-d-data-types). |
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
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The driver or data source does not support use of **SQLGetData** with multiple rows in **SQLFetchScroll**. This description does not apply to drivers that return the SQL_GD_BLOCK bitmask for the SQL_GETDATA_EXTENSIONS option in **SQLGetInfo**. The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the SQL data type of the corresponding column. This error applies only when the SQL data type of the column was mapped to a driver-specific SQL data type. The driver supports only ODBC 2.*x*, and the argument *TargetType* was one of the following: SQL_C_NUMERIC SQL_C_SBIGINT SQL_C_UBIGINT and any of the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *TargetType* was SQL_C_GUID. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver corresponding to the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

### SQLGetData — argument rules

- *BufferLength* [Input] Length of the \**TargetValuePtr* buffer in bytes. The
  driver uses *BufferLength* to avoid writing past the end of the
  \**TargetValuePtr* buffer when returning variable-length data, such as
  character or binary data. Note that the driver counts the null-termination
  character when returning character data to \**TargetValuePtr*.
  \**TargetValuePtr* must therefore contain space for the null-termination
  character, or the driver will truncate the data.
- When the driver returns fixed-length data, such as an integer or a date
  structure, the driver ignores *BufferLength* and assumes the buffer is large
  enough to hold the data.
- **SQLGetData** returns SQLSTATE HY090 (Invalid string or buffer length) when
  *BufferLength* is less than 0 but not when *BufferLength* is 0.
- *StrLen_or_IndPtr* [Output] Pointer to the buffer in which to return the
  length or indicator value. If this is a null pointer, no length or indicator
  value is returned. This returns an error when the data being fetched is NULL.
- If the *TargetType* argument is an SQL_C_NUMERIC data type, the default
  precision (driver-defined) and default scale (0), as set in the
  SQL_DESC_PRECISION and SQL_DESC_SCALE fields of the ARD, are used for the
  data. If any default precision or scale is not appropriate, the application
  should explicitly set the appropriate descriptor field by a call to
  **SQLSetDescField** or **SQLSetDescRec**.
- For all other data types, this is the length of the data after conversion;
  that is, it is the size of the type to which the data was converted.
- **SQLGetData** cannot be used to return fixed-length data in parts. If
  **SQLGetData** is called more than one time in a row for a column containing
  fixed-length data, it returns SQL_NO_DATA for all calls after the first.

### SQLGetDiagField — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_INVALID_HANDLE, or
SQL_NO_DATA.

### SQLGetDiagField — Diagnostics

- SQL_SUCCESS: The function successfully returned diagnostic information.
- SQL_SUCCESS_WITH_INFO: \**DiagInfoPtr* was too small to hold the requested
  diagnostic field. Therefore, the data in the diagnostic field was truncated.
  To determine that a truncation occurred, the application must compare
  *BufferLength* to the actual number of bytes available, which is written to
  \**StringLengthPtr*.
- SQL_INVALID_HANDLE: The handle indicated by *HandleType* and *Handle* was not
  a valid handle.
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

### SQLGetDiagField — record fields (verbatim rows)

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL_DIAG_CLASS_ORIGIN | SQLCHAR * | A string that indicates the document that defines the class portion of the SQLSTATE value in this record. Its value is "ISO 9075" for all SQLSTATEs defined by Open Group and ISO call-level interface. For ODBC-specific SQLSTATEs (all those whose SQLSTATE class is "IM"), its value is "ODBC 3.0". |
| SQL_DIAG_COLUMN_NUMBER | SQLINTEGER | If the SQL_DIAG_ROW_NUMBER field is a valid row number in a rowset or a set of parameters, this field contains the value that represents the column number in the result set or the parameter number in the set of parameters. Result set column numbers always start at 1; if this status record pertains to a bookmark column, the field can be zero. Parameter numbers start at 1. It has the value SQL_NO_COLUMN_NUMBER if the status record is not associated with a column number or parameter number. If the driver cannot determine the column number or parameter number that this record is associated with, this field has the value SQL_COLUMN_NUMBER_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL_DIAG_MESSAGE_TEXT | SQLCHAR * | An informational message on the error or warning. This field is formatted as described in [Diagnostic Messages](../develop-app/diagnostic-messages). There is no maximum length to the diagnostic message text. |
| SQL_DIAG_NATIVE | SQLINTEGER | A driver/data source-specific native error code. If there is no native error code, the driver returns 0. |
| SQL_DIAG_ROW_NUMBER | SQLLEN | This field contains the row number in the rowset, or the parameter number in the set of parameters, with which the status record is associated. Row numbers and parameter numbers start with 1. This field has the value SQL_NO_ROW_NUMBER if this status record is not associated with a row number or parameter number. If the driver cannot determine the row number or parameter number that this record is associated with, this field has the value SQL_ROW_NUMBER_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL_DIAG_SQLSTATE | SQLCHAR * | A five-character SQLSTATE diagnostic code. For more information, see [SQLSTATEs](../develop-app/sqlstates). |

Argument rules: *RecNumber* [Input] Indicates the status record from which the
application seeks information. Status records are numbered from 1. If the
*DiagIdentifier* argument indicates any field of the diagnostics header,
*RecNumber* is ignored. If not, it should be more than 0. *BufferLength*
[Input] If *DiagIdentifier* is an ODBC-defined field and \**DiagInfoPtr* is an
integer, *BufferLength* is ignored. *StringLengthPtr* [Output] Pointer to a
buffer in which to return the total number of bytes (excluding the number of
bytes required for the null-termination character) available to return in
\**DiagInfoPtr*, for character data.

### SQLGetDiagRec — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or
SQL_INVALID_HANDLE.

### SQLGetDiagRec — Diagnostics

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

Argument rules: *RecNumber* [Input] Indicates the status record from which the
application seeks information. Status records are numbered from 1.
*NativeErrorPtr* [Output] Pointer to a buffer in which to return the native
error code, specific to the data source. This information is contained in the
SQL_DIAG_NATIVE diagnostic field. *BufferLength* [Input] Length of the
\**MessageText* buffer in characters. There is no maximum length of the
diagnostic message text. *TextLengthPtr* [Output] Pointer to a buffer in which
to return the total number of characters (excluding the number of characters
required for the null-termination character) available to return in
*\*MessageText*.

Numbering and order (Comments): ODBC imposes no limit to the number of
diagnostic records that can be stored at any one time. An application can scan
all diagnostic records by looping, incrementing *RecNumber*, as long as
**SQLGetDiagRec** returns SQL_SUCCESS. Status records are numbered from 1.

## Part 1 — DECIMAL(38) on the wire

### Wire contract

`proto/row.proto` (carried, do not change):

```proto
message DecimalValue {
    sint64 unscaled = 1;
    sint32 scale = 2;
    // The same unscaled value as a signed two's-complement big-endian integer,
    // minimal length: no redundant leading 0x00 for a non-negative value and no
    // redundant leading 0xFF for a negative value; zero encodes as length 0.
    // When non-empty this field is authoritative; when empty or absent the
    // reader falls back to `unscaled`.
    bytes unscaled_be = 3;
}
```

`proto/driver.proto` (carried, do not change):

```proto
message HelloResponse {
    // ... fields 1-15 unchanged; field 12 stays reserved ...
    bool supports_wide_decimal = 16; // the sidecar reads/writes DecimalValue.unscaled_be
}
```

Encoding rules:

- `unscaled_be` is minimal two's-complement big-endian; zero is the empty byte
  string and field 3 is absent. The sender emits minimal form. The receiver
  accepts any length whose value fits `i128` after stripping redundant leading
  `0x00`/`0xFF` sign extension; a value outside `i128` is a protocol error
  (`SQL_ERROR`/`HY000`).
- When `unscaled_be` is non-empty it is authoritative; when empty or absent the
  reader uses `unscaled` (an empty/zero `unscaled_be` with `unscaled = 0` is
  zero).
- `supports_wide_decimal` is negotiated by capability, not a version bump. The
  host emits `unscaled_be` only when the sidecar advertised it. A host value
  that does not fit `i64` sent to a sidecar without the capability is
  `SQL_ERROR`/`22003` (numeric value out of range); it is never truncated.
- `MAX_NUMERIC_MAGNITUDE` is `10^38 - 1` (38 nines). DECIMAL precision 38 and
  `maximum_scale` 38 stay as advertised by `SQLGetTypeInfo`.

Pinned bytes (`crates/flex-odbc-proto/tests/wire.rs`, already seeded; keep
exactly):

- `DecimalValue { unscaled: 1, scale: 0, unscaled_be: vec![0x01] }` →
  `[0x08, 0x02, 0x1A, 0x01, 0x01]`.
- `DecimalValue { unscaled: -1, scale: 0, unscaled_be: vec![0xFF] }` →
  `[0x08, 0x01, 0x1A, 0x01, 0xFF]`.
- `DecimalValue { unscaled: 0, scale: 0, unscaled_be: vec![0x4B, 0x3B, 0x4C,
  0xA8, 0x5A, 0x86, 0xC4, 0x7A, 0x09, 0x8A, 0x22, 0x3F, 0xFF, 0xFF, 0xFF,
  0xFF] }` (10^38 - 1) → `[0x1A, 0x10, 0x4B, 0x3B, 0x4C, 0xA8, 0x5A, 0x86,
  0xC4, 0x7A, 0x09, 0x8A, 0x22, 0x3F, 0xFF, 0xFF, 0xFF, 0xFF]`.
- `DecimalValue::default()` → `[]` (field 3 absent; zero is length 0).
- `DecimalValue { unscaled: -12_345, scale: 3, unscaled_be: vec![] }` round
  trips and its encoding contains no `0x1A`.
- `HelloResponse { supports_wide_decimal: true, ..Default::default() }` →
  `[0x80, 0x01, 0x01]` (field 16 varint tag `0x80 0x01`); the encoding contains
  no `0x60` (field 12 reserved), `0x70` (field 14), or `0x78` (field 15). A
  default reply encodes to `[]`; an absent field 16 decodes `false`.

### Behavior

- Widen the internal decimal value (`SqlValue::Decimal` and its producers /
  consumers) from `i64` to `i128`; DECIMAL(38) fits (`10^38 < 2^127`).
- `value.rs` decode: prefer `unscaled_be`, validate it fits `i128`, else fall
  back to `unscaled`.
- `parameter.rs` encode: emit `unscaled_be` (minimal) when the sidecar
  advertised the capability and the value needs it (or always when advertised);
  emit `unscaled` as the fallback (saturating to the i64 value is forbidden).
- `to_c.rs` / `numeric.rs`: render 38 digits to text; `SQL_C_NUMERIC` writes
  `SQL_NUMERIC_STRUCT` with precision = 38 (the driver default, matching the
  SQLSRV32 capture), scale = 0, sign byte 1 for non-negative and 0 for
  negative, and a 16-byte little-endian magnitude (`val[16]`). A whole-part
  loss is `22003`; a fractional loss is `01S07`.
- `type_info.rs`: no precision change (already 38); `numeric.rs` bounds use
  38-digit magnitude.
- The mock parses and emits `unscaled_be`; it advertises `supports_wide_decimal`
  when `MOCK_SIDECAR_WIDE_DECIMAL=1` (default on for the mock). The C# and Java
  models widen to 128-bit; H2 (Java) rejects a value it cannot represent,
  never truncates; Java rejects an `unscaled_be` longer than 16 significant
  bytes.
- Docs: `docs/developer/sidecar-guide.md` §5/§7 and `docs/archive/deferred.md` (the wide-decimal
  note is resolved here; the operator-owned rule update is recorded).

### Test matrix

| Tier | Test | Expected |
| --- | --- | --- |
| pinned bytes | seeded `wire.rs` tests above | exact bytes |
| unit | round trip 38-digit `10^38 - 1` and `-(10^38 - 1)` through decode → text → `SQL_C_NUMERIC` | exact digits; `SQL_NUMERIC_STRUCT` sign/magnitude |
| unit | 18-digit `999_999_999_999_999_999` via `unscaled` fallback; 19-digit and 38-digit via `unscaled_be` | no truncation |
| unit | `unscaled_be` with 17 bytes of redundant `0xFF` (value -1) | accepted as -1 |
| unit | `unscaled_be` with a value above `i128::MAX` | `HY000` |
| SDK conformance | mock query returning DECIMAL(38,0) read with `SQL_C_CHAR` and `SQL_C_NUMERIC` | `SQL_SUCCESS`; 38 digits round-trip |
| SDK conformance | `SQLBindParameter` 38-digit `SQL_C_CHAR`/`SQL_C_NUMERIC` to a mock parameterized execute | `SQL_SUCCESS`; mock echoes the value |
| SDK conformance | 38-digit parameter to a sidecar without `supports_wide_decimal` | `SQL_ERROR`/`22003`; no truncation |
| C# unit | model/CSV cursor 38-digit round trip | exact value |
| Java unit | H2 backend 38-digit round trip; >38 digits rejected | exact value; rejection, never truncation |

## Part 2 — Byte-bounded pages and non-fatal oversize

### Wire contract

Append `uint32 max_bytes = N` to every page-carrying request; `0` means no byte
limit. Existing fields are unchanged.

| Message | `max_rows` | `max_bytes` |
| --- | --- | --- |
| `ExecuteRequest` | 3 | 7 |
| `ExecDirectRequest` | 4 | 8 |
| `FetchRequest` | 3 | 7 |
| `MoreResultsRequest` | 3 | 4 |
| `GetTablesRequest` | 7 | 8 |
| `GetColumnsRequest` | 7 | 8 |
| `GetPrimaryKeysRequest` | 6 | 7 |
| `GetStatisticsRequest` | 8 | 9 |
| `GetSpecialColumnsRequest` | 9 | 10 |
| `GetProceduresRequest` | 6 | 7 |
| `GetProcedureColumnsRequest` | 7 | 8 |
| `GetTablePrivilegesRequest` | 6 | 7 |
| `GetColumnPrivilegesRequest` | 7 | 8 |
| `GetForeignKeysRequest` | 9 | 10 |

Protocol constants (single source in `crates/flex-odbc-proto`):

- `PROTOCOL_DEFAULT_MAX_ROWS = 500` — the page size when `max_rows = 0`.
- `PROTOCOL_MAX_ROWS = 10_000` — a larger `max_rows` is clamped, not an error.
- `PROTOCOL_DEFAULT_MAX_BYTES = 0` — no byte limit when absent/zero.
- Host `HOST_PAGE_BYTES = 4_194_304` (4 MiB): every page-carrying request the
  host builds carries `max_bytes = HOST_PAGE_BYTES`.
- Host `max_rows` = `clamp(max(SQL_ATTR_ROW_ARRAY_SIZE, PAGE_SIZE), 1,
  PROTOCOL_MAX_ROWS)`; `PAGE_SIZE` stays 500. A single-row fetch still buffers
  a 500-row page.

Page rule (sidecar): stop at whichever bound comes first — the row count or the
encoded `Page` length (`prost` `encoded_len` of the `Page` message) — always
including at least one row when the result has one, and set `has_more` when
rows remain. A row larger than `max_bytes` alone is returned as a one-row page
with `has_more` as appropriate. `max_bytes = 0` disables the byte stop.

Request side (host): reserve the envelope and query overhead in the parameter
budget instead of comparing bare parameter bytes to `MAX_MESSAGE_SIZE`. Build
the request skeleton (envelope + query + fixed fields, no parameters), cap the
parameter bytes at `MAX_MESSAGE_SIZE - skeleton.encoded_len()`, and check the
final `Request::encoded_len() <= MAX_MESSAGE_SIZE` before enqueue. A host-built
oversize request is a per-request `SQL_ERROR`/`HY000` (request level); it never
marks the transport dead. The existing data-at-execution aggregate cap keeps
`HY090` and its frozen message when called with no query reserve (the 64 MiB
boundary test in `ffi/statement.rs` stays valid); the execute path adds the
actual reserve.

Reply side (host): a decode that fails because the message exceeds
`MAX_MESSAGE_SIZE` becomes a per-request error with `SQL_ERROR`/`HY000` (an
operation SQLSTATE), and the transport/session stays usable. `map_status` /
`is_fatal` classify that decode-limit failure as non-fatal; any other malformed
reply stays fatal. The sidecar is never killed for one oversized reply, and a
second connection under the same HENV still works.

Pinned bytes (`crates/flex-odbc-proto/tests/wire.rs`; coder adds):

- `FetchRequest { max_rows: 500, max_bytes: 4_194_304, ..Default::default() }` →
  `[0x18, 0xF4, 0x03, 0x38, 0x80, 0x80, 0x80, 0x02]`.
- `GetTablesRequest { max_rows: 500, max_bytes: 4_194_304, ..Default::default() }`
  → `[0x38, 0xF4, 0x03, 0x40, 0x80, 0x80, 0x80, 0x02]`.
- `FetchRequest { max_rows: 500, max_bytes: 0, ..Default::default() }` →
  `[0x18, 0xF4, 0x03]` (a zero `max_bytes` adds no bytes).
- `MoreResultsRequest { max_rows: 500, max_bytes: 4_194_304, ..Default::default() }`
  → `[0x18, 0xF4, 0x03, 0x20, 0x80, 0x80, 0x80, 0x02]`.

Varint facts used above: 500 = `0xF4 0x03`; 4,194,304 = `0x80 0x80 0x80 0x02`.

### Measurement

Add the P9 LOB/wide phase to `tools/perf/src/mock/`: rows of 200,000-byte
`LONGVARCHAR`, at least 600 rows (a 500-row page is ~100 MB, over the 64 MiB
bound). Phase names `mock.lob.getdata.page` and `mock.lob.getdata.call`, added
to the phase list. Before the change the run reproduces the transport failure;
after it streams. Acceptance command:
`cargo run --locked -q -p flex-odbc-perf -- --target mock --library --iterations 30 --warmup 5 --out target/perf/g2-page-bytes-after.json`.

### Test matrix

| Tier | Test | Expected |
| --- | --- | --- |
| pinned bytes | four tests above | exact bytes |
| mock unit | `effective_page_bound(0) == 500`, `(20_000) == 10_000` | clamp |
| mock unit | byte stop: small `max_bytes`, 200 KB rows | stops at the budget, `has_more` true |
| mock unit | one row larger than `max_bytes` | one-row page, `has_more` as appropriate |
| unit (host) | page-budget arithmetic: `max_rows` from `ROW_ARRAY_SIZE`, `max_bytes` 4 MiB on all 14 requests | exact fields |
| unit (host) | parameter reserve: skeleton length subtracted; 64 MiB boundary test unchanged | `HY090` frozen message |
| unit (host) | final `Request::encoded_len` over the bound | `HY000`, non-fatal |
| SDK conformance | `MOCK_SIDECAR_REQUIRE_MAX_BYTES=1`: `SQLTables` and a scan | both succeed, proving `max_bytes` present |
| SDK conformance | `MOCK_SIDECAR_REQUIRE_MAX_ROWS=<n>` with `ROW_ARRAY_SIZE=n` | `max_rows >= n` |
| SDK conformance | `MOCK_SIDECAR_OVERSIZE_REPLY=1` (ignore `max_bytes`, return >64 MiB page) | `SQL_ERROR`/`HY000`; second connection executes `select 1` |
| SDK conformance | large parameter set | `SQL_ERROR`/`HY090` (or `HY000` for the final check); environment still usable |
| cross-impl | three samples run the query tier with the 20 KB `LONGVARCHAR` case `longvarchar_20kb` | streamed, no transport death |
| perf | `mock.lob.getdata.*` before/after | failure before, streams after; every `mock.scan.*` p95 within 50% |

## Part 3 — Multi-record diagnostics

### Wire contract

New `proto/diagnostic.proto` (package `dev.flexconnect.odbc`):

```proto
message Diagnostic {
    string sql_state = 1;    // five-character SQLSTATE
    int32 native_error = 2;  // SQL_DIAG_NATIVE; 0 when absent
    string message = 3;      // SQL_DIAG_MESSAGE_TEXT
    int64 row_number = 4;    // SQL_DIAG_ROW_NUMBER; 0 when not associated
    int32 column_number = 5; // SQL_DIAG_COLUMN_NUMBER; 0 when not associated
    string class_origin = 6; // SQL_DIAG_CLASS_ORIGIN; empty = derive host-side
}
```

`driver.proto`, `connection.proto`, `statement.proto`, and `auth.proto` import
it and append `repeated Diagnostic diagnostics` to every sql_state-bearing
reply; the old `sql_state`/`error_message` stay as the fallback.

| Reply | File | last existing field | `diagnostics` |
| --- | --- | --- | --- |
| `OperationResponse` | `driver.proto` | 11 (`output_parameters`) | 12 |
| `AttributeResponse` | `driver.proto` | 7 (`null`) | 8 |
| `CancelResponse` | `driver.proto` | 5 (`error_message`) | 6 |
| `DescribeParamResponse` | `statement.proto` | 4 (`parameter`) | 5 |
| `GetInfoResponse` | `connection.proto` | 5 (`number`) | 6 |
| `AuthConfigResponse` | `auth.proto` | 6 (`oauth2`) | 7 |
| `RefreshAuthResponse` | `auth.proto` | 3 (`error_message`) | 4 |

The `connect` reply is an `OperationResponse`, so it is covered.

Pinned bytes (`wire.rs`; coder adds):

- `Diagnostic { sql_state: "42S02", native_error: 208, message: "bad",
  row_number: 3, column_number: 2, class_origin: "ISO 9075" }` →
  `[0x0A, 0x05, 0x34, 0x32, 0x53, 0x30, 0x32, 0x10, 0xD0, 0x01, 0x1A, 0x03,
  0x62, 0x61, 0x64, 0x20, 0x03, 0x28, 0x02, 0x32, 0x08, 0x49, 0x53, 0x4F,
  0x20, 0x39, 0x30, 0x37, 0x35]` (29 bytes; field tags 1 string `0x0A`,
  2 varint `0x10`, 3 string `0x1A`, 4 varint `0x20`, 5 varint `0x28`,
  6 string `0x32`; 208 = `0xD0 0x01`).
- `OperationResponse { diagnostics: vec![that record], ..Default::default() }`
  → `[0x62, 0x1D]` followed by the 29 bytes above (field 12 string tag `0x62`,
  length `0x1D`).
- `CancelResponse { diagnostics: vec![that record], ..Default::default() }` →
  `[0x32, 0x1D]` followed by the 29 bytes (field 6 string tag `0x32`).
- A default `OperationResponse` encodes to `[]` (empty diagnostics adds no
  bytes); a reply with only the legacy `sql_state`/`error_message` is unchanged.

### Behavior

- `DiagRecord` gains `row_number: i64`, `column_number: i32`, and
  `class_origin: Option<String>` (or equivalent; empty = absent).
- Reply mapping: when `diagnostics` is non-empty it replaces the single
  fallback record and is appended in list order; when empty, the existing
  `sql_state`/`error_message` fallback is used. Superseded by D4 in
  `docs/test-specs/phase-10/diagnostic-completeness.md`: the host caps the
  retained records at `MAX_RECORDS = 16`, inserts by rank (error, class 02,
  warning, stable within a rank), evicts the newest warning before any error,
  and never downgrades `SQL_ERROR`. Diagnostic message text is prefixed per D6
  (`[Flex Connect][flex-odbc]` for host records,
  `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]` for sidecar records when
  `SQL_DBMS_NAME` is cached), and ANSI diagnostic text truncates on whole
  characters.
- Return-code precedence: `push` must not downgrade an existing `SQL_ERROR` to
  `SQL_SUCCESS_WITH_INFO`. A reply with `status = ERROR` (or `success = false`)
  plus diagnostics returns `SQL_ERROR`; a `SUCCESS_WITH_INFO` reply returns
  `SQL_SUCCESS_WITH_INFO`.
- `ffi/diagnostics.rs` answers:
  - `SQL_DIAG_NATIVE` (5) → `native_error`.
  - `SQL_DIAG_ROW_NUMBER` (-1248) → `row_number` when non-zero, else
    `SQL_NO_ROW_NUMBER` (-1).
  - `SQL_DIAG_COLUMN_NUMBER` (-1247) → `column_number` when non-zero, else
    `SQL_NO_COLUMN_NUMBER` (-1).
  - `SQL_DIAG_CLASS_ORIGIN` (8) → the record's value when present; otherwise
    derive it from the SQLSTATE's class (its first two characters), matching the
    reference digest: `"ODBC 3.0"` for class `IM` only, and `"ISO 9075"` for
    every other class, including class `HY` (which covers the `HYTxx`
    subclasses). The ODBC-specific subclasses `01S`, `07S`, `08S`, `21S`,
    `25S`, `42S`, and the ODBC-specific `HY` subclasses (`HY095`, `HYT00`,
    `HYT01`, ...) therefore derive `"ISO 9075"` for the class origin: their
    class portion (`01`, `07`, `08`, `21`, `25`, `42`, `HY`) is an Open
    Group/ISO class, and the digest scopes `"ODBC 3.0"` to class `IM`. The
    reference's broader ODBC-specific list (`01S00`, `07S01`, `HYT00`, ...) is
    its `SQL_DIAG_SUBCLASS_ORIGIN` row and does not govern the class origin.
    ADR 0035 decides class `HY` → `"ISO 9075"`: ISO/IEC 9075-3 (SQL/CLI)
    subclause 5.3.7 defines class `HY` as "CLI-specific condition"; task
    `sql-diag-class-origin-hy-iso` implements this derivation (explicit
    sidecar values still pass through unchanged). The wide form counts bytes
    (existing rule).
  - Existing `NUMBER`, `RETURNCODE`, `SQLSTATE`, `MESSAGE_TEXT`, and
    `CURSOR_ROW_COUNT` behavior is unchanged; unknown identifiers stay
    `SQL_ERROR`; past the end stays `SQL_NO_DATA`.
- The mock populates multi-record replies (and the samples where they
  synthesize errors) with explicit native/row/column/class_origin values.

### Test matrix

| Tier | Test | Expected |
| --- | --- | --- |
| pinned bytes | three tests above | exact bytes |
| unit | `push` after `set(error)` keeps `SQL_ERROR` | last return code unchanged |
| unit | multi-record order within a rank oldest-first; 17th evicts the newest warning before any error (all-error FIFO keeps the newest 16); rank order error/class 02/warning; `SQL_ERROR` preserved | order, length 16 (D4 in `diagnostic-completeness.md`) |
| unit | `SQL_DIAG_ROW_NUMBER`/`COLUMN_NUMBER` zero → -1 | -1 |
| unit | class origin derivation `IM001`→`ODBC 3.0`; `HY000`/`HYT00`/`HYT01`→`ISO 9075` (ADR 0035); `01S02`/`42S02`/`22003`→`ISO 9075`; explicit passthrough | exact strings |
| SDK conformance | `MOCK_SIDECAR_DIAGNOSTIC_MULTI=1`: warning reply with `01004`, `01S07`, `01S02` | `SQLGetDiagRec` 1..=3 in order; native/row/column via `SQLGetDiagField`; class origin `ISO 9075` for all three (class `01`) |
| SDK conformance | `MOCK_SIDECAR_DIAGNOSTIC_ERROR_WITH_WARNING=1` | `SQL_ERROR`; records preserved |
| SDK conformance | `SQLGetDiagField` record 0 / unknown field / past end | `SQL_ERROR` / `SQL_ERROR` / `SQL_NO_DATA` |
| cross-impl | a sample-synthesized error carries native/row/column | values survive the reply |

## Part 4 — Protobuf schema-compatibility guard

### Contract

In-repo only; no third-party Action and no new external tool. Use the `protoc`
the build already requires (vendored `protoc-bin-vendored`, also available as a
dev-dependency) to emit a `FileDescriptorSet` for `proto/` at the merge base
(`origin/main`) and at HEAD, then compare.

- Guard: `crates/flex-odbc-proto/tests/schema_compat.rs` (a Rust integration
  test; add `prost-types = "0.14"` and `protoc-bin-vendored = "3"` as
  dev-dependencies; both are already in the lockfile through the build).
- Base ref: `PROTO_COMPAT_BASE` env var. The test resolves
  `git merge-base HEAD <base>`; when the variable is unset (local
  `cargo test -p flex-odbc-proto`) it prints a skip note and passes; when set
  but unresolvable it fails. CI sets it to `origin/main`.
- Materialize the base `proto/*.proto` with `git show <merge-base>:proto/<file>`
  into a fresh temporary directory, run `protoc --descriptor_set_out=...
  --include_imports -I <dir> <files>` for both trees, decode with
  `prost_types::FileDescriptorSet`.
- Compare by fully-qualified message/enum name:
  - **Fail** on a removed message; a removed field number; a field renamed at
    the same number; a field number renumbered for the same name; a changed
    field type (including a message/enum `type_name` change); a repeated ↔
    singular label change; a field moved into or out of a `oneof`; an enum
    value removed or renumbered; a base-reserved number reused by a new field.
  - **Pass** on a new message, a new field number, a new enum value, a new
    reserved range, a comment/option/source-info change, and a new file.
- CI: the `test` job gets `fetch-depth: 0`; add a step next to "Proto contract
  tests":
  `Proto schema compatibility guard` with
  `env: PROTO_COMPAT_BASE: origin/main` running
  `cargo test -p flex-odbc-proto --test schema_compat -- --test-threads=1`.
- Fixtures: programmatic `FileDescriptorProto` pairs inside the test — one
  positive (added field/message) and one negative per rule above (removed,
  renamed, retyped, renumbered, repeated→singular, oneof move, reserved
  reuse, enum removal).
- Docs: `DEVELOPMENT.md` / `BUILD.md` CI section.

`buf` is not required; the vendored-`protoc` descriptor diff satisfies the
task without a new external tool.

## Part 5 — Retained page and sample cursor streaming

Reference: sample-side; no new ODBC reference fetch. Where this part touches
`SQLFetch` behavior, reuse the digest in
`docs/test-specs/phase-2/query-tier.md`.

### Behavior

- `Cursor::finish` (reached at `SQL_NO_DATA`, the row limit, or the end of the
  page with `has_more = false`) releases the buffered page's rows (clear and
  shrink) and clears `read_state` (including `read_state.encoded`). Keep
  `exhausted = true`, `delivered`, `current_number`, `first_row`,
  `last_result_row`, and the page's `first_row`/`row_count`/`has_more`
  metadata so the frozen cursor tests and `SQL_ATTR_ROW_NUMBER` behavior are
  unchanged. `advance` checks `exhausted` first, so a second fetch still
  returns `SQL_NO_DATA`; `take_positioned_row` still returns `None`.
- Samples: stream pages instead of retaining every row of every open cursor.
  The Rust sample cursor, the C# `RowCursor` (the CSV starter's cursor;
  `BufferedCursor` was removed with `OdbcBackend` in #542), and the Java
  `RowCursor` own a query handle / page provider instead of the result rows
  and keep at most one page (or a bounded lookahead), re-fetching the next
  page from the backend, so a large result does not double the peak.

### Page-provider seam contract

- **Cursor owns a provider, not rows.** Each sample's `RowCursor` takes a
  backend page-provider handle instead of a materialized row list. The
  provider is the backend seam that builds rows on demand from the backend's
  data source: the CSV fixture data for Rust and C# (`SampleData` /
  `CsvDataSource`), and the seam `Statement`/H2 query or catalog model for
  Java. The provider must not retain the whole result; it yields one bounded
  page per request and reports whether more rows remain.
- **Bounded buffer.** The cursor keeps at most one page (or a bounded
  lookahead) and re-fetches the next page from the provider. It exposes a
  buffered-row count (or equivalent) that the unit test asserts is at most
  `PagePolicy` page size (2 rows in all three samples) while paging a result
  larger than one page.
- **Release.** The provider is released/closed when the cursor is exhausted or
  released: `free_cursor`, `free_stmt`, `more_results`,
  disconnect/`free_connect`/`free_env`, and a replacement execute. Exhaustion
  releases the provider as soon as the last page is delivered (or on the next
  fetch), and a released cursor releases it exactly once.
- **Preserved behavior.** Forward paging, static pages (start row, row count,
  bookmarks), row limit/truncate, cancellation (no page built, cursor
  unchanged), row count, `SetPos` where supported (Java), and identical
  cross-implementation query-tier rows are unchanged. Cancellation is observed
  before every row and before committing a page, as today.
- **Java two layers.** `WireBackend` is the wire layer and `H2Backend`
  implements the seam `Statement`. The query path must stream from the seam
  `Statement` (`execute`/`fetch`) instead of draining it into a
  `List<DataRow>`; catalog, escape, and arbitrary-result cursors also move to
  providers. `WireBackend`'s cursor map holds the provider-backed `RowCursor`;
  `H2Backend`'s seam `Statement` keeps its live JDBC result set / catalog
  model as the provider and closes it on exhaustion or `close()`.

### Sample unit-test plan

Each sample adds a unit test that pages a result larger than one page (the
six-row fixture query, page size 2) and asserts: the cursor's buffered-row
count is at most `PagePolicy` page size after every page; the pages match the
expected rows; and the provider is released exactly once on exhaustion and on
explicit release. Existing sample tests stay green.

| Sample | Test file | Test name(s) |
| --- | --- | --- |
| Rust | `samples/rust-sample/src/model/row_cursor.rs` (`#[cfg(test)] mod tests`) | `cursor_pages_with_at_most_one_page_buffered`, `cursor_releases_the_provider_on_exhaustion_and_release` |
| C# | `samples/csharp-sample/test/Model/RowCursorTests.cs` | `CursorPagesWithAtMostOnePageBuffered`, `CursorReleasesTheProviderOnExhaustionAndRelease` |
| Java | `samples/java-sample/src/test/java/dev/flexconnect/odbc/model/RowCursorTest.java` | `cursorPagesWithAtMostOnePageBuffered`, `cursorReleasesTheProviderOnExhaustionAndRelease` |
| Java seam | `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2CursorStreamingTest.java` | `queryPathStreamsFromTheSeamStatement`, `catalogEscapeAndArbitraryCursorsUseProviders` |

The Rust/C# tests use a fake/counting provider (or the real CSV provider with
a release counter) and assert the provider's page requests and release count.
The Java cursor test uses a fake provider; the Java seam test uses a counting
seam `Statement` (or the real H2 seam) and asserts the wire query path calls
`execute`/`fetch` page by page and closes the seam `Statement` on exhaustion
and on `free_cursor`/`free_stmt`/`more_results`/disconnect/`free_connect`/
`free_env`/replacement execute.

### Test matrix

| Tier | Test | Expected |
| --- | --- | --- |
| unit | advance to `NoData`, then inspect the cursor | `page.rows` empty; `read_state` `None`; `row_number()` is the last row; second `advance` `NoData` |
| unit | row-limit `finish` path | same release; limit behavior unchanged |
| SDK conformance | fetch to end, then fetch again | `SQL_NO_DATA` both times |
| SDK conformance | close cursor after end and re-execute | `SQL_SUCCESS` |
| cross-impl | samples on the query tier | identical rows; cursor buffer bounded to one page |
| sample unit | Rust/C#/Java cursor retains at most one page | buffered-row count at most `PagePolicy` page size (2) after every page; pages match expected rows; provider released on exhaustion/release |
| sample unit | Java seam query path streams from the seam `Statement` | `execute`/`fetch` page by page, not drained into a `List<DataRow>`; seam `Statement` closed on exhaustion/release |

## Expected outcomes

No SQL Server capture; every value below is from the reference digest or the
wire contract above. `Match` is exact.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `SQLGetData` 38-digit DECIMAL as `SQL_C_CHAR` | `SQL_SUCCESS` | — | exact 38 digits |
| `SQLGetData` 38-digit DECIMAL as `SQL_C_NUMERIC` | `SQL_SUCCESS` | — | precision 38, scale 0, sign, 16-byte magnitude |
| `SQLGetData` 38-digit DECIMAL as `SQL_C_NUMERIC` with a fraction | `SQL_SUCCESS_WITH_INFO` | `01S07` | scale 0, fractional truncation |
| `SQLBindParameter` 38-digit value, capability advertised | `SQL_SUCCESS` | — | value echoed exactly |
| `SQLBindParameter` 38-digit value, no capability | `SQL_ERROR` | `22003` | no truncation |
| `unscaled_be` outside `i128` | `SQL_ERROR` | `HY000` | malformed-reply message |
| `SQLExecDirect` wide page (`max_bytes` 4 MiB) | `SQL_SUCCESS` | — | bounded pages, correct rows |
| oversized reply decode | `SQL_ERROR` | `HY000` | per-request; session usable |
| host-built request over 64 MiB | `SQL_ERROR` | `HY000` | per-request; session usable |
| parameter budget exceeded (no reserve path) | `SQL_ERROR` | `HY090` | frozen message |
| `SQLGetDiagRec` multi-record warning | `SQL_SUCCESS_WITH_INFO` | `01000` first | records in order |
| error reply with warning records | `SQL_ERROR` | error record | records preserved |
| `SQLGetDiagField(ROW_NUMBER/COLUMN_NUMBER/CLASS_ORIGIN/NATIVE)` | `SQL_SUCCESS` | — | exact values; -1 when absent |
| `SQLFetch` after `SQL_NO_DATA` | `SQL_NO_DATA` | — | page released, same result |

## Replay plan

- `DriverApi` methods needed: none new. The tests use `SQLGetData`,
  `SQLBindParameter`, `SQLExecDirect`, `SQLFetch`, `SQLGetDiagRec`,
  `SQLGetDiagField`, `SQLGetInfo`, and `SQLAllocHandle`/`SQLConnect` as they
  exist.
- Replay test location and scenario filter: no `function_baselines.json`
  scenarios are added, so no `PENDING_REPLAY` entries and no golden-list
  change. The new coverage lives in `crates/flex-odbc-proto/tests/wire.rs`
  (pinned bytes), `sdk/` unit tests, `test-harness/tests/` SDK conformance
  (mock env modes named in the matrices), and the three sample suites.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: exact SQLSTATE, return code, and wire bytes; no server message
  text is matched.

## Conflicts / pending

- The task's oversize-request states are `22001`/`HY000`. This spec uses
  `HY000` for the final `Request::encoded_len` guard and keeps `HY090` for the
  aggregate parameter budget, because a frozen data-at-execution test pins
  `HY090` and its message and `22001` already means character truncation.
- A non-minimal `unscaled_be` is accepted when the value fits `i128`; only an
  out-of-range value is rejected, so older/looser senders stay compatible.
- The `.claude/rules/wire-protocol.md` update is operator-owned (the lane
  cannot write `.claude/`); it is recorded in `docs/archive/deferred.md`.

## Acceptance criteria

- Gate green; one PR; no `test-data` or baseline change.
- No silent truncation: 38-digit values round-trip through the mock and both
  samples; a missing capability is `22003`.
- No host-built request or reply can exceed 64 MiB fatally; a wide page is
  bounded and streams; a second connection survives an oversized reply.
- Native, row, column, and class-origin values survive the reply.
- The schema guard fails on a breaking descriptor pair and passes on the
  current tree.
- A finished cursor releases its page; fetch-after-end stays `SQL_NO_DATA`.
- Every pre-existing `mock.scan.*` p95 stays within the shared default 200% p95
  tolerance (with per-phase override).
