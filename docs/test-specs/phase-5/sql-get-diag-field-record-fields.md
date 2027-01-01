# SQLGetDiagField record and header fields (Phase 5)

## Reference

- [SQLGetDiagField function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17)
  (fetched 2026-12-21; this is the source of the digest, including the
  `SQL_DIAG_SUBCLASS_ORIGIN` code list, the `SQL_DIAG_CONNECTION_NAME` and
  `SQL_DIAG_SERVER_NAME` rows, the "Values of the Dynamic Function Fields"
  table, the undefined-field Comments paragraph, and the absence of a SQLSTATE
  table)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
  (count-of-characters vs octet lengths; names `SQLGetDiagField` among the
  functions with ANSI and W versions)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQLINTEGER`,
  `SQLRETURN`, and the `SQL_DIAG_*` identifier values.

This is a **reference-derived spec**. There is no SQL Server capture for these
diagnostic fields, no `diag_field_*` (or any `SQLGetDiagField`) baseline
scenario exists, and CI has no SQL Server, so no `ScenarioDefinition` is added
and `test-data/expected/function-baselines.json` is unchanged. The precedents
are `docs/test-specs/phase-5/sql-get-diag-field-w.md` (the same diagnostic
sink, wide output, no self-posted record), `docs/test-specs/phase-10/wire-evolution.md`
Part 3 (multi-record diagnostics, `CLASS_ORIGIN`, `ROW_NUMBER`,
`COLUMN_NUMBER`), and `docs/test-specs/phase-11/stmt-state-conformance.md`
(`SQL_DIAG_ROW_COUNT` and the header-field `RecNumber` rule). The test of
record is the direct-FFI ABI tests in `sdk/abi-tests/tests/diagnostics.rs` and
the unit tests in `sdk/src/odbc/ffi/diagnostics.rs`; the capture-based replay
set is unchanged.

The target is the remaining ODBC 3.5 diagnostic fields on **both**
`SQLGetDiagField` and `SQLGetDiagFieldW`:

- `SQL_DIAG_SUBCLASS_ORIGIN` (9), `SQL_DIAG_CONNECTION_NAME` (10), and
  `SQL_DIAG_SERVER_NAME` (11) record fields;
- `SQL_DIAG_DYNAMIC_FUNCTION` (7) and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` (12)
  statement-handle header fields;
- the reference's defined-but-undefined rule: a defined field with no value
  returns `SQL_SUCCESS` with an undefined value, and only an invalid identifier
  is `SQL_ERROR`.

It also freezes the Windows Driver Manager copy sequence that exposed the
owner-reported ODBC Test failure (2026-12-20): on a failed `SQLDriverConnectW`
the DM copies the driver's diagnostic record by calling `SQLGetDiagRecW` twice
and `SQLGetDiagFieldW` for identifiers 8, 9, 10, and 11; if any of those calls
returns `SQL_ERROR`, the DM discards the record and the application sees
`SQL_NO_DATA`. The same sequence explains the DM-tier config-failure
observation of `unobserved` for `IM002`/`IM001`.

Diagnostics are host-local per-handle records (`sdk/src/odbc/diag.rs`); the
wide form reads the same `DiagRecord`s. No protocol frame is added and the
sidecar is unaware of the new fields.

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
"Resolved decisions", item 2 of `sql-get-diag-field-w.md`).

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
to any `SQLGetDiagField`/`SQLGetDiagFieldW` outcome of its own: `SQL_ERROR`
(record field with `RecNumber` below 1, negative or odd character
`BufferLength`, invalid identifier, statement-only field on a non-statement
handle), `SQL_NO_DATA` (past the end), `SQL_INVALID_HANDLE`, and truncation's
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
| SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE | SQLINTEGER | This is a numeric code that describes the SQL statement that was executed by the underlying function. (See "Values of the Dynamic Function Fields," later in this section, for specific value.) The contents of this field are defined only for statement handles and only after a call to **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** has been called. Calling **SQLGetDiagField** with a *DiagIdentifier* of SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE on other than a statement handle will return SQL\_ERROR. The value of this field is undefined before a call to **SQLExecute** or **SQLExecDirect**. |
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
`SQL_DIAG_DYNAMIC_FUNCTION_CODE` 12; `SQL_DIAG_UNKNOWN_STATEMENT` is 0,
`SQL_DIAG_COLUMN_NUMBER` is -1247, `SQL_DIAG_ROW_NUMBER` is -1248, and
`SQL_DIAG_CURSOR_ROW_COUNT` is -1249.

### Values of the Dynamic Function Fields

Verbatim:

The following table describes the values of SQL\_DIAG\_DYNAMIC\_FUNCTION and
SQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE that apply to each type of SQL statement
executed by a call to **SQLExecute** or **SQLExecDirect**. The driver can add
driver-defined values to those listed.

| SQL statementexecuted | Value ofSQL\_DIAG\_DYNAMIC\_FUNCTION | Value ofSQL\_DIAG\_DYNAMIC\_FUNCTION\_CODE |
| --- | --- | --- |
| *alter-domain-statement* | "ALTER DOMAIN" | SQL\_DIAG\_ALTER\_DOMAIN |
| *alter-table-statement* | "ALTER TABLE" | SQL\_DIAG\_ALTER\_TABLE |
| *assertion-definition* | "CREATE ASSERTION" | SQL\_DIAG\_CREATE\_ASSERTION |
| *character-set-definition* | "CREATE CHARACTER SET" | SQL\_DIAG\_CREATE\_CHARACTER\_SET |
| *collation-definition* | "CREATE COLLATION" | SQL\_DIAG\_CREATE\_COLLATION |
| *domain-definition* | "CREATE DOMAIN" | SQL\_DIAG\_CREATE\_DOMAIN |
| *create-index-statement* | "CREATE INDEX" | SQL\_DIAG\_CREATE\_INDEX |
| *create-table-statement* | "CREATE TABLE" | SQL\_DIAG\_CREATE\_TABLE |
| *create-view-statement* | "CREATE VIEW" | SQL\_DIAG\_CREATE\_VIEW |
| *cursor-specification* | "SELECT CURSOR" | SQL\_DIAG\_SELECT\_CURSOR |
| *delete-statement-positioned* | "DYNAMIC DELETE CURSOR" | SQL\_DIAG\_DYNAMIC\_DELETE\_CURSOR |
| *delete-statement-searched* | "DELETE WHERE" | SQL\_DIAG\_DELETE\_WHERE |
| *drop-assertion-statement* | "DROP ASSERTION" | SQL\_DIAG\_DROP\_ASSERTION |
| *drop-character-set-stmt* | "DROP CHARACTER SET" | SQL\_DIAG\_DROP\_CHARACTER\_SET |
| *drop-collation-statement* | "DROP COLLATION" | SQL\_DIAG\_DROP\_COLLATION |
| *drop-domain-statement* | "DROP DOMAIN" | SQL\_DIAG\_DROP\_DOMAIN |
| *drop-index-statement* | "DROP INDEX" | SQL\_DIAG\_DROP\_INDEX |
| *drop-schema-statement* | "DROP SCHEMA" | SQL\_DIAG\_DROP\_SCHEMA |
| *drop-table-statement* | "DROP TABLE" | SQL\_DIAG\_DROP\_TABLE |
| *drop-translation-statement* | "DROP TRANSLATION" | SQL\_DIAG\_DROP\_TRANSLATION |
| *drop-view-statement* | "DROP VIEW" | SQL\_DIAG\_DROP\_VIEW |
| *grantstatement* | "GRANT" | SQL\_DIAG\_GRANT |
| *insert-statement* | "INSERT" | SQL\_DIAG\_INSERT |
| *ODBC-procedure-extension* | "CALL" | SQL\_DIAG\_ CALL |
| *revoke-statement* | "REVOKE" | SQL\_DIAG\_REVOKE |
| *schema-definition* | "CREATE SCHEMA" | SQL\_DIAG\_CREATE\_SCHEMA |
| *translation-definition* | "CREATE TRANSLATION" | SQL\_DIAG\_CREATE\_TRANSLATION |
| *update-statement-positioned* | "DYNAMIC UPDATE CURSOR" | SQL\_DIAG\_DYNAMIC\_UPDATE\_CURSOR |
| *update-statement-searched* | "UPDATE WHERE" | SQL\_DIAG\_UPDATE\_WHERE |
| Unknown | *empty string* | SQL\_DIAG\_UNKNOWN\_STATEMENT |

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
item 1 of `sql-get-diag-field-w.md`).

## Resolved decisions

### 1. `SQL_DIAG_SUBCLASS_ORIGIN` is derived from the SQLSTATE list

