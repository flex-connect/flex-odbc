# SQLColAttributeW (Phase 5)

## Reference

- [SQLColAttribute function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- [SQLDescribeCol function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17)
  (contrast only: its wide argument rules differ)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, the `SQL_DESC_*`/`SQL_COLUMN_*`
  identifiers, `SQLLEN`, and `SQLSMALLINT`.

The learn.microsoft.com syntax page carries the full SQLSTATE table under its
**Diagnostics** heading, so the ODBC 3.5 Programmer's Reference PDF was not
needed for this digest.

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added
and `test-data/expected/function-baselines.json` is unchanged. The precedents
are `docs/test-specs/phase-5/sql-describe-col-w.md` (host-local IRD metadata and
wide output) and `docs/test-specs/phase-5/sql-get-diag-rec-w.md` (output buffer
and truncation). The test of record is the direct-FFI ABI test
`col_attribute_w_through_the_dll`; the capture-based replay set is unchanged.

The target is `SQLColAttributeW` only. The ANSI `SQLColAttribute` is landed
(`sdk/src/odbc/ffi/statement.rs::SQLColAttribute`, line 1496) and is the
behavioral template. The function is host-local: it reads the statement's
implementation row descriptor (`stmt.ird`) and sends nothing to the sidecar. The
wide form changes the boundary (`CharacterAttributePtr` is `SQLWCHAR *`,
UTF-16LE) and, **unlike `SQLDescribeColW`**, its `BufferLength` and
`StringLengthPtr` are **byte counts** (see "Resolved decisions"). No protocol
frame is added and the sidecar is unaware of the width.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLColAttribute (  
     SQLHSTMT        StatementHandle,  
     SQLUSMALLINT    ColumnNumber,  
     SQLUSMALLINT    FieldIdentifier,  
     SQLPOINTER      CharacterAttributePtr,  
     SQLSMALLINT     BufferLength,  
     SQLSMALLINT *   StringLengthPtr,  
     SQLLEN *        NumericAttributePtr);  
```

The wide form `SQLColAttributeW` substitutes `SQLWCHAR *` for
`CharacterAttributePtr`; `BufferLength` and `StringLengthPtr` stay `SQLSMALLINT`.
The function page says the W form's `BufferLength` "must be an even number" and
returns "the total number of bytes" in `StringLengthPtr` (see "Arguments" and
"Resolved decisions").

### Arguments

*StatementHandle* [Input] Statement handle.

*ColumnNumber* [Input] The number of the record in the IRD from which the field
value is to be retrieved. This argument corresponds to the column number of
result data, ordered sequentially in increasing column order, starting at 1.
Columns can be described in any order.

Column 0 can be specified in this argument, but all values except SQL\_DESC\_TYPE
and SQL\_DESC\_OCTET\_LENGTH will return undefined values.

*FieldIdentifier* [Input] The descriptor handle. This handle defines which field
in the IRD should be queried (for example, SQL\_COLUMN\_TABLE\_NAME).

*CharacterAttributePtr* [Output] Pointer to a buffer in which to return the
value in the *FieldIdentifier* field of the *ColumnNumber* row of the IRD, if
the field is a character string. Otherwise, the field is unused.

If *CharacterAttributePtr* is NULL, *StringLengthPtr* will still return the
total number of bytes (excluding the null-termination character for character
data) available to return in the buffer pointed to by *CharacterAttributePtr*.

*BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and
*CharacterAttributePtr* points to a character string or binary buffer, this
argument should be the length of \**CharacterAttributePtr*. If *FieldIdentifier*
is an ODBC-defined field and \**CharacterAttribute*Ptr is an integer, this field
is ignored. If the *\*CharacterAttributePtr* is a Unicode string (when calling
**SQLColAttributeW**), the *BufferLength* argument must be an even number. If
*FieldIdentifier* is a driver-defined field, the application indicates the
nature of the field to the Driver Manager by setting the *BufferLength*
argument. *BufferLength* can have the following values:

- If *CharacterAttributePtr* is a pointer to a pointer, *BufferLength* should
  have the value SQL\_IS\_POINTER.
- If *CharacterAttributePtr* is a pointer to a character string, the
  *BufferLength* is the length of the buffer.
- If *CharacterAttributePtr* is a pointer to a binary buffer, the application
  places the result of the SQL\_LEN\_BINARY\_ATTR(*length*) macro in
  *BufferLength*. This places a negative value in *BufferLength*.
- If *CharacterAttributePtr* is a pointer to a fixed-length data type,
  *BufferLength* must be one of the following: SQL\_IS\_INTEGER,
  SQL\_IS\_UINTEGER, SQL\_IS\_SMALLINT, or SQL\_IS\_USMALLINT.

*StringLengthPtr* [Output] Pointer to a buffer in which to return the total
number of bytes (excluding the null-termination byte for character data)
available to return in \**CharacterAttributePtr*.

For character data, if the number of bytes available to return is greater than
or equal to *BufferLength*, the descriptor information in
\**CharacterAttributePtr* is truncated to *BufferLength* minus the length of a
null-termination character and is null-terminated by the driver.

For all other types of data, the value of *BufferLength* is ignored and the
driver assumes the size of \**CharacterAttributePtr* is 32 bits.

*NumericAttributePtr* [Output] Pointer to an integer buffer in which to return
the value in the *FieldIdentifier* field of the *ColumnNumber* row of the IRD,
if the field is a numeric descriptor type, such as SQL\_DESC\_COLUMN\_LENGTH.
Otherwise, the field is unused. Please note that some drivers may only write the
lower 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged.
Therefore, applications should initialize the value to 0 before calling this
function.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

Verbatim from the page's **Diagnostics** section. "The notation "(DM)" precedes
the descriptions of SQLSTATEs returned by the Driver Manager. The return code
associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise."

When **SQLColAttribute** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO,
an associated SQLSTATE value may be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLColAttribute** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL\_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \**CharacterAttributePtr* was not large enough to return the entire string value, so the string value was truncated. The length of the untruncated string value is returned in \**StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07005 | Prepared statement not a *cursor-specification* | The statement associated with the *StatementHandle* did not return a result set and *FieldIdentifier* was not SQL\_DESC\_COUNT. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for *ColumnNumber* was equal to 0, and the SQL\_ATTR\_USE\_BOOKMARKS statement attribute was SQL\_UB\_OFF. The value specified for the argument *ColumnNumber* was greater than the number of columns in the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagField** from the diagnostic data structure describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when SQLColAttribute was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The function was called prior to calling **SQLPrepare**, **SQLExecDirect**, or a catalog function for the *StatementHandle*. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) *\*CharacterAttributePtr* is a character string, and *BufferLength* was less than 0 but not equal to SQL\_NTS. |
| HY091 | Invalid descriptor field identifier | The value specified for the argument *FieldIdentifier* was not one of the defined values and was not an implementation-defined value. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Driver not capable | The value specified for the argument *FieldIdentifier* was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

When called after **SQLPrepare** and before **SQLExecute**, **SQLColAttribute**
can return any SQLSTATE that can be returned by **SQLPrepare** or
**SQLExecute**, depending on when the data source evaluates the SQL statement
associated with the *StatementHandle*.

For performance reasons, an application should not call **SQLColAttribute**
before executing a statement.

### Comments

Verbatim, the paragraphs that govern the argument pairing:

For information about how applications use the information returned by
**SQLColAttribute**, see [Result Set Metadata](../develop-app/result-set-metadata).

**SQLColAttribute** returns information either in \**NumericAttributePtr* or in
\**CharacterAttributePtr*. Integer information is returned in
\**NumericAttributePtr* as a SQLLEN value; all other formats of information are
returned in \**CharacterAttributePtr*. When information is returned in
\**NumericAttributePtr*, the driver ignores *CharacterAttributePtr*,
*BufferLength*, and *StringLengthPtr*. When information is returned in
\**CharacterAttributePtr*, the driver ignores *NumericAttributePtr*.

**SQLColAttribute** returns values from the descriptor fields of the IRD. The
function is called with a statement handle rather than a descriptor handle. The
values returned by **SQLColAttribute** for the *FieldIdentifier* values listed
later in this section can also be retrieved by calling **SQLGetDescField** with
the appropriate IRD handle.

The currently defined descriptor fields, the version of ODBC in which they were
introduced, and the arguments in which information is returned for them are
shown later in this section; more descriptor types may be defined by drivers to
take advantage of different data sources.

An ODBC 3.*x* driver must return a value for each of the descriptor fields. If a
descriptor field does not apply to a driver or data source and unless otherwise
stated, the driver returns 0 in \**StringLengthPtr* or an empty string in
\**CharacterAttributePtr*.

### Backward Compatibility

Verbatim, the bullets that apply to the identifiers this spec uses:

- If the **#define** value of the ODBC 2.*x* *FieldIdentifier* is the same as the
  **#define** value of the ODBC 3.*x* *FieldIdentifier*, the value in the
  function call is just passed through.
- The **#define** values of the ODBC 2.*x* *FieldIdentifiers* SQL\_COLUMN\_LENGTH,
  SQL\_COLUMN\_PRECISION, and SQL\_COLUMN\_SCALE are different from the
  **#define** values of the ODBC 3.*x* *FieldIdentifiers* SQL\_DESC\_PRECISION,
  SQL\_DESC\_SCALE, and SQL\_DESC\_LENGTH. An ODBC 2.*x* driver need only
  support the ODBC 2.*x* values. An ODBC 3.*x* driver must support both
  "SQL\_COLUMN" and "SQL\_DESC" values for these three *FieldIdentifiers*. These
  values are different because precision, scale, and length are defined
  differently in ODBC 3.*x* than they were in ODBC 2.*x*.
- If the **#define** value of the ODBC 2.*x* *FieldIdentifier* is different from
  the **#define** value of the ODBC 3.*x* *FieldIdentifier*, as occurs with the
  COUNT, NAME, and NULLABLE values, the value in the function call is mapped to
  the corresponding value. For example, SQL\_COLUMN\_COUNT is mapped to
  SQL\_DESC\_COUNT, and SQL\_DESC\_COUNT is mapped to SQL\_COLUMN\_COUNT,
  depending on the direction of the mapping.

### Unicode argument units

Verbatim from [Unicode Function
Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

**SQLColAttribute is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions**, so the general rule starts from count-of-characters.
The function page then states the specific rule for this function's wide form,
which is the narrow exception the quoted paragraph allows ("when a length ...
could refer to string or nonstring data, the length is described in octet
lengths"): `BufferLength` doubles as a non-string transfer size for
driver-defined fields (`SQL_IS_POINTER`, `SQL_IS_INTEGER`, `SQL_LEN_BINARY_ATTR`,
...), so it is an octet length. See "Resolved decisions" for the operative text.

## Resolved decisions

### 1. `BufferLength` and `StringLengthPtr` count **bytes** (not `SQLWCHAR` units)

Decided from the function page, not assumed from `SQLDescribeColW`. Exact
wording:

> *BufferLength* [Input] ... If the *\*CharacterAttributePtr* is a Unicode
> string (when calling **SQLColAttributeW**), the *BufferLength* argument must
> be an even number.

> *StringLengthPtr* [Output] Pointer to a buffer in which to return the total
> number of bytes (excluding the null-termination byte for character data)
> available to return in \**CharacterAttributePtr*.

> For character data, if the number of bytes available to return is greater
> than or equal to *BufferLength*, the descriptor information in
> \**CharacterAttributePtr* is truncated to *BufferLength* minus the length of a
> null-termination character and is null-terminated by the driver.

An even number is a constraint only for a byte count: a `SQLWCHAR`-unit count
has no reason to be even. `StringLengthPtr` is stated in bytes. Truncation keeps
"*BufferLength* minus the length of a null-termination character"; for a UTF-16
string the null-termination character is one `SQLWCHAR` = 2 bytes, so a valid
even `BufferLength` leaves an even text capacity and a 2-byte NUL.

Therefore, for `SQLColAttributeW`:

- `BufferLength` is a **byte** length of the `CharacterAttributePtr` buffer and
  must be even.
- `StringLengthPtr` is the **byte** count of the untruncated text, excluding the
  2-byte NUL. `"customer_id"` reports **22**, not 11.
- Truncation copies at most `BufferLength - 2` bytes (whole `SQLWCHAR`s) and
  writes a terminating 2-byte NUL unit.
- A non-BMP character is a surrogate pair: 4 bytes and 2 units.

**This differs from `SQLDescribeColW`.** The `SQLDescribeCol` page says
"Length of the \**ColumnName* buffer, in characters" / "total number of
characters" and has no even-number sentence, so that function's wide form counts
`SQLWCHAR` units (its spec asserts 11 for `"customer_id"`). The two wide
entrypoints must not share a unit rule. The landed ANSI capture's 22 for
`col_attribute_name_truncated` (recorded in the phase-1 spec as a Driver Manager
thunk artifact) is the same wide byte count the W form must return; ANSI stays
11 bytes.

### 2. Numeric fields ignore the character arguments

Verbatim (Comments): "When information is returned in \**NumericAttributePtr*,
the driver ignores *CharacterAttributePtr*, *BufferLength*, and
*StringLengthPtr*. When information is returned in \**CharacterAttributePtr*,
the driver ignores *NumericAttributePtr*." And *BufferLength*: "If
*FieldIdentifier* is an ODBC-defined field and \**CharacterAttribute*Ptr is an
integer, this field is ignored."

Therefore a numeric field writes `NumericAttributePtr` (when non-null) and
returns `SQL_SUCCESS`; `CharacterAttributePtr`, `BufferLength` (including a
negative or odd value), and `StringLengthPtr` are not inspected. A character
field writes `CharacterAttributePtr`/`BufferLength`/`StringLengthPtr` and does
not dereference `NumericAttributePtr`. `SQL_DESC_COUNT` is a numeric header
field and follows the numeric rule.

### 3. Character output

- `StringLengthPtr`, if non-null, receives the full untruncated **byte** count
  (excluding the NUL), capped at `SQLSMALLINT::MAX`. It is written even when
  `CharacterAttributePtr` is null or `BufferLength` is 0.
- A null `CharacterAttributePtr` writes no text and returns `SQL_SUCCESS`
  (never a truncation warning).
- `BufferLength == 0` writes no text, sets the length, and returns
  `SQL_SUCCESS` (ANSI helper parity; the reference's "greater than or equal"
  truncation rule does not state a return code for an empty buffer).
- `BufferLength < 0` on a **character** field is `SQL_ERROR`/`HY090`; nothing is
  written. The reference carves out `SQL_NTS`; the landed ANSI host rejects
  every negative value, and the wide form matches (see residual 1).
- An **odd** `BufferLength` on a **character** field is `SQL_ERROR`/`HY090`. The
  reference makes evenness an application requirement and assigns no state for
  violating it; `HY090` (invalid string or buffer length) is the defined
  buffer-length state, and rejecting the value avoids inventing a partial-unit
  write. Nothing is written.
- Otherwise copy at most `BufferLength - 2` bytes of complete `SQLWCHAR` units,
  write a 2-byte NUL, and report the full byte count.
- Truncation (bytes available >= `BufferLength`) returns
  `SQL_SUCCESS_WITH_INFO` and posts `01004` ("String data, right truncated").
  This matches the ANSI host and the page's `01004` row.
- Truncation is **pair-safe**: if the cut would end on the high half of a
  surrogate pair, back off one unit (2 bytes) rather than split the pair; the
  call still returns `SQL_SUCCESS_WITH_INFO`.
- Text is UTF-16LE; the ANSI entrypoint encodes the active code page.

### 4. Validation order

Fixed by the ANSI host and pinned here for the wide form:

1. Handle and connection state: a null, wrong-type, bogus, freed, or
   post-disconnect statement is `SQL_INVALID_HANDLE`, with no diagnostic.
2. Clear the statement's diagnostics on entry.
3. **`HY010`**: no result columns because the statement was never prepared or
   executed, or its directly executed cursor was closed (`SQLCloseCursor` or
   `SQLFreeStmt(SQL_CLOSE)`). This precedes `SQL_DESC_COUNT`: a never-executed
   statement reports `HY010` even for the count.
4. **`SQL_DESC_COUNT`** short-circuits: writes the IRD record count to
   `NumericAttributePtr` (when non-null) and returns `SQL_SUCCESS`. It ignores
   `ColumnNumber`, `CharacterAttributePtr`, `BufferLength`, and
   `StringLengthPtr`, and precedes the `07005`/`07009`/`HY091`/`HY090` checks.
   A prepared or executed non-query reports 0.
5. **`07005`**: a successful prepared/executed non-query (`count == 0`) for any
   field other than `SQL_DESC_COUNT`, checked before the column index, so any
   `ColumnNumber` (including one past the end) is `07005`.
6. **`07009`**: `ColumnNumber == 0` (bookmarks off) or `ColumnNumber` greater
   than the IRD record count, checked before the field and buffer-length checks.
7. **`HY091`**: a `FieldIdentifier` that is neither a numeric nor a character
   field of the IRD record, checked before `HY090`.
8. **`HY090`** (character fields only): negative or odd `BufferLength`, after
   the field is resolved, before any output is written.
9. Write the numeric or character output as decided above; post `01004` on
   `SQL_SUCCESS_WITH_INFO`.

Null pointers: `CharacterAttributePtr`, `StringLengthPtr`, and
`NumericAttributePtr` are each independently optional and guarded, never
dereferenced when null. There is no `HY009`.

### 5. SQLSTATEs this slice can produce

- **Produced by `SQLColAttributeW`:** `HY010`, `07005`, `07009`, `HY091`,
  `HY090`, and `01004` (`SQL_SUCCESS_WITH_INFO` truncation).
- **Return code only:** `SQL_INVALID_HANDLE` (null, wrong-type, stale/freed, or
  disconnected statement), with no diagnostic.
- **Inherited-only, not reachable in normal execution:** `HY000` from the
  generic `guard_with_handle` panic wrapper only.
- **Not produced:** `01000`, `HY001`, `HY008`, `HY013`, `HY117`, `HYC00`,
  `HYT01`, `IM001`, `IM017`, `IM018`, and `SQL_STILL_EXECUTING`. The function is
  host-local (no IPC, so no transport state), has no async or cancel path, has
  no suspended-transaction state, and supports every reference field (so no
  `HYC00`); `HY001`/`HY013` have no injection point in this tier.
- The reference's "any SQLSTATE that can be returned by SQLPrepare or
  SQLExecute" note does not apply: the host installs the prepared IRD from the
  prepare reply and never re-evaluates the statement at attribute time.

## Field identifiers in scope

Character (`CharacterAttributePtr`): `SQL_DESC_NAME` (1011),
`SQL_DESC_LABEL` (18), `SQL_DESC_TYPE_NAME` (14), `SQL_DESC_TABLE_NAME` (15),
`SQL_DESC_BASE_COLUMN_NAME` (22), `SQL_DESC_BASE_TABLE_NAME` (23),
`SQL_DESC_SCHEMA_NAME` (16), `SQL_DESC_CATALOG_NAME` (17),
`SQL_DESC_LITERAL_PREFIX` (27), `SQL_DESC_LITERAL_SUFFIX` (28),
`SQL_DESC_LOCAL_TYPE_NAME` (29).

Numeric (`NumericAttributePtr`): `SQL_DESC_CONCISE_TYPE` (2),
`SQL_DESC_TYPE` (1002), `SQL_DESC_NULLABLE` (1008), `SQL_DESC_PRECISION` (1005),
`SQL_COLUMN_PRECISION` (4), `SQL_DESC_SCALE` (1006), `SQL_COLUMN_SCALE` (5),
`SQL_DESC_LENGTH` (1003), `SQL_COLUMN_LENGTH` (3), `SQL_DESC_OCTET_LENGTH`
(1013), `SQL_DESC_DISPLAY_SIZE` (6), `SQL_DESC_UNSIGNED` (8),
`SQL_DESC_UPDATABLE` (10), `SQL_DESC_SEARCHABLE` (13),
`SQL_DESC_CASE_SENSITIVE` (12), `SQL_DESC_AUTO_UNIQUE_VALUE` (11),
`SQL_DESC_NUM_PREC_RADIX` (32), `SQL_DESC_FIXED_PREC_SCALE` (9),
`SQL_DESC_UNNAMED` (1012), and the `SQL_DESC_COUNT` (1001) header field.

`SQL_DESC_COUNT` is read before the record is selected and is the only field
that ignores `ColumnNumber`.

## Host behavior contract

The ANSI host (`sdk/src/odbc/ffi/statement/fetch.rs::SQLColAttribute`) supplies
the field values via `DescriptorRecord::numeric_attribute` and
`DescriptorRecord::character_attribute` (`sdk/src/odbc/descriptor/record.rs`);
the wide form reuses both lookups unchanged and swaps only the character write.
The derived values below are the fallback when the wire `Column.detail` field
is absent (the phase-1 capture); when a `detail` field is present and valid,
the IRD reports the supplied value verbatim instead (ADR 0033 / Phase 10
Slice 1, `docs/test-specs/phase-10/column-detail-metadata.md` Part 3). The
fallback values are:

- INTEGER column 1 of `select customer_id, name from customers order by
  customer_id`: CONCISE_TYPE 4, TYPE 4, NULLABLE 0, PRECISION 10,
  COLUMN_PRECISION 10, SCALE 0, COLUMN_SCALE 0, LENGTH 10, COLUMN_LENGTH 4,
  OCTET_LENGTH 4, DISPLAY_SIZE 11, UNSIGNED 0, UPDATABLE 2, SEARCHABLE 2,
  CASE_SENSITIVE 0, AUTO_UNIQUE_VALUE 0, NUM_PREC_RADIX 10, FIXED_PREC_SCALE 0,
  UNNAMED 0; NAME/LABEL `customer_id`, TYPE_NAME/LOCAL_TYPE_NAME `int`, the five
  source-name fields empty, LITERAL_PREFIX/SUFFIX empty.
- WVARCHAR(64) column 2 (`name`): CONCISE_TYPE -9, PRECISION 64, LENGTH 64,
  COLUMN_LENGTH 128, OCTET_LENGTH 128, DISPLAY_SIZE 64, UNSIGNED 1,
  SEARCHABLE 3, NUM_PREC_RADIX 0; NAME/LABEL `name`, TYPE_NAME `nvarchar`,
  LITERAL_PREFIX `N'`, LITERAL_SUFFIX `'`.
- Prepared `select credit_limit from customers order by customer_id`:
  CONCISE_TYPE 3, TYPE 3, PRECISION 10, SCALE 2, LENGTH 10, OCTET_LENGTH 12;
  NAME `credit_limit`.
- The two-column select has `SQL_DESC_COUNT` 2; the prepared one-column select
  has 1; a successful non-query has 0.

The existing `write_wide_output_string` (`sdk/src/odbc/ffi/strings.rs`)
interprets its `buffer_length` as `SQLWCHAR` units. `SQLColAttributeW` needs a
**byte-counted** character write (capacity `BufferLength / 2 - 1` units after
the negative/odd checks), so the coder adds a wide byte-counted writer or
converts the byte length to units at the boundary. The existing unit-counted
helper must not change: `SQLDescribeColW` and `SQLGetDiagRecW` depend on it.

## Scenarios

No `ScenarioDefinition` is added: the function is host-local, the sidecar sees
no request, and no SQL Server capture exists for the wide entrypoint. Each row
is a host/ABI test scenario, classified for replay. All rows are exercised in
`sdk/abi-tests/tests/statement.rs::col_attribute_w_through_the_dll`.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `col_attribute_w_before_execute` | A statement neither prepared nor executed is `HY010`, including for `SQL_DESC_COUNT`. | none / portable | ABI 1 |
| `col_attribute_w_numeric_core` | The INTEGER and WVARCHAR columns expose the captured numeric core and informational fields. | none / portable | ABI 2 |
| `col_attribute_w_count_ignores_column_and_buffer` | `SQL_DESC_COUNT` with column 99, `BufferLength` -1, and a null character pointer reports 2. | none / portable | ABI 3 |
| `col_attribute_w_name_units` | `SQL_DESC_NAME` reports 22 bytes and the 11 UTF-16 units; ANSI reports 11 bytes. | none / portable | ABI 4 |
| `col_attribute_w_character_fields` | TYPE_NAME, LITERAL_PREFIX/SUFFIX, and the empty source names are byte-length reported. | none / portable | ABI 5 |
| `col_attribute_w_prepared_decimal` | A prepared DECIMAL IRD reports its numeric fields and `SQL_DESC_COUNT` 1. | none / portable | ABI 6 |
| `col_attribute_w_truncation` | `BufferLength` 6 on `customer_id` copies `cu` + NUL, reports 22, and warns `01004`. | none / portable | ABI 7 |
| `col_attribute_w_truncation_boundary` | 22 bytes (equal to the text) truncates to 10 units and warns; 24 bytes fits and succeeds, clearing `01004`. | none / portable | ABI 8 |
| `col_attribute_w_zero_buffer_length` | `BufferLength` 0 leaves the buffer untouched, reports 22, and returns `SQL_SUCCESS`. | none / portable | ABI 9 |
| `col_attribute_w_negative_buffer_length` | `BufferLength` -2 on a character field is `HY090` with no output written. | none / portable | ABI 10 |
| `col_attribute_w_odd_buffer_length` | The even-byte contract: `BufferLength` 7 is `HY090` with no output written. | none / portable | ABI 11 |
| `col_attribute_w_numeric_ignores_character_args` | A numeric field with `BufferLength` -2 and a null character pointer succeeds and writes the value. | none / portable | ABI 12 |
| `col_attribute_w_invalid_field` | Field 9999 is `HY091`, before `HY090`. | none / portable | ABI 13 |
| `col_attribute_w_index_precedes_field_and_length` | Column 3 is `07009` before `HY091`/`HY090`; column 0 is `07009`. | none / portable | ABI 14 |
| `col_attribute_w_after_non_query` | A non-query reports `SQL_DESC_COUNT` 0 and `07005` for every other field, before the index check. | none / portable | ABI 15 |
| `col_attribute_w_null_outputs` | Null `StringLengthPtr`, null `CharacterAttributePtr`, and null `NumericAttributePtr` are tolerated. | none / portable | ABI 16 |
| `col_attribute_w_after_close_cursor` | After `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`, the call is `HY010`. | none / portable | ABI 17 |
| `col_attribute_w_invalid_handle` | Null STMT, a DBC passed as the handle, a freed STMT, and a post-disconnect STMT are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 18 |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

"Output" is the wide buffer state after the call; lengths are bytes. The
two-column query is `select customer_id, name from customers order by
customer_id`; the prepared query is `select credit_limit from customers order by
customer_id`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLColAttributeW` | neither prepared nor executed (any field, including COUNT) | `SQL_ERROR` | `HY010` | nothing written |
| `SQLColAttributeW` | INTEGER column 1, numeric core | `SQL_SUCCESS` | — | CONCISE_TYPE 4, TYPE 4, NULLABLE 0, PRECISION 10, COLUMN_PRECISION 10, SCALE 0, LENGTH 10, COLUMN_LENGTH 4, OCTET_LENGTH 4, DISPLAY_SIZE 11 |
| `SQLColAttributeW` | INTEGER column 1, informational numeric | `SQL_SUCCESS` | — | UNSIGNED 0, UPDATABLE 2, SEARCHABLE 2, CASE_SENSITIVE 0, AUTO_UNIQUE_VALUE 0, NUM_PREC_RADIX 10, FIXED_PREC_SCALE 0, UNNAMED 0 |
| `SQLColAttributeW` | WVARCHAR column 2, numeric | `SQL_SUCCESS` | — | CONCISE_TYPE -9, PRECISION 64, LENGTH 64, COLUMN_LENGTH 128, OCTET_LENGTH 128, DISPLAY_SIZE 64, UNSIGNED 1, SEARCHABLE 3, NUM_PREC_RADIX 0 |
| `SQLColAttributeW` | COUNT, column 99, `BufferLength` -1, null char buffer | `SQL_SUCCESS` | — | 2; character args untouched |
| `SQLColAttributeW` | NAME column 1, `BufferLength` 64 | `SQL_SUCCESS` | — | `customer_id` + NUL (12 units); length **22** |
| `SQLColAttributeW` | ANSI `SQLColAttribute` NAME column 1 | `SQL_SUCCESS` | — | `customer_id` + NUL; length **11** |
| `SQLColAttributeW` | TYPE_NAME column 1 | `SQL_SUCCESS` | — | `int` + NUL (4 units); length 6 |
| `SQLColAttributeW` | TYPE_NAME column 2 | `SQL_SUCCESS` | — | `nvarchar` + NUL (9 units); length 16 |
| `SQLColAttributeW` | LITERAL_PREFIX column 2 | `SQL_SUCCESS` | — | `N'` + NUL (3 units); length 4 |
| `SQLColAttributeW` | LITERAL_SUFFIX column 2 | `SQL_SUCCESS` | — | `'` + NUL (2 units); length 2 |
| `SQLColAttributeW` | TABLE_NAME / BASE_COLUMN_NAME / BASE_TABLE_NAME / SCHEMA_NAME / CATALOG_NAME | `SQL_SUCCESS` | — | NUL unit only; length 0 |
| `SQLColAttributeW` | prepared DECIMAL, column 1 numeric | `SQL_SUCCESS` | — | CONCISE_TYPE 3, TYPE 3, PRECISION 10, SCALE 2, LENGTH 10, OCTET_LENGTH 12 |
| `SQLColAttributeW` | prepared DECIMAL, COUNT, column 99 | `SQL_SUCCESS` | — | 1 |
| `SQLColAttributeW` | NAME column 1, `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | `01004` | `cu` + NUL (3 units); length 22 |
| `SQLColAttributeW` | NAME column 1, `BufferLength` 22 | `SQL_SUCCESS_WITH_INFO` | `01004` | `customer_i` + NUL (11 units); length 22 |
| `SQLColAttributeW` | NAME column 1, `BufferLength` 24 | `SQL_SUCCESS` | — | `customer_id` + NUL (12 units); length 22; prior `01004` cleared |
| `SQLColAttributeW` | NAME column 1, `BufferLength` 0 | `SQL_SUCCESS` | — | buffer untouched; length 22 |
| `SQLColAttributeW` | NAME column 1, `BufferLength` -2 | `SQL_ERROR` | `HY090` | nothing written (buffer, length untouched) |
| `SQLColAttributeW` | NAME column 1, `BufferLength` 7 (odd) | `SQL_ERROR` | `HY090` | nothing written |
| `SQLColAttributeW` | CONCISE_TYPE column 1, `BufferLength` -2, null char buffer | `SQL_SUCCESS` | — | numeric value written; buffer length ignored |
| `SQLColAttributeW` | field 9999, `BufferLength` -2 | `SQL_ERROR` | `HY091` | nothing written; field check precedes length |
| `SQLColAttributeW` | column 3, field 9999 / column 3, `BufferLength` -2 | `SQL_ERROR` | `07009` | nothing written; index precedes field and length |
| `SQLColAttributeW` | column 0 (bookmarks off) | `SQL_ERROR` | `07009` | nothing written |
| `SQLColAttributeW` | non-query, COUNT column 99 | `SQL_SUCCESS` | — | 0 |
| `SQLColAttributeW` | non-query, CONCISE_TYPE column 1 or column 3 | `SQL_ERROR` | `07005` | nothing written; non-query precedes index |
| `SQLColAttributeW` | NAME, null `StringLengthPtr` | `SQL_SUCCESS` | — | text + NUL written |
| `SQLColAttributeW` | NAME, null `CharacterAttributePtr`, `BufferLength` 64 | `SQL_SUCCESS` | — | no text; length 22 |
| `SQLColAttributeW` | CONCISE_TYPE, null `NumericAttributePtr` | `SQL_SUCCESS` | — | nothing written |
| `SQLColAttributeW` | after `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)` | `SQL_ERROR` | `HY010` | nothing written |
| `SQLColAttributeW` | null / wrong-type / freed / post-disconnect handle | `SQL_INVALID_HANDLE` | — | nothing written |

## Test plan

### `sdk/abi-tests/tests/statement.rs::col_attribute_w_through_the_dll`

Mirror `describe_col_w_through_the_dll` (line 873) and
`col_attribute_through_the_dll` (line 1667): the same `CONFIG_ENV_LOCK`,
temporary `driver.properties`, `mock_sidecar_path()`, `library()`, and cleanup.
Add:

- Resolve `b"SQLColAttributeW\0"`. The existing `ColAttributeFn` (line 103) is
  already the right signature: `(SqlHandle, u16, u16, *mut c_void, i16,
  *mut i16, *mut isize) -> SqlReturn`. No new type is needed; `CharacterAttributePtr`
  is passed as a `[u16]` buffer cast to `*mut c_void`.
- Reuse `wide(text) -> Vec<u16>` (line 974) and `diagnostic_state` (line 986)
  with the ANSI `GetDiagRecFn` for `01004`/`HY090`/`HY091`/`07009`/`07005`/`HY010`.
- Add the missing `SQL_DESC_*` constants used (`SQL_DESC_LABEL` 18,
  `SQL_DESC_TYPE_NAME` 14, `SQL_DESC_TABLE_NAME` 15, `SQL_DESC_LITERAL_PREFIX`
  27, `SQL_DESC_LITERAL_SUFFIX` 28); only 2/1001/1011 exist today
  (`common/mod.rs`, line 496).
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `DriverConnectFn`, `DisconnectFn`, `ExecDirectFn`, `PrepareFn`,
  `CloseCursorFn`, `FreeStmtFn`, and ANSI `ColAttributeFn`. No `MOCK_SIDECAR_*`
  mode or report file is needed because this path sends no request.

Setup: allocate the ENV, set `SQL_ATTR_ODBC_VERSION` to 3, allocate the DBC,
`SQLDriverConnect` with `DSN=mock`, and allocate one STMT. Use a `[0xABCDu16; 64]`
name buffer, `sentinel: i16 = -12345`, and sentinel-filled numeric cells so "not
written" is observable. Assertions, in this order:

1. Before any execute: `CONCISE_TYPE` and `COUNT` -> `SQL_ERROR`,
   `diagnostic_state` `HY010`.
2. Execute the two-column query with ANSI `SQLExecDirect` and `SQL_NTS` ->
   `SQL_SUCCESS`. Numeric core of column 1 -> `SQL_SUCCESS`; assert the values
   in the expected-outcomes table (CONCISE_TYPE/TYPE/NULLABLE/PRECISION/
   COLUMN_PRECISION/SCALE/LENGTH/COLUMN_LENGTH/OCTET_LENGTH/DISPLAY_SIZE) and
   the informational set (UNSIGNED/UPDATABLE/SEARCHABLE/CASE_SENSITIVE/
   AUTO_UNIQUE_VALUE/NUM_PREC_RADIX/FIXED_PREC_SCALE/UNNAMED). Column 2 ->
   `-9`, 64, 64, 128, 128, 64, 1, 3, 0.
3. `SQL_DESC_COUNT` with column 99, `BufferLength` -1, and a null character
   pointer -> `SQL_SUCCESS`, value 2; with a null `NumericAttributePtr` ->
   `SQL_SUCCESS` and no dereference.
4. `SQL_DESC_NAME` column 1 with `BufferLength` 64 -> `SQL_SUCCESS`, units 0..11
   equal `"customer_id".encode_utf16()` + NUL, `StringLengthPtr == 22` (not 11).
   ANSI `SQLColAttribute` on the same column -> the same text and
   `StringLengthPtr == 11`, proving the unit difference.
5. Character fields: `TYPE_NAME` column 1 (`int`, length 6), `TYPE_NAME` column 2
   (`nvarchar`, length 16), `LITERAL_PREFIX` column 2 (`N'`, length 4),
   `LITERAL_SUFFIX` column 2 (`'`, length 2), and each source-name field (empty,
   length 0, buffer unit 0 NUL).
