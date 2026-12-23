# SQLGetDiagFieldW (Phase 5)

## Reference

- [SQLGetDiagField function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17)
  (fetched 2026-12-04; this is the source of the digest, including the W-form
  `BufferLength` sentence and the absence of a SQLSTATE table)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (count-of-characters vs octet lengths; names `SQLGetDiagField` among the
  functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLINTEGER`,
  `SQLRETURN`, and the `SQL_DIAG_*` identifier values.

The [Unicode Drivers](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-drivers?view=sql-server-ver17)
page was also consulted; it states the Unicode driver contract but carries no
`SQLCHAR *` -> `SQLWCHAR *` mapping sentence, so it is not the citation for the
pointer type. That decision rests on the function page's own W-form sentence
(see "Resolved decisions", item 2).

This is a **reference-derived spec**. There is no SQL Server capture for the
wide entrypoint, no `diag_field_*` (or any `SQLGetDiagField`) baseline scenario
exists, and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedents are
`docs/test-specs/phase-5/sql-get-diag-rec-w.md` (the same diagnostic sink, wide
output, no self-posted record) and `docs/test-specs/phase-5/sql-col-attribute-w.md`
(the byte-counted wide buffer). The test of record is the direct-FFI ABI test
`get_diag_field_w_through_the_dll`; the capture-based replay set is unchanged.

> **Later supersession (Phase 10 Part 6).** SQLSTATE sanitization (D2), rank
> ordering/eviction and `SQL_ERROR` preservation (D4), the message prefix
> `[Flex Connect][flex-odbc]` / `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]`
> (D6), and whole-character ANSI diagnostic truncation are specified by
> `docs/test-specs/phase-10/diagnostic-completeness.md`; where this spec
> restates message text or truncation rules, that spec governs.

The target is `SQLGetDiagFieldW` only. The ANSI `SQLGetDiagField` is landed
(`sdk/src/odbc/ffi/diagnostics.rs`, line 113, with only a unit test today) and
is the behavioral template. Diagnostics are host-local per-handle records
(`sdk/src/odbc/diag.rs`); the wide form reads the same `DiagRecord`s and changes
the boundary: `SQL_DIAG_SQLSTATE` and `SQL_DIAG_MESSAGE_TEXT` are UTF-16LE, and
**`BufferLength` and `StringLengthPtr` are byte counts**, not `SQLWCHAR` units
(see "Resolved decisions"). No protocol frame is added and the sidecar is
unaware of the width.

This spec is also the frozen contract for architecture finding F2
(`SQL_DIAG_RETURNCODE` after a truncation warning). The six host sites that post
`01004` must record `SQL_SUCCESS_WITH_INFO` as the handle's last return code, so
a `SQL_DIAG_RETURNCODE` header read then answers `SQL_SUCCESS_WITH_INFO`, not
`SQL_ERROR`. See Resolved decision 11 and "F2: `SQL_DIAG_RETURNCODE` after
truncation warnings" in the test plan.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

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

The wide form `SQLGetDiagFieldW` keeps this signature; `DiagInfoPtr` is
`SQLPOINTER`, and the pointed-to type is chosen by `DiagIdentifier` (see
"Resolved decisions", item 2).

### Arguments

*HandleType* [Input] A handle type identifier that describes the type of handle
for which diagnostics are required. Must be one of the following:

- SQL\_HANDLE\_DBC
- SQL\_HANDLE\_DBC\_INFO\_TOKEN
- SQL\_HANDLE\_DESC
- SQL\_HANDLE\_ENV
- SQL\_HANDLE\_STMT

SQL\_HANDLE\_DBC\_INFO\_TOKEN handle is used only by the Driver Manager and
driver. Applications should not use this handle type. For more information
about SQL\_HANDLE\_DBC\_INFO\_TOKEN, see [Developing Connection-Pool Awareness
in an ODBC Driver](../develop-driver/developing-connection-pool-awareness-in-an-odbc-driver).

*Handle* [Input] A handle for the diagnostic data structure, of the type
indicated by *HandleType*. If *HandleType* is SQL\_HANDLE\_ENV, *Handle* can be
either a shared or an unshared environment handle.

*RecNumber* [Input] Indicates the status record from which the application
seeks information. Status records are numbered from 1. If the *DiagIdentifier*
argument indicates any field of the diagnostics header, *RecNumber* is ignored.
If not, it should be more than 0.

*DiagIdentifier* [Input] Indicates the field of the diagnostic whose value is
to be returned. For more information, see the "*DiagIdentifier* Argument"
section in "Comments."

*DiagInfoPtr* [Output] Pointer to a buffer in which to return the diagnostic
information. The data type depends on the value of *DiagIdentifier*. If
*DiagInfoPtr* is an integer type, applications should use a buffer of SQLULEN
and initialize the value to 0 before calling this function, as some drivers may
only write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit
unchanged.

If *DiagInfoPtr* is NULL, *StringLengthPtr* will still return the total number
of bytes (excluding the null-termination character for character data)
available to return in the buffer pointed to by *DiagInfoPtr*.

*BufferLength* [Input] If *DiagIdentifier* is an ODBC-defined diagnostic and
*DiagInfoPtr* points to a character string or a binary buffer, this argument
should be the length of \**DiagInfoPtr*. If *DiagIdentifier* is an ODBC-defined
field and \**DiagInfoPtr* is an integer, *BufferLength* is ignored. If the value
in *\*DiagInfoPtr* is a Unicode string (when calling **SQLGetDiagFieldW**), the
*BufferLength* argument must be an even number.

If *DiagIdentifier* is a driver-defined field, the application indicates the
nature of the field to the Driver Manager by setting the *BufferLength* argument.
*BufferLength* can have the following values:

- If *DiagInfoPtr* is a pointer to a character string, *BufferLength* is the
  length of the string or SQL\_NTS.
- If *DiagInfoPtr* is a pointer to a binary buffer, the application places the
  result of the SQL\_LEN\_BINARY\_ATTR(*length*) macro in *BufferLength*. This
  places a negative value in *BufferLength*.
- If *DiagInfoPtr* is a pointer to a value other than a character string or
  binary string, *BufferLength* should have the value SQL\_IS\_POINTER.
- If *\*DiagInfoPtr* contains a fixed-length data type, *BufferLength* is
  SQL\_IS\_INTEGER, SQL\_IS\_UINTEGER, SQL\_IS\_SMALLINT, or
  SQL\_IS\_USMALLINT, as appropriate.

*StringLengthPtr* [Output] Pointer to a buffer in which to return the total
number of bytes (excluding the number of bytes required for the null-termination
character) available to return in \**DiagInfoPtr*, for character data. If the
number of bytes available to return is greater than or equal to *BufferLength*,
the text in \**DiagInfoPtr* is truncated to *BufferLength* minus the length of a
null-termination character.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_INVALID\_HANDLE, or
SQL\_NO\_DATA.

### SQLSTATE

**The function page has no SQLSTATE table.** `SQLGetDiagField` reports its own
outcome through the return values and the Diagnostics section below, not
through a diagnostic record. The page's diagnostics text, verbatim:

### Diagnostics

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

Because the page exposes no SQLSTATE table, this spec assigns **no SQLSTATE**
to any `SQLGetDiagFieldW` outcome of its own: `SQL_ERROR` (record field with
`RecNumber` below 1, negative or odd character `BufferLength`, unsupported
identifier), `SQL_NO_DATA` (past the end), `SQL_INVALID_HANDLE`, and truncation's
`SQL_SUCCESS_WITH_INFO` carry **no diagnostic record** and no `01004`, `HY090`,
`HY091`, or `HYC00`. The states this spec asserts are the *records being read*,
produced by other entrypoints.

### DiagIdentifier Argument

Verbatim:

This argument indicates the identifier of the field required from the
diagnostic data structure. If *RecNumber* is greater than or equal to 1, the
data in the field describes the diagnostic information returned by a function.
If *RecNumber* is 0, the field is in the header of the diagnostic data structure
and therefore contains data pertaining to the function call that returned the
diagnostic information, not to the specific information.

Drivers can define driver-specific header and record fields in the diagnostic
data structure.

An ODBC 3\*.x\* application working with an ODBC 2\*.x\* driver will be able to
call **SQLGetDiagField** only with a *DiagIdentifier* argument of
SQL\_DIAG\_CLASS\_ORIGIN, SQL\_DIAG\_CLASS\_SUBCLASS\_ORIGIN,
SQL\_DIAG\_CONNECTION\_NAME, SQL\_DIAG\_MESSAGE\_TEXT, SQL\_DIAG\_NATIVE,
SQL\_DIAG\_NUMBER, SQL\_DIAG\_RETURNCODE, SQL\_DIAG\_SERVER\_NAME, or
SQL\_DIAG\_SQLSTATE. All other diagnostic fields will return SQL\_ERROR.

### Header Fields

The header fields listed in the following table can be included in the
*DiagIdentifier* argument.

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL\_DIAG\_CURSOR\_ROW\_COUNT | SQLLEN | This field contains the count of rows in the cursor. Its semantics depend on the **SQLGetInfo** information types SQL\_DYNAMIC\_CURSOR\_ATTRIBUTES2, SQL\_FORWARD\_ONLY\_CURSOR\_ATTRIBUTES2, SQL\_KEYSET\_CURSOR\_ATTRIBUTES2, and SQL\_STATIC\_CURSOR\_ATTRIBUTES2, which indicate which row counts are available for each cursor type (in the SQL\_CA2\_CRC\_EXACT and SQL\_CA2\_CRC\_APPROXIMATE bits). The contents of this field are defined only for statement handles and only after **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** has been called. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL\_DIAG\_CURSOR\_ROW\_COUNT on other than a statement handle will return SQL\_ERROR. |
| SQL\_DIAG\_DYNAMIC\_FUNCTION | SQLCHAR \* | This is a string that describes the SQL statement that the underlying function executed. (See "Values of the Dynamic Function fields," later in this section, for specific values.) The contents of this field are defined only for statement handles and only after a call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults**. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL\_DIAG\_DYNAMIC\_FUNCTION on other than a statement handle will return SQL\_ERROR. The value of this field is undefined before a call to **SQLExecute** or **SQLExecDirect**. |
| SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE | SQLINTEGER | This is a numeric code that describes the SQL statement that was executed by the underlying function. (See "Values of the Dynamic Function Fields," later in this section, for specific value.) The contents of this field are defined only for statement handles and only after **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** has been called. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE on other than a statement handle will return SQL\_ERROR. The value of this field is undefined before a call to **SQLExecute** or **SQLExecDirect**. |
| SQL\_DIAG\_NUMBER | SQLINTEGER | The number of status records that are available for the specified handle. |
| SQL\_DIAG\_RETURNCODE | SQLRETURN | Return code returned by the function. For a list of return codes, see [Return Codes](../develop-app/return-codes-odbc). The driver does not have to implement SQL\_DIAG\_RETURNCODE; it is always implemented by the Driver Manager. If no function has yet been called on the *Handle*, SQL\_SUCCESS will be returned for SQL\_DIAG\_RETURNCODE. |
| SQL\_DIAG\_ROW\_COUNT | SQLLEN | The number of rows affected by an insert, delete, or update performed by **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos**. It is driver-defined after a *cursor specification* has been executed. The contents of this field are defined only for statement handles. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL\_DIAG\_ROW\_COUNT on other than a statement handle will return SQL\_ERROR. The data in this field is also returned in the *RowCountPtr* argument of **SQLRowCount**. The data in this field is reset after every nondiagnostic function call, whereas the row count returned by **SQLRowCount** remains the same until the statement is set back to the prepared or allocated state. |

### Record Fields

The record fields listed in the following table can be included in the
*DiagIdentifier* argument.

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL\_DIAG\_CLASS\_ORIGIN | SQLCHAR \* | A string that indicates the document that defines the class portion of the SQLSTATE value in this record. Its value is "ISO 9075" for all SQLSTATEs defined by Open Group and ISO call-level interface. For ODBC-specific SQLSTATEs (all those whose SQLSTATE class is "IM"), its value is "ODBC 3.0". |
| SQL\_DIAG\_COLUMN\_NUMBER | SQLINTEGER | If the SQL\_DIAG\_ROW\_NUMBER field is a valid row number in a rowset or a set of parameters, this field contains the value that represents the column number in the result set or the parameter number in the set of parameters. Result set column numbers always start at 1; if this status record pertains to a bookmark column, the field can be zero. Parameter numbers start at 1. It has the value SQL\_NO\_COLUMN\_NUMBER if the status record is not associated with a column number or parameter number. If the driver cannot determine the column number or parameter number that this record is associated with, this field has the value SQL\_COLUMN\_NUMBER\_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL\_DIAG\_CONNECTION\_NAME | SQLCHAR \* | A string that indicates the name of the connection that the diagnostic record relates to. This field is driver-defined. For diagnostic data structures associated with the environment handle and for diagnostics that do not relate to any connection, this field is a zero-length string. |
| SQL\_DIAG\_MESSAGE\_TEXT | SQLCHAR \* | An informational message on the error or warning. This field is formatted as described in [Diagnostic Messages](../develop-app/diagnostic-messages). There is no maximum length to the diagnostic message text. |
| SQL\_DIAG\_NATIVE | SQLINTEGER | A driver/data source-specific native error code. If there is no native error code, the driver returns 0. |
| SQL\_DIAG\_ROW\_NUMBER | SQLLEN | This field contains the row number in the rowset, or the parameter number in the set of parameters, with which the status record is associated. Row numbers and parameter numbers start with 1. This field has the value SQL\_NO\_ROW\_NUMBER if this status record is not associated with a row number or parameter number. If the driver cannot determine the row number or parameter number that this record is associated with, this field has the value SQL\_ROW\_NUMBER\_UNKNOWN. The contents of this field are defined only for statement handles. |
| SQL\_DIAG\_SERVER\_NAME | SQLCHAR \* | A string that indicates the server name that the diagnostic record relates to. It is the same as the value returned for a call to **SQLGetInfo** with the SQL\_DATA\_SOURCE\_NAME option. For diagnostic data structures associated with the environment handle and for diagnostics that do not relate to any server, this field is a zero-length string. |
| SQL\_DIAG\_SQLSTATE | SQLCHAR \* | A five-character SQLSTATE diagnostic code. For more information, see [SQLSTATEs](../develop-app/sqlstates). |
| SQL\_DIAG\_SUBCLASS\_ORIGIN | SQLCHAR \* | A string with the same format and valid values as SQL\_DIAG\_CLASS\_ORIGIN, that identifies the defining portion of the subclass portion of the SQLSTATE code. The ODBC-specific SQLSTATES for which "ODBC 3.0" is returned include the following: 01S00, 01S01, 01S02, 01S06, 01S07, 07S01, 08S01, 21S01, 21S02, 25S01, 25S02, 25S03, 42S01, 42S02, 42S11, 42S12, 42S21, 42S22, HY095, HY097, HY098, HY099, HY100, HY101, HY105, HY107, HY109, HY110, HY111, HYT00, HYT01, IM001, IM002, IM003, IM004, IM005, IM006, IM007, IM008, IM010, IM011, IM012. |

The Windows SDK `sql.h` values are `SQL_DIAG_RETURNCODE` 1, `SQL_DIAG_NUMBER` 2,
`SQL_DIAG_ROW_COUNT` 3, `SQL_DIAG_SQLSTATE` 4, `SQL_DIAG_NATIVE` 5,
`SQL_DIAG_MESSAGE_TEXT` 6, `SQL_DIAG_DYNAMIC_FUNCTION` 7,
`SQL_DIAG_CLASS_ORIGIN` 8, `SQL_DIAG_SUBCLASS_ORIGIN` 9,
`SQL_DIAG_CONNECTION_NAME` 10, `SQL_DIAG_SERVER_NAME` 11, and
`SQL_DIAG_DYNAMIC_FUNCTION_CODE` 12.

### Comments (governing paragraphs, selected)

Verbatim:

Any ODBC function can post zero or more diagnostic records every time that it
is called, so an application can call **SQLGetDiagField** after any ODBC
function call. There is no limit to the number of diagnostic records that can be
stored at any one time. **SQLGetDiagField** retrieves only the diagnostic
information most recently associated with the diagnostic data structure
specified in the *Handle* argument. If the application calls an ODBC function
other than **SQLGetDiagField** or **SQLGetDiagRec**, any diagnostic information
from a previous call with the same handle is lost.

An application can call **SQLGetDiagField** to return any diagnostic field at
any time, except for SQL\_DIAG\_CURSOR\_ROW\_COUNT or SQL\_DIAG\_ROW\_COUNT,
which will return SQL\_ERROR if *Handle* is not a statement handle. If any other
diagnostic field is undefined, the call to **SQLGetDiagField** will return
SQL\_SUCCESS (provided no other diagnostic is encountered) and an undefined
value is returned for the field.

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

`SQLGetDiagField` is in that page's list of functions that support both Unicode
(W) and ANSI (A) versions. The general rule starts from count-of-characters, but
the function page's specific W-form rule overrides it (see "Resolved decisions",
item 1).

## Resolved decisions

### 1. `BufferLength` and `StringLengthPtr` count **bytes** (not `SQLWCHAR` units)

Decided from the function page, not assumed from `SQLGetDiagRecW`. Exact
wording:

> If the value in *\*DiagInfoPtr* is a Unicode string (when calling
> **SQLGetDiagFieldW**), the *BufferLength* argument must be an even number.

> *StringLengthPtr* [Output] Pointer to a buffer in which to return the total
> number of bytes (excluding the number of bytes required for the
> null-termination character) available to return in \**DiagInfoPtr*, for
> character data. If the number of bytes available to return is greater than or
> equal to *BufferLength*, the text in \**DiagInfoPtr* is truncated to
> *BufferLength* minus the length of a null-termination character.

An even-number requirement is a constraint only for a byte count: a
`SQLWCHAR`-unit count has no reason to be even. `StringLengthPtr` is stated in
bytes, and the null-termination character of a UTF-16 string is one
`SQLWCHAR` = 2 bytes. The general Unicode rule's own exception ("when a length
... could refer to string or nonstring data, the length is described in octet
lengths") also applies: this `BufferLength` is ignored for integer fields and is
a byte length for character fields.

Therefore, for `SQLGetDiagFieldW`:

- `BufferLength` is a **byte** length of the `DiagInfoPtr` buffer and must be
  even (for character fields).
- `StringLengthPtr` is the **byte** count of the untruncated character field,
  excluding the 2-byte NUL. `SQL_DIAG_SQLSTATE` reports **10** (5 units), not 5;
  a 41-unit message reports **82**, not 41.
- Truncation copies at most `BufferLength - 2` bytes of whole `SQLWCHAR` units,
  writes a terminating 2-byte NUL unit, and warns when the text did not fit.
  A 5-unit SQLSTATE needs a **12-byte** buffer to fit; `BufferLength` 10 copies
  four units (`HY09`) and warns.
- A non-BMP character is a surrogate pair: 4 bytes and 2 units.

**This differs from `SQLGetDiagRecW`.** The `SQLGetDiagRec` page says
"Length of the \**MessageText* buffer in characters" and "total number of
characters" and has no even-number sentence, so that function's wide form counts
`SQLWCHAR` units. The two wide diagnostic entrypoints must not share a unit
rule. The byte-counted writer already exists as
`strings.rs::write_wide_output_string_bytes` (added for `SQLColAttributeW`) and
must be reused; `write_wide_output_string` (unit-counted) must not change.

### 2. `DiagInfoPtr` type per identifier, and header vs record

The function page's W-form sentence above establishes that `DiagInfoPtr` holds
a Unicode string in the W form. Combined with the record-fields table, which
types `SQL_DIAG_SQLSTATE` and `SQL_DIAG_MESSAGE_TEXT` as `SQLCHAR *`, and the
Unicode Function Arguments page, which lists `SQLGetDiagField` among the
functions with ANSI and W versions:

| Identifier | Value | Kind | `DiagInfoPtr` in the W form | `BufferLength` |
| --- | --- | --- | --- | --- |
| `SQL_DIAG_RETURNCODE` | 1 | header | `SQLRETURN *` (16-bit) | ignored |
| `SQL_DIAG_NUMBER` | 2 | header | `SQLINTEGER *` (32-bit) | ignored |
| `SQL_DIAG_SQLSTATE` | 4 | record | **`SQLWCHAR *`** | bytes, even |
| `SQL_DIAG_NATIVE` | 5 | record | `SQLINTEGER *` (32-bit) | ignored |
| `SQL_DIAG_MESSAGE_TEXT` | 6 | record | **`SQLWCHAR *`** | bytes, even |

The remaining reference identifiers (`SQL_DIAG_ROW_COUNT` 3,
`SQL_DIAG_DYNAMIC_FUNCTION` 7, `SQL_DIAG_CLASS_ORIGIN` 8,
`SQL_DIAG_SUBCLASS_ORIGIN` 9, `SQL_DIAG_CONNECTION_NAME` 10,
`SQL_DIAG_SERVER_NAME` 11, `SQL_DIAG_DYNAMIC_FUNCTION_CODE` 12, and the
`SQL_DIAG_CURSOR_ROW_COUNT`/`ROW_NUMBER`/`COLUMN_NUMBER` fields) were **not
implemented** by the host when this spec landed. They are now implemented on
both forms by `docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`
(2026-12-21), which also pins the reference's defined-but-undefined rule; the
wide form mirrors ANSI for all of them.

### 3. `RecNumber` rules

- Header fields (`SQL_DIAG_NUMBER`, `SQL_DIAG_RETURNCODE`) **ignore**
  `RecNumber`: 0, a negative value, and a value past the record count all
  succeed and return the header value (verbatim: "If the *DiagIdentifier*
  argument indicates any field of the diagnostics header, *RecNumber* is
  ignored.").
- Record fields (`SQLSTATE`, `NATIVE`, `MESSAGE_TEXT`): `RecNumber < 1` is
  `SQL_ERROR` (verbatim SQL_ERROR condition); a positive `RecNumber` past the
  record count, including any positive number on a handle with no records, is
  `SQL_NO_DATA` (verbatim SQL_NO_DATA sentence). Neither writes output and
  neither posts a record.
- Order: handle validation, then the header short-circuit, then the record
  number check, then the record lookup, then the identifier and buffer checks.

### 4. Null `DiagInfoPtr` with nonzero `BufferLength`

Verbatim: "If *DiagInfoPtr* is NULL, *StringLengthPtr* will still return the
total number of bytes (excluding the null-termination character for character
data) available to return in the buffer pointed to by *DiagInfoPtr*." A null
character-field pointer is therefore **tolerated**: `SQL_SUCCESS`, no text
written, `StringLengthPtr` receives the full byte count (10 for `SQLSTATE`,
2 x units for `MESSAGE_TEXT`). A null pointer is not one of the page's
`SQL_ERROR` conditions.

For an integer field (`NUMBER`, `RETURNCODE`, `NATIVE`), the page gives no rule
and `StringLengthPtr` is described only "for character data"; the ANSI host
returns `SQL_ERROR` and writes nothing. The wide form mirrors ANSI: a null
integer `DiagInfoPtr` is `SQL_ERROR` with nothing written.

**Divergence from the ANSI host:** the ANSI `SQL_DIAG_SQLSTATE` branch returns
`SQL_ERROR` for a null `DiagInfoPtr` with a nonzero `BufferLength`, while its
`SQL_DIAG_MESSAGE_TEXT` branch (via `write_bytes`) succeeds. The wide form
follows the reference for both character fields. ANSI is not changed in this PR
(see "Conflicts / pending").

### 5. `BufferLength` 0, negative, and odd

- `BufferLength == 0` on a character field: no text is written, the buffer is
  untouched, `StringLengthPtr` receives the full byte count, `SQL_SUCCESS`
  (ANSI helper parity; the reference states no return code for an empty
  buffer).
- A negative `BufferLength` on a character field is `SQL_ERROR` (verbatim),
  with **nothing written** (`StringLengthPtr` untouched) and no record.
- An **odd** `BufferLength` on a character field is `SQL_ERROR`, with nothing
  written. The reference makes evenness an application obligation and assigns
  no state; the host rejects the value rather than invent a partial-unit write
  (`write_wide_output_string_bytes` already does this). Unlike
  `SQLColAttributeW`, **no `HY090` is posted**: this page has no SQLSTATE table
  and the ANSI host posts none.
- Integer fields ignore `BufferLength` entirely (verbatim), including a negative
  or odd value.

### 6. Truncation and its return code

When the bytes available are greater than or equal to `BufferLength`,
`SQL_SUCCESS_WITH_INFO` is returned and `StringLengthPtr` holds the full byte
count. **No `01004` record is posted**: the page says SQLGetDiagField "does not
post diagnostic records for itself". The copy is **pair-safe**: a cut between a
high and a low surrogate backs off one unit rather than splitting the pair, and
still warns. `BufferLength == 2` writes only the NUL and warns for non-empty
text.

### 7. Unsupported `DiagIdentifier`

A value that is not a valid `DiagIdentifier` (for example 9999) is `SQL_ERROR`
per the verbatim condition "The *DiagIdentifier* argument was not one of the
valid values." The page assigns **no SQLSTATE** — not `HYC00` and not `HY091` —
and the host posts no diagnostic record. The pre-existing records are left
intact.

### 8. `SQLSTATE` output for a missing or padded state

`SQLGetDiagFieldW` never invents or normalizes a state. For a record field it
widens the record's five stored bytes verbatim (ASCII byte -> `SQLWCHAR` unit),
including any NUL padding from `state_bytes`, and appends a NUL unit at index 5;
it does not use the trimmed `state_str()`. A non-existent record is
`SQL_NO_DATA` with the buffer untouched. The `SQL_DIAG_SQLSTATE` buffer is
therefore a 6-unit/12-byte field when it fits.

### 9. `SQL_DIAG_NATIVE` and `SQL_DIAG_RETURNCODE` values

- `SQL_DIAG_NATIVE` returns the record's stored `SQLINTEGER` unchanged. Every
  record reachable in the ABI tier (host-validation records and mock sidecar
  failures) stores 0; the mock exposes no native-error override.
- `SQL_DIAG_RETURNCODE` is implemented by the host (the reference says the
  Driver Manager normally implements it): it reports the return code of the
  last function on the handle — `SQL_SUCCESS` after a clear, `SQL_ERROR` after
  an error record, `SQL_SUCCESS_WITH_INFO` after a warning record (for example
  `01004`, `01S02`, `01S07`), and `SQL_NO_DATA` after an end-of-result or
  consumed-column return. This matches "return code returned by the function"
  (F14, 2026-12-05, PR #111). The diagnostic read functions themselves do not
  change the code (they post no diagnostic for themselves).

### 10. No self-posted diagnostics

Under every outcome above, `SQLGetDiagFieldW` leaves the handle's existing
records intact: it neither clears nor appends. A subsequent record read still
sees the pre-existing record, and `SQL_DIAG_NUMBER` is unchanged.

### 11. Truncation warnings record `SQL_SUCCESS_WITH_INFO` in `SQL_DIAG_RETURNCODE` (F2)

`DiagSink::set` (`sdk/src/odbc/diag.rs`) replaces the records and records
`last_return_code = SQL_ERROR`; `DiagSink::push` records
`SQL_SUCCESS_WITH_INFO`. A call that returns `SQL_SUCCESS_WITH_INFO` must not
leave the sink's last return code at `SQL_ERROR`: the header field is "Return
code returned by the function" (Header Fields table), and the host implements it
(item 9). Six sites call `set("01004", ...)` after returning
`SQL_SUCCESS_WITH_INFO` and are the defect:

| Source site | Entrypoints |
|---|---|
| `connection.rs` `SQLNativeSql` | `SQLNativeSql` |
| `connection.rs` `SQLNativeSqlW` | `SQLNativeSqlW` |
| `statement.rs` `SQLGetCursorName` | `SQLGetCursorName` |
| `statement.rs` `SQLGetCursorNameW` | `SQLGetCursorNameW` |
| `statement.rs` `get_desc_field` helper | `SQLGetDescField`, `SQLGetDescFieldW` |
| `statement.rs` `get_desc_rec` helper | `SQLGetDescRec`, `SQLGetDescRecW` |

**Contract.** Every truncation warning at those eight entrypoints records
`SQL_SUCCESS_WITH_INFO` in `SQL_DIAG_RETURNCODE`. The planned host fix is a
`DiagSink::set_warning(state, native, message)` that replaces the records but
records `SQL_SUCCESS_WITH_INFO`, used at all six sites. The `01004` record
itself is unchanged (state `01004`, native 0, "String data, right truncated").
A following `SQLGetDiagField`/`SQLGetDiagFieldW` with `DiagIdentifier`
`SQL_DIAG_RETURNCODE` and `RecNumber` 0 returns `SQL_SUCCESS` and writes
`SQL_SUCCESS_WITH_INFO`; the read posts no record (item 10).

The record and return code live on the sink the call posts to: the DBC for
`SQLNativeSql*`, the STMT for `SQLGetCursorName*`, the parent statement for
`SQLGetDescField`/`SQLGetDescFieldW` (an implicit descriptor's diagnostics
route to its statement, matching the existing `HY090` read in that test; a
standalone explicit descriptor keeps its own DESC sink), and the DESC handle for
`SQLGetDescRec`/`SQLGetDescRecW`.

The reference says the Driver Manager normally implements
`SQL_DIAG_RETURNCODE` ("it is always implemented by the Driver Manager"). The
direct-FFI ABI tier calls the DLL without a DM and therefore observes the host
value. This is host-local diagnostics behavior: no sidecar frame, no SQL Server
capture, and no baseline scenario. The existing F14 assertions
(`get_diag_field_w_through_the_dll` step 3b, `col_attribute_through_the_dll`)
already pin the warning-return-code rule for warning-only successes; F2 extends
the same rule to truncation.

### 12. `SQL_DIAG_CLASS_ORIGIN` for class `HY` (ADR 0035)

ADR 0035 decides that `SQL_DIAG_CLASS_ORIGIN` for a SQLSTATE in class `HY`
(including `HYT00`/`HYT01`) is `"ISO 9075"` when the sidecar leaves
`Diagnostic.class_origin` empty: the reference's class-origin rule names only
class `IM` as `"ODBC 3.0"`, and ISO/IEC 9075-3 (SQL/CLI) subclause 5.3.7
defines class `HY` as "CLI-specific condition". The ODBC-specific `HY`
subclasses keep `"ODBC 3.0"` for `SQL_DIAG_SUBCLASS_ORIGIN` (see
`sql-get-diag-field-record-fields.md`). The host currently returns `"ODBC 3.0"`
for class `HY`; the implementation follow-up changes `default_class_origin`
and the unit test. The wide form mirrors ANSI for this field (byte-counted,
item 1); this task is docs-only and does not change `CLASS_ORIGIN` values.

## Host behavior contract

`SQLGetDiagFieldW` mirrors ANSI `SQLGetDiagField`; only the boundary encoding
and unit width change for the two character fields. It reuses `with_diags`, the
five identifier constants, and `write_wide_output_string_bytes`.

Validation and call order:

1. **Handle.** `guard_with_handle` then `with_diags`: a null handle, a stale or
   freed token, or a token whose type does not match `HandleType` is
   `SQL_INVALID_HANDLE`, with no diagnostic. This check precedes `RecNumber`:
   a null handle with `RecNumber` 0 is `SQL_INVALID_HANDLE`, not `SQL_ERROR`.
   ENV, DBC, STMT, and DESC handles are accepted; `SQL_HANDLE_SENV`,
   `SQL_HANDLE_DBC_INFO_TOKEN`, and async notification do not exist in this
   host.
2. **Header short-circuit.** `SQL_DIAG_NUMBER` writes the record count
   (`i32::try_from(records.len())`, capped at `i32::MAX`) to the `SQLINTEGER`
   cell and returns `SQL_SUCCESS`; `SQL_DIAG_RETURNCODE` writes
   `SQL_SUCCESS`/`SQL_ERROR` per item 9 to the `SQLRETURN` (16-bit) cell and
   returns `SQL_SUCCESS`. Both ignore `RecNumber`, `BufferLength`, and
   `StringLengthPtr`; a null integer pointer is `SQL_ERROR`.
3. **Record number.** For any other identifier, `RecNumber < 1` is `SQL_ERROR`
   with no output and no diagnostic.
4. **Record lookup.** A positive `RecNumber` past the count (including any
   positive number on a handle with no records) is `SQL_NO_DATA` with no
   output. Reads are non-destructive.
5. **`SQL_DIAG_SQLSTATE`.** Widen the five stored bytes and write them with a
   byte-counted buffer: negative or odd `BufferLength` is `SQL_ERROR` with
   nothing written; otherwise `StringLengthPtr` receives 10 (the full byte
   count, before truncation), and the text (5 units + NUL when it fits) is
   copied pair-safely with a 2-byte NUL. A null `DiagInfoPtr` or
   `BufferLength == 0` writes no text and succeeds.
6. **`SQL_DIAG_NATIVE`.** Write the stored `SQLINTEGER` when the pointer is
   non-null; a null pointer is `SQL_ERROR`. `BufferLength` and
   `StringLengthPtr` are ignored.
7. **`SQL_DIAG_MESSAGE_TEXT`.** Encode the record's message to UTF-16LE and call
   `write_wide_output_string_bytes`: negative or odd `BufferLength` is
   `SQL_ERROR` with nothing written; `StringLengthPtr` receives the full
   untruncated byte count (capped at `SQLSMALLINT::MAX`); a null destination or
   zero length writes no text and succeeds; truncation is pair-safe and returns
   `SQL_SUCCESS_WITH_INFO`.
8. **Any other identifier.** `SQL_ERROR` with no output and no diagnostic.

Null arguments: `DiagInfoPtr` and `StringLengthPtr` are independently optional
for character fields (item 4). There is no `HY009`.

ANSI parity: the ANSI entrypoint counts bytes in the active code page; the W
form counts bytes in UTF-16LE. For ASCII states and messages the two forms
produce equal text, but the reported lengths differ by the unit size (5 vs 10
for `SQLSTATE`; 41 vs 82 for the HY092 message). The ANSI host posts no
diagnostic for record-below-1, past-the-end, negative length, odd length, an
unsupported identifier, or truncation, and the W form must match.

## Scenarios

No `ScenarioDefinition` is added: diagnostics are host-local, the sidecar emits
the same records, and no SQL Server capture exists for the wide entrypoint. Each
row is a host test scenario, classified for replay. The `get_diag_field_w_*` rows
are exercised in
`sdk/abi-tests/tests/diagnostics.rs::get_diag_field_w_through_the_dll`; the eight
F2 rows are exercised in the entrypoint test named in the last column.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `get_diag_field_w_env_record` | An ENV `HY024` record exposes `SQL_DIAG_NUMBER` 1, `SQL_DIAG_SQLSTATE` `HY024`, `SQL_DIAG_MESSAGE_TEXT`, `SQL_DIAG_NATIVE` 0, and `SQL_DIAG_RETURNCODE` `SQL_ERROR` through the wide form. | none / portable | ABI 1 |
| `get_diag_field_w_dbc_record` | A DBC `08003` record exposes the same five fields through the wide form. | none / portable | ABI 2 |
| `get_diag_field_w_header_ignores_rec_number` | Header fields ignore `RecNumber` (0, 99, -5) and `BufferLength`; a record field on a handle with no records is `SQL_NO_DATA`. | none / portable | ABI 3 |
| `get_diag_field_w_state_bytes` | `SQL_DIAG_SQLSTATE` writes 5 units plus NUL and reports 10 **bytes**, not 5 units. | none / portable | ABI 4 |
| `get_diag_field_w_message_bytes` | `SQL_DIAG_MESSAGE_TEXT` writes the UTF-16 message and reports 82 bytes for the 41-unit host text. | none / portable | ABI 5 |
| `get_diag_field_w_native` | `SQL_DIAG_NATIVE` writes the stored `SQLINTEGER` 0 and ignores `BufferLength`. | none / portable | ABI 6 |
| `get_diag_field_w_state_truncation` | A 10-byte state buffer copies `HY09` + NUL and warns; 12 bytes fits; no record is posted. | none / portable | ABI 7 |
| `get_diag_field_w_message_truncation_pair_safe` | An 8-byte buffer on `ab😀cd` backs off the split pair to `ab` + NUL, reports 12 bytes, warns, and adds no record. | none / portable | ABI 8 |
| `get_diag_field_w_zero_buffer_length` | `BufferLength` 0 leaves the buffer untouched, reports the full byte count, and succeeds. | none / portable | ABI 9 |
| `get_diag_field_w_negative_and_odd_buffer_length` | `BufferLength` -1 or 7 on a character field is `SQL_ERROR` with nothing written and no record. | none / portable | ABI 10 |
| `get_diag_field_w_null_character_pointer` | A null `SQLSTATE`/`MESSAGE_TEXT` pointer with a nonzero `BufferLength` succeeds and still writes the byte count. | none / portable | ABI 11 |
| `get_diag_field_w_null_integer_pointer` | A null `NUMBER`/`RETURNCODE`/`NATIVE` pointer is `SQL_ERROR` with nothing written. | none / portable | ABI 12 |
| `get_diag_field_w_record_number_rules` | Record fields with `RecNumber` 0/-1 are `SQL_ERROR`; past the end is `SQL_NO_DATA`; record 1 stays readable. | none / portable | ABI 13 |
| `get_diag_field_w_unknown_identifier` | Identifier 9999 is `SQL_ERROR` with nothing written and no diagnostic record (no `HYC00`/`HY091`). | none / portable | ABI 14 |
| `get_diag_field_w_ansi_parity` | The same record read through ANSI and W has equal state and ASCII text; ANSI reports 5/41 bytes and W 10/82. | none / portable | ABI 15 |
| `get_diag_field_w_invalid_handle` | A null handle (with `RecNumber` 0), a freed STMT, a type-mismatched handle, and a post-disconnect STMT are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates invalid handles before the driver) | ABI 16 |
| `get_cursor_name_truncation_records_warning` | A truncated `SQLGetCursorName` posts `01004` and leaves `SQL_DIAG_RETURNCODE` `SQL_SUCCESS_WITH_INFO` on the STMT. | none / portable | `get_cursor_name_through_the_dll` |
| `get_cursor_name_w_truncation_records_warning` | The wide form does the same on the STMT. | none / portable | `get_cursor_name_w_through_the_dll` |
| `native_sql_truncation_records_warning` | A truncated `SQLNativeSql` posts `01004` and leaves `SQL_DIAG_RETURNCODE` `SQL_SUCCESS_WITH_INFO` on the DBC. | none / portable | `native_sql_through_the_dll` |
| `native_sql_w_truncation_records_warning` | The wide form does the same on the DBC. | none / portable | `native_sql_w_through_the_dll` |
| `get_desc_field_truncation_records_warning` | A truncated `SQLGetDescField` character field posts `01004` and leaves `SQL_DIAG_RETURNCODE` `SQL_SUCCESS_WITH_INFO` on the parent STMT of the implicit IRD. | none / portable | `get_desc_field_through_the_dll` |
| `get_desc_field_w_truncation_records_warning` | The wide form does the same on the parent STMT of the implicit IRD. | none / portable | `get_desc_field_w_through_the_dll` |
| `get_desc_rec_truncation_records_warning` | A truncated `SQLGetDescRec` name posts `01004` and leaves `SQL_DIAG_RETURNCODE` `SQL_SUCCESS_WITH_INFO` on the DESC handle. | none / portable | `get_desc_rec_through_the_dll` |
| `get_desc_rec_w_truncation_records_warning` | The wide form does the same on the DESC handle. | none / portable | `get_desc_rec_w_through_the_dll` |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change. The byte-counted writer is
already covered by `strings.rs::wide_byte_counted_*`; this spec adds no unit
test.

## Expected outcomes

"SQLSTATE" below is the state of the record being read; `SQLGetDiagFieldW` posts
no record for any of its own outcomes. "Output" is the wide buffer state after
the call and lengths are bytes, except in the eight F2 header rows, where
"Output" is the `SQLRETURN` cell. The statement record used by ABI 4-7 and 15 is
the host `HY092` record from `SQLSetStmtAttr(stmt, 1234, ....)`; ABI 8-14 use the
sidecar `42S02` record from `select 1 FAIL` with `MOCK_SIDECAR_MESSAGE=ab😀cd`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLGetDiagFieldW` | ENV, `SQL_DIAG_NUMBER`, `RecNumber` 0 | `SQL_SUCCESS` | — | `SQLINTEGER` 1 |
| `SQLGetDiagFieldW` | ENV, `SQL_DIAG_RETURNCODE` | `SQL_SUCCESS` | — | `SQLRETURN` `SQL_ERROR` (one record) |
| `SQLGetDiagFieldW` | ENV, `SQL_DIAG_SQLSTATE`, `BufferLength` 12 | `SQL_SUCCESS` | `HY024` | 5 units + NUL; length 10 |
| `SQLGetDiagFieldW` | ENV, `SQL_DIAG_MESSAGE_TEXT`, `BufferLength` 128 | `SQL_SUCCESS` | `HY024` | `Invalid value 99 for SQL_ATTR_ODBC_VERSION`; length 84 |
| `SQLGetDiagFieldW` | ENV, `SQL_DIAG_NATIVE` | `SQL_SUCCESS` | — | `SQLINTEGER` 0 |
| `SQLGetDiagFieldW` | DBC, `SQL_DIAG_NUMBER` / `RETURNCODE` | `SQL_SUCCESS` | — | 1 / `SQL_ERROR` |
| `SQLGetDiagFieldW` | DBC, `SQL_DIAG_SQLSTATE`, `BufferLength` 12 | `SQL_SUCCESS` | `08003` | 5 units + NUL; length 10 |
| `SQLGetDiagFieldW` | DBC, `SQL_DIAG_MESSAGE_TEXT` | `SQL_SUCCESS` | `08003` | `Connection not open`; length 38 |
| `SQLGetDiagFieldW` | no-record handle, `SQL_DIAG_NUMBER` | `SQL_SUCCESS` | — | 0 |
| `SQLGetDiagFieldW` | no-record handle, `SQL_DIAG_RETURNCODE` | `SQL_SUCCESS` | — | `SQL_SUCCESS` |
| `SQLGetDiagFieldW` | no-record handle, record field `RecNumber` 1 | `SQL_NO_DATA` | — | nothing written |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_NUMBER`, `RecNumber` 0/99/-5, `BufferLength` -1 | `SQL_SUCCESS` | — | 1; `StringLengthPtr` untouched |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_RETURNCODE`, `BufferLength` 7 | `SQL_SUCCESS` | — | `SQLRETURN` `SQL_ERROR`; `BufferLength` ignored |
| `SQLGetDiagFieldW` | STMT, warning-only `01S02`, `SQL_DIAG_RETURNCODE` | `SQL_SUCCESS` | — | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (F14) |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_SQLSTATE`, `BufferLength` 12 or 20 | `SQL_SUCCESS` | `HY092` | `HY092` + NUL; length **10** |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_MESSAGE_TEXT`, `BufferLength` 128 | `SQL_SUCCESS` | `HY092` | 41 units + NUL; length **82** |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_NATIVE`, `BufferLength` -1 | `SQL_SUCCESS` | — | `SQLINTEGER` 0 |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_SQLSTATE`, `BufferLength` 10 | `SQL_SUCCESS_WITH_INFO` | `HY092` | `HY09` + NUL (4 units); length 10 |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_SQLSTATE`, `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | `HY092` | `HY` + NUL (2 units); length 10 |
| `SQLGetDiagFieldW` | STMT, `SQL_DIAG_SQLSTATE`, `BufferLength` 12 | `SQL_SUCCESS` | `HY092` | `HY092` + NUL; length 10 |
| `SQLGetDiagFieldW` | `42S02`, `SQL_DIAG_MESSAGE_TEXT`, `BufferLength` 8 | `SQL_SUCCESS_WITH_INFO` | `42S02` | `ab` + NUL (pair backed off); length 12 |
| `SQLGetDiagFieldW` | `42S02`, `SQL_DIAG_MESSAGE_TEXT`, large buffer | `SQL_SUCCESS` | `42S02` | `ab😀cd` (6 units) + NUL; length 12 |
| `SQLGetDiagFieldW` | character field, `BufferLength` 0 | `SQL_SUCCESS` | record state | buffer untouched; length 10 or 12 |
| `SQLGetDiagFieldW` | character field, `BufferLength` -1 | `SQL_ERROR` | none posted | nothing written (buffer and length sentinels) |
| `SQLGetDiagFieldW` | character field, `BufferLength` 7 (odd) | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagFieldW` | character field, null `DiagInfoPtr`, `BufferLength` 12/128 | `SQL_SUCCESS` | record state | no text; length 10 or 12 |
| `SQLGetDiagFieldW` | integer field, null `DiagInfoPtr` | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagFieldW` | record field, `RecNumber` 0 or -1 | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagFieldW` | record field, `RecNumber` 2 with one record | `SQL_NO_DATA` | none posted | nothing written; record 1 still readable |
| `SQLGetDiagFieldW` | identifier 9999, `RecNumber` 1 or 0 | `SQL_ERROR` | none posted | nothing written; no record added |
| `SQLGetDiagFieldW` | null / freed / type-mismatched / post-disconnect handle | `SQL_INVALID_HANDLE` | none posted | nothing written |
| `SQLGetDiagField` (ANSI) | same `HY092` record, `SQLSTATE` / `MESSAGE_TEXT` | `SQL_SUCCESS` | `HY092` | length **5** / **41**; text equals the W form |
| `SQLGetDiagField` (STMT, header) | after `SQLGetCursorName` truncation | `SQL_SUCCESS` | `01004` on the STMT | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (STMT, header) | after `SQLGetCursorNameW` truncation | `SQL_SUCCESS` | `01004` on the STMT | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (DBC, header) | after `SQLNativeSql` truncation | `SQL_SUCCESS` | `01004` on the DBC | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (DBC, header) | after `SQLNativeSqlW` truncation | `SQL_SUCCESS` | `01004` on the DBC | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (STMT, header) | after `SQLGetDescField` truncation | `SQL_SUCCESS` | `01004` on the parent STMT | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (STMT, header) | after `SQLGetDescFieldW` truncation | `SQL_SUCCESS` | `01004` on the parent STMT | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (DESC, header) | after `SQLGetDescRec` truncation | `SQL_SUCCESS` | `01004` on the DESC | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |
| `SQLGetDiagField` (DESC, header) | after `SQLGetDescRecW` truncation | `SQL_SUCCESS` | `01004` on the DESC | `SQLRETURN` `SQL_SUCCESS_WITH_INFO` (`RecNumber` 0) |

## Test plan

### `sdk/abi-tests/tests/diagnostics.rs::get_diag_field_w_through_the_dll`

Mirror `get_diag_rec_w_through_the_dll` (line 11): the same
`CONFIG_ENV_LOCK`, temporary `driver.properties`, `mock_sidecar_path()`,
`library()`, and cleanup. Add:

- `type GetDiagFieldFn = unsafe extern "system" fn(i16, SqlHandle, i16, i16,
  *mut c_void, i16, *mut i16) -> SqlReturn;`. The ANSI and wide
  `SQLGetDiagField` exports share this signature (`DiagInfoPtr` is
  `SQLPOINTER` in both). Resolve `b"SQLGetDiagFieldW\0"`, and resolve
  `b"SQLGetDiagField\0"` with the same type for parity.
- Reuse the existing `GetDiagRecFn` and `diagnostic_state` (line 986) to prove
  no record was posted, and `wide(&str) -> Vec<u16>` (line 974) for text.
- Resolve the existing `AllocHandleFn`, `FreeHandleFn`, `SetEnvAttrFn`,
  `SetAttrFn` (used as `SQLSetStmtAttr`), `DriverConnectFn`, `ExecDirectFn`,
  `ExecDirectWFn`, `DisconnectFn`, and `GetDiagRecFn`.
- Set `MOCK_SIDECAR_SQLSTATE=42S02` and `MOCK_SIDECAR_MESSAGE=ab😀cd` **before**
  `SQLAllocHandle(ENV)`; remove both under the lock in cleanup. Use
  sentinel-filled state/length cells (`0xFFFFu16`, `-7`) so "not written" is
  observable, and exact-width integer cells (`i32` for `NUMBER`/`NATIVE`,
  `i16` for `RETURNCODE`).

Setup order: allocate the ENV; set `SQL_ATTR_ODBC_VERSION` to 3; set it to 99
-> `SQL_ERROR`/`HY024` while no DBC exists (so the "set too late" `HY010` rule
cannot interfere); read that record through `SQLGetDiagFieldW`. Then allocate
the DBC (this clears the ENV records), attempt `SQLAllocHandle(STMT, dbc)` before
connect -> `SQL_ERROR`/`08003`, and read that DBC record. Then
`SQLDriverConnect`, allocate the DESC and the live STMT, and continue. The
listed order groups by subject, not by literal call order.

1. **ENV record.** `SQL_DIAG_NUMBER` (`RecNumber` 0) -> `SQL_SUCCESS`, 1.
   `SQL_DIAG_RETURNCODE` -> `SQL_SUCCESS`, `SQLRETURN` `SQL_ERROR`.
   `SQL_DIAG_SQLSTATE` with `BufferLength` 12 -> `SQL_SUCCESS`, units `HY024` +
   NUL, `StringLengthPtr` 10. `SQL_DIAG_MESSAGE_TEXT` with a 128-byte buffer ->
   `SQL_SUCCESS`, `Invalid value 99 for SQL_ATTR_ODBC_VERSION` as UTF-16,
   length 84. `SQL_DIAG_NATIVE` -> `SQL_SUCCESS`, `SQLINTEGER` 0.
2. **DBC record.** After the failed pre-connect STMT allocation:
   `SQL_DIAG_NUMBER` -> 1; `SQL_DIAG_RETURNCODE` -> `SQL_ERROR`;
   `SQL_DIAG_SQLSTATE` -> `08003` (length 10); `SQL_DIAG_MESSAGE_TEXT` ->
   `Connection not open` (length 38).
3. **Header rules.** After `SQLAllocHandle(DBC)` cleared the ENV records: ENV
   `SQL_DIAG_NUMBER` -> 0 and `SQL_DIAG_RETURNCODE` -> `SQL_SUCCESS`. After
   connect, a fresh STMT and a fresh DESC both report `SQL_DIAG_NUMBER` 0 and
   `SQL_DIAG_RETURNCODE` `SQL_SUCCESS`; the fresh STMT's `SQL_DIAG_SQLSTATE`
   with `RecNumber` 1 -> `SQL_NO_DATA` and writes nothing. On the live STMT with
   one record, `SQL_DIAG_NUMBER` with `RecNumber` 0, 99, and -5 and
   `BufferLength` -1 returns 1 each time and leaves `StringLengthPtr` untouched;
   `SQL_DIAG_RETURNCODE` with `BufferLength` 7 returns `SQLRETURN` `SQL_ERROR`.
3b. **Warning-only return code (F14).** `SQLSetStmtAttr(stmt,
   SQL_ATTR_ROW_ARRAY_SIZE, 2, 0)` -> `SQL_SUCCESS_WITH_INFO`/`01S02`; then
   `SQL_DIAG_RETURNCODE` through both `SQLGetDiagFieldW` and the ANSI
   `SQLGetDiagField` returns `SQLRETURN` `SQL_SUCCESS_WITH_INFO`.
4. **State bytes.** `SQLSetStmtAttr(stmt, 1234, null, 0)` -> `SQL_ERROR`/`HY092`.
   `SQL_DIAG_SQLSTATE` with `BufferLength` 12 -> `SQL_SUCCESS`, cells
   `H,Y,0,9,2,0`, `StringLengthPtr` **10** (not 5); with `BufferLength` 20 ->
   `SQL_SUCCESS`, same text and length.
5. **Message bytes.** `SQL_DIAG_MESSAGE_TEXT` with a 128-byte buffer ->
   `SQL_SUCCESS`, `"Invalid attribute/option identifier: 1234"` as UTF-16
   (41 units), `StringLengthPtr` **82** (not 41).
6. **Native.** `SQL_DIAG_NATIVE` -> `SQL_SUCCESS`, `SQLINTEGER` 0; with
   `BufferLength` -1 it still succeeds (integer fields ignore the buffer
   length); `StringLengthPtr` stays at its sentinel.
7. **State truncation.** `SQL_DIAG_SQLSTATE` with `BufferLength` 10 ->
   `SQL_SUCCESS_WITH_INFO`, `HY09` + NUL (4 units), length 10; `BufferLength` 6
   -> `SQL_SUCCESS_WITH_INFO`, `HY` + NUL (2 units), length 10; `BufferLength`
   12 -> `SQL_SUCCESS`, full `HY092` + NUL, length 10. After each warning,
   `SQL_DIAG_NUMBER` is still 1 and ANSI `SQLGetDiagRec(stmt, 2, ...)` is
   `SQL_NO_DATA` (no `01004` record).
8. **Message truncation and pair safety.** Execute `wide("select 1 FAIL")`
   through `SQLExecDirectW` -> `SQL_ERROR`/`42S02` with message `ab😀cd`
   (6 units, 12 bytes). `SQL_DIAG_MESSAGE_TEXT` with `BufferLength` 8 ->
   `SQL_SUCCESS_WITH_INFO`; the capacity of three units would split the pair,
   so units 0..2 are `a`, `b`, NUL, cell 3 keeps `0xFFFF`, and
   `StringLengthPtr` is 12. `SQL_DIAG_NUMBER` is still 1 and ANSI
   `SQLGetDiagRec(stmt, 2, ...)` is `SQL_NO_DATA`. A second read with a
   128-byte buffer -> `SQL_SUCCESS`, exactly `ab😀cd` + NUL.
9. **Zero length.** `SQL_DIAG_SQLSTATE` and `SQL_DIAG_MESSAGE_TEXT` with
   `BufferLength` 0 on a `0xABCD`-filled buffer -> `SQL_SUCCESS`, buffer
   unchanged, lengths 10 and 12.
10. **Negative and odd lengths.** `SQL_DIAG_SQLSTATE` with `BufferLength` -1 ->
    `SQL_ERROR`; `SQL_DIAG_MESSAGE_TEXT` with `BufferLength` 7 (odd) ->
    `SQL_ERROR`; in both cases the buffer and `StringLengthPtr` keep their
    sentinels and `SQL_DIAG_NUMBER` stays 1 (no record posted).
11. **Null character pointers.** `SQL_DIAG_SQLSTATE` with a null
    `DiagInfoPtr` and `BufferLength` 12 -> `SQL_SUCCESS`, `StringLengthPtr` 10,
    no text. `SQL_DIAG_MESSAGE_TEXT` with a null `DiagInfoPtr` and
    `BufferLength` 128 -> `SQL_SUCCESS`, `StringLengthPtr` 12, no text. (This
    is the reference rule; the ANSI `SQLSTATE` branch differs, see
    "Conflicts / pending".)
12. **Null integer pointers.** `SQL_DIAG_NUMBER`, `SQL_DIAG_RETURNCODE`, and
    `SQL_DIAG_NATIVE` with a null `DiagInfoPtr` -> `SQL_ERROR` each, with
    `StringLengthPtr` untouched and no record posted.
13. **Record number rules.** `SQL_DIAG_SQLSTATE` and `SQL_DIAG_MESSAGE_TEXT`
    with `RecNumber` 0 and -1 -> `SQL_ERROR`, nothing written; `RecNumber` 2
    with one record -> `SQL_NO_DATA`, nothing written; then `RecNumber` 1 ->
    `SQL_SUCCESS` (records are non-destructive).
14. **Unknown identifier.** `SQL_DIAG_*` value 9999 with `RecNumber` 1 and a
    sentinel buffer -> `SQL_ERROR`, nothing written. ANSI
    `SQLGetDiagRec(stmt, 1, ...)` still returns `42S02` and `SQL_DIAG_NUMBER`
    is still 1, proving no `HYC00`/`HY091` record was posted and the existing
    record was not replaced. Value 9999 with `RecNumber` 0 -> `SQL_ERROR`.
15. **ANSI parity.** Re-post `HY092` with `SQLSetStmtAttr(stmt, 1234, null, 0)`.
    Read `SQL_DIAG_SQLSTATE` and `SQL_DIAG_MESSAGE_TEXT` through ANSI
    `SQLGetDiagField` and through the W form: the state and ASCII message are
    equal; ANSI reports 5 and 41 bytes, the W form 10 and 82.
16. **Invalid handles.** Null handle with `RecNumber` 0 -> `SQL_INVALID_HANDLE`
    (handle check first). Allocate a second STMT, free it, call ->
    `SQL_INVALID_HANDLE`; `SQLGetDiagFieldW(SQL_HANDLE_DBC, env, ...)` (ENV
    token, DBC type) -> `SQL_INVALID_HANDLE`. Finally `SQLDisconnect` and call
    on the live STMT -> `SQL_INVALID_HANDLE`. In every case nothing is written.

Cleanup: free the DESC before the disconnect; after `SQLDisconnect` the live
STMT is already invalid, so free only the DBC and ENV under the lock and remove
`MOCK_SIDECAR_*` and `FLEX_ODBC_CONFIG`.

### F2: `SQL_DIAG_RETURNCODE` after truncation warnings

Each of the eight entrypoint tests below resolves `b"SQLGetDiagField\0"` as the
existing `GetDiagFieldFn` (line 46) and asserts the header immediately after the
truncation case the test already has. `SQL_DIAG_RETURNCODE` (value 1) is a
header field: `RecNumber` 0 (ignored), `BufferLength` 0, and a null
`StringLengthPtr` are sufficient. The assertion returns `SQL_SUCCESS` and writes
`SQL_SUCCESS_WITH_INFO` to the `SQLRETURN` (`i16`) cell:

```rust
let mut return_code: i16 = -1;
assert_eq!(
    get_diag_field(
        SQL_HANDLE_STMT, stmt, 0, SQL_DIAG_RETURNCODE,
        (&mut return_code as *mut i16).cast(), 0, std::ptr::null_mut(),
    ),
    SQL_SUCCESS
);
assert_eq!(return_code, SQL_SUCCESS_WITH_INFO);
```

- `get_cursor_name_through_the_dll` (line 6215): after the `BufferLength` 4
  truncation, read on `SQL_HANDLE_STMT`/`stmt`.
- `get_cursor_name_w_through_the_dll` (line 6467): after its `BufferLength` 4
  truncation, on `SQL_HANDLE_STMT`/`stmt`.
- `native_sql_through_the_dll` (line 6747): after its truncation, on
  `SQL_HANDLE_DBC`/`dbc`.
- `native_sql_w_through_the_dll` (line 7071): after its truncation, on
  `SQL_HANDLE_DBC`/`dbc`.
- `get_desc_field_w_through_the_dll` (line 11179): after the 8-byte truncation,
  on `SQL_HANDLE_STMT`/`stmt` (the implicit IRD's diagnostics post
  to its parent statement).
- `get_desc_rec_through_the_dll` (line 9595): after the 4-byte name truncation,
  on `SQL_HANDLE_DESC`/`ird`.
- `get_desc_rec_w_through_the_dll` (line 9985): after its name truncation, on
  `SQL_HANDLE_DESC`/`ird`.
- `get_desc_field_through_the_dll` (line 9013): this test's `SQL_DESC_NAME` read
  uses a 256-byte buffer and does not truncate today. Add a short
  (`BufferLength` 4) `SQL_DESC_NAME` read that returns
  `SQL_SUCCESS_WITH_INFO`/`01004` (mirroring the ANSI `col_attribute` and
  `get_desc_rec` four-byte cases), then assert the header on
  `SQL_HANDLE_STMT`/`stmt` (the implicit IRD's diagnostics post to its parent
  statement, matching the existing `HY090` read in that test).

`get_desc_field` and `get_desc_rec` are shared helpers with one ANSI export and
one W export each, so the wide tests need their own assertion: the helper's code
path is identical, but an ANSI-only test would not cover the W export's caller
wiring. `col_attribute_through_the_dll` (line 1667) is the existing pattern for
this assertion.

### Unit tests

None. The byte-counted writer is already covered by
`strings.rs::wide_byte_counted_buffer_reports_bytes_and_truncates`,
`wide_byte_counted_buffer_rejects_negative_and_odd_lengths`,
`wide_byte_counted_truncation_does_not_split_a_surrogate_pair`, and
`wide_byte_counted_null_or_empty_writes_no_text`. The unit-counted
`write_wide_output_string` is covered by `strings.rs::wide_*` and must not
change. No new helper is expected.

### ANSI tests this spec mirrors

- `sdk/src/odbc/ffi/diagnostics.rs::diag_field_reads_number_state_and_message`
  (the `SQL_DIAG_NUMBER`/`SQL_DIAG_SQLSTATE`/`SQL_DIAG_MESSAGE_TEXT` values, the
  5-byte ANSI state, truncation, and the negative-length `SQL_ERROR`).
- `sdk/abi-tests/tests/diagnostics.rs::get_diag_rec_w_through_the_dll` (the same
  records, mock environment variables, wide text comparisons, and cleanup).
- `sdk/abi-tests/tests/connect.rs::allocates_sets_env_attr_and_frees_through_the_dll`
  (the `HY024` ENV record and the `08003` DBC record) and
  `sdk/abi-tests/tests/statement.rs::exec_direct_w_through_the_dll` (the `42S02` sidecar record).

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, `SUPPORTED_CALLS`,
  and `KNOWN_CALLS` are unchanged; the replay runner keeps driving ANSI
  `SQLGetDiagRec` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set). The
  `replayable_scenarios_are_the_expected_set` list is unchanged.
- Every existing `diag_rec_*` scenario keeps its outcome, including
  `diag_rec_iteration` in `PENDING_REPLAY` for its unrelated `HY011` vs `HY092`
  deviation. There is no `diag_field_*` capture to change.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute` and `connect_empty_connection_string` are
  unchanged.