The reference gives an explicit list of 42 SQLSTATEs for which
`SQL_DIAG_SUBCLASS_ORIGIN` is `"ODBC 3.0"`; every other SQLSTATE is
`"ISO 9075"` (the same format and valid values as `SQL_DIAG_CLASS_ORIGIN`).
The host derives the field from the record's trimmed five-character SQLSTATE
(`DiagRecord::state_str()`), with an exact, case-sensitive match against the
list:

- `"ODBC 3.0"` for: `01S00`, `01S01`, `01S02`, `01S06`, `01S07`, `07S01`,
  `08S01`, `21S01`, `21S02`, `25S01`, `25S02`, `25S03`, `42S01`, `42S02`,
  `42S11`, `42S12`, `42S21`, `42S22`, `HY095`, `HY097`, `HY098`, `HY099`,
  `HY100`, `HY101`, `HY105`, `HY107`, `HY109`, `HY110`, `HY111`, `HYT00`,
  `HYT01`, `IM001`, `IM002`, `IM003`, `IM004`, `IM005`, `IM006`, `IM007`,
  `IM008`, `IM010`, `IM011`, `IM012`.
- `"ISO 9075"` for every other SQLSTATE, including `IM009` (not in the list),
  `HY000`, `HY092`, `HY096`, `HY104`, `HY106`, `HY108`, `HYC00`, `01004`,
  `22003`, `28000`, and `08003`.

The wire `Diagnostic` message has no `subclass_origin` field and this spec adds
none; the value is always host-derived. `SQL_DIAG_CLASS_ORIGIN` follows
ADR 0035 and the reference's class-origin rule: when the sidecar leaves
`Diagnostic.class_origin` empty, the host derives `"ODBC 3.0"` only for class
`IM` and `"ISO 9075"` for every other class, including `HY` and the `HYTxx`
subclasses (`HY000`, `HY092`, `HY095`, `HYC00`, `HYT00`, `HYT01`); an explicit
sidecar `class_origin` passes through unchanged. ISO/IEC 9075-3 SQL/CLI
subclause 5.3.7 defines class `HY` as "CLI-specific condition", while the
ODBC-specific `HY` subclasses keep `"ODBC 3.0"` for
`SQL_DIAG_SUBCLASS_ORIGIN`. The two fields can therefore differ for a class-`HY`
state that is not in the subclass list (for example `HY000`: class origin
`"ISO 9075"`, subclass origin `"ISO 9075"`), for an ODBC-specific `HY`
subclass (for example `HYT00` or `HY095`: class origin `"ISO 9075"`, subclass
origin `"ODBC 3.0"`), and for a class-`42S` state (`42S02`: class origin
`"ISO 9075"`, subclass origin `"ODBC 3.0"`). That is the reference's own split
between the class and subclass rules. Implemented by task
`sql-diag-class-origin-hy-iso`.

### 2. `SQL_DIAG_CONNECTION_NAME` is the DSN name, else the redacted connection string

The reference makes the field driver-defined and requires a zero-length string
for an environment handle and for diagnostics that do not relate to any
connection. The host pins this derivation:

- **ENV handle:** always the zero-length string.
- **DBC, STMT, or DESC handle:** the connection's stored name. The name is
  recorded on the connection at the start of every connect attempt, before the
  config-failure precheck and before any request, so a failed connect's
  diagnostic record still carries it:
  - `SQLConnect`/`SQLConnectW`: the `ServerName` argument (the DSN) when it is
    non-empty; otherwise empty.
  - `SQLDriverConnect`/`SQLDriverConnectW`: the input connection string's
    non-empty `DSN` value when present; otherwise
    `trace_redact_connection_string(input, schema)` (the fail-closed redactor
    in `sdk/src/odbc/auth/echo.rs`), where `schema` is the resolved driver's
    setup schema when available and `None` otherwise. The seven reserved secret
    keys (`PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
    `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, `CertificatePassword`) are
    always replaced with `***`; a string that fails strict
    `ConnectionString::parse` becomes `<unparseable>`. An empty input string
    yields the empty name.
  - A DBC that has never had a connect attempt has the empty name.
  - The name persists for the life of the DBC (until `SQLFreeHandle(DBC)`); a
    later connect attempt replaces it.
- The field never contains a secret value: a connection string with `PWD`,
  `OAuth2ClientSecret`, `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`,
  `AccessToken`, or `CertificatePassword` is redacted before it can become the
  name, and a DSN name is used verbatim only when the `DSN` keyword is present.

### 3. `SQL_DIAG_SERVER_NAME` equals `SQLGetInfo(SQL_DATA_SOURCE_NAME)`

The reference says `SQL_DIAG_SERVER_NAME` "is the same as the value returned for
a call to **SQLGetInfo** with the SQL\_DATA\_SOURCE\_NAME option" and is a
zero-length string for an environment handle and for diagnostics that do not
relate to any server. The host pins:

- The connection stores a **server name** recorded at the connect attempt from
  the `Server` keyword of the input connection string (or, after
  `resolved_connection_string` succeeds, of the resolved/forwarded string, so a
  DSN configuration's `Server` value is included; an explicit `Server` value
  wins over the DSN configuration because `ConnectionString::merge` replaces
  the matching key). The value is empty when the keyword is absent or empty,
  before a server is selected, and for a never-connected DBC.
- `SQL_DIAG_SERVER_NAME` returns the stored server name for a DBC, STMT, or
  DESC handle, and the zero-length string for an ENV handle. It is readable on
  a handle with no records only as a record field (so `SQL_NO_DATA` past the
  end, like every record field); the value is the connection's server name.
- `SQLGetInfo(SQL_DATA_SOURCE_NAME)` (InfoType 2) becomes **host-owned** and
  returns the same stored server name as an `InfoValue::Text` (empty when
  unknown), without a sidecar request. It is available on an
  allocated-but-never-connected DBC (empty, or the value recorded by a failed
  connect attempt) like the other host-owned values, and is `08003` after a
  later disconnect except `SQL_ODBC_VER` (the existing host-owned rule). On an
  open connection the two calls return the same string.

### 4. `SQL_DIAG_DYNAMIC_FUNCTION` and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` are statement-only header fields

Both are header fields: `RecNumber` is ignored. The reference's `SQL_ERROR`
condition applies on a non-statement handle (ENV, DBC, DESC): both return
`SQL_ERROR` with nothing written and no diagnostic record. On a statement
handle both return `SQL_SUCCESS` in every state, including before execute and
on a statement with no records.

The host does not classify statements today, so both return the reference's
**Unknown** value in every state: `SQL_DIAG_DYNAMIC_FUNCTION` is the empty
string (length 0) and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` is
`SQL_DIAG_UNKNOWN_STATEMENT` (0). The reference allows driver-defined values
and the Unknown row; a future statement classifier may return the table's
values, but this spec pins Unknown.

`SQL_DIAG_DYNAMIC_FUNCTION` is a character field: ANSI uses the active code
page and byte `BufferLength`/`StringLengthPtr`; W uses UTF-16LE with an even
byte `BufferLength` and byte `StringLengthPtr`; a negative (or odd, W)
`BufferLength` is `SQL_ERROR` with nothing written; a null `DiagInfoPtr` is
tolerated and still writes the length 0; `BufferLength` 0 writes nothing and
succeeds. `SQL_DIAG_DYNAMIC_FUNCTION_CODE` is an integer field (`SQLINTEGER`):
`BufferLength` and `StringLengthPtr` are ignored, and a null `DiagInfoPtr` is
`SQL_ERROR`.

### 5. Defined-but-undefined fields return `SQL_SUCCESS`

The reference's Comments say: "If any other diagnostic field is undefined, the
call to **SQLGetDiagField** will return SQL\_SUCCESS (provided no other
diagnostic is encountered) and an undefined value is returned for the field."
The host recognizes the ODBC 3.5 defined set:

- header: `SQL_DIAG_RETURNCODE` (1), `SQL_DIAG_NUMBER` (2),
  `SQL_DIAG_ROW_COUNT` (3), `SQL_DIAG_DYNAMIC_FUNCTION` (7),
  `SQL_DIAG_DYNAMIC_FUNCTION_CODE` (12), `SQL_DIAG_CURSOR_ROW_COUNT` (-1249);
- record: `SQL_DIAG_SQLSTATE` (4), `SQL_DIAG_NATIVE` (5),
  `SQL_DIAG_MESSAGE_TEXT` (6), `SQL_DIAG_CLASS_ORIGIN` (8),
  `SQL_DIAG_SUBCLASS_ORIGIN` (9), `SQL_DIAG_CONNECTION_NAME` (10),
  `SQL_DIAG_SERVER_NAME` (11), `SQL_DIAG_COLUMN_NUMBER` (-1247),
  `SQL_DIAG_ROW_NUMBER` (-1248).

Every identifier in that set returns `SQL_SUCCESS` on a valid handle/record
(subject to the existing `SQL_ERROR` conditions below), with the field's value
or the undefined value when the field has no value: `0` for integer fields,
the empty string for character fields, `SQL_NO_ROW_NUMBER` /
`SQL_NO_COLUMN_NUMBER` (-1) for the unset row/column fields, and `-1` for
`SQL_DIAG_CURSOR_ROW_COUNT` before execute or on a forward-only cursor. An
identifier outside the set (for example 9999) is `SQL_ERROR` with nothing
written and no diagnostic record.

The existing `SQL_ERROR` conditions are kept:

- a record field with `RecNumber < 1`;
- a negative character `BufferLength` (and an odd byte `BufferLength` in the W
  form);
- `SQL_DIAG_ROW_COUNT`, `SQL_DIAG_CURSOR_ROW_COUNT`,
  `SQL_DIAG_DYNAMIC_FUNCTION`, or `SQL_DIAG_DYNAMIC_FUNCTION_CODE` on a
  non-statement handle;
- `SQL_DIAG_ROW_COUNT` on a statement in a non-executed state (the reference's
  state table, Appendix B, as pinned by
  `docs/test-specs/phase-11/stmt-state-conformance.md`);
- a null integer `DiagInfoPtr` (including `SQL_DIAG_DYNAMIC_FUNCTION_CODE`);
- `SQL_NO_DATA` for a record field past the end (including any positive
  `RecNumber` on a handle with no records).

### 6. ANSI/W parity and the W byte rules

The new character fields (`SQL_DIAG_SUBCLASS_ORIGIN`,
`SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, `SQL_DIAG_DYNAMIC_FUNCTION`)
follow the existing `SQL_DIAG_MESSAGE_TEXT`/`SQL_DIAG_CLASS_ORIGIN` boundary
rules:

- ANSI: active code page, byte `BufferLength` and byte `StringLengthPtr`,
  NUL-terminated, truncation `SQL_SUCCESS_WITH_INFO` with no diagnostic record,
  negative `BufferLength` `SQL_ERROR` with nothing written, null `DiagInfoPtr`
  tolerated (length still written), `BufferLength` 0 writes nothing and
  succeeds.
- W: UTF-16LE, **byte** `BufferLength` that must be even and byte
  `StringLengthPtr`, pair-safe truncation with `SQL_SUCCESS_WITH_INFO` and no
  diagnostic record, negative or odd `BufferLength` `SQL_ERROR` with nothing
  written, null `DiagInfoPtr` tolerated, `BufferLength` 0 writes nothing and
  succeeds. The existing `write_wide_output_string_bytes` helper is reused.
- `SQL_DIAG_DYNAMIC_FUNCTION_CODE` is an integer field in both forms and
  ignores `BufferLength`/`StringLengthPtr`.
- No outcome posts a diagnostic record for itself; the handle's existing
  records are neither cleared nor appended.

### 7. The Windows DM copy sequence on a failed connect

On a failed `SQLDriverConnectW` the Windows Driver Manager copies the driver's
diagnostic record by calling, in order:

1. `SQLGetDiagRecW(DBC, rec=1, sqlstate, NULL, NULL, 0, len)` -> `SQL_SUCCESS`;
2. `SQLGetDiagRecW(DBC, rec=1, NULL, native, msg, 121, len)` -> `SQL_SUCCESS`;
3. `SQLGetDiagFieldW(DBC, rec=1, 8 = SQL_DIAG_CLASS_ORIGIN)` -> `SQL_SUCCESS`;
4. `SQLGetDiagFieldW(DBC, rec=1, 9 = SQL_DIAG_SUBCLASS_ORIGIN)` -> `SQL_SUCCESS`;
5. `SQLGetDiagFieldW(DBC, rec=1, 10 = SQL_DIAG_CONNECTION_NAME)` -> `SQL_SUCCESS`;
6. `SQLGetDiagFieldW(DBC, rec=1, 11 = SQL_DIAG_SERVER_NAME)` -> `SQL_SUCCESS`.

If any of the four `SQLGetDiagFieldW` calls returns `SQL_ERROR`, the DM
discards the record and the application sees `SQL_NO_DATA` from
`SQLGetDiagRecW`. The host must answer all four on a DBC with a failed-connect
record. The direct-FFI regression test replays this exact sequence against the
mock sidecar returning `28000`; the DM-tier config-failure harness now expects
the `IM002`/`IM001` record to be observed through `odbc32.dll` rather than
classified `unobserved`.

### 8. No protocol change

