# SQLGetInfo (Phase 4)

## Reference

- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  - refetched 2026-12-15; syntax, arguments, return codes, diagnostics, the
  character-vs-numeric buffer rules, the "Information Types" table, and the
  default values for unsupported or inapplicable information types.
- [SQLGetData function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17)
  - `SQL_GETDATA_EXTENSIONS` bits (`SQL_GD_ANY_COLUMN` 0x1,
  `SQL_GD_ANY_ORDER` 0x2, `SQL_GD_BLOCK` 0x4, `SQL_GD_BOUND` 0x8).
- `um/sql.h` and `um/sqlext.h` (Windows SDK 10.0.26100.0), read through the
  windows-sys-generated constants in
  `target/info-types/windows-sys-search.rs` - the numeric InfoType defines
  (`SQL_INFO_FIRST` 0, `SQL_INFO_LAST` 114, `SQL_INFO_DRIVER_START` 1000) and
  the `SQL_GD_*` bit values. The reference page states that the reserved and
  driver-specific ranges exist but gives no numeric boundary; the header values
  are the numeric source.
- `microsoft/ODBC-Specification`, `Windows/inc/sqlext.h` - the ODBC 3.0 header
  block's conversion InfoTypes that the Learn page omits or versions
  early: `SQL_CONVERT_WCHAR` 122, `SQL_CONVERT_INTERVAL_DAY_TIME` 123,
  `SQL_CONVERT_INTERVAL_YEAR_MONTH` 124, `SQL_CONVERT_WLONGVARCHAR` 125, and
  `SQL_CONVERT_WVARCHAR` 126, each an `SQLUINTEGER` bitmask whose default is 0.
  The header's 125 is `SQL_CONVERT_WLONGVARCHAR` and 126 is
  `SQL_CONVERT_WVARCHAR`; an earlier task record had those two swapped, and
  the header is authoritative. The same header places 122-126 in its ODBC 3.0
  block and `SQL_CONVERT_GUID` 173 in its ODBC 3.5 block.

The reference page named `appendixes/sqlgetinfo-information-types` in the
task returns HTTP 404; the InfoType descriptions are on the function page's
"Information Types" table, which is the source used here.

**Reference-page gap.** The Learn "Information Types" table does not list the
three W conversion InfoTypes (`SQL_CONVERT_WCHAR`,
`SQL_CONVERT_WLONGVARCHAR`, `SQL_CONVERT_WVARCHAR`): its merged
`SQL_CONVERT_*` row names 22 types, and the "Conversion Information" prose
names 21 (it also omits `SQL_CONVERT_GUID`). This is a documentation omission,
not a driver deviation; the values and the `SQLUINTEGER` format come from the
ODBC 3.0 `sqlext.h` block, and the 0 default is the reference's default-value
rule for an inapplicable `SQLUINTEGER` bitmask. The page's own `SQL_CVT_*`
labels agree on the versions: `SQL_CVT_INTERVAL_DAY_TIME` and
`SQL_CVT_INTERVAL_YEAR_MONTH` are ODBC 3.0 (the merged row's version cell says
1.0), and `SQL_CVT_GUID` is ODBC 3.5.

ANSI `SQLGetInfo` fixtures. `SQLGetInfoW` inherits the same InfoType
classification through `info::get_info` and differs only in UTF-16LE output and
byte-counted `BufferLength`/`StringLengthPtr` (Phase 5 fixture work).

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

> When **SQLGetInfo** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
> associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
> *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
> following table lists the SQLSTATE values typically returned by **SQLGetInfo**
> and explains each one in the context of this function; the notation "(DM)"
> precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
> return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
> otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \*\*InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \*\*StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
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

The page is internally inconsistent about `HYC00`: the SQLSTATE table says
"Optional field not implemented", while the Comments paragraph says "Optional
feature not implemented". The captured driver message also uses "feature". The
SQLSTATE is `HYC00` either way; only the state is asserted.

### Connection requirement (verbatim)

> All calls to **SQLGetInfo** require an open connection, except when the
> *InfoType* is SQL_ODBC_VER, which returns the version of the Driver Manager.

This agrees with the `08003` row above: of the ODBC-reserved information
types, only `SQL_ODBC_VER` can be returned without an open connection.

### Argument rules

- *ConnectionHandle* [Input] Connection handle.
- *InfoType* [Input] Type of information.
- *InfoValuePtr* [Output] Pointer to a buffer in which to return the
  information. Depending on the *InfoType* requested, the information returned
  will be one of the following: a null-terminated character string, an
  SQLUSMALLINT value, an SQLUINTEGER bitmask, an SQLUINTEGER flag, an SQLUINTEGER
  binary value, or a SQLULEN value.
- If the *InfoType* argument is SQL\_DRIVER\_HDESC or SQL\_DRIVER\_HSTMT, the
  *InfoValuePtr* argument is both input and output. (See the SQL\_DRIVER\_HDESC
  or SQL\_DRIVER\_HSTMT descriptors later in this function description for more
  information.)
- If *InfoValuePtr* is NULL, *StringLengthPtr* will still return the total
  number of bytes (excluding the null-termination character for character data)
  available to return in the buffer pointed to by *InfoValuePtr*.
- *BufferLength* [Input] Length of the \*\*InfoValuePtr* buffer. If the value in
  *\*InfoValuePtr* is not a character string or if *InfoValuePtr* is a null
  pointer, the *BufferLength* argument is ignored. The driver assumes that the
  size of *\*InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER, based on the
  *InfoType*. If *\*InfoValuePtr* is a Unicode string (when calling
  **SQLGetInfoW**), the *BufferLength* argument must be an even number; if not,
  SQLSTATE HY090 (Invalid string or buffer length) is returned.
- *StringLengthPtr* [Output] Pointer to a buffer in which to return the total
  number of bytes (excluding the null-termination character for character data)
  available to return in \*\*InfoValuePtr*.
- For character data, if the number of bytes available to return is greater than
  or equal to *BufferLength*, the information in \*\*InfoValuePtr* is truncated
  to *BufferLength* bytes minus the length of a null-termination character and
  is null-terminated by the driver.
- For all other types of data, the value of *BufferLength* is ignored and the
  driver assumes the size of \*\*InfoValuePtr* is SQLUSMALLINT or SQLUINTEGER,
  depending on the *InfoType*.

### SQL_DRIVER_ODBC_VER (verbatim)

| SQL\_DRIVER\_ODBC\_VER | 2.0 | A character string with the version of ODBC that the driver supports. The version is of the form ##.##, where the first two digits are the major version and the next two digits are the minor version. SQL\_SPEC\_MAJOR and SQL\_SPEC\_MINOR define the major and minor version numbers. For the version of ODBC described in this manual, these are 3 and 0, and the driver should return "03.00".The ODBC Driver Manager will not modify the return value of SQLGetInfo(SQL\_DRIVER\_ODBC\_VER) to maintain backward compatibility for existing applications. The driver specifies which value will be returned. However, a driver that supports C data type extensibility must return 3.8 (or higher) when an application calls **SQLSetEnvAttr** to set SQL\_ATTR\_ODBC\_VERSION to 3.8. For more information, see [C Data Types in ODBC](../develop-app/c-data-types-in-odbc). |

The reference leaves the value to the driver and requires 3.8 (or higher) only
for a driver that supports C data type extensibility. This driver targets ODBC
3.5, so its host-owned answer is `"03.50"`. The SQL Server capture (`SQLSRV32`)
records its own `"03.52"`; that is the captured driver's value, not the host
expectation.

### SQL_ODBC_VER (verbatim)

| SQL\_ODBC\_VER | 1.0 | A character string with the version of ODBC to which the Driver Manager conforms. The version is of the form ##.##.0000, where the first two digits are the major version and the next two digits are the minor version. This is implemented only in the Driver Manager. |