6. Close the cursor (`SQLCloseCursor` -> `SQL_SUCCESS`), `SQLPrepare` the
   credit-limit query with ANSI `SQL_NTS` -> `SQL_SUCCESS`. Column 1:
   CONCISE_TYPE 3, TYPE 3, PRECISION 10, SCALE 2, LENGTH 10, OCTET_LENGTH 12;
   `COUNT` with column 99 -> 1; NAME -> `credit_limit` + NUL, length 24.
7. Re-execute the two-column query. `NAME` column 1 with `BufferLength` 6 ->
   `SQL_SUCCESS_WITH_INFO`, units `c`,`u`,NUL in cells 0..2, `StringLengthPtr`
   22, `diagnostic_state` `01004`.
8. `BufferLength` 22 -> `SQL_SUCCESS_WITH_INFO`, `customer_i` + NUL (11 units),
   length 22, `01004`. Then `BufferLength` 24 -> `SQL_SUCCESS`, `customer_id` +
   NUL, length 22; ANSI `SQLGetDiagRec(SQL_HANDLE_STMT, stmt, 1, ...)` is now
   `SQL_NO_DATA`.
9. `BufferLength` 0 with the buffer pre-filled with `0xABCD` -> `SQL_SUCCESS`,
   buffer unchanged, length 22, no diagnostic.