All new fields are host-local. `SQL_DIAG_SUBCLASS_ORIGIN` is derived from the
stored SQLSTATE; `SQL_DIAG_CONNECTION_NAME` and `SQL_DIAG_SERVER_NAME` are
stored on the connection at the connect attempt; `SQL_DIAG_DYNAMIC_FUNCTION`
and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` return the Unknown value. No proto
message, field, capability bit, or sidecar behavior changes.

## Host behavior contract

`SQLGetDiagField` and `SQLGetDiagFieldW` share the validation order and the
identifier set; only the boundary encoding and unit width differ for character
fields.

Validation and call order:

1. **Handle.** `guard_with_handle` then `with_diags`: a null handle, a stale or
   freed token, or a token whose type does not match `HandleType` is
   `SQL_INVALID_HANDLE`, with no diagnostic. This check precedes `RecNumber`.
   ENV, DBC, STMT, and DESC handles are accepted; `SQL_HANDLE_SENV`,
   `SQL_HANDLE_DBC_INFO_TOKEN`, and async notification do not exist in this
   host.
2. **Header short-circuit.** Header fields ignore `RecNumber`:
   - `SQL_DIAG_NUMBER` writes the record count (`i32::try_from(records.len())`,
     capped at `i32::MAX`) to the `SQLINTEGER` cell and returns `SQL_SUCCESS`.
   - `SQL_DIAG_RETURNCODE` writes the last return code to the `SQLRETURN`
     (16-bit) cell and returns `SQL_SUCCESS`.
   - `SQL_DIAG_CURSOR_ROW_COUNT` (statement only) writes the cursor row count
     (`-1` before execute/forward-only) to the `SQLLEN` cell and returns
     `SQL_SUCCESS`; a non-statement handle is `SQL_ERROR`.
   - `SQL_DIAG_ROW_COUNT` (statement only) writes the execute row count to the
     `SQLLEN` cell and returns `SQL_SUCCESS`; a non-statement handle or a
     statement in a non-executed state is `SQL_ERROR`.
   - `SQL_DIAG_DYNAMIC_FUNCTION` (statement only) writes the Unknown empty
     string with the character-field rules and returns `SQL_SUCCESS`; a
     non-statement handle is `SQL_ERROR`.
   - `SQL_DIAG_DYNAMIC_FUNCTION_CODE` (statement only) writes
     `SQL_DIAG_UNKNOWN_STATEMENT` (0) to the `SQLINTEGER` cell and returns
     `SQL_SUCCESS`; a non-statement handle is `SQL_ERROR`.
   A null integer pointer is `SQL_ERROR`; `BufferLength` and `StringLengthPtr`
   are ignored for integer fields.
3. **Record number.** For any record field, `RecNumber < 1` is `SQL_ERROR` with
   no output and no diagnostic.
4. **Record lookup.** A positive `RecNumber` past the count (including any
   positive number on a handle with no records) is `SQL_NO_DATA` with no
   output. Reads are non-destructive.
5. **Record fields.**
   - `SQL_DIAG_SQLSTATE`, `SQL_DIAG_NATIVE`, `SQL_DIAG_MESSAGE_TEXT`,
     `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_ROW_NUMBER`, `SQL_DIAG_COLUMN_NUMBER`:
     unchanged from `sql-get-diag-field-w.md`; `SQL_DIAG_CLASS_ORIGIN` derives
     per ADR 0035 (`"ODBC 3.0"` for class `IM` only, `"ISO 9075"` for every
     other class including `HY`/`HYTxx`; an explicit sidecar value passes
     through unchanged).
   - `SQL_DIAG_SUBCLASS_ORIGIN`: derive from the trimmed SQLSTATE with the
     42-code list (item 1); write with the character-field rules.
   - `SQL_DIAG_CONNECTION_NAME`: ENV -> empty; DBC/STMT/DESC -> the
     connection's stored name (item 2); write with the character-field rules.
   - `SQL_DIAG_SERVER_NAME`: ENV -> empty; DBC/STMT/DESC -> the connection's
     stored server name (item 3); write with the character-field rules.
6. **Defined-but-undefined.** Any identifier in the defined set that reaches
   this point returns `SQL_SUCCESS` with the undefined value (0/empty); an
   identifier outside the set is `SQL_ERROR` with no output and no diagnostic.
7. **No self-posted diagnostics.** Every outcome leaves the handle's existing
   records intact.

Connection identity:

- `SQLConnect`/`SQLConnectW` record the connection name from the `ServerName`
  argument (non-empty) and an empty server name before the config-failure
  precheck and before any request.
- `SQLDriverConnect`/`SQLDriverConnectW` record the connection name (non-empty
  `DSN` value, else the fail-closed redacted input string, else empty) and the
  server name (non-empty `Server` value, else empty) before the config-failure
  precheck and before any request. After `resolved_connection_string` succeeds,
  the server name is updated from the resolved/forwarded string (the explicit
  `Server` value wins over the DSN configuration).
- The identity is stored on the `Connection` and persists until the DBC is
  freed; a later connect attempt replaces it. A never-connected DBC has empty
  values.
- `SQLGetInfo(SQL_DATA_SOURCE_NAME)` returns the stored server name as a
  host-owned text value (empty when unknown), available on an
  allocated-but-never-connected DBC and `08003` after a later disconnect; on an
  open connection it equals `SQL_DIAG_SERVER_NAME`.

ANSI parity: the ANSI entrypoint counts bytes in the active code page; the W
form counts bytes in UTF-16LE. For ASCII values the two forms produce equal
text, but the reported lengths differ by the unit size (for example `"mock"` is
4 ANSI bytes and 8 W bytes; `"ISO 9075"` is 8 and 16; `"ODBC 3.0"` is 8 and
16). Neither form posts a diagnostic for record-below-1, past-the-end, negative
or odd length, an invalid identifier, a statement-only field on a non-statement
handle, or truncation.

## Scenarios

No `ScenarioDefinition` is added: diagnostics are host-local, the sidecar emits
the same records, and no SQL Server capture exists for these fields. Each row
is a host test scenario, classified for replay. The `diag_field_*` rows are
exercised in the unit tests in `sdk/src/odbc/ffi/diagnostics.rs` and the
direct-FFI ABI tests in `sdk/abi-tests/tests/diagnostics.rs`; the `dm_*` rows
are exercised in the DM tier (`test-harness/src/dm/`), which is operator/CI-run.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `diag_field_subclass_origin_list` | All 42 reference codes return `"ODBC 3.0"`; `IM009`, `HY000`, `HY092`, `HY096`, `HY104`, `HY106`, `HY108`, `HYC00`, `01004`, `22003`, `28000`, and `08003` return `"ISO 9075"`; ANSI and W agree. | none / portable | Unit `subclass_origin_follows_the_reference_list`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_subclass_origin_ansi_w_parity` | The same record read through ANSI and W has equal text; ANSI reports 8 bytes and W 16 for `"ISO 9075"`/`"ODBC 3.0"`. | none / portable | Unit `diag_field_new_string_fields_ansi_w_parity`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_connection_name_dsn` | A connect string with `DSN=mock` reports `"mock"` on the DBC/STMT/DESC record; an ENV record and a never-connected DBC report the empty string. | none / portable | Unit `diag_field_reads_connection_and_server_names`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_connection_name_redacted` | A connect string without `DSN` reports the fail-closed redacted string; `PWD=secret-sentinel` becomes `PWD=***` and the sentinel never appears; a malformed string becomes `<unparseable>`. | none / portable | Unit `connection_name_redacts_secrets_and_malformed_strings` |
| `diag_field_server_name` | `Server=db.example` in the connect string reports `"db.example"` on the DBC/STMT/DESC record; an absent `Server` reports the empty string; an ENV record reports the empty string; `SQLGetInfo(SQL_DATA_SOURCE_NAME)` returns the same value. | none / portable | Unit `diag_field_reads_connection_and_server_names`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_dynamic_function_statement_only` | On a STMT, `SQL_DIAG_DYNAMIC_FUNCTION` returns `SQL_SUCCESS` with the empty string and length 0, and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` returns `SQL_SUCCESS` with 0, before and after execute and with no records; on ENV/DBC/DESC both are `SQL_ERROR`. | none / portable | Unit `dynamic_function_fields_are_statement_header_fields`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_dynamic_function_buffer_rules` | `RecNumber` is ignored; a negative (or odd, W) `BufferLength` on `SQL_DIAG_DYNAMIC_FUNCTION` is `SQL_ERROR` with nothing written; a null character pointer succeeds with length 0; `BufferLength` 0 succeeds; a null `SQL_DIAG_DYNAMIC_FUNCTION_CODE` pointer is `SQL_ERROR`; `BufferLength` is ignored for the code. | none / portable | Unit `dynamic_function_fields_are_statement_header_fields`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_defined_but_undefined` | Every identifier in the defined set (1-12, -1247, -1248, -1249) returns `SQL_SUCCESS` on a valid handle/record with its value or the undefined value (0/empty/-1); 9999 is `SQL_ERROR`; the existing `SQL_ERROR` conditions (record below 1, negative/odd character length, statement-only fields on non-statement handles, `ROW_COUNT` in a non-executed state, null integer pointer) are kept. | none / portable | Unit `defined_diag_identifiers_succeed_and_invalid_ones_fail`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_new_string_truncation` | ANSI and W truncation of `SQL_DIAG_SUBCLASS_ORIGIN`, `SQL_DIAG_CONNECTION_NAME`, and `SQL_DIAG_SERVER_NAME` returns `SQL_SUCCESS_WITH_INFO`, keeps the full byte count, copies whole units, and posts no record. | none / portable | Unit `new_string_fields_truncate_and_report_bytes`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_new_string_negative_odd_buffer` | A negative `BufferLength` (ANSI and W) or an odd byte `BufferLength` (W) on the new character fields is `SQL_ERROR` with nothing written and no record. | none / portable | Unit `new_string_fields_reject_negative_and_odd_lengths`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_new_string_null_pointer` | A null `DiagInfoPtr` on the new character fields succeeds and still writes the full byte count; `BufferLength` 0 leaves the buffer untouched and succeeds. | none / portable | Unit `new_string_fields_tolerate_null_and_zero_length`; ABI `get_diag_field_record_fields_through_the_dll` |
| `diag_field_dm_copy_sequence_28000` | A failed `SQLDriverConnectW` against the mock returning `28000` answers the DM copy sequence: `SQLGetDiagRecW` twice and `SQLGetDiagFieldW` ids 8, 9, 10, 11 all return `SQL_SUCCESS`; the state is `28000`; class/subclass origin `"ISO 9075"`, connection name `"mock"`, server name empty. | none / portable | ABI `failed_driver_connect_w_answers_the_dm_copy_sequence` |
| `dm_config_failure_observed` | The DM tier observes the host `IM002`/`IM001` connect-failure record through `odbc32.dll` for both `SQLConnectW` and `SQLDriverConnectW`; an empty chain is a failure, not `unobserved`. | none / dm (operator/CI-run) | DM `config_failure.rs` |
| `dm_diagnostics_new_fields` | The DM tier reads `SQL_DIAG_SUBCLASS_ORIGIN`, `SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME` (agreeing with `SQLGetInfo(SQL_DATA_SOURCE_NAME)`), `SQL_DIAG_DYNAMIC_FUNCTION`, and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` through `odbc32.dll`. | none / dm (operator/CI-run) | DM `diagnostics.rs` |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