- F2 adds eight host-only rows. Each is `none / portable` and has no
  `ScenarioDefinition`: `REQUIRED_SCENARIOS`, `test-data/expected/*`, the golden
  set, and `PENDING_REPLAY` are unchanged. Their outcome is green in the named
  direct-FFI ABI test; there is no capture to replay.
- Assertions: direct `assert_eq!` in the ABI test for the return code, the
  widened state units, the exact `u16` message, the **byte** `StringLengthPtr`,
  the `SQLINTEGER`/`SQLRETURN` header values, and the untouched sentinels;
  ANSI `SQLGetDiagRec` proves no record was posted, and ANSI `SQLGetDiagField`
  proves parity. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLGetDiagFieldW"` beside
  `"SQLGetDiagField"`. `sdk/abi-tests/tests/export_table.rs` compares the
  actual DLL export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` covers the symbol. Add
  `GetDiagFieldFn` and
  `get_diag_field_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/conformance-matrix.md`: title "the 43 exports" -> "the 44 exports"
  (line 1); add a `SQLGetDiagFieldW` row after `SQLGetDiagField` (line 60) with
  UTF-16LE `SQLSTATE`/`MESSAGE_TEXT`, **byte-counted even** `BufferLength` and
  byte `StringLengthPtr` (10 for `SQLSTATE`, 2 x units for a message), header
  fields (`NUMBER`/`RETURNCODE`) ignoring `RecNumber` and `BufferLength`,
  pair-safe truncation with `SQL_SUCCESS_WITH_INFO` and **no posted `01004`**,
  `SQL_ERROR` for record below 1, negative/odd character length, and an unknown
  identifier, `SQL_NO_DATA` past the end, and `SQL_INVALID_HANDLE`; null
  character pointers tolerated, null integer pointers `SQL_ERROR`.
  Reference-derived; no capture exists. Extend the no-capture note (lines
  93-98) from seven to eight wide entrypoints and name `SQLGetDiagFieldW`;
  state that its units are bytes and therefore differ from `SQLGetDiagRecW`.
  Also correct the existing ANSI `SQLGetDiagField` row's "truncation `01004`" to
  "truncation returns `SQL_SUCCESS_WITH_INFO` with no diagnostic record" (the
  ANSI host posts none; the page has no SQLSTATE table), so the ANSI and W rows
  agree (decided 2026-12-04: same PR).
- `docs/handoff.md`: "43 exports" -> 44 (line 29); add `SQLGetDiagFieldW` to
  the entrypoint and wide lists (lines 36, 38-40); change "seven Phase 5 wide
  entrypoints" to eight. The replay counts (213 passed, 3 pending, 0 failed) are
  unchanged.
- `DEVELOPMENT.md`: "the 43 exports" -> 44 (line 175); the ABI test row
  `26` -> `27` (line 144).
- `docs/roadmap.md`: Phase 5 ledger line (line 713) — add `SQLGetDiagFieldW` to
  the landed wide list; keep "the remaining wide entrypoints remain".
- `sdk/src/odbc/ffi/mod.rs`: add `SQLGetDiagFieldW` to the `diagnostics`
  re-export (line 30).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLGETDIAGFIELD` (1010)
  is already supported (`functions.rs:150`); the W export is a new symbol, not a
  new id.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)`. Update the comment (lines 142-144) to "44 exported
  symbols over 36 supported ids (the eight W symbols share ids 6, 7, 8, 11, 19,
  41, 1010, and 1011)".
- `sdk/src/odbc/ffi/diagnostics.rs`: add `SQLGetDiagFieldW` beside the ANSI
  entrypoint under `guard_with_handle` + `with_diags`; reuse `SQL_STATE_LEN`,
  the five identifier constants, and `write_wide_output_string_bytes` for both
  character fields. Widen the five stored `SQLSTATE` bytes (not the trimmed
  `state_str()`) so `StringLengthPtr` is 10. Keep `NUMBER`/`RETURNCODE`'s
  header short-circuit and the ANSI validation order. No protocol change.
- F2 (`SQL_DIAG_RETURNCODE`): `sdk/src/odbc/diag.rs` adds
  `DiagSink::set_warning(state, native, message)` that replaces the records but
  records `SQL_SUCCESS_WITH_INFO`. Use it at the six sites in
  `sdk/src/odbc/ffi/connection.rs` (`SQLNativeSql`, `SQLNativeSqlW`) and
  `sdk/src/odbc/ffi/statement.rs` (`SQLGetCursorName`, `SQLGetCursorNameW`,
  `get_desc_field`, `get_desc_rec`). In `sdk/abi-tests/tests/statement.rs`, resolve
  `b"SQLGetDiagField\0"` as `GetDiagFieldFn` in the eight named tests and add
  the `SQL_DIAG_RETURNCODE` assertion after each truncation case (see the F2
  test-plan section). No new export, no protocol change, no baseline.

## Conflicts / pending

- **No SQLSTATE table on the reference page.** This spec reproduces the page's
  Diagnostics return-value rules and assigns no SQLSTATE to
  `SQLGetDiagFieldW`'s own outcomes. `SQL_ERROR` (record below 1, negative or
  odd character `BufferLength`, unknown identifier), `SQL_NO_DATA`, and
  truncation's `SQL_SUCCESS_WITH_INFO` carry no diagnostic record; there is no
  `HY090`, `HY091`, `HYC00`, or `01004`. This is a property of the reference,
  not a capture conflict.
- **Null character `DiagInfoPtr`: reference vs ANSI host.** The reference says
  `StringLengthPtr` still returns the byte count when `DiagInfoPtr` is NULL and
  lists no null-pointer SQL_ERROR condition. The ANSI `SQL_DIAG_SQLSTATE` branch
  returns `SQL_ERROR` for a null pointer with a nonzero `BufferLength`, while
  its `SQL_DIAG_MESSAGE_TEXT` branch succeeds. The wide form follows the
  reference for both character fields; ANSI is unchanged in this PR. If the
  architect wants the surfaces aligned, that is a separate ANSI change with its
  own fixture.
- **Defined-but-unimplemented fields (resolved 2026-12-21).** The reference's
  Comments say an undefined field returns `SQL_SUCCESS` with an undefined
  value. When this spec landed, the ANSI host returned `SQL_ERROR` for every
  identifier outside its five, and the wide form mirrored it. That deviation is
  now resolved by `docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`:
  every defined ODBC 3.5 identifier (1-12, -1247, -1248, -1249) returns
  `SQL_SUCCESS` with its value or the undefined value, and only an invalid
  identifier (for example 9999) is `SQL_ERROR`. The ABI test in this spec still
  pins 9999 as `SQL_ERROR`.
- **Unit and state-posting differences from the other wide entrypoints.**
  `SQLGetDiagFieldW` counts bytes like `SQLColAttributeW` (even `BufferLength`,
  byte `StringLengthPtr`), not `SQLWCHAR` units like `SQLGetDiagRecW`.
  Truncation and the even/negative length violations return
  `SQL_SUCCESS_WITH_INFO`/`SQL_ERROR` with **no state**, unlike
  `SQLColAttributeW`'s `01004`/`HY090`, because this page has no SQLSTATE table
  and the ANSI host posts none. Do not "fix" the entries to match.
- **No SQL Server capture exists** for `SQLGetDiagFieldW` (nor for the ANSI
  `SQLGetDiagField`); the unit test and the direct-FFI ABI test are the only
  oracle. The capture-based replay set is unchanged.
- `SQL_HANDLE_SENV`, `SQL_HANDLE_DBC_INFO_TOKEN`, and the asynchronous
  notification `SQL_ERROR` condition are outside this host's handle model and
  are not implemented or tested.
- **`SQL_DIAG_NATIVE` nonzero** cannot be staged: the mock exposes no
  native-error override and every reachable record stores 0. The field's
  pass-through is asserted at 0.
- **F2: no reference or capture conflict.** The reference's "always implemented
  by the Driver Manager" sentence describes the DM; the direct-FFI ABI tier
  observes the host's implementation (item 9). There is no SQL Server capture.
  The only test-plan addition beyond an assertion is the truncating ANSI
  `SQL_DESC_NAME` read in `get_desc_field_through_the_dll`, which that test
  lacks today; it mirrors the four-byte cases in `col_attribute_through_the_dll`
  and `get_desc_rec_through_the_dll`.

## Resolved / out of scope

No residual open questions (all decided 2026-12-04).

1. **Conformance-matrix ANSI row.** The existing `SQLGetDiagField` row's
   "truncation `01004`" is corrected in the same PR to "SQL_SUCCESS_WITH_INFO
   with no diagnostic record", so the ANSI and W rows agree.
2. **Reported-length saturation.** `write_wide_output_string_bytes` caps
   `StringLengthPtr` at `SQLSMALLINT::MAX`; a message above 32,767 bytes cannot
   be staged through the mock, so this stays inherited helper behavior, not an
   ABI scenario.
3. **`SQLGetDiagFieldW` is the only target.** No other wide entrypoint, and no
   change to `SQLGetDiagRecW`, is in scope.