10. `BufferLength` -2 with sentinel outputs -> `SQL_ERROR`, `HY090`, buffer and
    `StringLengthPtr` still sentinels.
11. `BufferLength` 7 (odd) -> `SQL_ERROR`, `HY090`, nothing written.
12. `CONCISE_TYPE` column 1 with `BufferLength` -2 and a null character pointer
    -> `SQL_SUCCESS`, value 4 (the character arguments are ignored).
13. Field 9999 with `BufferLength` -2 -> `SQL_ERROR`, `HY091` (field before
    length).
14. Column 3 with field 9999 -> `SQL_ERROR`, `07009`; column 3 with
    `BufferLength` -2 -> `SQL_ERROR`, `07009`; column 0 -> `SQL_ERROR`, `07009`.
15. Execute `set nocount on` -> `SQL_SUCCESS`. `COUNT` with column 99 ->
    `SQL_SUCCESS`, 0. `CONCISE_TYPE` column 1 -> `SQL_ERROR`, `07005`;
    `CONCISE_TYPE` column 3 -> `SQL_ERROR`, `07005`.
16. Null outputs: `NAME` with null `StringLengthPtr` -> `SQL_SUCCESS` and text
    written; `NAME` with null `CharacterAttributePtr` and `BufferLength` 64 ->
    `SQL_SUCCESS`, length 22, no text; `CONCISE_TYPE` with null
    `NumericAttributePtr` -> `SQL_SUCCESS`.