"SQLSTATE" below is the state of the record being read; `SQLGetDiagField`/
`SQLGetDiagFieldW` posts no record for any of its own outcomes. "Output" is the
buffer state after the call; lengths are bytes in the ANSI form and bytes in the
W form (2 x units for character fields). The `HY024` record is the ENV record
from `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION, 99)`; the `08003` record is the DBC
record from a pre-connect `SQLAllocHandle(STMT)`; the `HY092` record is the STMT
record from `SQLSetStmtAttr(stmt, SQL_ATTR_ROW_NUMBER, ...)`; the `42S02` record
is the STMT record from `select 1 FAIL` with `MOCK_SIDECAR_SQLSTATE=42S02` and
`MOCK_SIDECAR_MESSAGE=ab😀cd`; the `IM002` record is the config-failure DBC
record; the `28000` record is the failed `SQLDriverConnectW` DBC record.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `SQLGetDiagField`/`W` | ENV `HY024` (empty `class_origin`), `SQL_DIAG_CLASS_ORIGIN` | `SQL_SUCCESS` | `HY024` | `"ISO 9075"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | ENV `HY024`, `SQL_DIAG_SUBCLASS_ORIGIN` | `SQL_SUCCESS` | `HY024` | `"ISO 9075"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | ENV `HY024`, `SQL_DIAG_CONNECTION_NAME` | `SQL_SUCCESS` | `HY024` | empty; length 0 |
| `SQLGetDiagField`/`W` | ENV `HY024`, `SQL_DIAG_SERVER_NAME` | `SQL_SUCCESS` | `HY024` | empty; length 0 |
| `SQLGetDiagField`/`W` | ENV `HY024`, `SQL_DIAG_DYNAMIC_FUNCTION` | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagField`/`W` | ENV `HY024`, `SQL_DIAG_DYNAMIC_FUNCTION_CODE` | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagField`/`W` | DBC `08003`, `SQL_DIAG_SUBCLASS_ORIGIN` | `SQL_SUCCESS` | `08003` | `"ISO 9075"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | never-connected DBC, `SQL_DIAG_CONNECTION_NAME` / `SERVER_NAME` | `SQL_SUCCESS` | record state | empty; length 0 |
| `SQLGetDiagField`/`W` | DBC `IM002` from `DSN=mock;Server=db.example;`, `SQL_DIAG_SUBCLASS_ORIGIN` | `SQL_SUCCESS` | `IM002` | `"ODBC 3.0"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | DBC `IM002`, `SQL_DIAG_CONNECTION_NAME` | `SQL_SUCCESS` | `IM002` | `"mock"`; length 4 / 8 |
| `SQLGetDiagField`/`W` | DBC `IM002`, `SQL_DIAG_SERVER_NAME` | `SQL_SUCCESS` | `IM002` | `"db.example"`; length 10 / 20 |
| `SQLGetDiagField`/`W` | DBC `IM002` from `DRIVER={flex-odbc};Server=db.example;PWD=secret-sentinel`, `SQL_DIAG_CONNECTION_NAME` | `SQL_SUCCESS` | `IM002` | `DRIVER={flex-odbc};Server=db.example;PWD=***`; no sentinel |
| `SQLGetDiagField`/`W` | DBC `IM002` from a malformed string, `SQL_DIAG_CONNECTION_NAME` | `SQL_SUCCESS` | `IM002` | `<unparseable>` |
| `SQLGetDiagField`/`W` | STMT `42S02`, `SQL_DIAG_SUBCLASS_ORIGIN` | `SQL_SUCCESS` | `42S02` | `"ODBC 3.0"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | STMT `42S02`, `SQL_DIAG_CLASS_ORIGIN` | `SQL_SUCCESS` | `42S02` | `"ISO 9075"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | STMT `42S02`, `SQL_DIAG_CONNECTION_NAME` | `SQL_SUCCESS` | `42S02` | `"mock"`; length 4 / 8 |
| `SQLGetDiagField`/`W` | STMT `42S02`, `SQL_DIAG_SERVER_NAME` | `SQL_SUCCESS` | `42S02` | `"db.example"`; length 10 / 20 |
| `SQLGetDiagField`/`W` | STMT `HY092` (empty `class_origin`), `SQL_DIAG_CLASS_ORIGIN` | `SQL_SUCCESS` | `HY092` | `"ISO 9075"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | STMT `HY092`, `SQL_DIAG_SUBCLASS_ORIGIN` | `SQL_SUCCESS` | `HY092` | `"ISO 9075"` (HY092 is not in the list) |
| `SQLGetDiagField`/`W` | DBC `HY095` (from `SQLGetFunctions(dbc, 9999, ...)`), `SQL_DIAG_CLASS_ORIGIN` | `SQL_SUCCESS` | `HY095` | `"ISO 9075"`; length 8 / 16 |
| `SQLGetDiagField`/`W` | DBC `HY095` (from `SQLGetFunctions(dbc, 9999, ...)`), `SQL_DIAG_SUBCLASS_ORIGIN` | `SQL_SUCCESS` | `HY095` | `"ODBC 3.0"` |
| `SQLGetDiagField`/`W` | STMT, `SQL_DIAG_DYNAMIC_FUNCTION`, `RecNumber` 0/1/-5 | `SQL_SUCCESS` | record state | empty; length 0 |
| `SQLGetDiagField`/`W` | STMT, `SQL_DIAG_DYNAMIC_FUNCTION_CODE`, `RecNumber` 0/1/-5 | `SQL_SUCCESS` | record state | `SQLINTEGER` 0 |
| `SQLGetDiagField`/`W` | STMT, `SQL_DIAG_DYNAMIC_FUNCTION`, `BufferLength` -1 (or odd W) | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagField`/`W` | STMT, `SQL_DIAG_DYNAMIC_FUNCTION`, null pointer | `SQL_SUCCESS` | record state | no text; length 0 |
| `SQLGetDiagField`/`W` | STMT, `SQL_DIAG_DYNAMIC_FUNCTION_CODE`, null pointer | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagField`/`W` | ENV/DBC/DESC, `SQL_DIAG_DYNAMIC_FUNCTION` or `_CODE` | `SQL_ERROR` | none posted | nothing written |
| `SQLGetDiagField`/`W` | ENV record, `SQL_DIAG_ROW_NUMBER` / `COLUMN_NUMBER` unset | `SQL_SUCCESS` | record state | `-1` / `-1` |
| `SQLGetDiagField`/`W` | STMT with no records, `SQL_DIAG_CURSOR_ROW_COUNT` | `SQL_SUCCESS` | — | `-1` |
| `SQLGetDiagField`/`W` | STMT with no records, `SQL_DIAG_ROW_COUNT` | `SQL_ERROR` | none posted | nothing written (existing Appendix B rule) |
| `SQLGetDiagField`/`W` | any handle, identifier 9999 | `SQL_ERROR` | none posted | nothing written; no record added |
| `SQLGetDiagField`/`W` | `SQL_DIAG_CONNECTION_NAME` `"mock"`, ANSI `BufferLength` 4 | `SQL_SUCCESS_WITH_INFO` | record state | `"moc"` + NUL; length 4 |
| `SQLGetDiagFieldW` | `SQL_DIAG_CONNECTION_NAME` `"mock"`, `BufferLength` 4 | `SQL_SUCCESS_WITH_INFO` | record state | `"m"` + NUL (2 units); length 8 |
| `SQLGetDiagFieldW` | `SQL_DIAG_CONNECTION_NAME` `"mock"`, `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | record state | `"mo"` + NUL (3 units); length 8 |
| `SQLGetDiagField`/`W` | `SQL_DIAG_SUBCLASS_ORIGIN` `"ODBC 3.0"`, ANSI `BufferLength` 4 / W `BufferLength` 4 | `SQL_SUCCESS_WITH_INFO` | record state | `"ODB"` + NUL / `"O"` + NUL; length 8 / 16 |
| `SQLGetDiagField`/`W` | `SQL_DIAG_SERVER_NAME` `"db.example"`, ANSI `BufferLength` 6 / W `BufferLength` 6 | `SQL_SUCCESS_WITH_INFO` | record state | `"db.ex"` + NUL / `"db"` + NUL; length 10 / 20 |
| `SQLGetDiagField`/`W` | new character field, `BufferLength` -1 (ANSI/W) or 7 (W) | `SQL_ERROR` | none posted | nothing written; no record added |
| `SQLGetDiagField`/`W` | new character field, null `DiagInfoPtr`, nonzero `BufferLength` | `SQL_SUCCESS` | record state | no text; full byte count |
| `SQLGetDiagField`/`W` | new character field, `BufferLength` 0 | `SQL_SUCCESS` | record state | buffer untouched; full byte count |
| `SQLGetInfo` | open DBC with `Server=db.example`, `SQL_DATA_SOURCE_NAME` | `SQL_SUCCESS` | — | `"db.example"`; length 10 |
| `SQLGetInfoW` | open DBC with `Server=db.example`, `SQL_DATA_SOURCE_NAME` | `SQL_SUCCESS` | — | `"db.example"` UTF-16LE; length 20 bytes |
| `SQLGetInfo` | never-connected DBC, `SQL_DATA_SOURCE_NAME` | `SQL_SUCCESS` | — | empty; length 0 |
| `SQLGetDiagRecW` | failed `SQLDriverConnectW` (`auth-reject`), `sqlstate` only, `BufferLength` 0 | `SQL_SUCCESS` | `28000` | state `28000`; length 48 units (the message length) |
| `SQLGetDiagRecW` | same record, `sqlstate` NULL, `BufferLength` 121 | `SQL_SUCCESS` | `28000` | native 0; message `"the sidecar rejected the authentication material"`; length 48 units |
| `SQLGetDiagFieldW` | same record, id 8 / 9 / 10 / 11 | `SQL_SUCCESS` | `28000` | `"ISO 9075"` / `"ISO 9075"` / `"mock"` / empty |

## Test plan

### Unit tests in `sdk/src/odbc/ffi/diagnostics.rs`

Add to the existing `#[cfg(test)] mod tests` (the module already has
`dbc_with_config_failure`, `diag_field_reads_number_state_and_message`,
`diag_field_reads_row_column_and_class_origin`, and
`cursor_row_count_is_a_statement_header_field`):