The reference implements this value only in the Driver Manager. The host is a
driver, not the Driver Manager, so its direct-FFI answer stays the reference
default for a defined but inapplicable other-character InfoType: the empty
string, `StringLengthPtr` 0, and `SQL_SUCCESS`, with no diagnostic. The host
does not invent a Driver Manager version such as `"03.50.0000"`. The behavior
change is availability only: `SQL_ODBC_VER` becomes host-owned and is answerable
on an allocated-but-never-connected DBC and after a later disconnect, where it
was previously `SQL_ERROR`/`08003`.

### Output formats

> The format of the information returned in `*InfoValuePtr` depends on the
> InfoType requested. SQLGetInfo will return information in one of five
> different formats: A null-terminated character string; An SQLUSMALLINT value;
> An SQLUINTEGER bitmask; An SQLUINTEGER value; A SQLUINTEGER binary value.

### Default values for unsupported or inapplicable information types

> A driver must return a value for each information type that is defined in the
> following tables. If an information type does not apply to the driver or data
> source, the driver returns one of the values listed in the following table.

| Type of information | Default value |
|---|---|
| Character string (`"Y"` or `"N"`) | `"N"` |
| Character string (not `"Y"` or `"N"`) | Empty string |
| `SQLUSMALLINT` | 0 |
| `SQLUINTEGER` bitmask or `SQLUINTEGER` binary value | 0L |

The table does not cover a plain `SQLUINTEGER` value (not a bitmask or binary
value) or `SQLULEN`. The architect decision fills that gap: 0 at the C width
the InfoType names (4 bytes for `SQLUINTEGER`, 8 bytes for `SQLULEN` on x64).
See "Reference-derived rules".

### Information type ranges

> SQLGetInfo returns SQLSTATE HY096 (Invalid argument value) for values of
> InfoType that are in the range of information types reserved for use by ODBC
> but are not defined by the version of ODBC supported by the driver. To
> determine what version of ODBC a driver complies with, an application calls
> SQLGetInfo with the SQL_DRIVER_ODBC_VER information type. SQLGetInfo returns
> SQLSTATE HYC00 (Optional feature not implemented) for values of InfoType that
> are in the range of information types reserved for driver-specific use but
> are not supported by the driver.

## Defined InfoTypes (ODBC 3.5)

One row per InfoType introduced in ODBC 1.0 through 3.5, including the
deprecated ODBC 2.x types. The symbol, version, and output format are from the
reference page's Information Types table, except the three W conversion types
(122, 125, 126) that the table omits; their value, version, and format come
from the ODBC 3.0 `sqlext.h` block (see Reference). ODBC 2.0 alias names that
share one numeric value are merged into the ODBC 3.x row. The numeric value is from the
`windows-sys` 0.61.2 crate's `Windows.Win32.System.Search` module, whose
constants are generated from the Windows SDK 10.0.26100.0 `um/sql.h` /
`um/sqlext.h` (`pub const SQL_<NAME>: u32 = <value>u32;`). An alias takes its
canonical 3.x symbol's value.

**Numeric verification.** Every symbol in the table is present in the
windows-sys-generated constants, and the values agree with the capture tool's
`Odbc32.cs` and the captured scenarios, except the three W conversion ids
(122, 125, 126) added by the 2026-12-15 audit: their values come from the
ODBC 3.0 `sqlext.h` block in the Reference, no capture scenario covers them,
and `Odbc32.cs` defines no `SQL_CONVERT_*` constant. Do not change a row
without changing the header-backed source.

Output-format legend: `Y/N char` = character string whose only values are
`"Y"`/`"N"`; `other char` = any other character string; `UINTEGER bitmask`;
`UINTEGER binary`; `plain UINTEGER` = an `SQLUINTEGER` value that is not a
bitmask (including enumerated values); `SQLULEN`; `INTEGER bitmask` = the
reference's `SQLINTEGER` bitmask named only by `SQL_POS_OPERATIONS` (signed
32-bit; the host maps it to the same `InfoFormat::Integer`, so the default is
the same 4-byte zero as for an unsigned bitmask).