17. `SQLCloseCursor` on the executed statement -> describe -> `SQL_ERROR`,
    `HY010`. Re-execute, `SQLFreeStmt(SQL_CLOSE)` -> describe -> `SQL_ERROR`,
    `HY010`.
18. Null STMT -> `SQL_INVALID_HANDLE`; `SQLColAttributeW(dbc, ...)` (DBC as a
    statement handle) -> `SQL_INVALID_HANDLE`; allocate a second STMT, free it,
    call -> `SQL_INVALID_HANDLE`; then `SQLDisconnect` and call on the live
    first STMT -> `SQL_INVALID_HANDLE`.

Cleanup: after `SQLDisconnect` the live statement is already invalid, so free
only the DBC and ENV under the lock, and remove `FLEX_ODBC_CONFIG`.

### Unit tests

`write_wide_output_string` is unit-counted and already covered by
`strings.rs::wide_*`; it must not change. The byte-counted character write this
entrypoint needs has no unit test today. The ABI test covers every ASCII case
above. Pair-safe truncation cannot be staged through the mock (golden column
names are ASCII), so the coder adds focused unit coverage for the byte-counted
writer: an even buffer truncates to whole units plus a 2-byte NUL and warns; an
odd/negative byte length is rejected before writing; and a cut inside a
surrogate pair backs off one unit. The helper's name and shape are the coder's
choice; the behavior above is the contract.