- `subclass_origin_follows_the_reference_list`: loop over the 42 reference
  codes, set an ENV record with each state, read `SQL_DIAG_SUBCLASS_ORIGIN`
  through ANSI and W, and assert `"ODBC 3.0"`; loop over the non-list states
  (`IM009`, `HY000`, `HY092`, `HY096`, `HY104`, `HY106`, `HY108`, `HYC00`,
  `01004`, `22003`, `28000`, `08003`) and assert `"ISO 9075"`. Also assert
  `SQL_DIAG_CLASS_ORIGIN` per ADR 0035: `HY000`, `HYT00`, `HYT01`, `HY092`,
  and `42S02` derive `"ISO 9075"`; `IM001` derives `"ODBC 3.0"`; an explicit
  sidecar `Diagnostic.class_origin` passes through unchanged. Update
  `class_origin_defaults_follow_the_sqlstate_class` in
  `sdk/src/odbc/ffi/diagnostics.rs` so `HY000`/`HYT00`/`HYT01` expect
  `"ISO 9075"` while `IM001` stays `"ODBC 3.0"`.
- `diag_field_reads_connection_and_server_names`: allocate a config-failed ENV
  and DBC, call `connect::connect(&dbc, "DSN=mock;Server=db.example;PWD=secret-sentinel", false)`
  -> `SQL_ERROR`/`IM002`; read `SQL_DIAG_CONNECTION_NAME` (`"mock"`),
  `SQL_DIAG_SERVER_NAME` (`"db.example"`), and `SQL_DIAG_SUBCLASS_ORIGIN`
  (`"ODBC 3.0"` for `IM002`) through ANSI and W; assert
  `info::get_info(&dbc, 2)` is `InfoValue::Text("db.example")`; assert the
  secret sentinel never appears in the connection name. Also test a
  never-connected DBC (empty name/server), an ENV record (empty name/server),
  and a STMT/DESC record inheriting the connection's name/server (post a record
  on the STMT/DESC directly through `diags().set`).
- `connection_name_redacts_secrets_and_malformed_strings`: config-failed DBC
  with `connect::connect(&dbc, "DRIVER={flex-odbc};Server=db.example;PWD=secret-sentinel", false)`
  -> connection name `DRIVER={flex-odbc};Server=db.example;PWD=***`, no
  sentinel; with `"DRIVER={unterminated"` -> `<unparseable>`; with
  `"DSN=mock;PWD=secret-sentinel"` -> `"mock"` (DSN wins, no sentinel). Also
  call `SQLConnect`/`SQLConnectW` on a config-failed DBC with server `"mock"`
  and password `"secret-sentinel"` -> connection name `"mock"`, no sentinel.
- `dynamic_function_fields_are_statement_header_fields`: allocate ENV, DBC,
  STMT, DESC; on the STMT, `SQL_DIAG_DYNAMIC_FUNCTION` -> `SQL_SUCCESS`, empty,
  length 0, and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` -> `SQL_SUCCESS`, 0, for
  `RecNumber` 0, 1, -5 and `BufferLength` -1, 0, 8 (integer code ignores
  `BufferLength`); negative/odd `BufferLength` on the string -> `SQL_ERROR`;
  null string pointer -> `SQL_SUCCESS`, length 0; null code pointer ->
  `SQL_ERROR`; on ENV/DBC/DESC both -> `SQL_ERROR`. Repeat the W form.
- `defined_diag_identifiers_succeed_and_invalid_ones_fail`: on an ENV with a
  record, read every defined identifier (1-12, -1247, -1248, -1249) and assert
  `SQL_SUCCESS` with the expected value or undefined value (0/empty/-1); on a
  STMT with no records, assert the header fields succeed (`NUMBER` 0,
  `RETURNCODE` `SQL_SUCCESS`, `CURSOR_ROW_COUNT` -1, `DYNAMIC_FUNCTION` empty,
  `DYNAMIC_FUNCTION_CODE` 0) and `ROW_COUNT` is `SQL_ERROR`; record fields on
  the no-record STMT are `SQL_NO_DATA`; identifier 9999 is `SQL_ERROR` with
  nothing written and no record added; record fields with `RecNumber` 0/-1 are
  `SQL_ERROR`.
- `new_string_fields_truncate_and_report_bytes`: config-failed DBC with
  `DSN=mock;Server=db.example;`; ANSI `SQL_DIAG_CONNECTION_NAME` with
  `BufferLength` 4 -> `"moc"` + NUL, `SQL_SUCCESS_WITH_INFO`, length 4; W with
  `BufferLength` 4 -> `"m"` + NUL, length 8; W with `BufferLength` 6 -> `"mo"`
  + NUL, length 8; `SQL_DIAG_SUBCLASS_ORIGIN` `"ODBC 3.0"` with ANSI 4 / W 4 ->
  `"ODB"` / `"O"`, length 8 / 16; `SQL_DIAG_SERVER_NAME` `"db.example"` with
  ANSI 6 / W 6 -> `"db.ex"` / `"db"`, length 10 / 20; after each warning,
  `SQL_DIAG_NUMBER` is unchanged and `SQLGetDiagRec(..., 2, ...)` is
  `SQL_NO_DATA` (no `01004` record).
- `new_string_fields_reject_negative_and_odd_lengths`: ANSI and W negative
  `BufferLength` and W odd `BufferLength` on `SQL_DIAG_SUBCLASS_ORIGIN`,
  `SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, and
  `SQL_DIAG_DYNAMIC_FUNCTION` -> `SQL_ERROR`, buffer and `StringLengthPtr`
  sentinels untouched, `SQL_DIAG_NUMBER` unchanged.
- `new_string_fields_tolerate_null_and_zero_length`: null `DiagInfoPtr` with a
  nonzero `BufferLength` -> `SQL_SUCCESS`, full byte count written, no text;
  `BufferLength` 0 -> `SQL_SUCCESS`, buffer untouched, full byte count written.
- `diag_field_new_string_fields_ansi_w_parity`: the same record read through
  ANSI and W has equal text for `SQL_DIAG_SUBCLASS_ORIGIN`,
  `SQL_DIAG_CONNECTION_NAME`, and `SQL_DIAG_SERVER_NAME`; ANSI reports the
  byte count and W reports 2 x units.

### ABI tests in `sdk/abi-tests/tests/diagnostics.rs`

Add the constants to `sdk/abi-tests/tests/common/mod.rs`:
`SQL_DIAG_ROW_COUNT = 3`, `SQL_DIAG_DYNAMIC_FUNCTION = 7`,
`SQL_DIAG_CLASS_ORIGIN = 8`, `SQL_DIAG_SUBCLASS_ORIGIN = 9`,
`SQL_DIAG_CONNECTION_NAME = 10`, `SQL_DIAG_SERVER_NAME = 11`,
`SQL_DIAG_DYNAMIC_FUNCTION_CODE = 12`, `SQL_DIAG_COLUMN_NUMBER = -1247`,
`SQL_DIAG_ROW_NUMBER = -1248`, `SQL_DIAG_CURSOR_ROW_COUNT = -1249`,
`SQL_DIAG_UNKNOWN_STATEMENT = 0`, and `SQL_DATA_SOURCE_NAME = 2`.

Add two tests:

1. `get_diag_field_record_fields_through_the_dll`: mirror
   `get_diag_field_w_through_the_dll` (same `DriverConfigFixture::with_sidecar`,
   `EnvGuard`, `MOCK_SIDECAR_SQLSTATE=42S02`, `MOCK_SIDECAR_MESSAGE=ab😀cd`,
   `library()`, cleanup). Resolve `SQLAllocHandle`, `SQLFreeHandle`,
   `SQLSetEnvAttr`, `SQLSetStmtAttr`, `SQLGetDiagRec`, `SQLGetDiagField`,
   `SQLGetDiagFieldW`, `SQLDriverConnectW`, `SQLExecDirectW`, `SQLDisconnect`,
   `SQLGetInfo`, `SQLGetInfoW`, `SQLGetFunctions`, and `SQLGetDescField`.
   Steps:
   - ENV `HY024` record (host-generated, empty `class_origin`):
     `SQL_DIAG_CLASS_ORIGIN` `"ISO 9075"` (ANSI and W; length 8 / 16) and
     `SQL_DIAG_SUBCLASS_ORIGIN` `"ISO 9075"` (ANSI and W),
     `SQL_DIAG_CONNECTION_NAME`/`SERVER_NAME` empty, `SQL_DIAG_DYNAMIC_FUNCTION`
     and `_CODE` `SQL_ERROR`.
   - DBC `08003` record: `SQL_DIAG_SUBCLASS_ORIGIN` `"ISO 9075"`,
     `SQL_DIAG_CONNECTION_NAME`/`SERVER_NAME` empty (never connected).
   - Connect with `SQLDriverConnectW` and `wide("DSN=mock;Server=db.example;")`
     -> `SQL_SUCCESS`; allocate STMT and DESC.
   - `SQLGetInfo(dbc, SQL_DATA_SOURCE_NAME, ...)` -> `"db.example"`, length 10;
     `SQLGetInfoW` -> UTF-16LE `"db.example"`, length 20 bytes.
   - `SQLGetFunctions(dbc, 9999, ...)` -> `SQL_ERROR`/`HY095`; read
     `SQL_DIAG_SUBCLASS_ORIGIN` on the DBC -> `"ODBC 3.0"` and
     `SQL_DIAG_CLASS_ORIGIN` (empty `class_origin`) -> `"ISO 9075"` (ANSI 8
     bytes / W 16 bytes).
   - Execute `wide("select 1 FAIL")` -> `SQL_ERROR`/`42S02`; read
     `SQL_DIAG_SUBCLASS_ORIGIN` `"ODBC 3.0"`, `SQL_DIAG_CLASS_ORIGIN`
     `"ISO 9075"`, `SQL_DIAG_CONNECTION_NAME` `"mock"`, `SQL_DIAG_SERVER_NAME`
     `"db.example"`, `SQL_DIAG_DYNAMIC_FUNCTION` empty/length 0,
     `SQL_DIAG_DYNAMIC_FUNCTION_CODE` 0, `SQL_DIAG_ROW_NUMBER`/`COLUMN_NUMBER`
     -1, `SQL_DIAG_CURSOR_ROW_COUNT` -1, `SQL_DIAG_ROW_COUNT` `SQL_ERROR`.
   - `SQLSetStmtAttr(stmt, SQL_ATTR_ROW_NUMBER, null, 0)` -> `HY092`; read
     `SQL_DIAG_SUBCLASS_ORIGIN` -> `"ISO 9075"` (HY092 is not in the list) and
     `SQL_DIAG_CLASS_ORIGIN` (empty `class_origin`) -> `"ISO 9075"` (ANSI 8
     bytes / W 16 bytes).
   - Stage a DESC record with `SQLGetDescField(desc, 0, 9999, ...)` ->
     `SQL_ERROR`/`HY091`; read `SQL_DIAG_CONNECTION_NAME` `"mock"` and
     `SQL_DIAG_SERVER_NAME` `"db.example"` on the DESC.
   - Truncation: ANSI `SQL_DIAG_CONNECTION_NAME` with `BufferLength` 4 ->
     `"moc"` + NUL, `SQL_SUCCESS_WITH_INFO`, length 4; W with `BufferLength` 4
     -> `"m"` + NUL, length 8; W with `BufferLength` 6 -> `"mo"` + NUL, length
     8; `SQL_DIAG_SUBCLASS_ORIGIN` `"ODBC 3.0"` with ANSI 4 / W 4 -> `"ODB"` /
     `"O"`, length 8 / 16; `SQL_DIAG_SERVER_NAME` `"db.example"` with ANSI 6 /
     W 6 -> `"db.ex"` / `"db"`, length 10 / 20; no record posted.
   - Negative/odd `BufferLength`: ANSI/W -1 and W 7 on the new character fields
     -> `SQL_ERROR`, nothing written, `SQL_DIAG_NUMBER` unchanged.
   - Null pointer and zero length: null `DiagInfoPtr` -> `SQL_SUCCESS`, full
     byte count; `BufferLength` 0 -> `SQL_SUCCESS`, buffer untouched, full byte
     count.
   - Defined-but-undefined: on the STMT with no records (a fresh STMT),
     `SQL_DIAG_DYNAMIC_FUNCTION` -> `SQL_SUCCESS`, empty, length 0;
     `SQL_DIAG_DYNAMIC_FUNCTION_CODE` -> `SQL_SUCCESS`, 0;
     `SQL_DIAG_CURSOR_ROW_COUNT` -> `SQL_SUCCESS`, -1; `SQL_DIAG_ROW_COUNT` ->
     `SQL_ERROR`; identifier 9999 -> `SQL_ERROR` with nothing written and no
     record added.
   - ANSI/W parity: compare the text and lengths for the new fields.
   - Cleanup: free the DESC before `SQLDisconnect`; after `SQLDisconnect` free
     the DBC and ENV under the lock and remove `MOCK_SIDECAR_*` and
     `FLEX_ODBC_CONFIG`.

2. `failed_driver_connect_w_answers_the_dm_copy_sequence`: use
   `with_mock_env("auth-reject", &[], |library| { ... })` (the same helper as
   `auth_abi.rs::sidecar_rejection_reports_28000_via_diag_rec`). Allocate an
   ENV/DBC pair (`alloc_pair`), call `SQLDriverConnectW` with
   `wide("DSN=mock;UID=user;PWD=password")` and `SQL_DRIVER_NOPROMPT` ->
   `SQL_ERROR`. Then replay the DM copy sequence:
   - `SQLGetDiagRecW(DBC, dbc, 1, state, NULL, NULL, 0, &mut len)` ->
     `SQL_SUCCESS`, `len` 48 (the message length), state `28000`;
   - `SQLGetDiagRecW(DBC, dbc, 1, NULL, &mut native, msg, 121, &mut len)` ->
     `SQL_SUCCESS`, `native` 0, `len` 48, message
     `"the sidecar rejected the authentication material"`;
   - `SQLGetDiagFieldW(DBC, dbc, 1, 8, buf, 64, &mut len)` -> `SQL_SUCCESS`,
     `"ISO 9075"`, length 16;
   - id 9 -> `SQL_SUCCESS`, `"ISO 9075"`, length 16;
   - id 10 -> `SQL_SUCCESS`, `"mock"`, length 8;
   - id 11 -> `SQL_SUCCESS`, empty, length 0.
   Assert the state is `28000` and free the pair (`free_pair`). Do not print
   the connection string or credentials.

Related ABI update (ADR 0035): the existing `diag_message_prefix_through_the_dll`
HY092 `SQL_DIAG_CLASS_ORIGIN` assertion changes from `"ODBC 3.0"` to
`"ISO 9075"` (ANSI 8 bytes); its message-prefix contract is otherwise unchanged.

### DM harness updates

- `test-harness/src/dm/config_failure.rs`: change the classification so an
  empty chain on both the DBC and the ENV is a failure (`FAIL ... classification=unobserved`)
  rather than a passing observation; `pass-through` (a record carries the
  expected host state) is the expected pass; `dm-substituted` remains a printed
  observation with a note. Update the module doc comment and the `SUMMARY`
  line. The DM tier is operator/CI-run (`scripts/test-dm.ps1` is denied in lane
  settings), so the change is prepared and handed to the operator.
- `test-harness/src/dm/diagnostics.rs`: add the new identifier constants and
  checks in `check_record_fields`/`check_wide`: `SQL_DIAG_SUBCLASS_ORIGIN` for
  the `HY000` record is `"ISO 9075"`; `SQL_DIAG_CONNECTION_NAME` succeeds with a
  non-empty value; `SQL_DIAG_SERVER_NAME` succeeds and equals
  `SQLGetInfo(SQL_DATA_SOURCE_NAME)`; `SQL_DIAG_DYNAMIC_FUNCTION` succeeds with
  the empty string and `SQL_DIAG_DYNAMIC_FUNCTION_CODE` succeeds with 0 on the
  statement.

### Docs updates

- `docs/test-specs/phase-5/sql-get-diag-field-w.md`: update Resolved decision 2
  and the "Defined-but-unimplemented fields" note in Conflicts/pending to point
  at this spec and state that the remaining fields are now implemented on both
  forms.
- `docs/developer/conformance-matrix.md`: update the `SQLGetDiagField` and
  `SQLGetDiagFieldW` rows (112-113) with the new fields, derivations, the
  defined-but-undefined rule, and the new tests.
- `docs/audits/compliance/agreed-findings.md`: update C4-9's status to resolved by
  `sql-get-diag-field-record-fields` with the spec and tests.
- `docs/archive/deferred/open.md` and `docs/archive/deferred/archive/2026-12.md`: close
  `DEF-2026-12-16-phase-10-part-6-diagnostic-completeness` in the same PR
  (status `resolved (2026-12-21, sql-get-diag-field-record-fields)`, remove it
  from `open.md`); leave `DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin`
  open and untouched.
- `docs/archive/agent-changes/sql-get-diag-field-record-fields-rule.md`: operator-applied
  draft for the diagnostics bullet in `.claude/rules/odbc-behavior.md`.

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
- Every scenario in this spec is host-local (`none / portable`) or DM-tier
  (`none / dm`) and has no `ScenarioDefinition`: `REQUIRED_SCENARIOS`,
  `test-data/expected/*`, the golden set, and `PENDING_REPLAY` are unchanged.
  The direct-FFI ABI tests and unit tests are the oracle; the DM-tier rows are
  operator/CI-run.