| InfoType (ODBC 2.0 alias) | InfoType # | Introduced | Output format |
|---|---|---|---|
| `SQL_ACCESSIBLE_PROCEDURES` | 20 | 1.0 | Y/N char |
| `SQL_ACCESSIBLE_TABLES` | 19 | 1.0 | Y/N char |
| `SQL_ACTIVE_ENVIRONMENTS` | 116 | 3.0 | SQLUSMALLINT |
| `SQL_AGGREGATE_FUNCTIONS` | 169 | 3.0 | UINTEGER bitmask |
| `SQL_ALTER_DOMAIN` | 117 | 3.0 | UINTEGER bitmask |
| `SQL_ALTER_TABLE` | 86 | 2.0 | UINTEGER bitmask |
| `SQL_ASYNC_MODE` | 10021 | 3.0 | plain UINTEGER |
| `SQL_BATCH_ROW_COUNT` | 120 | 3.0 | UINTEGER bitmask |
| `SQL_BATCH_SUPPORT` | 121 | 3.0 | UINTEGER bitmask |
| `SQL_BOOKMARK_PERSISTENCE` | 82 | 2.0 | UINTEGER bitmask |
| `SQL_CATALOG_LOCATION` (`SQL_QUALIFIER_LOCATION`) | 114 | 2.0 | SQLUSMALLINT |
| `SQL_CATALOG_NAME` | 10003 | 3.0 | Y/N char |
| `SQL_CATALOG_NAME_SEPARATOR` (`SQL_QUALIFIER_NAME_SEPARATOR`) | 41 | 1.0 | other char |
| `SQL_CATALOG_TERM` (`SQL_QUALIFIER_TERM`) | 42 | 1.0 | other char |
| `SQL_CATALOG_USAGE` (`SQL_QUALIFIER_USAGE`) | 92 | 2.0 | UINTEGER bitmask |
| `SQL_COLLATION_SEQ` | 10004 | 3.0 | other char |
| `SQL_COLUMN_ALIAS` | 87 | 2.0 | Y/N char |
| `SQL_CONCAT_NULL_BEHAVIOR` | 22 | 1.0 | SQLUSMALLINT |
| `SQL_CONVERT_BIGINT` | 53 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_BINARY` | 54 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_BIT` | 55 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_CHAR` | 56 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_GUID` | 173 | 3.5 | UINTEGER bitmask |
| `SQL_CONVERT_DATE` | 57 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_DECIMAL` | 58 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_DOUBLE` | 59 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_FLOAT` | 60 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_INTEGER` | 61 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_INTERVAL_DAY_TIME` | 123 | 3.0 | UINTEGER bitmask |
| `SQL_CONVERT_INTERVAL_YEAR_MONTH` | 124 | 3.0 | UINTEGER bitmask |
| `SQL_CONVERT_LONGVARBINARY` | 71 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_LONGVARCHAR` | 62 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_NUMERIC` | 63 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_REAL` | 64 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_SMALLINT` | 65 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_TIME` | 66 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_TIMESTAMP` | 67 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_TINYINT` | 68 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_VARBINARY` | 69 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_VARCHAR` | 70 | 1.0 | UINTEGER bitmask |
| `SQL_CONVERT_WCHAR` | 122 | 3.0 | UINTEGER bitmask |
| `SQL_CONVERT_WLONGVARCHAR` | 125 | 3.0 | UINTEGER bitmask |
| `SQL_CONVERT_WVARCHAR` | 126 | 3.0 | UINTEGER bitmask |
| `SQL_CONVERT_FUNCTIONS` | 48 | 1.0 | UINTEGER bitmask |
| `SQL_CORRELATION_NAME` | 74 | 1.0 | SQLUSMALLINT |
| `SQL_CREATE_ASSERTION` | 127 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_CHARACTER_SET` | 128 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_COLLATION` | 129 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_DOMAIN` | 130 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_SCHEMA` | 131 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_TABLE` | 132 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_TRANSLATION` | 133 | 3.0 | UINTEGER bitmask |
| `SQL_CREATE_VIEW` | 134 | 3.0 | UINTEGER bitmask |
| `SQL_CURSOR_COMMIT_BEHAVIOR` | 23 | 1.0 | SQLUSMALLINT |
| `SQL_CURSOR_ROLLBACK_BEHAVIOR` | 24 | 1.0 | SQLUSMALLINT |
| `SQL_CURSOR_SENSITIVITY` | 10001 | 3.0 | plain UINTEGER |
| `SQL_DATA_SOURCE_NAME` | 2 | 1.0 | other char |
| `SQL_DATA_SOURCE_READ_ONLY` | 25 | 1.0 | Y/N char |
| `SQL_DATABASE_NAME` | 16 | 1.0 | other char |
| `SQL_DATETIME_LITERALS` | 119 | 3.0 | UINTEGER bitmask |
| `SQL_DBMS_NAME` | 17 | 1.0 | other char |
| `SQL_DBMS_VER` | 18 | 1.0 | other char |
| `SQL_DDL_INDEX` | 170 | 3.0 | plain UINTEGER |
| `SQL_DEFAULT_TXN_ISOLATION` | 26 | 1.0 | plain UINTEGER |
| `SQL_DESCRIBE_PARAMETER` | 10002 | 3.0 | Y/N char |
| `SQL_DM_VER` | 171 | 3.0 | other char |
| `SQL_DRIVER_HDBC` | 3 | 1.0 | SQLULEN |
| `SQL_DRIVER_HENV` | 4 | 1.0 | SQLULEN |
| `SQL_DRIVER_HDESC` | 135 | 3.0 | SQLULEN |
| `SQL_DRIVER_HLIB` | 76 | 2.0 | SQLULEN |
| `SQL_DRIVER_HSTMT` | 5 | 1.0 | SQLULEN |
| `SQL_DRIVER_NAME` | 6 | 1.0 | other char |
| `SQL_DRIVER_ODBC_VER` | 77 | 2.0 | other char |
| `SQL_DRIVER_VER` | 7 | 1.0 | other char |
| `SQL_DROP_ASSERTION` | 136 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_CHARACTER_SET` | 137 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_COLLATION` | 138 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_DOMAIN` | 139 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_SCHEMA` | 140 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_TABLE` | 141 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_TRANSLATION` | 142 | 3.0 | UINTEGER bitmask |
| `SQL_DROP_VIEW` | 143 | 3.0 | UINTEGER bitmask |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES1` | 144 | 3.0 | UINTEGER bitmask |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES2` | 145 | 3.0 | UINTEGER bitmask |
| `SQL_EXPRESSIONS_IN_ORDERBY` | 27 | 1.0 | Y/N char |
| `SQL_FETCH_DIRECTION` (deprecated) | 8 | 2.0 | UINTEGER bitmask |
| `SQL_FILE_USAGE` | 84 | 2.0 | SQLUSMALLINT |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1` | 146 | 3.0 | UINTEGER bitmask |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2` | 147 | 3.0 | UINTEGER bitmask |
| `SQL_GETDATA_EXTENSIONS` | 81 | 2.0 | UINTEGER bitmask |
| `SQL_GROUP_BY` | 88 | 2.0 | SQLUSMALLINT |
| `SQL_IDENTIFIER_CASE` | 28 | 1.0 | SQLUSMALLINT |
| `SQL_IDENTIFIER_QUOTE_CHAR` | 29 | 1.0 | other char |
| `SQL_INDEX_KEYWORDS` | 148 | 3.0 | UINTEGER bitmask |
| `SQL_INFO_SCHEMA_VIEWS` | 149 | 3.0 | UINTEGER bitmask |
| `SQL_INSERT_STATEMENT` | 172 | 3.0 | UINTEGER bitmask |
| `SQL_INTEGRITY` (`SQL_ODBC_SQL_OPT_IEF`) | 73 | 1.0 | Y/N char |
| `SQL_KEYSET_CURSOR_ATTRIBUTES1` | 150 | 3.0 | UINTEGER bitmask |
| `SQL_KEYSET_CURSOR_ATTRIBUTES2` | 151 | 3.0 | UINTEGER bitmask |
| `SQL_KEYWORDS` | 89 | 2.0 | other char |
| `SQL_LIKE_ESCAPE_CLAUSE` | 113 | 2.0 | Y/N char |
| `SQL_LOCK_TYPES` (deprecated) | 78 | 2.0 | UINTEGER bitmask |
| `SQL_MAX_ASYNC_CONCURRENT_STATEMENTS` | 10022 | 3.0 | plain UINTEGER |
| `SQL_MAX_BINARY_LITERAL_LEN` | 112 | 2.0 | plain UINTEGER |
| `SQL_MAX_CATALOG_NAME_LEN` (`SQL_MAX_QUALIFIER_NAME_LEN`) | 34 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_CHAR_LITERAL_LEN` | 108 | 2.0 | plain UINTEGER |
| `SQL_MAX_COLUMN_NAME_LEN` | 30 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_COLUMNS_IN_GROUP_BY` | 97 | 2.0 | SQLUSMALLINT |
| `SQL_MAX_COLUMNS_IN_INDEX` | 98 | 2.0 | SQLUSMALLINT |
| `SQL_MAX_COLUMNS_IN_ORDER_BY` | 99 | 2.0 | SQLUSMALLINT |
| `SQL_MAX_COLUMNS_IN_SELECT` | 100 | 2.0 | SQLUSMALLINT |
| `SQL_MAX_COLUMNS_IN_TABLE` | 101 | 2.0 | SQLUSMALLINT |
| `SQL_MAX_CONCURRENT_ACTIVITIES` (`SQL_ACTIVE_STATEMENTS`) | 1 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_CURSOR_NAME_LEN` | 31 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_DRIVER_CONNECTIONS` (`SQL_ACTIVE_CONNECTIONS`) | 0 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_IDENTIFIER_LEN` | 10005 | 3.0 | SQLUSMALLINT |
| `SQL_MAX_INDEX_SIZE` | 102 | 2.0 | plain UINTEGER |
| `SQL_MAX_PROCEDURE_NAME_LEN` | 33 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_ROW_SIZE` | 104 | 2.0 | plain UINTEGER |
| `SQL_MAX_ROW_SIZE_INCLUDES_LONG` | 103 | 3.0 | Y/N char |
| `SQL_MAX_SCHEMA_NAME_LEN` (`SQL_MAX_OWNER_NAME_LEN`) | 32 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_STATEMENT_LEN` | 105 | 2.0 | plain UINTEGER |
| `SQL_MAX_TABLE_NAME_LEN` | 35 | 1.0 | SQLUSMALLINT |
| `SQL_MAX_TABLES_IN_SELECT` | 106 | 2.0 | SQLUSMALLINT |
| `SQL_MAX_USER_NAME_LEN` | 107 | 2.0 | SQLUSMALLINT |
| `SQL_MULT_RESULT_SETS` | 36 | 1.0 | Y/N char |
| `SQL_MULTIPLE_ACTIVE_TXN` | 37 | 1.0 | Y/N char |
| `SQL_NEED_LONG_DATA_LEN` | 111 | 2.0 | Y/N char |
| `SQL_NON_NULLABLE_COLUMNS` | 75 | 1.0 | SQLUSMALLINT |
| `SQL_NULL_COLLATION` | 85 | 2.0 | SQLUSMALLINT |
| `SQL_NUMERIC_FUNCTIONS` | 49 | 1.0 | UINTEGER bitmask |
| `SQL_ODBC_API_CONFORMANCE` (deprecated) | 9 | 1.0 | SQLUSMALLINT |
| `SQL_ODBC_INTERFACE_CONFORMANCE` | 152 | 3.0 | plain UINTEGER |
| `SQL_ODBC_SQL_CONFORMANCE` (deprecated) | 15 | 1.0 | SQLUSMALLINT |
| `SQL_ODBC_VER` | 10 | 1.0 | other char |
| `SQL_OJ_CAPABILITIES` | 115 | 2.01 | UINTEGER bitmask |
| `SQL_ORDER_BY_COLUMNS_IN_SELECT` | 90 | 2.0 | Y/N char |
| `SQL_OUTER_JOINS` | 38 | 1.0 | other char |
| `SQL_PARAM_ARRAY_ROW_COUNTS` | 153 | 3.0 | plain UINTEGER |
| `SQL_PARAM_ARRAY_SELECTS` | 154 | 3.0 | plain UINTEGER |
| `SQL_POS_OPERATIONS` | 79 | 2.0 | INTEGER bitmask |
| `SQL_POSITIONED_STATEMENTS` (deprecated) | 80 | 2.0 | UINTEGER bitmask |
| `SQL_PROCEDURE_TERM` | 40 | 1.0 | other char |
| `SQL_PROCEDURES` | 21 | 1.0 | Y/N char |
| `SQL_QUOTED_IDENTIFIER_CASE` | 93 | 2.0 | SQLUSMALLINT |
| `SQL_ROW_UPDATES` | 11 | 1.0 | Y/N char |
| `SQL_SCHEMA_TERM` (`SQL_OWNER_TERM`) | 39 | 1.0 | other char |
| `SQL_SCHEMA_USAGE` (`SQL_OWNER_USAGE`) | 91 | 2.0 | UINTEGER bitmask |
| `SQL_SCROLL_CONCURRENCY` (deprecated) | 43 | 2.0 | UINTEGER bitmask |
| `SQL_SCROLL_OPTIONS` | 44 | 1.0 | UINTEGER bitmask |
| `SQL_SEARCH_PATTERN_ESCAPE` | 14 | 1.0 | other char |
| `SQL_SERVER_NAME` | 13 | 1.0 | other char |
| `SQL_SPECIAL_CHARACTERS` | 94 | 2.0 | other char |
| `SQL_SQL_CONFORMANCE` | 118 | 3.0 | plain UINTEGER |
| `SQL_SQL92_DATETIME_FUNCTIONS` | 155 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_FOREIGN_KEY_DELETE_RULE` | 156 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_FOREIGN_KEY_UPDATE_RULE` | 157 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_GRANT` | 158 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_NUMERIC_VALUE_FUNCTIONS` | 159 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_PREDICATES` | 160 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_RELATIONAL_JOIN_OPERATORS` | 161 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_REVOKE` | 162 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_ROW_VALUE_CONSTRUCTOR` | 163 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_STRING_FUNCTIONS` | 164 | 3.0 | UINTEGER bitmask |
| `SQL_SQL92_VALUE_EXPRESSIONS` | 165 | 3.0 | UINTEGER bitmask |
| `SQL_STANDARD_CLI_CONFORMANCE` | 166 | 3.0 | UINTEGER bitmask |
| `SQL_STATIC_CURSOR_ATTRIBUTES1` | 167 | 3.0 | UINTEGER bitmask |
| `SQL_STATIC_CURSOR_ATTRIBUTES2` | 168 | 3.0 | UINTEGER bitmask |
| `SQL_STATIC_SENSITIVITY` (deprecated) | 83 | 2.0 | UINTEGER bitmask |
| `SQL_STRING_FUNCTIONS` | 50 | 1.0 | UINTEGER bitmask |
| `SQL_SUBQUERIES` | 95 | 2.0 | UINTEGER bitmask |
| `SQL_SYSTEM_FUNCTIONS` | 51 | 1.0 | UINTEGER bitmask |
| `SQL_TABLE_TERM` | 45 | 1.0 | other char |
| `SQL_TIMEDATE_ADD_INTERVALS` | 109 | 2.0 | UINTEGER bitmask |
| `SQL_TIMEDATE_DIFF_INTERVALS` | 110 | 2.0 | UINTEGER bitmask |
| `SQL_TIMEDATE_FUNCTIONS` | 52 | 1.0 | UINTEGER bitmask |
| `SQL_TXN_CAPABLE` | 46 | 1.0 | SQLUSMALLINT |
| `SQL_TXN_ISOLATION_OPTION` | 72 | 1.0 | UINTEGER bitmask |
| `SQL_UNION` | 96 | 2.0 | UINTEGER bitmask |
| `SQL_USER_NAME` | 47 | 1.0 | other char |
| `SQL_XOPEN_CLI_YEAR` | 10000 | 3.0 | other char |