### ANSI tests this spec mirrors

- `test-harness/tests/statement_col_attribute.rs::statement_col_attribute` (the
  full validation order, `HY010`/`07005`/`07009`/`HY090`/`HY091`, null buffer
  and null outputs, truncation).
- `sdk/abi-tests/tests/statement.rs::col_attribute_through_the_dll` (the same
  assertions through the DLL; ANSI length 11).
- `sdk/src/odbc/descriptor.rs` unit tests
  (`integer_attributes_match_the_capture`, `varchar_is_unsigned_and_searchable`,
  `wide_character_octet_length_doubles_and_prefix_is_n`,
  `decimal_includes_sign_and_decimal_point_in_octet_and_display`,
  `nullable_and_unnamed_follow_the_column`,
  `unknown_field_identifiers_have_no_value`) for the derived values.
- Captured replay scenarios (unchanged): `col_attribute_core_integer`,
  `col_attribute_info_integer`, `col_attribute_character_integer`,
  `col_attribute_core_varchar`, `col_attribute_core_wvarchar`,
  `col_attribute_core_decimal`, `col_attribute_core_timestamp`,
  `col_attribute_core_bit`, `col_attribute_core_double`,
  `col_attribute_nullable`, `col_attribute_count_after_non_query`,
  `col_attribute_after_non_query`, `col_attribute_before_execute`,
  `col_attribute_after_close_cursor`, `col_attribute_after_free_stmt_close`,
  `col_attribute_column_zero`, `col_attribute_column_out_of_range`,
  `col_attribute_invalid_field`, `col_attribute_after_disconnect`,
  `col_attribute_null_handle` (`dm`), `col_attribute_after_free_stmt_drop` (`dm`),
  `col_attribute_name_truncated`, `col_attribute_null_character_buffer`,
  `col_attribute_count_ignores_column`.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLColAttribute` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `col_attribute_*` scenario keeps its outcome: the flex/portable
  ones replay green, `col_attribute_null_handle` and
  `col_attribute_after_free_stmt_drop` stay `dm`/never replayed, and
  `col_attribute_name_truncated` keeps `SQL_SUCCESS_WITH_INFO`/`01004`.
  `SQLColAttributeW` does not touch the capture or the host result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute` and `connect_empty_connection_string` are
  unchanged.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  widened text units, the **byte** `StringLengthPtr`, the `SQLLEN` numeric
  values, and untouched sentinels; `diagnostic_state` for the posted SQLSTATE.
  No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLColAttributeW"` beside
  `"SQLColAttribute"`. `sdk/abi-tests/tests/export_table.rs` compares the
  actual DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add the constants listed
  above and `col_attribute_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 42 exports" -> "the 43 exports"
  (line 1); add a `SQLColAttributeW` row beside `SQLColAttribute` (line 50) with
  UTF-16LE `CharacterAttributePtr`, **byte-counted even** `BufferLength` and
  byte `StringLengthPtr` (22 for `customer_id`), numeric fields ignoring the
  character arguments, pair-safe truncation with `SQL_SUCCESS_WITH_INFO`/`01004`,
  `HY010`/`07005`/`07009`/`HY091`/`HY090`, and null guards; reference-derived,
  ABI `col_attribute_w_through_the_dll`, unit coverage for the byte-counted
  writer. Extend the no-capture note (lines 93-94) from six to seven wide
  entrypoints and name `SQLColAttributeW`; state that its units differ from
  `SQLDescribeColW`.
- `docs/handoff.md`: "42 exports" -> 43 (line 29); add `SQLColAttributeW` to the
  entrypoint and wide lists (lines 30-32, 38-39); change "six Phase 5 wide
  entrypoints" to seven. The replay counts (213 passed, 3 pending, 0 failed) are
  unchanged.
- `DEVELOPMENT.md`: "the 42 exports" -> 43 (line 175); the ABI test row
  `25` -> `26` (line 144).
- `docs/archive/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLColAttributeW` to
  the landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLColAttributeW` to the `statement` re-export
  list (line 33).
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-144) to "43 exported
  symbols over 36 supported ids (the seven W symbols share ids 6, 7, 8, 11, 19,
  41, and 1011)". `SQL_API_SQLCOLATTRIBUTE` (6) is already supported
  (`functions.rs:84`), so the bitmap and the individual answers do not change.
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLCOLATTRIBUTE` (6)
  covers both the ANSI and wide symbols.
- `sdk/src/odbc/ffi/statement.rs`: add `SQLColAttributeW` beside the ANSI
  entrypoint under `guard_with_handle`; reuse `stmt.ird`,
  `numeric_attribute`/`character_attribute`, and `narrow`; implement the
  reference order where a non-COUNT numeric field ignores the character
  arguments and the negative/odd `BufferLength` checks apply only to character
  fields; write UTF-16LE with a byte-counted capacity and post `01004` on
  `SQL_SUCCESS_WITH_INFO`. No protocol change.
- `.claude/rules/odbc-behavior.md` (outside this spec's edit scope): the
  `SQLColAttribute` paragraph still ends "The wide entrypoint is Phase 5." and
  the file counts six wide entrypoints. The count/wide-list/paragraph update
  belongs with this change; route it through the architect if the coder does not
  own that file.

## Conflicts / pending

- **Reference vs reference: the Unicode page's general rule vs this function's
  explicit W rule.** The Unicode page says length arguments are
  count-of-characters; the `SQLColAttribute` page says `StringLengthPtr` is
  bytes and the W form's `BufferLength` must be even, and the Unicode page's own
  non-string-transfer-size exception applies. The specific function page wins;
  the wide form counts bytes. This is a documented property of the reference,
  not a capture conflict.
- **The wide units differ from `SQLDescribeColW`.** The `SQLDescribeCol` page has
  no even-number sentence and says "in characters"; the two wide specs therefore
  deliberately disagree (22 bytes here, 11 units there). Do not "fix" one to
  match the other.
- **ANSI/wide divergence for a numeric field with a negative `BufferLength`.**
  The reference says the field is ignored for numeric output. The landed ANSI
  host checks `buffer_length < 0` before its numeric branch, so ANSI returns
  `HY090` there; no capture pins that. The wide form follows the reference
  (numeric succeeds, character arguments ignored). This spec does not change the
  ANSI entrypoint; if the architect wants the host surfaces aligned, that is a
  separate ANSI change with its own fixture.
- **Odd `BufferLength` is not assigned a SQLSTATE by the reference.** The host
  rejects it with `HY090` (see residual 1); the ABI test pins that. No capture is
  affected.
- **No SQL Server capture exists** for `SQLColAttributeW`, so the ANSI
  `col_attribute_*` captures are the only oracle and they are unchanged.
- `SQL_STILL_EXECUTING`, `HY008`, `HYC00`, `HY117`, `HYT01`, `IM001`, `IM017`,
  and `IM018` are unreachable in this host-local, non-async slice and are not
  tested. The reference's "any SQLSTATE that can be returned by SQLPrepare or
  SQLExecute" note does not apply.

## Residual open questions

1. **Odd/negative `BufferLength` policy.** The reference makes evenness an
   application obligation and assigns no state; the ANSI `HY090` row covers only
   "less than 0 but not equal to SQL_NTS". This spec requires `HY090` for every
   negative value (including `SQL_NTS`, mirroring the ANSI host) and for an odd
   value on a character field, with nothing written. The alternative — clamp an
   odd value down to the largest even byte count — is not adopted because it
   invents a truncation result with no reference basis. If the architect prefers
   leniency, that is a fixture change before implementation.
2. **Reported-length saturation.** A character value above `SQLSMALLINT::MAX`
   bytes (65,534 units) cannot be staged through the mock; the cap stays
   inherited helper behavior, not an ABI scenario.
3. **Non-ASCII column names cannot be staged through the mock.** `known_result`
   returns the golden columns' fixed ASCII names, so exact non-ASCII code points
   and pair-safe truncation remain unit coverage; the ABI test asserts byte
   counts and ASCII text.