- Outcomes: `diag_field_subclass_origin_list`,
  `diag_field_subclass_origin_ansi_w_parity`,
  `diag_field_connection_name_dsn`, `diag_field_connection_name_redacted`,
  `diag_field_server_name`, `diag_field_dynamic_function_statement_only`,
  `diag_field_dynamic_function_buffer_rules`,
  `diag_field_defined_but_undefined`, `diag_field_new_string_truncation`,
  `diag_field_new_string_negative_odd_buffer`,
  `diag_field_new_string_null_pointer`, and
  `diag_field_dm_copy_sequence_28000` are green in the named unit/ABI test once
  the coder implements the contract (the fixture commit is red by design,
  test-first). `dm_config_failure_observed` and `dm_diagnostics_new_fields` are
  prepared in the DM harness and handed to the operator/CI for verification.
- ADR 0035 class-origin assertions are host-local in the unit and ABI tests
  (`HY000`/`HYT00`/`HYT01`/`HY092`/`HY095` → `"ISO 9075"`, `IM001` →
  `"ODBC 3.0"`, explicit sidecar passthrough); no scenario, golden-set, or
  `PENDING_REPLAY` entry changes.
- Assertions: direct `assert_eq!` in the unit and ABI tests for the return
  code, the exact text, the byte `StringLengthPtr`, the `SQLINTEGER`/`SQLLEN`
  header values, and the untouched sentinels; ANSI `SQLGetDiagRec` proves no
  record was posted; `SQLGetInfo`/`SQLGetInfoW` prove the server-name
  agreement. No `step_matches` changes.

## Shared-file updates (coder)

- `sdk/src/odbc/ffi/diagnostics.rs`: add the identifier constants
  `SQL_DIAG_DYNAMIC_FUNCTION = 7`, `SQL_DIAG_SUBCLASS_ORIGIN = 9`,
  `SQL_DIAG_CONNECTION_NAME = 10`, `SQL_DIAG_SERVER_NAME = 11`,
  `SQL_DIAG_DYNAMIC_FUNCTION_CODE = 12`, and `SQL_DIAG_UNKNOWN_STATEMENT = 0`;
  add the 42-code subclass-origin derivation; add the new header and record
  branches to both `SQLGetDiagField` and `get_diag_field_w`; add the
  defined-set check so a defined-but-undefined identifier returns `SQL_SUCCESS`
  with 0/empty and only an invalid identifier is `SQL_ERROR`; reuse
  `write_bytes`/`write_wide_output_string_bytes` for the new character fields.
  No protocol change.
- `sdk/src/odbc/handles/connection.rs`: store the connection name and server
  name on `Connection` (with accessors) and update them at the connect attempt;
  the values persist until the DBC is freed.
- `sdk/src/odbc/connect.rs` and `sdk/src/odbc/ffi/connection.rs`: record the
  identity at the start of `SQLConnect`/`SQLConnectW`/`SQLDriverConnect`/
  `SQLDriverConnectW` before the config-failure precheck and before any
  request; parse the non-empty `DSN`/`Server` values with
  `ConnectionString::parse_lenient`; use
  `trace_redact_connection_string(input, schema)` for the no-DSN connection
  name; update the server name from the resolved/forwarded string after
  `resolved_connection_string` succeeds.
- `sdk/src/odbc/info.rs` and `sdk/src/odbc/mod.rs`: add
  `SQL_DATA_SOURCE_NAME` (InfoType 2) as a host-owned text value returning the
  connection's server name (empty when unknown); add the constant if it is not
  already defined; update `is_host_owned`/the FFI availability gate so it is
  answerable on an allocated-but-never-connected DBC and `08003` after a later
  disconnect.
- `sdk/abi-tests/tests/common/mod.rs`: add the diagnostic and
  `SQL_DATA_SOURCE_NAME` constants listed in the test plan.
- `sdk/abi-tests/tests/diagnostics.rs`: add the two ABI tests.
- `test-harness/src/dm/config_failure.rs` and
  `test-harness/src/dm/diagnostics.rs`: the DM-tier changes above.
- Docs: the five files listed under "Docs updates".

## Conflicts / pending

- **No SQLSTATE table on the reference page.** This spec reproduces the page's
  Diagnostics return-value rules and assigns no SQLSTATE to
  `SQLGetDiagField`/`SQLGetDiagFieldW`'s own outcomes. `SQL_ERROR` (record
  below 1, negative or odd character `BufferLength`, invalid identifier,
  statement-only field on a non-statement handle), `SQL_NO_DATA`, and
  truncation's `SQL_SUCCESS_WITH_INFO` carry no diagnostic record; there is no
  `HY090`, `HY091`, `HYC00`, or `01004`. This is a property of the reference,
  not a capture conflict.
- **`SQL_DIAG_CLASS_ORIGIN` HY/HYT deviation (ADR 0035) — resolved.** The
  reference's `SQL_DIAG_CLASS_ORIGIN` row names only class `IM` as
  `"ODBC 3.0"`; ISO/IEC 9075-3 SQL/CLI subclause 5.3.7 defines class `HY` as
  "CLI-specific condition". ADR 0035 decided class `HY` (including `HYTxx`) →
  `"ISO 9075"`; task `sql-diag-class-origin-hy-iso` implements it
  (`default_class_origin` returns `"ODBC 3.0"` only for class `IM` and
  `"ISO 9075"` for every other class; an explicit sidecar `class_origin`
  passes through unchanged). `SQL_DIAG_SUBCLASS_ORIGIN` follows the
  reference's explicit 42-code list, so `HY000`/`HY092` are `"ISO 9075"`
  there while `HYT00`/`HY095` are `"ODBC 3.0"`; the class origin is
  `"ISO 9075"` for all of them. The owner decision
  `DEF-2026-12-16-sql-diag-class-origin-for-the-odbc-defin` is resolved by
  ADR 0035.
- **`SQL_DIAG_ROW_COUNT` in a non-executed state.** The reference's state table
  (Appendix B) and `docs/test-specs/phase-11/stmt-state-conformance.md` pin
  `SQL_ERROR` for `SQL_DIAG_ROW_COUNT` on a statement in S1/S2/S3/S8-S10. The
  defined-but-undefined rule does not override that state rule; the new tests
  keep it.
- **`SQL_DIAG_DYNAMIC_FUNCTION(_CODE)` returns Unknown.** The host does not
  classify statements, so both fields return the reference's Unknown value
  (empty string / `SQL_DIAG_UNKNOWN_STATEMENT` 0) in every statement state.
  The reference allows driver-defined values and the Unknown row; a future
  classifier can return the table's values.
- **`SQL_DIAG_CONNECTION_NAME` is driver-defined.** The host derivation (DSN
  name, else the fail-closed redacted connection string, else empty) is pinned
  in Resolved decision 2. The redactor uses the resolved driver's setup schema
  when available and `None` otherwise; the seven reserved secret keys are
  always redacted, and a malformed string becomes `<unparseable>`.
- **`SQL_DIAG_SERVER_NAME` / `SQLGetInfo(SQL_DATA_SOURCE_NAME)` agreement.**
  `SQL_DATA_SOURCE_NAME` becomes host-owned and returns the connection's server
  name. On an open connection the two calls agree; on a never-connected DBC
  both are empty; after a later disconnect `SQLGetInfo(SQL_DATA_SOURCE_NAME)`
  is `08003` (the existing host-owned rule) while `SQL_DIAG_SERVER_NAME` remains
  readable from the stored identity. The agreement is pinned on an open
  connection.
- **No SQL Server capture exists** for these fields; the unit tests and the
  direct-FFI ABI tests are the only oracle. The capture-based replay set is
  unchanged.
- **DM tier is operator/CI-run.** `scripts/test-dm.ps1` is denied in lane
  settings, so the `config_failure.rs` and `diagnostics.rs` changes are
  prepared and handed to the operator/CI for verification. The direct-FFI
  `IM002`/`IM001` contract is unchanged.
- `SQL_HANDLE_SENV`, `SQL_HANDLE_DBC_INFO_TOKEN`, and the asynchronous
  notification `SQL_ERROR` condition are outside this host's handle model and
  are not implemented or tested.
- **`SQL_DIAG_NATIVE` nonzero** cannot be staged: the mock exposes no
  native-error override and every reachable record stores 0. The field's
  pass-through is asserted at 0.

## Resolved / out of scope

All decisions resolved 2026-12-21.

1. **Statement classification for `SQL_DIAG_DYNAMIC_FUNCTION(_CODE)`** is out of
   scope; the host returns the Unknown value.
2. **`SQL_DIAG_CLASS_ORIGIN` for class `HY`/`HYT`** is resolved by ADR 0035
   and implemented by task `sql-diag-class-origin-hy-iso`: class `HY` (and
   `HYT00`/`HYT01`) derives `"ISO 9075"`, class `IM` stays `"ODBC 3.0"`, and
   an explicit sidecar value passes through unchanged.
3. **Changing `SQL_DIAG_ROW_COUNT` in a non-executed state** is out of scope;
   the existing Appendix B rule stays.
4. **Protocol changes** are out of scope; all fields are host-local.
5. **New baseline scenarios** are out of scope; no SQL Server capture exists.