Row count: 181.

### Not defined by 3.5 (HY096)

These three are introduced in ODBC 3.8, so an ODBC 3.5 driver treats their
values as ODBC-reserved and undefined (`SQL_ERROR`/`HY096`). Their values
(10023, 10025, and 10024) fall in the ODBC-reserved 10000-19999 block.

- `SQL_ASYNC_DBC_FUNCTIONS` (3.8, 10023, plain `SQLUINTEGER`)
- `SQL_ASYNC_NOTIFICATION` (3.8, 10025, plain `SQLUINTEGER`)
- `SQL_DRIVER_AWARE_POOLING_SUPPORTED` (3.8, 10024, plain `SQLUINTEGER`)

## Scope of this slice

The host keeps these nine implemented values:

| InfoType | Value | Output | Owner |
|---|---|---|---|
| `SQL_ACTIVE_STATEMENTS` (ODBC 2.0 alias) | 1 | `SQLUSMALLINT` | host |
| `SQL_MAX_CONCURRENT_ACTIVITIES` | 1 | `SQLUSMALLINT` | host |
| `SQL_DRIVER_NAME` | 6 | character string | host |
| `SQL_DRIVER_VER` | 7 | character string | host |
| `SQL_ODBC_VER` | 10 | character string (empty) | host |
| `SQL_DBMS_NAME` | 17 | character string | sidecar (forwarded) |
| `SQL_DBMS_VER` | 18 | character string | sidecar (forwarded) |
| `SQL_DRIVER_ODBC_VER` | 77 | character string | host |
| `SQL_GETDATA_EXTENSIONS` | 81 | `SQLUINTEGER` bitmask | host |

The eight information types implemented before this change keep their current
values and connection rules. `SQL_ODBC_VER` becomes host-owned and is answered
with the reference default for an inapplicable other-character InfoType: the
empty string, as recorded in the reference digest above. It is the only value
answerable without an open connection; the host does not synthesize a Driver
Manager version. The defaults slice adds the reference's three-way
classification for every other `InfoType`:

1. **Defined by the supported ODBC version (3.5; the driver reports
   `"03.50"`) but inapplicable** - `SQL_SUCCESS` with the reference default at
   the InfoType's output width.
2. **ODBC-reserved range, not defined by ODBC 3.5** - `SQL_ERROR`/`HY096`.
3. **Driver-specific range, unsupported by the driver** - `SQL_ERROR`/`HYC00`.

The numeric ranges come from `um/sql.h`, read through the
windows-sys-generated constants: `SQL_INFO_FIRST` 0 and `SQL_INFO_LAST` 114
bound the ODBC 1.0/2.0 low block, which remains ODBC-reserved through 999;
`SQL_INFO_DRIVER_START` 1000 begins the driver-specific low block, which ends
at 9999. ODBC 3.x-defined types occupy the 10000-19999 block (for example the
repo-verified `SQL_ASYNC_MODE` 10021), and 20000 and above is driver-specific
again. The reference page states that both kinds of range exist but gives no
numbers. A driver-specific value the driver actually supports would return its
own value, but this driver supports none in that range.

`SQL_DBMS_NAME` and `SQL_DBMS_VER` cross the process boundary through the
`get_info` request; everything else is host-local.

## Scenarios

All scenarios live in `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`
and are appended to `Catalog.All` after `Bind`.

- `get_info_driver_name` - connected, `SQL_DRIVER_NAME`, 256-byte buffer; success returns a character string.
- `get_info_driver_ver` - `SQL_DRIVER_VER`; character string.
- `get_info_driver_odbc_ver` - `SQL_DRIVER_ODBC_VER`; character string the driver controls (the DM does not rewrite it). The host answer is `"03.50"` (ODBC 3.5); the capture records SQL Server's `"03.52"` and matches only the return code.
- `get_info_dbms_name` - `SQL_DBMS_NAME`; character string from the sidecar.
- `get_info_dbms_ver` - `SQL_DBMS_VER`; character string from the sidecar.
- `get_info_getdata_extensions` - `SQL_GETDATA_EXTENSIONS`; `SQLUINTEGER` bitmask, `BufferLength` 4.
- `get_info_max_concurrent_activities` - `SQL_MAX_CONCURRENT_ACTIVITIES`; `SQLUSMALLINT`, `BufferLength` 2.
- `get_info_active_statements` - the ODBC 2.0 alias for `SQL_MAX_CONCURRENT_ACTIVITIES`; also `SQLUSMALLINT`; the rename kept the value, so both names send InfoType 1.
- `get_info_name_truncated` - `SQL_DRIVER_NAME` in a 4-byte buffer; keeps three bytes plus the terminator and returns `SQL_SUCCESS_WITH_INFO`/`01004` with the untruncated length.
- `get_info_buffer_length_zero` - `SQL_DRIVER_NAME` with `BufferLength` 0; success with no text and the available length.
- `get_info_null_info_value` - `SQL_DRIVER_NAME` with a null `InfoValuePtr`; success with only `StringLengthPtr` written.
- `get_info_invalid_info_type` - InfoType 9999 (driver-specific range); `SQL_ERROR`/`HYC00`.
- `get_info_before_connect` - allocated but not connected DBC, InfoType 6 (`SQL_DRIVER_NAME`); DM-screened `08003`. Direct FFI answers the host-owned values before connect; see the host-only test.
- `get_info_after_disconnect` - connect, disconnect, then `SQLGetInfo` InfoType 6; DM-screened `08003`. Direct FFI is `08003` for `SQL_DRIVER_NAME`; only `SQL_ODBC_VER` succeeds after disconnect.
- `get_info_negative_buffer_length` - `SQL_DRIVER_NAME` with `BufferLength` -1; DM-screened `HY090`.
- `get_info_invalid_handle` - null connection handle; DM-screened `SQL_INVALID_HANDLE`.
- `get_info_default_row_updates_yn` - `SQL_ROW_UPDATES` (11), Y/N character category; inapplicable default is `"N"`.
- `get_info_default_search_pattern_escape` - `SQL_SEARCH_PATTERN_ESCAPE` (14), other-character category; inapplicable default is the empty string.
- `get_info_default_max_driver_connections` - `SQL_MAX_DRIVER_CONNECTIONS` (0), `SQLUSMALLINT` category; inapplicable default is 0 at 2 bytes.
- `get_info_default_string_functions` - `SQL_STRING_FUNCTIONS` (50), `SQLUINTEGER` bitmask category; inapplicable default is 0L at 4 bytes.
- `get_info_default_async_mode` - `SQL_ASYNC_MODE` (10021, ODBC 3.0), plain `SQLUINTEGER` (not in the fallback table); architect default 0 at 4 bytes.
- `get_info_default_driver_hdbc` - `SQL_DRIVER_HDBC` (3, ODBC 1.0), `SQLULEN` (not in the fallback table); architect default 0 at 8 bytes. The Driver Manager implements this type alone, so the capture never reaches the driver and the scenario never replays; the host direct-FFI default is pinned by the host-only test.
- `get_info_reserved_undefined_info_type` - 999, a literal value in the ODBC-reserved low block 0-999 (`SQL_INFO_LAST` is 114 and `SQL_INFO_DRIVER_START` is 1000), undefined by ODBC 3.5; the reference requires `SQL_ERROR`/`HY096`.
- `get_info_driver_specific_info_type` - `SQL_INFO_DRIVER_START` (1000), the first driver-specific value, unsupported; `SQL_ERROR`/`HYC00`.

## Expected outcomes

Captured from the SQL Server ODBC driver (`SQLSRV32.DLL` 10.00.26100 in this
environment). The `Match` column is the fixture's matcher policy; `result` is
never matched.

| Scenario | InfoType | Buffer | Return | SQLSTATE | Match | Classification |
|---|---|---|---|---|---|---|
| `get_info_driver_name` | 6 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_driver_ver` | 7 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_driver_odbc_ver` | 77 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_dbms_name` | 17 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_dbms_ver` | 18 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_getdata_extensions` | 81 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_concurrent_activities` | 1 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_active_statements` | 1 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_name_truncated` | 6 | 4 | `SQL_SUCCESS_WITH_INFO` | `01004` | return, sql_state | flex / portable |
| `get_info_buffer_length_zero` | 6 | 0 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_null_info_value` | 6 | 256 (null ptr) | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_invalid_info_type` | 9999 | 256 | `SQL_ERROR` | `HYC00` | return, sql_state | flex / portable |
| `get_info_before_connect` | 6 | 256 | `SQL_ERROR` | `08003` | return, sql_state | flex / dm |
| `get_info_after_disconnect` | 6 | 256 | `SQL_ERROR` | `08003` | return, sql_state | flex / dm |
| `get_info_negative_buffer_length` | 6 | -1 | `SQL_ERROR` | `HY090` | return, sql_state | flex / dm |
| `get_info_invalid_handle` | 6 | 256 | `SQL_INVALID_HANDLE` | - | return | flex / dm |
| `get_info_default_row_updates_yn` | 11 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_default_search_pattern_escape` | 14 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_default_max_driver_connections` | 0 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_default_string_functions` | 50 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_default_async_mode` | 10021 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_default_driver_hdbc` | 3 | 8 | `SQL_SUCCESS` | - | return | flex / dm |
| `get_info_reserved_undefined_info_type` | 999 | 256 | `SQL_ERROR` | `HY096` (host; capture `HYC00`) | return, sql_state | flex / portable |
| `get_info_driver_specific_info_type` | 1000 | 256 | `SQL_ERROR` | `HYC00` | return, sql_state | flex / portable |

Values recorded for reference only (never matched):

| Scenario | Captured value |
|---|---|
| `get_info_driver_name` | `"SQLSRV32.DLL"`, length 12 |
| `get_info_driver_ver` | `"10.00.26100"`, length 11 |
| `get_info_driver_odbc_ver` | `"03.52"`, length 5 (SQL Server's value; host answer is `"03.50"`) |
| `get_info_dbms_name` | `"Microsoft SQL Server"`, length 20 |
| `get_info_dbms_ver` | `"16.00.4245"`, length 10 |
| `get_info_getdata_extensions` | 4 (`SQL_GD_BLOCK`), `stringLength` 4 |
| `get_info_max_concurrent_activities` | 1, `stringLength` 2 |
| `get_info_active_statements` | 1, `stringLength` 2 |
| `get_info_name_truncated` | text `"SQL"`, `stringLength` 24 (DM wide-byte artifact) |
| `get_info_buffer_length_zero` | text `""`, `stringLength` 24 (DM wide-byte artifact) |
| `get_info_null_info_value` | `stringLength` 24 (DM wide-byte artifact) |
| `get_info_default_row_updates_yn` | text `"N"`, `stringLength` 1 |
| `get_info_default_search_pattern_escape` | text `"\\"`, `stringLength` 1 |
| `get_info_default_max_driver_connections` | value 0, `stringLength` 2 |
| `get_info_default_string_functions` | value 5242879, `stringLength` 4 |
| `get_info_default_async_mode` | value 2 (`SQL_AM_STATEMENT`), `stringLength` 4 |
| `get_info_default_driver_hdbc` | value 2689641324720, `stringLength` 8 |
| `get_info_reserved_undefined_info_type` | `HYC00`, native 0, "Optional feature not implemented" (SQLSRV32 capture; the host expectation is `HY096`) |
| `get_info_driver_specific_info_type` | `HYC00`, native 0, "Optional feature not implemented" |

## Reference-derived rules

- **Default values.** For an information type defined by the supported ODBC
  version (3.5) that does not apply, return `SQL_SUCCESS` with the reference
  default at the InfoType's C width: Y/N character -> `"N"` (length 1, plus
  terminator); other character -> empty string (length 0, plus terminator);
  `SQLUSMALLINT` -> 0 (2 bytes); `SQLUINTEGER` bitmask or binary -> 0L
  (4 bytes). The plain-`SQLUINTEGER` default (0 at 4 bytes) and `SQLULEN`
  default (0 at 8 bytes on x64) are the architect decision for the two formats
  the reference table omits. `StringLengthPtr` reports the written width
  (2/4/8) for numeric output.
- **InfoType ranges.** `um/sql.h`, read through the windows-sys-generated
  constants, defines `SQL_INFO_FIRST` 0, `SQL_INFO_LAST` 114, and
  `SQL_INFO_DRIVER_START` 1000. The ODBC-reserved blocks are 0-999 and
  10000-19999 (the ODBC 3.x definitions; `SQL_ASYNC_MODE` 10021 is
  repo-verified); a value there that ODBC 3.5 does not define is
  `SQL_ERROR`/`HY096`. The driver-specific blocks are 1000-9999 and 20000 and
  above; an unsupported value there is `SQL_ERROR`/`HYC00`. The reference page
  gives no numeric boundary. `InfoType` is an unsigned `SQLUSMALLINT`, so there
  are no negative values.
- **Defined InfoTypes.** The host needs a catalog of the ODBC 3.5 information
  types with their ODBC version and output format, keyed by the numeric values
  in `um/sql.h`/`um/sqlext.h`. The reference page's "Information Types" table
  is the source for the version and format, except the three W conversion
  types (122, 125, 126), which the page omits and the ODBC 3.0 header block
  defines (see Reference); the coder fetches the page only if the digest
  leaves a question open. The audited catalog is 181 ids.
- **Output formats.** `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`, `SQL_DBMS_NAME`,
  `SQL_DBMS_VER`, and `SQL_DRIVER_ODBC_VER` are null-terminated character
  strings. `SQL_MAX_CONCURRENT_ACTIVITIES` and `SQL_ACTIVE_STATEMENTS` are
  `SQLUSMALLINT`. `SQL_GETDATA_EXTENSIONS` is an `SQLUINTEGER` bitmask.
  `SQL_ASYNC_MODE` is a plain `SQLUINTEGER` value. `SQL_DRIVER_HDBC` is
  `SQLULEN`.
- **BufferLength.** Used only for character output; must not be negative.
  For numeric output it is ignored and the driver assumes the C width named by
  the InfoType. A null `InfoValuePtr` ignores it.
- **StringLengthPtr.** The total number of bytes available excluding the
  terminator, even when `InfoValuePtr` is NULL. On character truncation the
  driver writes `BufferLength - 1` bytes plus a terminator and reports the
  untruncated length with `SQL_SUCCESS_WITH_INFO`/`01004`.
- **Connection state.** `SQL_ODBC_VER` (InfoType 10) is the sole value
  answerable without an open connection, per the reference: it succeeds with
  the empty-string default on an allocated-but-never-connected DBC and after a
  later disconnect. Forwarded values (`SQL_DBMS_NAME`, `SQL_DBMS_VER`), the
  defaults, and the range errors require an open connection; before connect and
  after disconnect the reference's `08003` applies. The remaining host-owned
  values are available only on an allocated-but-never-connected DBC because
  the Windows DM probes `SQL_DRIVER_ODBC_VER` before connect to classify the
  driver as ODBC 3.x; this is a documented DM-required deviation from the
  reference's open-connection rule. After a later disconnect they are `08003`
  again. In particular `SQL_DRIVER_ODBC_VER` is available only before the first
  connect.
- **Error precedence.** A negative `BufferLength` is `HY090` for character
  output with a non-null `InfoValuePtr` (DM-screened); numeric output and a
  null `InfoValuePtr` ignore `BufferLength`. A null handle is
  `SQL_INVALID_HANDLE` (DM-screened). The `HY096`/`HYC00` range check applies
  to the InfoType numeric value; an InfoType with a valid range but a null
  `InfoValuePtr` still succeeds with the default length.

## Replay plan

- **`DriverApi` surface.** `DriverApi::get_info` takes the DBC handle, the
  numeric InfoType, a mutable output buffer, and `BufferLength`, and returns
  the return code plus the `StringLengthPtr` value (and reads the buffer as the
  InfoType's C width).
- **Call decoding.** The step args are `handle` (`"dbc"`/`"null"`),
  `infoType` (the numeric value, authoritative), `infoTypeName` (the symbolic
  name, mapped to the same number for readability/validation), `bufferLength`,
  and `infoValue: "null"` when a null `InfoValuePtr` was passed. `diagnostic`
  records which diagnostic record the asserted SQLSTATE came from. Numeric
  reads use `SQLUSMALLINT` (2 bytes) or `SQLUINTEGER` (4 bytes) by InfoType,
  and `SQLULEN` (8 bytes) for `SQL_DRIVER_HDBC`; character reads use
  `BufferLength`.
- **Replay test location/filter.** `test-harness/src/function_baseline_replay.rs`
  replays every `replay == "flex" && portability == "portable"` scenario.
  `SQLGetInfo` is already in `SUPPORTED_CALLS`; the default scenarios use the
  same `execute_step` arm.
- **PENDING_REPLAY entries added by this fixture.** Five explicit entries,
  each red today because the host still returns `SQL_ERROR`/`HYC00` where the
  capture is `SQL_SUCCESS`:
  `get_info_default_row_updates_yn`,
  `get_info_default_search_pattern_escape`,
  `get_info_default_max_driver_connections`,
  `get_info_default_string_functions`, and
  `get_info_default_async_mode`. Each reason names the reference default the
  host must return. Remove each entry when the defaults slice lands and the
  scenario replays green.
- **`get_info_reserved_undefined_info_type` stays `PENDING_REPLAY` forever.**
  Its reason is the reference-over-capture deviation: the host returns
  `HY096` where the SQLSRV32 capture recorded `HYC00`. It is not a
  pending-implementation entry and is never removed when the defaults slices
  land.
- **`get_info_driver_odbc_ver` stays golden, no entry changes.** Its `match`
  is `["return"]` only, so the host's new `"03.50"` answer does not disturb the
  captured `"03.52"` (SQL Server's value); the client-simulator also does not
  compare `SQLGetInfo` text. No `PENDING_REPLAY` entry is added.
- **This fixture adds no scenario and no `PENDING_REPLAY` entry.** The
  InfoType catalog audit is host-local: there is no capture for InfoTypes 122,
  125, or 126, the golden flex/portable set and the pinned
  `replayable_scenarios_are_the_expected_set` list are unchanged, and the
  catalog is pinned by the unit and ABI tests below.
- **No PENDING_REPLAY entries removed.** `get_info_invalid_info_type` and
  `get_info_driver_specific_info_type` are already golden.
- **Mock/sidecar.** `SQL_DBMS_NAME`/`SQL_DBMS_VER` are forwarded; the mock
  sidecar answers the `get_info` request. Defaults, `HY096`, and `HYC00` are
  host-local and never cross the wire.
- **Assertions.** `step_matches`; `match` is `["return"]` for success and
  `["return", "sql_state"]` for the truncation, invalid-type, and range-error
  scenarios. No `result` field is matched.
- **Host tests added by this fixture (not replay).**
  `test-harness/tests/connection_get_info.rs` pins the exact ANSI `"03.50"`
  bytes and `StringLengthPtr` 5; `sdk/abi-tests/tests/connect.rs` pins the exact
  wide `"03.50"` (10 bytes); `sdk/src/odbc/info.rs` and
  `sdk/src/odbc/ffi/env.rs` unit tests follow; `test-harness/src/dm.rs` asserts
  the exact `"03.50"` through `odbc32.dll`.
  `test-harness/tests/environment_attributes.rs` pins the default/round-trip
  `SQL_OV_ODBC3` and the `SQL_OV_ODBC3_80` rejection (see
  `docs/test-specs/phase-5/sql-get-env-attr.md`).

Per-scenario replay outcome:

| Scenario | Now | After this slice lands |
|---|---|---|
| `get_info_driver_name` | green | green; value unchanged |
| `get_info_driver_ver` | green | green; value unchanged |
| `get_info_driver_odbc_ver` | green | green; the host answers `"03.50"`, the captured `"03.52"` is not matched |
| `get_info_dbms_name` | green | green; value unchanged |
| `get_info_dbms_ver` | green | green; value unchanged |
| `get_info_getdata_extensions` | green | green; value unchanged |
| `get_info_max_concurrent_activities` | green | green; value unchanged |
| `get_info_active_statements` | green | green; value unchanged |
| `get_info_name_truncated` | green | green |
| `get_info_buffer_length_zero` | green | green |
| `get_info_null_info_value` | green | green |
| `get_info_invalid_info_type` (9999) | green (`HYC00`) | green (`HYC00`) |
| `get_info_before_connect` | never replays (dm) | never replays; the DM answers `08003`, and the host-only test pins the direct-FFI pre-connect success for a host-owned value |
| `get_info_after_disconnect` | never replays (dm) | never replays; host-only test pins `08003` |
| `get_info_negative_buffer_length` | never replays (dm) | never replays; host-only test pins `HY090` |
| `get_info_invalid_handle` | never replays (dm) | never replays; host-only test pins `SQL_INVALID_HANDLE` |
| `get_info_default_row_updates_yn` | `PENDING_REPLAY` (host `HYC00`) | green (`SQL_SUCCESS`, `"N"`); remove the entry |
| `get_info_default_search_pattern_escape` | `PENDING_REPLAY` (host `HYC00`) | green (`SQL_SUCCESS`, `""`); remove the entry |
| `get_info_default_max_driver_connections` | `PENDING_REPLAY` (host `HYC00`) | green (`SQL_SUCCESS`, 0); remove the entry |
| `get_info_default_string_functions` | `PENDING_REPLAY` (host `HYC00`) | green (`SQL_SUCCESS`, 0L); remove the entry |
| `get_info_default_async_mode` | `PENDING_REPLAY` (host `HYC00`) | green (`SQL_SUCCESS`, 0); remove the entry |
| `get_info_default_driver_hdbc` | never replays (dm) | never replays; host-only test pins the `SQLULEN` default |
| `get_info_reserved_undefined_info_type` (999) | green (`HYC00` matched the capture before the range rule) | permanent `PENDING_REPLAY`: the host follows the reference `HY096`; the SQLSRV32 `HYC00` capture is the documented deviation |
| `get_info_driver_specific_info_type` (1000) | green | green (`HYC00`) |

## Host-only conformance test

The coder extends the direct-FFI conformance test (for example
`test-harness/tests/connection_get_info.rs`) to pin behavior the SQL Server
capture cannot portably assert:

- The eight existing values keep their slots; `SQL_DRIVER_ODBC_VER` changes
  from `"03.52"` to the exact bytes `"03.50"` (length 5):
  `SQL_DRIVER_NAME` -> `"flex_odbc.dll"`; `SQL_DRIVER_VER` -> the crate
  version in `##.##.####` form; `SQL_DRIVER_ODBC_VER` -> exact `"03.50"`;
  `SQL_GETDATA_EXTENSIONS` -> `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER == 3`;
  `SQL_MAX_CONCURRENT_ACTIVITIES`/`SQL_ACTIVE_STATEMENTS` -> `SQLUSMALLINT` 1;
  the sidecar-backed names -> forwarded values.
- The DM-required pre-connect answer and the exact value are pinned in
  `test-harness/tests/connection_get_info.rs` (exact `"03.50"` bytes and
  `StringLengthPtr` 5), `test-harness/src/dm.rs` (exact `"03.50"` through
  `odbc32.dll`), and `sdk/abi-tests/tests/connect.rs` (exact wide `"03.50"`).
  `sdk/src/odbc/info.rs` and `sdk/src/odbc/ffi/env.rs` unit tests follow.
- `SQL_ODBC_VER` (InfoType 10) becomes host-owned and answerable without an
  open connection; it returns the reference default empty text, not a
  synthesized Driver Manager version such as `"03.50.0000"`. Pin in
  `test-harness/tests/connection_get_info.rs` (ANSI) and
  `sdk/abi-tests/tests/connect.rs` (wide), with unit tests in
  `sdk/src/odbc/info.rs` and the FFI adapter:
  - on an allocated-but-never-connected DBC: `SQL_SUCCESS`,
    `StringLengthPtr` 0, empty null-terminated text, and no diagnostic;
  - after a connect and a later `SQLDisconnect`: the same `SQL_SUCCESS`,
    `StringLengthPtr` 0, and empty text;
  - `SQL_DRIVER_ODBC_VER` on the after-disconnect DBC: still
    `SQL_ERROR`/`08003`;
  - `SQL_DBMS_NAME` on the never-connected and the after-disconnect DBC: still
    `SQL_ERROR`/`08003` in both states.
- The coder also registers `DriverODBCVer "03.50"` in `scripts/build-sdk.ps1`
  so the installed driver key mirrors the host value.
- Defaults per category: `SQL_ROW_UPDATES` -> `"N"` with `StringLengthPtr` 1;
  `SQL_SEARCH_PATTERN_ESCAPE` -> empty string with length 0;
  `SQL_MAX_DRIVER_CONNECTIONS` -> `SQLUSMALLINT` 0 with length 2;
  `SQL_STRING_FUNCTIONS` -> `SQLUINTEGER` 0 with length 4;
  `SQL_ASYNC_MODE` -> plain `SQLUINTEGER` 0 with length 4;
  `SQL_DRIVER_HDBC` -> `SQLULEN` 0 with length 8 (direct FFI; the DM intercepts
  this type in the DM path).
- Every other ODBC 3.5-defined-but-inapplicable InfoType follows the same
  default rule at its named width. A value in the reserved blocks (0-999 or
  10000-19999) that ODBC 3.5 does not define (for example 999) ->
  `SQL_ERROR`/`HY096`. A value in the driver-specific blocks (1000-9999 or
  20000 and above) that the driver does not support (for example 1000 and
  9999) -> `SQL_ERROR`/`HYC00`.
- Character semantics: a too-small buffer is `SQL_SUCCESS_WITH_INFO`/`01004`
  with the untruncated **ANSI** byte length; a null `InfoValuePtr` is
  `SQL_SUCCESS` with the length and no value; `BufferLength` 0 is
  `SQL_SUCCESS` with the length and no text.
- Numeric semantics: `BufferLength` is ignored; the buffer is read as
  `SQLUSMALLINT`/`SQLUINTEGER`/`SQLULEN` by InfoType.
- Direct-FFI error paths the DM screens: forwarded values, defaults, and range
  errors on an unconnected/after-disconnect connection ->
  `SQL_ERROR`/`08003`; `SQL_ODBC_VER` succeeds in both states with the
  empty-string default; the other host-owned values are available only before
  the first connect and are `08003` after a later disconnect; a negative
  `BufferLength` on character output with a non-null `InfoValuePtr` ->
  `SQL_ERROR`/`HY090` (numeric output and a null `InfoValuePtr` ignore it);
  null connection handle -> `SQL_INVALID_HANDLE`.

### InfoType catalog audit tests (this fixture)

This fixture is host-local: no capture, baseline, proto, mock, sample, or
`ScenarioDefinition` changes, so the replay set and counts are unchanged. The
coder must add or update exactly these tests:

- `sdk/src/odbc/info.rs::wide_conversion_information_types_are_uint_bitmasks` -
  new unit test. `defined_format(122)`, `defined_format(125)`, and
  `defined_format(126)` are each `Some(InfoFormat::Integer)`;
  `defined_format(info_type).unwrap().default_value()` is
  `InfoValue::Integer(0)` and `numeric_width()` is `Some(4)`. These three ids
  currently fall through to `range_error` and answer `HY096`.
- `sdk/src/odbc/info.rs::catalog_matches_the_odbc_35_table` - update only: the
  filtered `defined` count is **181** (178 + 122/125/126). Keep the three
  `assert_eq!(defined_format(10023/10024/10025), None)` assertions: the ODBC
  3.8 types stay outside the 3.5 catalog.
- `sdk/abi-tests/tests/connect.rs::get_info_through_the_dll` - extend the
  existing test right after the InfoType 81 block, reusing its `numeric`
  buffer and `length`. For each of InfoType 122, 125, and 126:
  `get_info(dbc, info_type, numeric.as_mut_ptr().cast(), 0, &mut length)` ->
  `SQL_SUCCESS`, `length == 4`, and `&numeric[..4] == &0u32.to_le_bytes()`.
  Then pin the boundary with InfoType 180 -> `SQL_ERROR` and
  `diagnostic_state(*get_diag_rec, SQL_HANDLE_DBC, dbc) == *b"HY096"` (an
  ODBC-reserved, ODBC 3.5-undefined id; it contrasts with 122/125/126, which
  are now `SQL_SUCCESS`). The existing `numeric` buffer is 8 bytes, so the
  4-byte read needs no new buffer.

## Conflicts / pending

- **`SQL_DRIVER_ODBC_VER`: capture is `"03.52"`, host is `"03.50"`.** The
  reference makes the driver choose the value and requires 3.8 (or higher) only
  for a driver that supports C data type extensibility; this driver targets ODBC
  3.5, so the host-owned value is `"03.50"`. The SQL Server capture (SQLSRV32)
  recorded its own `"03.52"`. `get_info` matches only `["return"]`, and the
  client-simulator never compares `SQLGetInfo` text, so the scenario stays green
  with a `"03.50"` host; no `PENDING_REPLAY` entry is needed. Recorded in
  `docs/deferred.md`.
- **InfoType 999: capture deviates from the reference.** SQLSRV32 returns
  `SQL_ERROR`/`HYC00`; the reference requires `HY096` because 999 is a literal
  value in the ODBC-reserved low block 0-999 (`SQL_INFO_LAST` is 114 and
  `SQL_INFO_DRIVER_START` is 1000) and ODBC 3.5 defines no InfoType 999.
  The host implements the reference rule: `range_error` in
  `sdk/src/odbc/info.rs` classifies the ODBC-reserved blocks 0-999 and
  10000-19999 as `InfoError::Reserved`, and the FFI adapter posts `HY096`
  (landed in #244). `test-harness/tests/connection_get_info.rs` pins 999,
  10023, and 19999 as `HY096`. The fixture keeps the capture (per the rule
  that a contradicting capture stays as a documented deviation, never the host
  expectation), so `get_info_reserved_undefined_info_type` is a permanent
  `PENDING_REPLAY` entry in `test-harness/src/function_baseline_replay.rs`.
  Recorded in `docs/deferred.md`.
- **InfoType 9999 is driver-specific, not reserved.** 9999 is in the
  driver-specific block 1000-9999 that begins at `SQL_INFO_DRIVER_START` (1000)
  in `um/sql.h`, so the reference's `HYC00` applies. The capture agrees and the
  scenario stays golden. The boundary source is the Windows SDK header, read
  through `target/info-types/windows-sys-search.rs`; the reference page states
  the ranges exist but gives no numbers.
- **InfoType 1000 is driver-specific.** `SQL_INFO_DRIVER_START` begins the
  1000-9999 driver-specific block; unsupported -> `HYC00`. Capture and
  reference agree; golden now and after implementation.
- **Plain `SQLUINTEGER` and `SQLULEN` defaults are an architect decision.**
  The reference's fallback table covers only Y/N character, other character,
  `SQLUSMALLINT`, and `SQLUINTEGER` bitmask/binary. `SQL_ASYNC_MODE`
  (`SQLUINTEGER`, ODBC 3.0) defaults to 0 at 4 bytes by decision;
  `SQL_DRIVER_HDBC` (`SQLULEN`) defaults to 0 at 8 bytes by decision and is
  DM-only, so only the host-only test can pin it.
- **Numeric InfoType values in the original plan were wrong.**
  `SQL_MAX_CONCURRENT_ACTIVITIES` is 1 (not 23) and `SQL_ACTIVE_STATEMENTS`
  is 1 (not 0) in the Windows SDK headers; 0 is
  `SQL_MAX_DRIVER_CONNECTIONS` and 23 is `SQL_CURSOR_COMMIT_BEHAVIOR`. The
  tool uses 1 for both. The two names share one ABI value, so they are the
  same driver call.
- **`SQL_MAX_CONCURRENT_ACTIVITIES` width.** The original plan said
  `SQLUINTEGER`; the reference says `SQLUSMALLINT`. The capture reads 2 bytes.
- **DM `StringLengthPtr` wide-byte artifact.** Truncation, zero-buffer, and
  null-`InfoValuePtr` reads report 24 (UTF-16 bytes) where the reference wants
  12 (ANSI bytes). `result` is not matched; the host implements ANSI counts
  (`test-harness/tests/connection_get_info.rs`). The `docs/deferred.md` entry
  is closed: the artifact is capture-only and never the host expectation.
- **`SQL_ODBC_VER` is Driver Manager-only; the host answers the default.** The
  reference implements `SQL_ODBC_VER` only in the Driver Manager, and the
  Windows DM intercepts it, so it never reaches the driver through the DM.
  There is no capture or replay scenario; the behavior is pinned only by the
  host-only tests. For direct-FFI callers the host is a driver, not the Driver
  Manager, so it returns the reference default for a defined but inapplicable
  other-character InfoType: empty string, `StringLengthPtr` 0, `SQL_SUCCESS`,
  and no diagnostic. Availability is the only change from the reference's
  open-connection rule: `SQL_ODBC_VER` answers on an allocated-but-never-
  connected DBC and after a later disconnect, while the other host-owned
  values stay pre-connect only. Recorded in the `docs/deferred.md` entry
  "2026-12-08 — `SQL_ODBC_VER` requires an open connection".
- **DM-screened paths are reference-only.** Through the DM, `08003` (before
  connect, after disconnect), `HY090` (negative buffer), and
  `SQL_INVALID_HANDLE` (null handle) are produced by the Windows Driver Manager
  and never reach the driver; those scenarios are `portability: "dm"` and never
  replay. Direct FFI differs for host-owned values: they succeed before the
  first connect, and `SQL_ODBC_VER` alone also succeeds after a later
  disconnect.
- **Captured values are not portable.** The SQL Server file name, versions,
  DBMS name, `SQL_GETDATA_EXTENSIONS` value 4, `SQL_ROW_UPDATES` `"N"`,
  `SQL_SEARCH_PATTERN_ESCAPE` `\`, `SQL_MAX_DRIVER_CONNECTIONS` 0,
  `SQL_STRING_FUNCTIONS` 5242879, `SQL_ASYNC_MODE` 2, and `SQL_DRIVER_HDBC`
  2689641324720 are recorded but never asserted.
- **The W conversion InfoTypes are a reference-page gap, not a deviation.**
  A 2026-12-15 Power BI ODBC DM trace showed `SQLGetInfoW` returning `HY096`
  for InfoTypes 122, 125, and 126 (12 times each) because `defined_format`
  omitted them, while InfoType 180 legitimately returned `HY096`. The ODBC 3.0
  header block defines 122 (`SQL_CONVERT_WCHAR`), 125
  (`SQL_CONVERT_WLONGVARCHAR`), and 126 (`SQL_CONVERT_WVARCHAR`) as
  `SQLUINTEGER` bitmasks with default 0; the Learn "Information Types" table
  and its "Conversion Information" prose omit them. The host follows the
  header/reference definition: `SQL_SUCCESS`, `SQLUINTEGER` 0, `StringLengthPtr`
  4. No capture scenario exists for these ids, so there is no baseline or
  `PENDING_REPLAY` change.
- **Audited version cells.** The reference page's merged `SQL_CONVERT_*` row
  is labeled 1.0, but its own `SQL_CVT_*` labels make
  `SQL_CONVERT_INTERVAL_DAY_TIME` 123 and `SQL_CONVERT_INTERVAL_YEAR_MONTH`
  124 ODBC 3.0 and `SQL_CONVERT_GUID` 173 ODBC 3.5; the header block agrees.
  The table now records 3.0/3.0/3.5. The page also describes
  `SQL_POS_OPERATIONS` 79 as an `SQLINTEGER` bitmask; the default is still a
  4-byte zero, so the host keeps `InfoFormat::Integer` and only the table
  label changes.
- **Audit result.** Added 122, 125, 126; removed none; no other of the 178
  rows is misclassified. Catalog size 181, matching the test count.
