# SQLGetInfo (Phase 4)

## Reference

- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  - refetched 2026-12-15; syntax, arguments, return codes, diagnostics, the
  character-vs-numeric buffer rules, the "Information Types" table, and the
  default values for unsupported or inapplicable information types.
  - refetched 2026-12-21 for the ADR 0031 widening: the `SQL_SUBQUERIES`,
  `SQL_UNION`, and `SQL_KEYWORDS` rows in the Reference digest below.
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

### Capability information types (verbatim)

The capability slice reuses the page's Returns, SQLSTATE, and default-value
text quoted above. The rows below are verbatim from the same page's
"Information Types" table (Information Type | ODBC Version | Description).

> SQL\_GROUP\_BY | 2.0 | An SQLUSMALLINT value that specifies the relationship between the columns in the **GROUP BY** clause and the nonaggregated columns in the select list:SQL\_GB\_COLLATE = A **COLLATE** clause can be specified at the end of each grouping column. (ODBC 3.0)SQL\_GB\_NOT\_SUPPORTED = **GROUP BY** clauses are not supported. (ODBC 2.0)SQL\_GB\_GROUP\_BY\_EQUALS\_SELECT = The **GROUP BY** clause must contain all nonaggregated columns in the select list. It cannot contain any other columns. For example, **SELECT DEPT, MAX(SALARY) FROM EMPLOYEE GROUP BY DEPT**. (ODBC 2.0)SQL\_GB\_GROUP\_BY\_CONTAINS\_SELECT = The **GROUP BY** clause must contain all nonaggregated columns in the select list. It can contain columns that are not in the select list. For example, **SELECT DEPT, MAX(SALARY) FROM EMPLOYEE GROUP BY DEPT, AGE**. (ODBC 2.0)SQL\_GB\_NO\_RELATION = The columns in the **GROUP BY** clause and the select list are not related. The meaning of nongrouped, nonaggregated columns in the select list is data source-dependent. For example, **SELECT DEPT, SALARY FROM EMPLOYEE GROUP BY DEPT, AGE**. (ODBC 2.0)A SQL-92 Entry level-conformant driver will always return the SQL\_GB\_GROUP\_BY\_EQUALS\_SELECT option as supported. A SQL-92 Full level-conformant driver will always return the SQL\_GB\_COLLATE option as supported. If none of the options are supported, the **GROUP BY** clause is not supported by the data source.

> SQL\_MAX\_COLUMNS\_IN\_GROUP\_BY | 2.0 | An SQLUSMALLINT value that specifies the maximum number of columns allowed in a **GROUP BY** clause. If there is no specified limit or the limit is unknown, this value is set to zero.An FIPS Entry level-conformant driver will return at least 6. An FIPS Intermediate level-conformant driver will return at least 15.

> SQL\_MAX\_COLUMNS\_IN\_ORDER\_BY | 2.0 | An SQLUSMALLINT value that specifies the maximum number of columns allowed in an **ORDER BY** clause. If there is no specified limit or the limit is unknown, this value is set to zero.An FIPS Entry level-conformant driver will return at least 6. An FIPS Intermediate level-conformant driver will return at least 15.

> SQL\_MAX\_COLUMNS\_IN\_SELECT | 2.0 | An SQLUSMALLINT value that specifies the maximum number of columns allowed in a select list. If there is no specified limit or the limit is unknown, this value is set to zero.An FIPS Entry level-conformant driver will return at least 100. An FIPS Intermediate level-conformant driver will return at least 250.

> SQL\_OJ\_CAPABILITIES | 2.01 | An SQLUINTEGER bitmask enumerating the types of outer joins supported by the driver and data source. The following bitmasks are used to determine which types are supported:SQL\_OJ\_LEFT = Left outer joins are supported.SQL\_OJ\_RIGHT = Right outer joins are supported.SQL\_OJ\_FULL = Full outer joins are supported.SQL\_OJ\_NESTED = Nested outer joins are supported.SQL\_OJ\_NOT\_ORDERED = The column names in the ON clause of the outer join do not have to be in the same order as their respective table names in the **OUTER JOIN** clause.SQL\_OJ\_INNER = The inner table (the right table in a left outer join or the left table in a right outer join) can also be used in an inner join. This does not apply to full outer joins, which do not have an inner table.SQL\_OJ\_ALL\_COMPARISON\_OPS = The comparison operator in the ON clause can be any of the ODBC comparison operators. If this bit is not set, only the equals (=) comparison operator can be used in outer joins.If none of these options is returned as supported, no outer join clause is supported.For information about the support of relational join operators in a SELECT statement, as defined by SQL-92, see SQL\_SQL92\_RELATIONAL\_JOIN\_OPERATORS.

> SQL\_COLUMN\_ALIAS | 2.0 | A character string: "Y" if the data source supports column aliases; otherwise, "N".A column alias is an alternative name that can be specified for a column in the select list by using an AS clause. A SQL-92 Entry level-conformant driver will always return "Y".

> SQL\_MAX\_IDENTIFIER\_LEN | 3.0 | An SQLUSMALLINT that indicates the maximum size in characters that the data source supports for user-defined names.An FIPS Entry level-conformant driver will return at least 18. An FIPS Intermediate level-conformant driver will return at least 128.

> SQL\_IDENTIFIER\_QUOTE\_CHAR | 1.0 | The character string that is used as the starting and ending delimiter of a quoted (delimited) identifier in SQL statements. (Identifiers passed as arguments to ODBC functions do not have to be quoted.) If the data source does not support quoted identifiers, a blank is returned.This character string can also be used for quoting catalog function arguments when the connection attribute SQL\_ATTR\_METADATA\_ID is set to SQL\_TRUE.Because the identifier quote character in SQL-92 is the double quotation mark ("), a driver that conforms strictly to SQL-92 will always return the double quotation mark character.

> SQL\_CONVERT\_FUNCTIONS | 1.0 | An SQLUINTEGER bitmask enumerating the scalar conversion functions supported by the driver and associated data source.The following bitmask is used to determine which conversion functions are supported:SQL\_FN\_CVT\_CASTSQL\_FN\_CVT\_CONVERT

> SQL\_CONVERT\_BIGINTSQL\_CONVERT\_BINARYSQL\_CONVERT\_BITSQL\_CONVERT\_CHARSQL\_CONVERT\_GUIDSQL\_CONVERT\_DATESQL\_CONVERT\_DECIMALSQL\_CONVERT\_DOUBLESQL\_CONVERT\_FLOATSQL\_CONVERT\_INTEGERSQL\_CONVERT\_INTERVAL\_YEAR\_MONTHSQL\_CONVERT\_INTERVAL\_DAY\_TIMESQL\_CONVERT\_LONGVARBINARYSQL\_CONVERT\_LONGVARCHARSQL\_CONVERT\_NUMERICSQL\_CONVERT\_REALSQL\_CONVERT\_SMALLINTSQL\_CONVERT\_TIMESQL\_CONVERT\_TIMESTAMPSQL\_CONVERT\_TINYINTSQL\_CONVERT\_VARBINARYSQL\_CONVERT\_VARCHAR | 1.0 | An SQLUINTEGER bitmask. The bitmask indicates the conversions supported by the data source with the **CONVERT** scalar function for data of the type named in the *InfoType*. If the bitmask equals zero, the data source does not support any conversions from data of the named type, including conversion to the same data type.For example, to determine if a data source supports the conversion of SQL\_INTEGER data to the SQL\_BIGINT data type, an application calls **SQLGetInfo** with the *InfoType* of SQL\_CONVERT\_INTEGER. The application performs an **AND** operation with the returned bitmask and SQL\_CVT\_BIGINT. If the resulting value is nonzero, the conversion is supported.The following bitmasks are used to determine which conversions are supported:SQL\_CVT\_BIGINT (ODBC 1.0)SQL\_CVT\_BINARY (ODBC 1.0)SQL\_CVT\_BIT (ODBC 1.0)SQL\_CVT\_GUID (ODBC 3.5)SQL\_CVT\_CHAR (ODBC 1.0)SQL\_CVT\_DATE (ODBC 1.0)SQL\_CVT\_DECIMAL (ODBC 1.0)SQL\_CVT\_DOUBLE (ODBC 1.0)SQL\_CVT\_FLOAT (ODBC 1.0)SQL\_CVT\_INTEGER (ODBC 1.0)SQL\_CVT\_INTERVAL\_YEAR\_MONTH (ODBC 3.0)SQL\_CVT\_INTERVAL\_DAY\_TIME (ODBC 3.0)SQL\_CVT\_LONGVARBINARY (ODBC 1.0)SQL\_CVT\_LONGVARCHAR (ODBC 1.0)SQL\_CVT\_NUMERIC (ODBC 1.0)SQL\_CVT\_REAL (ODBC 1.0)SQL\_CVT\_SMALLINT (ODBC 1.0)SQL\_CVT\_TIME (ODBC 1.0)SQL\_CVT\_TIMESTAMP (ODBC 1.0)SQL\_CVT\_TINYINT (ODBC 1.0)SQL\_CVT\_VARBINARY (ODBC 1.0)SQL\_CVT\_VARCHAR (ODBC 1.0)

The page's "Conversion Information" prose (verbatim):

> The following values of the *InfoType* argument return a list of the SQL data types to which the data source can convert the specified SQL data type with the **CONVERT** scalar function:

> SQL\_CONVERT\_BIGINT SQL\_CONVERT\_BINARY SQL\_CONVERT\_BIT SQL\_CONVERT\_CHAR SQL\_CONVERT\_DATE SQL\_CONVERT\_DECIMAL SQL\_CONVERT\_DOUBLE SQL\_CONVERT\_FLOAT SQL\_CONVERT\_INTEGER SQL\_CONVERT\_INTERVAL\_DAY\_TIME SQL\_CONVERT\_INTERVAL\_YEAR\_MONTH

> SQL\_CONVERT\_LONGVARBINARY SQL\_CONVERT\_LONGVARCHAR SQL\_CONVERT\_NUMERIC SQL\_CONVERT\_REAL SQL\_CONVERT\_SMALLINT SQL\_CONVERT\_TIME SQL\_CONVERT\_TIMESTAMP SQL\_CONVERT\_TINYINT SQL\_CONVERT\_VARBINARY SQL\_CONVERT\_VARCHAR

> SQL\_NUMERIC\_FUNCTIONS | 1.0 | Note: The information type was introduced in ODBC 1.0; each bitmask is labeled with the version in which it was introduced.An SQLUINTEGER bitmask enumerating the scalar numeric functions supported by the driver and associated data source.The following bitmasks are used to determine which numeric functions are supported:SQL\_FN\_NUM\_ABS (ODBC 1.0)SQL\_FN\_NUM\_ACOS (ODBC 1.0)SQL\_FN\_NUM\_ASIN (ODBC 1.0)SQL\_FN\_NUM\_ATAN (ODBC 1.0)SQL\_FN\_NUM\_ATAN2 (ODBC 1.0)SQL\_FN\_NUM\_CEILING (ODBC 1.0)SQL\_FN\_NUM\_COS (ODBC 1.0)SQL\_FN\_NUM\_COT (ODBC 1.0)SQL\_FN\_NUM\_DEGREES (ODBC 2.0)SQL\_FN\_NUM\_EXP (ODBC 1.0)SQL\_FN\_NUM\_FLOOR (ODBC 1.0)SQL\_FN\_NUM\_LOG (ODBC 1.0)SQL\_FN\_NUM\_LOG10 (ODBC 2.0)SQL\_FN\_NUM\_MOD (ODBC 1.0)SQL\_FN\_NUM\_PI (ODBC 1.0)SQL\_FN\_NUM\_POWER (ODBC 2.0)SQL\_FN\_NUM\_RADIANS (ODBC 2.0)SQL\_FN\_NUM\_RAND (ODBC 1.0)SQL\_FN\_NUM\_ROUND (ODBC 2.0)SQL\_FN\_NUM\_SIGN (ODBC 1.0)SQL\_FN\_NUM\_SIN (ODBC 1.0)SQL\_FN\_NUM\_SQRT (ODBC 1.0)SQL\_FN\_NUM\_TAN (ODBC 1.0)SQL\_FN\_NUM\_TRUNCATE (ODBC 2.0)

> SQL\_STRING\_FUNCTIONS | 1.0 | Note: The information type was introduced in ODBC 1.0; each bitmask is labeled with the version in which it was introduced.An SQLUINTEGER bitmask enumerating the scalar string functions supported by the driver and associated data source.The following bitmasks are used to determine which string functions are supported:SQL\_FN\_STR\_ASCII (ODBC 1.0)SQL\_FN\_STR\_BIT\_LENGTH (ODBC 3.0)SQL\_FN\_STR\_CHAR (ODBC 1.0)SQL\_FN\_STR\_CHAR\_LENGTH (ODBC 3.0)SQL\_FN\_STR\_CHARACTER\_LENGTH (ODBC 3.0)SQL\_FN\_STR\_CONCAT (ODBC 1.0)SQL\_FN\_STR\_DIFFERENCE (ODBC 2.0)SQL\_FN\_STR\_INSERT (ODBC 1.0)SQL\_FN\_STR\_LCASE (ODBC 1.0)SQL\_FN\_STR\_LEFT (ODBC 1.0)SQL\_FN\_STR\_LENGTH (ODBC 1.0)SQL\_FN\_STR\_LOCATE (ODBC 1.0)SQL\_FN\_STR\_LTRIM (ODBC 1.0)SQL\_FN\_STR\_OCTET\_LENGTH (ODBC 3.0)SQL\_FN\_STR\_POSITION (ODBC 3.0)SQL\_FN\_STR\_REPEAT (ODBC 1.0)SQL\_FN\_STR\_REPLACE (ODBC 1.0)SQL\_FN\_STR\_RIGHT (ODBC 1.0)SQL\_FN\_STR\_RTRIM (ODBC 1.0)SQL\_FN\_STR\_SOUNDEX (ODBC 2.0)SQL\_FN\_STR\_SPACE (ODBC 2.0)SQL\_FN\_STR\_SUBSTRING (ODBC 1.0)SQL\_FN\_STR\_UCASE (ODBC 1.0)If an application can call the **LOCATE** scalar function with the *string\_exp1*, *string\_exp2*, and *start* arguments, the driver returns the SQL\_FN\_STR\_LOCATE bitmask. If an application can call the LOCATE scalar function with only the *string\_exp1* and *string\_exp2* arguments, the driver returns the SQL\_FN\_STR\_LOCATE\_2 bitmask. Drivers that fully support the **LOCATE** scalar function return both bitmasks.(For more information, see [String Functions](../appendixes/string-functions) in Appendix E, "Scalar Functions.")

> SQL\_SYSTEM\_FUNCTIONS | 1.0 | An SQLUINTEGER bitmask enumerating the scalar system functions supported by the driver and associated data source.The following bitmasks are used to determine which system functions are supported:SQL\_FN\_SYS\_DBNAMESQL\_FN\_SYS\_IFNULLSQL\_FN\_SYS\_USERNAME

> SQL\_TIMEDATE\_FUNCTIONS | 1.0 | Note: The information type was introduced in ODBC 1.0; each bitmask is labeled with the version in which it was introduced.An SQLUINTEGER bitmask enumerating the scalar date and time functions supported by the driver and associated data source.The following bitmasks are used to determine which date and time functions are supported:SQL\_FN\_TD\_CURRENT\_DATE (ODBC 3.0)SQL\_FN\_TD\_CURRENT\_TIME (ODBC 3.0)SQL\_FN\_TD\_CURRENT\_TIMESTAMP (ODBC 3.0)SQL\_FN\_TD\_CURDATE (ODBC 1.0)SQL\_FN\_TD\_CURTIME (ODBC 1.0)SQL\_FN\_TD\_DAYNAME (ODBC 2.0)SQL\_FN\_TD\_DAYOFMONTH (ODBC 1.0)SQL\_FN\_TD\_DAYOFWEEK (ODBC 1.0)SQL\_FN\_TD\_DAYOFYEAR (ODBC 1.0)SQL\_FN\_TD\_EXTRACT (ODBC 3.0)SQL\_FN\_TD\_HOUR (ODBC 1.0)SQL\_FN\_TD\_MINUTE (ODBC 1.0)SQL\_FN\_TD\_MONTH (ODBC 1.0)SQL\_FN\_TD\_MONTHNAME (ODBC 2.0)SQL\_FN\_TD\_NOW (ODBC 1.0)SQL\_FN\_TD\_QUARTER (ODBC 1.0)SQL\_FN\_TD\_SECOND (ODBC 1.0)SQL\_FN\_TD\_TIMESTAMPADD (ODBC 2.0)SQL\_FN\_TD\_TIMESTAMPDIFF (ODBC 2.0)SQL\_FN\_TD\_WEEK (ODBC 1.0)SQL\_FN\_TD\_YEAR (ODBC 1.0)

> SQL\_TIMEDATE\_ADD\_INTERVALS | 2.0 | An SQLUINTEGER bitmask enumerating the timestamp intervals supported by the driver and associated data source for the TIMESTAMPADD scalar function.The following bitmasks are used to determine which intervals are supported:SQL\_FN\_TSI\_FRAC\_SECONDSQL\_FN\_TSI\_SECONDSQL\_FN\_TSI\_MINUTESQL\_FN\_TSI\_HOURSQL\_FN\_TSI\_DAYSQL\_FN\_TSI\_WEEKSQL\_FN\_TSI\_MONTHSQL\_FN\_TSI\_QUARTERSQL\_FN\_TSI\_YEARAn FIPS Transitional level-conformant driver will always return a bitmask in which all of these bits are set.

> SQL\_TIMEDATE\_DIFF\_INTERVALS | 2.0 | An SQLUINTEGER bitmask enumerating the timestamp intervals supported by the driver and associated data source for the TIMESTAMPDIFF scalar function.The following bitmasks are used to determine which intervals are supported:SQL\_FN\_TSI\_FRAC\_SECONDSQL\_FN\_TSI\_SECONDSQL\_FN\_TSI\_MINUTESQL\_FN\_TSI\_HOURSQL\_FN\_TSI\_DAYSQL\_FN\_TSI\_WEEKSQL\_FN\_TSI\_MONTHSQL\_FN\_TSI\_QUARTERSQL\_FN\_TSI\_YEARAn FIPS Transitional level-conformant driver will always return a bitmask in which all of these bits are set.

> SQL\_ORDER\_BY\_COLUMNS\_IN\_SELECT | 2.0 | A character string: "Y" if the columns in the **ORDER BY** clause must be in the select list; otherwise, "N".

> SQL\_SQL\_CONFORMANCE | 3.0 | An SQLUINTEGER value that indicates the level of SQL-92 supported by the driver:SQL\_SC\_SQL92\_ENTRY = Entry level SQL-92 compliant.SQL\_SC\_FIPS127\_2\_TRANSITIONAL = FIPS 127-2 transitional level compliant.SQL\_SC\_SQL92\_FULL = Full level SQL-92 compliant.SQL\_SC\_ SQL92\_INTERMEDIATE = Intermediate level SQL-92 compliant.

> SQL\_ODBC\_INTERFACE\_CONFORMANCE | 3.0 | An SQLUINTEGER value that indicates the level of the ODBC 3\*.x\* interface that the driver complies with.SQL\_OIC\_CORE: The minimum level that all ODBC drivers are expected to comply with. This level includes basic interface elements such as connection functions, functions for preparing and executing a SQL statement, basic result set metadata functions, basic catalog functions, and so on.SQL\_OIC\_LEVEL1: A level including the core standards compliance level functionality, plus scrollable cursors, bookmarks, positioned updates and deletes, and so on.SQL\_OIC\_LEVEL2: A level including level 1 standards compliance level functionality, plus advanced features such as sensitive cursors; update, delete, and refresh by bookmarks; stored procedure support; catalog functions for primary and foreign keys; multi-catalog support; and so on.For more information, see [Interface Conformance Levels](../develop-app/interface-conformance-levels).

> SQL\_CATALOG\_NAME | 3.0 | A character string: "Y" if the server supports catalog names, or "N" if it does not.A SQL-92 Full level-conformant driver will always return "Y".

> SQL\_CATALOG\_NAME\_SEPARATOR | 1.0 | A character string: the character or characters that the data source defines as the separator between a catalog name and the qualified name element that follows or precedes it.An empty string is returned if catalogs are not supported by the data source. To determine whether catalogs are supported, an application calls **SQLGetInfo** with the SQL\_CATALOG\_NAME information type. A SQL-92 Full level-conformant driver will always return ".".This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_QUALIFIER\_NAME\_SEPARATOR.

> SQL\_CATALOG\_LOCATION | 2.0 | An SQLUSMALLINT value that indicates the position of the catalog in a qualified table name:SQL\_CL\_STARTSQL\_CL\_ENDFor example, an Xbase driver returns SQL\_CL\_START because the directory (catalog) name is at the start of the table name, as in \EMPDATA\EMP.DBF. An ORACLE Server driver returns SQL\_CL\_END because the catalog is at the end of the table name, as in ADMIN.EMP@EMPDATA.A SQL-92 Full level-conformant driver will always return SQL\_CL\_START. A value of 0 is returned if catalogs are not supported by the data source. To determine whether catalogs are supported, an application calls **SQLGetInfo** with the SQL\_CATALOG\_NAME information type.This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_QUALIFIER\_LOCATION.

> SQL\_CATALOG\_USAGE | 2.0 | An SQLUINTEGER bitmask enumerating the statements in which catalogs can be used.The following bitmasks are used to determine where catalogs can be used:SQL\_CU\_DML\_STATEMENTS = Catalogs are supported in all Data Manipulation Language statements: **SELECT**, **INSERT**, **UPDATE**, **DELETE**, and if supported, **SELECT FOR UPDATE** and positioned update and delete statements.SQL\_CU\_PROCEDURE\_INVOCATION = Catalogs are supported in the ODBC procedure invocation statement.SQL\_CU\_TABLE\_DEFINITION = Catalogs are supported in all table definition statements: **CREATE TABLE**, **CREATE VIEW**, **ALTER TABLE**, **DROP TABLE**, and **DROP VIEW**.SQL\_CU\_INDEX\_DEFINITION = Catalogs are supported in all index definition statements: **CREATE INDEX** and **DROP INDEX**.SQL\_CU\_PRIVILEGE\_DEFINITION = Catalogs are supported in all privilege definition statements: **GRANT** and **REVOKE**.A value of 0 is returned if catalogs are not supported by the data source. To determine whether catalogs are supported, an application calls **SQLGetInfo** with the SQL\_CATALOG\_NAME information type. A SQL-92 Full level-conformant driver will always return a bitmask with all of these bits set.This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_QUALIFIER\_USAGE.

> SQL\_SCHEMA\_USAGE | 2.0 | An SQLUINTEGER bitmask enumerating the statements in which schemas can be used.The following bitmasks are used to determine where schemas can be used:SQL\_SU\_DML\_STATEMENTS = Schemas are supported in all Data Manipulation Language statements: **SELECT**, **INSERT**, **UPDATE**, **DELETE**, and if supported, **SELECT FOR UPDATE** and positioned update and delete statements.SQL\_SU\_PROCEDURE\_INVOCATION = Schemas are supported in the ODBC procedure invocation statement.SQL\_SU\_TABLE\_DEFINITION = Schemas are supported in all table definition statements: **CREATE TABLE**, **CREATE VIEW**, **ALTER TABLE**, **DROP TABLE**, and **DROP VIEW**.SQL\_SU\_INDEX\_DEFINITION = Schemas are supported in all index definition statements: **CREATE INDEX** and **DROP INDEX**.SQL\_SU\_PRIVILEGE\_DEFINITION = Schemas are supported in all privilege definition statements: **GRANT** and **REVOKE**.A SQL-92 Entry level-conformant driver will always return the SQL\_SU\_DML\_STATEMENTS, SQL\_SU\_TABLE\_DEFINITION, and SQL\_SU\_PRIVILEGE\_DEFINITION options, as supported.This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_OWNER\_USAGE.

> SQL\_MAX\_CATALOG\_NAME\_LEN | 1.0 | An SQLUSMALLINT value that specifies the maximum length of a catalog name in the data source. If there is no maximum length or the length is unknown, this value is set to zero.An FIPS Full level-conformant driver will return at least 128.This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_MAX\_QUALIFIER\_NAME\_LEN.

> SQL\_MAX\_SCHEMA\_NAME\_LEN | 1.0 | An SQLUSMALLINT value that specifies the maximum length of a schema name in the data source. If there is no maximum length or the length is unknown, this value is set to zero.An FIPS Entry level-conformant driver will return at least 18. An FIPS Intermediate level-conformant driver will return at least 128.This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_MAX\_OWNER\_NAME\_LEN.

> SQL\_MAX\_TABLE\_NAME\_LEN | 1.0 | An SQLUSMALLINT value that specifies the maximum length of a table name in the data source. If there is no maximum length or the length is unknown, this value is set to zero.An FIPS Entry level-conformant driver will return at least 18. An FIPS Intermediate level-conformant driver will return at least 128.

> SQL\_MAX\_COLUMN\_NAME\_LEN | 1.0 | An SQLUSMALLINT value that specifies the maximum length of a column name in the data source. If there is no maximum length or the length is unknown, this value is set to zero.An FIPS Entry level-conformant driver will return at least 18. An FIPS Intermediate level-conformant driver will return at least 128.

> SQL\_CATALOG\_TERM | 1.0 | A character string with the data source vendor's name for a catalog; for example, "database" or "directory". This string can be in upper, lower, or mixed case.An empty string is returned if catalogs are not supported by the data source. To determine whether catalogs are supported, an application calls **SQLGetInfo** with the SQL\_CATALOG\_NAME information type. A SQL-92 Full level-conformant driver will always return "catalog".This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_QUALIFIER\_TERM.

> SQL\_SCHEMA\_TERM | 1.0 | A character string with the data source vendor's name for a schema; for example, "owner", "Authorization ID", or "Schema".The character string can be returned in upper, lower, or mixed case.A SQL-92 Entry level-conformant driver will always return "schema".This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_OWNER\_TERM.

> SQL\_TABLE\_TERM | 1.0 | A character string with the data source vendor's name for a table; for example, "table" or "file".This character string can be in upper, lower, or mixed case.A SQL-92 Entry level-conformant driver will always return "table".

> SQL\_SQL92\_RELATIONAL\_JOIN\_OPERATORS | 3.0 | An SQLUINTEGER bitmask enumerating the relational join operators supported in a **SELECT** statement, as defined in SQL-92.The SQL-92 or FIPS conformance level at which this feature must be supported is shown in parentheses next to each bitmask.The following bitmasks are used to determine which options are supported by the data source:SQL\_SRJO\_CORRESPONDING\_CLAUSE (Intermediate level)SQL\_SRJO\_CROSS\_JOIN (Full level)SQL\_SRJO\_EXCEPT\_JOIN (Intermediate level)SQL\_SRJO\_FULL\_OUTER\_JOIN (Intermediate level)SQL\_SRJO\_INNER\_JOIN (FIPS Transitional level)SQL\_SRJO\_INTERSECT\_JOIN (Intermediate level)SQL\_SRJO\_LEFT\_OUTER\_JOIN (FIPS Transitional level)SQL\_SRJO\_NATURAL\_JOIN (FIPS Transitional level)SQL\_SRJO\_RIGHT\_OUTER\_JOIN (FIPS Transitional level)SQL\_SRJO\_UNION\_JOIN (Full level)SQL\_SRJO\_INNER\_JOIN indicates support for the **INNER JOIN** syntax, not for the inner join capability. Support for the **INNER JOIN** syntax is FIPS TRANSITIONAL, whereas support for the inner join capability is **ENTRY**.

> SQL\_SQL92\_VALUE\_EXPRESSIONS | 3.0 | An SQLUINTEGER bitmask enumerating the value expressions supported, as defined in SQL-92.The SQL-92 or FIPS conformance level at which this feature must be supported is shown in parentheses next to each bitmask.The following bitmasks are used to determine which options are supported by the data source:SQL\_SVE\_CASE (Intermediate level)SQL\_SVE\_CAST (FIPS Transitional level)SQL\_SVE\_COALESCE (Intermediate level)SQL\_SVE\_NULLIF (Intermediate level)

**ODBC-version note.** The page's `SQL_CATALOG_LOCATION` row names `SQL_CL_START`
and `SQL_CL_END` as its values; neither is an InfoType. The capability set
therefore captures `SQL_CATALOG_LOCATION` (InfoType 114) and the host reports
`SQL_CL_START` as its value.

### SQL_TXN_CAPABLE (verbatim)

> SQL\_TXN\_CAPABLE | 1.0 | Note: The information type was introduced in ODBC 1.0; each return value is labeled with the version in which it was introduced.An SQLUSMALLINT value describing the transaction support in the driver or data source:SQL\_TC\_NONE = Transactions not supported. (ODBC 1.0)SQL\_TC\_DML = Transactions can contain only Data Manipulation Language (DML) statements (**SELECT**, **INSERT**, **UPDATE**, **DELETE**). Data Definition Language (DDL) statements encountered in a transaction cause an error. (ODBC 1.0)SQL\_TC\_DDL\_COMMIT = Transactions can contain only DML statements. DDL statements (**CREATE TABLE**, **DROP INDEX**, and so on) encountered in a transaction cause the transaction to be committed. (ODBC 2.0)SQL\_TC\_DDL\_IGNORE = Transactions can contain only DML statements. DDL statements encountered in a transaction are ignored. (ODBC 2.0)SQL\_TC\_ALL = Transactions can contain DDL statements and DML statements in any order. (ODBC 1.0)(Because support of transactions is mandatory in SQL-92, a SQL-92 conformant driver [any level] will never return SQL\_TC\_NONE.)

The numeric InfoType id 46 and the five `SQL_TC_*` values come from the Windows
SDK headers (`um/sqlext.h`), as with the other catalog constants; the Learn
table gives names, versions, and descriptions, not numeric ids.

### SQL_USER_NAME (verbatim)

> SQL\_USER\_NAME | 1.0 | A character string with the name used in a particular database, which can be different from the login name.

The numeric InfoType id 47 and the `other char` output format come from the
Windows SDK headers (`um/sqlext.h`), as with the other catalog constants; the
Learn table gives names, versions, and descriptions, not numeric ids. The
reference's default-value table gives a character string that is not `"Y"` or
`"N"` the empty string when the information type does not apply. The value is
connection-scoped and data-source-dependent ("the name used in a particular
database, which can be different from the login name"), so the host cannot
derive it from the connection string; effective with Slice 1 (ADR 0037) it is
forwarded through `get_info` when the sidecar advertises
`HelloResponse.supports_user_name = 24` (see "SQL_USER_NAME forwarding" below).

### SQL_SUBQUERIES, SQL_UNION, and SQL_KEYWORDS (verbatim)

The capability widening (effective with Slice 1 (ADR 0031)) reuses the page's
Returns, SQLSTATE, and default-value text quoted above. The rows below are
verbatim from the same page's "Information Types" table (Information Type |
ODBC Version | Description).

> SQL\_SUBQUERIES | 2.0 | An SQLUINTEGER bitmask enumerating the predicates that support subqueries:SQL\_SQ\_CORRELATED\_SUBQUERIESSQL\_SQ\_COMPARISONSQL\_SQ\_EXISTSSQL\_SQ\_INSQL\_SQ\_QUANTIFIEDThe SQL\_SQ\_CORRELATED\_SUBQUERIES bitmask indicates that all predicates that support subqueries support correlated subqueries.A SQL-92 Entry level-conformant driver will always return a bitmask in which all of these bits are set.

> SQL\_UNION | 2.0 | An SQLUINTEGER bitmask enumerating the support for the **UNION** clause:SQL\_U\_UNION = The data source supports the **UNION** clause.SQL\_U\_UNION\_ALL = The data source supports the **ALL** keyword in the **UNION** clause. (**SQLGetInfo** returns both SQL\_U\_UNION and SQL\_U\_UNION\_ALL in this case.)A SQL-92 Entry level-conformant driver will always return both of these options as supported.

> SQL\_KEYWORDS | 2.0 | A character string that contains a comma-separated list of all data source-specific keywords. This list does not contain keywords specific to ODBC or keywords used by both the data source and ODBC. This list represents all the reserved keywords; interoperable applications should not use these words in object names.For a list of ODBC keywords, see [Reserved Keywords](../appendixes/reserved-keywords) in [Appendix C: SQL Grammar](../appendixes/appendix-c-sql-grammar). The **#define** value SQL\_ODBC\_KEYWORDS contains a comma-separated list of ODBC keywords.

The reference states no maximum length for `SQL_KEYWORDS`; the 8192-byte cap
is a host validation bound (driver-defined), not a reference requirement. The
reference's default-value table gives `SQLUINTEGER` bitmask 0L and character
string (not `"Y"`/`"N"`) the empty string, which are the host built-in defaults
for 95/96/89. The reference's SQL-92 Entry implication (all `SQL_SUBQUERIES`
bits, both `SQL_UNION` bits) is a tension with the host's fixed
`SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` while its built-in defaults for
95/96 are 0; see "Conflicts / pending". The reference defines `SQL_KEYWORDS`
as "all data source-specific keywords", so it is data-source-attributed: the
sidecar advertises it only when the keyword list holds for every connection
the environment serves (a multi-data-source sidecar omits it).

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
ODBC 3.0 `sqlext.h` block in the Reference. This fixture now covers them with
capture scenarios (`get_info_convert_wchar`, `get_info_convert_wlongvarchar`,
`get_info_convert_wvarchar`), and `Odbc32.cs` defines the `SQL_CONVERT_*`
constants. Do not change a row without changing the header-backed source.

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
| `SQL_ASYNC_MODE` | 10021 | 3.0 | plain UINTEGER (`SQL_AM_STATEMENT` = 2, host-local) |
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
`get_info` request; everything else is host-local. Effective with Slice 1
(ADR 0028), the advertisable capability ids may also arrive in the hello
handshake as an environment-scoped advertisement (see "Hello capability
advertisement (effective with Slice 1 (ADR 0028))" below); they still never
cross the wire as a `get_info` request. Effective with Slice 1 (ADR 0031), the
advertisable set widens from 61 to 64 ids: `SQL_KEYWORDS` (89),
`SQL_SUBQUERIES` (95), and `SQL_UNION` (96) join it.

The capability slice below adds 57 host-owned values, and those InfoTypes stop
returning the inapplicable default. Effective with Slice 1 (ADR 0031),
`SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and `SQL_UNION` (96) also join the
host-owned set with the reference's inapplicable defaults (empty string / 0 /
0), so they answer before connect and are `08003` after a later disconnect; the
host built-in defaults stay 0/0/empty. The three-way classification above still
applies to every other InfoType, and `SQL_GROUP_BY` (88) moves from the default
to the capability value. `SQL_DRIVER_ODBC_VER`, the cursor values, and the
forwarded `SQL_DBMS_*` values are unchanged. Phase 5 (merged async slice) moves
`SQL_ASYNC_MODE` (10021) to a host-owned capability value: `SQL_AM_STATEMENT`
(2) at 4 bytes, available pre-connect and `08003` after a later disconnect, no
`get_info` request. See `docs/test-specs/phase-5/sql-attributes.md`
("Asynchronous execution semantics").

## Capability defaults (this slice)

Power BI DirectQuery could not fold Group/Sort/AddColumns because `SQLGetInfo`
answered the reference default (0 / `"N"` / empty) for capability InfoTypes. The
host now reports an ANSI-sidecar capability default for the set below and keeps
the three-way classification unchanged for every other InfoType (defined
default, `HY096`, `HYC00`). The values are host-designed: the SQL Server
capture is a checklist and the scenarios match only the return code.

**Effective with Slice 1 (ADR 0028).** The advertisable capability ids (the
`capability_value` ids minus `SQL_MAX_IDENTIFIER_LEN` 10005,
`SQL_MAX_STATEMENT_LEN` 105, `SQL_SQL_CONFORMANCE` 118, and
`SQL_ODBC_INTERFACE_CONFORMANCE` 152) become host defaults that a sidecar hello
advertisement can override (see "Hello capability advertisement (effective with
Slice 1 (ADR 0028))" below); the host built-in value in the table stays the
default when no valid advertisement or override is present. **Effective with
Slice 1 (ADR 0031),** `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and
`SQL_UNION` (96) join `capability_value` with the reference's inapplicable
defaults (`InfoValue::Text("")`, `InfoValue::Integer(0)`,
`InfoValue::Integer(0)`), so the set is 68 `capability_value` ids minus the
same four excluded ids = 64 advertisable ids. The host built-in defaults for
95/96 stay 0 and for 89 stay the empty string (the H2 ADR owns the SQL-92
Entry tension; see "Conflicts / pending"). The four `SQL_MAX_*_NAME_LEN`
advertised values are bounded by 128 (`descriptor::MAX_IDENTIFIER_LEN`),
consistent with the fixed `SQL_MAX_IDENTIFIER_LEN = 128`. The four excluded
ids stay host-only: `SQL_MAX_IDENTIFIER_LEN`, `SQL_MAX_STATEMENT_LEN`,
`SQL_SQL_CONFORMANCE`, and `SQL_ODBC_INTERFACE_CONFORMANCE` are not
advertisable (see Scope below).

**Host values.** Numeric values are `SQLUINTEGER` bitmasks unless the format
says `SQLUSMALLINT` or `SQLUINTEGER`. The `SQL_CVT_*` bit values are
`0x1` CHAR, `0x2` NUMERIC, `0x4` DECIMAL, `0x8` INTEGER, `0x10` SMALLINT,
`0x20` FLOAT, `0x40` REAL, `0x80` DOUBLE, `0x100` VARCHAR, `0x200` LONGVARCHAR,
`0x400` BINARY, `0x800` VARBINARY, `0x1000` BIT, `0x2000` TINYINT,
`0x4000` BIGINT, `0x8000` DATE, `0x10000` TIME, `0x20000` TIMESTAMP,
`0x40000` LONGVARBINARY, `0x80000` INTERVAL_YEAR_MONTH, `0x100000`
INTERVAL_DAY_TIME, `0x200000` WCHAR, `0x400000` WLONGVARCHAR, `0x800000`
WVARCHAR, `0x1000000` GUID.

| InfoType (#) | Format | Capture (SQL Server 2022) | Host value |
|---|---|---|---|
| `SQL_GROUP_BY` (88) | `SQLUSMALLINT` | 2 | **3** (`SQL_GB_NO_RELATION`) |
| `SQL_MAX_COLUMNS_IN_GROUP_BY` (97) | `SQLUSMALLINT` | 0 (no limit) | **64** |
| `SQL_MAX_COLUMNS_IN_ORDER_BY` (99) | `SQLUSMALLINT` | 0 (no limit) | **64** |
| `SQL_MAX_COLUMNS_IN_SELECT` (100) | `SQLUSMALLINT` | 4096 | **255** |
| `SQL_OJ_CAPABILITIES` (115) | bitmask | 127 | **63** (`LEFT|RIGHT|FULL|NESTED|NOT_ORDERED|INNER`) |
| `SQL_COLUMN_ALIAS` (87) | Y/N char | `"Y"` | **`"Y"`** |
| `SQL_MAX_IDENTIFIER_LEN` (10005) | `SQLUSMALLINT` | 128 | **128** |
| `SQL_IDENTIFIER_QUOTE_CHAR` (29) | other char | `"` | **`"`** (double quote) |
| `SQL_SQL92_RELATIONAL_JOIN_OPERATORS` (161) | bitmask | 858 | **346** (`CROSS|FULL_OUTER|INNER|LEFT_OUTER|RIGHT_OUTER`) |
| `SQL_SQL92_VALUE_EXPRESSIONS` (165) | bitmask | 15 | **15** (`CASE|CAST|COALESCE|NULLIF`) |
| `SQL_CONVERT_FUNCTIONS` (48) | bitmask | 3 | **2** (`SQL_FN_CVT_CAST`) |
| `SQL_CONVERT_BIGINT` (53) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_BINARY` (54) | bitmask | 10775839 | **265216** (`0x40C00`) |
| `SQL_CONVERT_BIT` (55) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_CHAR` (56) | bitmask | 31883135 | **14939135** (`0xE3F3FF`) |
| `SQL_CONVERT_DATE` (57) | bitmask | 0 | **14844673** (`0xE28301`) |
| `SQL_CONVERT_DECIMAL` (58) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_DOUBLE` (59) | bitmask | 0 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_FLOAT` (60) | bitmask | 10514815 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_INTEGER` (61) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_LONGVARCHAR` (62) | bitmask | 14680833 | **14939135** (`0xE3F3FF`) |
| `SQL_CONVERT_NUMERIC` (63) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_REAL` (64) | bitmask | 10514815 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_SMALLINT` (65) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_TIME` (66) | bitmask | 0 | **14877441** (`0xE30301`) |
| `SQL_CONVERT_TIMESTAMP` (67) | bitmask | 10620161 | **14910209** (`0xE38301`) |
| `SQL_CONVERT_TINYINT` (68) | bitmask | 10517887 | **14709759** (`0xE073FF`) |
| `SQL_CONVERT_VARBINARY` (69) | bitmask | 10775839 | **265216** (`0x40C00`) |
| `SQL_CONVERT_VARCHAR` (70) | bitmask | 31883135 | **14939135** (`0xE3F3FF`) |
| `SQL_CONVERT_LONGVARBINARY` (71) | bitmask | 265216 | **265216** (`0x40C00`) |
| `SQL_CONVERT_WCHAR` (122) | bitmask | 31883135 | **14939135** (`0xE3F3FF`) |
| `SQL_CONVERT_INTERVAL_DAY_TIME` (123) | bitmask | 0 | **1048576** (`0x100000`) |
| `SQL_CONVERT_INTERVAL_YEAR_MONTH` (124) | bitmask | 0 | **524288** (`0x80000`) |
| `SQL_CONVERT_WLONGVARCHAR` (125) | bitmask | 14680833 | **14939135** (`0xE3F3FF`) |
| `SQL_CONVERT_WVARCHAR` (126) | bitmask | 31883135 | **14939135** (`0xE3F3FF`) |
| `SQL_CONVERT_GUID` (173) | bitmask | 27263233 | **31458049** (`0x1E00301`) |
| `SQL_STRING_FUNCTIONS` (50) | bitmask | 5242879 | **6225** (`CONCAT|LENGTH|LCASE|SUBSTRING|UCASE`) |
| `SQL_NUMERIC_FUNCTIONS` (49) | bitmask | 16777215 | **4200993** (`ABS|CEILING|FLOOR|MOD|SIGN|ROUND`) |
| `SQL_TIMEDATE_FUNCTIONS` (52) | bitmask | 2097151 | **1998116** (`CURRENT_DATE|CURRENT_TIME|CURRENT_TIMESTAMP|EXTRACT|YEAR|MONTH|DAYOFMONTH|HOUR|MINUTE|SECOND|TIMESTAMPADD|TIMESTAMPDIFF`) |
| `SQL_SYSTEM_FUNCTIONS` (51) | bitmask | 7 | **4** (`SQL_FN_SYS_IFNULL`) |
| `SQL_TIMEDATE_ADD_INTERVALS` (109) | bitmask | 511 | **350** (`YEAR|MONTH|DAY|HOUR|MINUTE|SECOND`) |
| `SQL_TIMEDATE_DIFF_INTERVALS` (110) | bitmask | 511 | **350** (same six fields) |
| `SQL_ORDER_BY_COLUMNS_IN_SELECT` (90) | Y/N char | `"N"` | **`"N"`** |
| `SQL_SQL_CONFORMANCE` (118) | plain `SQLUINTEGER` | 1 | **1** (`SQL_SC_SQL92_ENTRY`) |
| `SQL_ODBC_INTERFACE_CONFORMANCE` (152) | plain `SQLUINTEGER` | 3 | **1** (`SQL_OIC_CORE`) |
| `SQL_CATALOG_NAME` (10003) | Y/N char | `"Y"` | **`"Y"`** |
| `SQL_CATALOG_NAME_SEPARATOR` (41) | other char | `"."` | **`"."`** |
| `SQL_CATALOG_LOCATION` (114) | `SQLUSMALLINT` | 1 | **1** (`SQL_CL_START`) |
| `SQL_CATALOG_USAGE` (92) | bitmask | 7 | **5** (`DML|TABLE_DEFINITION`) |
| `SQL_SCHEMA_USAGE` (91) | bitmask | 31 | **5** (`DML|TABLE_DEFINITION`) |
| `SQL_MAX_CATALOG_NAME_LEN` (34) | `SQLUSMALLINT` | 128 | **128** |
| `SQL_MAX_SCHEMA_NAME_LEN` (32) | `SQLUSMALLINT` | 128 | **128** |
| `SQL_MAX_TABLE_NAME_LEN` (35) | `SQLUSMALLINT` | 128 | **128** |
| `SQL_MAX_COLUMN_NAME_LEN` (30) | `SQLUSMALLINT` | 128 | **128** |
| `SQL_CATALOG_TERM` (42) | other char | `"database"` | **`"catalog"`** |
| `SQL_SCHEMA_TERM` (39) | other char | `"owner"` | **`"schema"`** |
| `SQL_TABLE_TERM` (45) | other char | `"table"` | **`"table"`** |
| `SQL_KEYWORDS` (89) | other char | - (no capture) | **`""`** (empty string; effective with Slice 1 (ADR 0031)) |
| `SQL_SUBQUERIES` (95) | bitmask | - (no capture) | **0** (effective with Slice 1 (ADR 0031)) |
| `SQL_UNION` (96) | bitmask | - (no capture) | **0** (effective with Slice 1 (ADR 0031)) |

**Conversion masks.** The per-type `SQL_CONVERT_*` value is the union of the
target types the host can run through its SQL/C conversion matrix plus the
sidecar's ANSI `CAST`:

- `0xE073FF` (14709759) = all character targets (`CHAR`, `VARCHAR`,
  `LONGVARCHAR`, `WCHAR`, `WLONGVARCHAR`, `WVARCHAR` = `0xE00301`) plus exact
  numerics (`NUMERIC`, `DECIMAL`, `INTEGER`, `SMALLINT`, `TINYINT`, `BIGINT` =
  `0x601E`), approximate numerics (`FLOAT`, `REAL`, `DOUBLE` = `0xE0`), and
  `BIT` (`0x1000`). Used for every exact-numeric, approximate-numeric, and
  `BIT` source.
- `0xE3F3FF` (14939135) = the numeric-family mask `0xE073FF` plus the temporal
  targets (`DATE`, `TIME`, `TIMESTAMP` = `0x38000`). Used for every character
  source.
- `0x40C00` (265216) = `BINARY|VARBINARY|LONGVARBINARY` only. A binary source
  has no character cast in the host matrix (`SQL_C_BINARY` accepts a binary
  source only, and no other C target defines the pair).
- `0xE28301` DATE -> character plus `DATE|TIMESTAMP`; `0xE30301` TIME ->
  character plus `TIME|TIMESTAMP`; `0xE38301` TIMESTAMP -> character plus
  `DATE|TIME|TIMESTAMP`. These match `sdk/src/odbc/convert/temporal.rs`: a
  date-to-time cast is `07006`, a time-to-timestamp uses the current date, and
  a timestamp-to-date/time truncates with `01S07`.
- `0x1E00301` GUID -> character plus `SQL_CVT_GUID` (the host renders and
  parses GUID text in `sdk/src/odbc/convert/guid.rs`).
- `0x100000` / `0x80000` for an interval source -> its own interval bit only.

**Exclusions and rationale.**

- `SQL_GROUP_BY` is `SQL_GB_NO_RELATION` (3): a folding client gets GROUP BY
  support without the select-list relationship constraint. This is the
  architect's choice for DirectQuery folding; the reference says an SQL-92
  Entry driver "will always return" `SQL_GB_GROUP_BY_EQUALS_SELECT`, so record
  the two as a documented tension (Conflicts below) rather than silently
  claiming strict Entry behavior on grouping.
- The non-zero column limits exceed the reference's FIPS Entry floor (6 for
  GROUP BY/ORDER BY, 100 for SELECT) but stay below the SQL Server capture
  where the capture is larger (4096). A zero is avoided because Power BI treats
  it as no folding capacity.
- `SQL_OJ_CAPABILITIES` excludes `SQL_OJ_ALL_COMPARISON_OPS` (0x40): the
  sidecar's outer-join ON clause is only proven with equality, which is what
  DirectQuery emits. `SQL_SQL92_RELATIONAL_JOIN_OPERATORS` excludes
  `CORRESPONDING_CLAUSE`, `NATURAL_JOIN`, `EXCEPT_JOIN`, `INTERSECT_JOIN`, and
  `UNION_JOIN`.
- `SQL_CONVERT_FUNCTIONS` is `SQL_FN_CVT_CAST` only: the host normalizer maps
  the ODBC `{fn CONVERT(...)}` escape to standard `CAST(...)`, and the ANSI
  sidecar's scalar `CONVERT` is not part of the contract.
- Function/interval families advertise only the SQL-92 standard core the
  sidecar contract exercises: the trim/ASCII/CHAR/SOUNDEX/SPACE/LOCATE
  families, the non-core numeric functions, and `DBNAME`/`USERNAME` are
  unproven and excluded. `SQL_FN_STR_LENGTH` maps to the standard character
  length; `SQL_FN_SYS_IFNULL` maps to `COALESCE`.
- Usage bits advertise DML and table-definition qualification only. The
  reference's Entry floor also names `SQL_SU_PRIVILEGE_DEFINITION`; the ANSI
  sidecar contract does not exercise `GRANT`/`REVOKE`, so the host stays
  conservative and a client must not rely on that bit.
- `SQL_SQL_CONFORMANCE` is `SQL_SC_SQL92_ENTRY`, the captured equivalent and
  the highest level the sidecar demonstrably meets without a Full-only feature.
  `SQL_ODBC_INTERFACE_CONFORMANCE` is `SQL_OIC_CORE`; the capture's LEVEL2
  (3) advertises scrollable cursors, positioned updates, and stored procedures
  that an ANSI sidecar does not guarantee.
- **Effective with Slice 1 (ADR 0031),** `SQL_SUBQUERIES` (95) and `SQL_UNION`
  (96) stay at the reference's inapplicable default 0 and `SQL_KEYWORDS` (89)
  at the empty string until a sidecar advertises; the host does not claim the
  SQL-92 Entry floor for 95/96 (the reference says an Entry driver always
  returns all `SQL_SQ_*` bits and both `SQL_U_*` bits; see "Conflicts /
  pending"). A sidecar that supports them advertises the full Entry bitmask;
  the host does not validate the bits.

**Connection rule.** The capability values join the host-owned set, so they
follow the existing host-owned rule: answerable on an allocated-but-never-
connected DBC (the DM carve-out) and `08003` after a later disconnect. Effective
with Slice 1 (ADR 0031), `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and
`SQL_UNION` (96) join the host-owned set and follow the same rule; the
pre-connect answer is the existing documented deviation from the reference's
`08003` row extended to these three ids (see "Conflicts / pending").
`SQL_KEYWORDS` is data-source-attributed: the sidecar advertises it only when
the keyword list holds for every connection the environment serves (a
multi-data-source sidecar omits it). Cursor values stay gated on the sidecar's
`supports_static_cursor` bit. No other connection rule changes.
`SQL_TXN_CAPABLE` is not one of these host-owned capability defaults; effective
with Slice 1 (ADR 0027) it follows the `SQL_TXN_CAPABLE` forwarding contract
below and keeps its open-connection requirement.

**Audit of InfoTypes 110-173.** `defined_format()` in
`sdk/src/odbc/info.rs` covers every id in 110-173 with the reference's format:
110-121 and 127-172 are in the existing bitmask/plain/Y-N/character arms;
122, 123, 124, 125, 126, and 173 are in the bitmask arm; 135 (driver handle)
is `Size`; 170 is plain `Integer`; 171 is `Text`. No omission was found, so
this slice adds no `defined_format()` change beyond the capability values
themselves.

## Per-driver ODBCINST override

This slice adds a host-local, per-driver override for the values the host
answers itself without the sidecar. It is configuration only: no wire change,
no sidecar change, no new SQL Server capture, and no `test-data/expected` edit
(the hello capability advertisement is a separate wire contract, effective
with Slice 1 (ADR 0028), in "Hello capability advertisement" below). The
[SQLGetInfo
reference](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
describes no configuration-supplied value mechanism, so validation and
fallback are explicitly driver-defined; the rules below are the frozen
contract, not a deviation from the reference.

**Effective with Slice 1 (ADR 0027), `SQL_TXN_CAPABLE` joins
`INFO_OVERRIDE_NAMES`.** It is the one override name that is not host-owned:
the "override names are exactly the host-owned set" invariant becomes "the
host-owned set plus `SQL_TXN_CAPABLE`". `is_host_owned` and availability are
unchanged (see Availability below), and the forwarding contract is in
"SQL_TXN_CAPABLE forwarding (effective with Slice 1 (ADR 0027))" below. Until
Slice 1 lands, `SQL_TXN_CAPABLE` is not an override name and the current-slice
rules and tests below remain the contract.

**Effective with Slice 1 (ADR 0031), `SQL_KEYWORDS` (89), `SQL_SUBQUERIES`
(95), and `SQL_UNION` (96) join `INFO_OVERRIDE_NAMES` and the host-owned set.**
The table grows from 77 spellings / 72 distinct ids to 80 spellings / 75
distinct ids (no new aliases; the three ids have no ODBC 2.0 alias). The
invariant "override names are the host-owned set plus `SQL_TXN_CAPABLE`" stays
true. The precedence chain for the three ids is the uniform one: ODBCINST
override > hello advertisement > host built-in default (empty string / 0 / 0)
> connector-side override.

**Effective with Slice 1 (ADR 0037), `SQL_USER_NAME` (47) joins
`INFO_OVERRIDE_NAMES`.** It is the second override name that is not host-owned:
the invariant "override names are the host-owned set plus `SQL_TXN_CAPABLE`"
becomes "the host-owned set plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME`". On the
current tree (ADR 0031 Slice 1 not landed) the table grows from 77 spellings /
72 distinct ids to 78 spellings / 73 distinct ids; if ADR 0031 Slice 1 lands
first, the counts are 80 / 75 → 81 / 76. `is_host_owned` and availability are
unchanged (see Availability below), and the forwarding contract is in
"SQL_USER_NAME forwarding (effective with Slice 1 (ADR 0037))" below. Until
Slice 1 lands, `SQL_USER_NAME` is not an override name and the current-slice
rules and tests below remain the contract.

### Precedence

One chain, highest first:

1. **Per-driver `ODBCINST.INI` override** - a `SqlGetInfo.<InfoTypeName>`
   value on the resolved driver key (this slice).
2. **Hello advertisement (effective with Slice 1 (ADR 0028))** - a valid
   `GetInfoValue` entry for that `info_type` in the environment's hello reply,
   for the 64 advertisable capability ids only (effective with Slice 1
   (ADR 0031); see "Hello capability advertisement" below). For every other
   value this step is absent.
3. **Host built-in default** - the driver identity values and the capability
   defaults table above (the current `host_value`/`capability_value` answers).
4. **Connector-side `SQLGetInfo` override** - last resort, implemented in
   flex-powerbi-connector outside this repository; the host never sees it.

The override replaces only the value. It never changes the InfoType's
classification or output format and never crosses the process boundary; when
absent or unappliable it falls through to the next source in the chain (for the
64 advertisable capability ids, the hello advertisement, then the host built-in
default; for the other host-owned values, the host built-in default; or the
sidecar value/fallback for `SQL_TXN_CAPABLE`, effective with Slice 1
(ADR 0027), and `SQL_USER_NAME`, effective with Slice 1 (ADR 0037)).

**Advertisable capability precedence (effective with Slice 1 (ADR 0028)).**
For the 64 advertisable capability InfoTypes (Scope below; effective with
Slice 1 (ADR 0031)), one chain, highest first:

1. **Per-driver `ODBCINST.INI` `SqlGetInfo.<InfoTypeName>` override** - the
   existing registry spelling, case-insensitivity, empty-as-absent,
   malformed-as-absent, alias rules, and payload formats apply unchanged. An
   absent, malformed, or ambiguous override is not applied and falls through to
   the advertisement, then the built-in default. All spellings resolving to one
   InfoType are parsed together; if any spelling is malformed or their values
   disagree, the override is ambiguous (for example
   `SqlGetInfo.SQL_CATALOG_TERM` and `SqlGetInfo.SQL_QUALIFIER_TERM`).
2. **Hello advertisement** - a valid `GetInfoValue` entry for that `info_type`
   in the environment's hello reply (validated per "Hello capability
   advertisement - Validation and fallback" below).
3. **Host built-in default** - the `capability_value` answer (the Capability
   defaults table above).
4. **Connector-side `SQLGetInfo` override** - last resort, implemented in
   flex-powerbi-connector outside this repository; the host never sees it;
   unchanged.

`SQL_TXN_CAPABLE` (46) is not advertisable and its chain is unchanged from
ADR 0027: override > sidecar `get_info` when `supports_txn_capable` >
`SQL_TC_NONE` fallback > connector-side. ADR 0028 adds no second gate for it
and keeps `supports_txn_capable = 19` as decided. Effective with Slice 1
(ADR 0031), `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and `SQL_UNION` (96)
are advertisable and follow the uniform chain: ODBCINST override > hello
advertisement > host built-in default (empty string / 0 / 0) > connector-side
override. Effective with Slice 1 (ADR 0037), `SQL_USER_NAME` (47) is not
advertisable and its chain is override > sidecar `get_info` when
`supports_user_name` > empty-string fallback > connector-side. Non-advertisable
InfoTypes are unchanged; a hello entry for one is ignored.

**`SQL_TXN_CAPABLE` precedence (effective with Slice 1 (ADR 0027)).** One
chain, highest first:

1. **Per-driver `ODBCINST.INI` `SqlGetInfo.SQL_TXN_CAPABLE` override** - the
   same registry spelling, case-insensitivity, empty-as-absent,
   malformed-as-absent, and alias rules as every other override.
2. **Sidecar value** - when the environment has a connected sidecar that
   advertised `HelloResponse.supports_txn_capable = true`, the host sends
   `get_info` with `info_type = 46` through the existing forwarding path
   (`env.request_with_refresh` under the connection's
   `SQL_ATTR_CONNECTION_TIMEOUT` deadline, the same path and refresh handling
   as `SQL_DBMS_NAME`/`SQL_DBMS_VER`) and returns the reply's numeric value.
3. **Host fallback** - when a connected DBC's sidecar did not advertise the
   bit (absent or false), return `SQL_TC_NONE` (0) at 2 bytes and send no
   request. This is the reference's defined `SQL_TC_NONE` answer ("Transactions
   not supported") for an autocommit-only driver, not the inapplicable-default
   table. A host-only environment cannot connect a DBC; an unconnected or
   disconnected DBC is `SQL_ERROR`/`08003` before `get_info` is reached, so it
   never reaches the fallback.
4. **Connector-side `SQLGetInfo` override** - last resort, implemented in
   flex-powerbi-connector outside this repository; unchanged.

### Registry spelling

- One string value per overridden InfoType on the same resolved driver key the
  transport configuration comes from. The value name is
  `SqlGetInfo.<InfoTypeName>`, where `<InfoTypeName>` is the ODBC InfoType name
  including its `SQL_` prefix, for example `SqlGetInfo.SQL_GROUP_BY`.
- The `SqlGetInfo.` prefix and the InfoType name match ASCII
  case-insensitively (`sqlgetinfo.sql_group_by` is the same override; Windows
  registry value names are themselves case-insensitive).
- The value is a string (`REG_SZ`, or `REG_EXPAND_SZ` with `%VAR%` expanded by
  the host, matching the driver-key type rule). An empty value counts as
  absent, as for every other driver-key value. A non-string type, or a value
  name that does not begin with `SqlGetInfo.`, is not an override.
- `<InfoTypeName>` is matched against `INFO_OVERRIDE_NAMES`, the
  driver-answered set: the host-owned values and the reference-default
  capability rows the driver reports itself, including the set's ODBC 2.0
  aliases (for example `SQL_ACTIVE_STATEMENTS` 1, `SQL_QUALIFIER_TERM` 42,
  `SQL_QUALIFIER_LOCATION` 114, `SQL_QUALIFIER_NAME_SEPARATOR` 41, and
  `SQL_QUALIFIER_USAGE` 92). **Effective with Slice 1 (ADR 0027),
  `SQL_TXN_CAPABLE` also joins `INFO_OVERRIDE_NAMES`:** the set grows from 76
  to 77 spellings and its distinct-id set grows from 71 to 72 (five ODBC 2.0
  alias pairs share ids). The invariant "override names are exactly the
  host-owned set" becomes "the host-owned set plus `SQL_TXN_CAPABLE`".
  **Effective with Slice 1 (ADR 0031), `SQL_KEYWORDS`, `SQL_SUBQUERIES`, and
  `SQL_UNION` also join `INFO_OVERRIDE_NAMES`:** the set grows from 77 to 80
  spellings and its distinct-id set grows from 72 to 75 (still five ODBC 2.0
  alias pairs share ids; the three new ids have no ODBC 2.0 alias). The
  invariant "override names are the host-owned set plus `SQL_TXN_CAPABLE`"
  stays true. **Effective with Slice 1 (ADR 0037), `SQL_USER_NAME` also joins
  `INFO_OVERRIDE_NAMES`:** on the current tree the set grows from 77 to 78
  spellings and its distinct-id set grows from 72 to 73 (if ADR 0031 Slice 1
  lands first, 80 / 75 → 81 / 76). The invariant becomes "the host-owned set
  plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME`". A name
  outside that set - an undefined name, a numeric id, a name without the
  `SQL_` prefix, a value symbol such as `SQL_CL_START`, a forwarded name such
  as `SQL_DBMS_NAME`, a connection-scoped cursor value, or a
  Driver-Manager-owned handle name such as `SQL_DRIVER_HDBC` - is not an
  override name and is treated like an unknown name (ignored).

### Payload formats

The payload is decoded at the format the InfoType already names in the Defined
InfoTypes table (`defined_format`):

| Format | Accepted text | Examples |
|---|---|---|
| Y/N character | exactly `Y` or `N` (uppercase) | `SQL_COLUMN_ALIAS`, `SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_CATALOG_NAME` |
| other character | the literal text, used verbatim | `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`, `SQL_DRIVER_ODBC_VER`, `SQL_ODBC_VER`, `SQL_IDENTIFIER_QUOTE_CHAR`, `SQL_CATALOG_NAME_SEPARATOR`, `SQL_CATALOG_TERM`, `SQL_SCHEMA_TERM`, `SQL_TABLE_TERM`, `SQL_KEYWORDS` (effective with Slice 1 (ADR 0031)), `SQL_USER_NAME` (effective with Slice 1 (ADR 0037)) |
| `SQLUSMALLINT` | one or more ASCII decimal digits, no sign, whitespace, or `0x`; value 0-65535 (except `SQL_TXN_CAPABLE`: 0-4 only, effective with Slice 1 (ADR 0027)) | InfoType 1, `SQL_GROUP_BY`, the max-column and max-name lengths, `SQL_CATALOG_LOCATION`, `SQL_MAX_IDENTIFIER_LEN`; `SQL_TXN_CAPABLE` (0-4 only) |
| `SQLUINTEGER` | the same decimal form; value 0-4294967295 | `SQL_GETDATA_EXTENSIONS` and the capability bitmask/plain-value rows, including `SQL_SUBQUERIES`/`SQL_UNION` (effective with Slice 1 (ADR 0031)) |
| `SQLULEN` | the same decimal form; value 0-2^64-1 | none host-owned: `SQL_DRIVER_HDBC` and the other handle InfoTypes are defined at `SQLULEN` but Driver-Manager-owned and not override names, so the arm exists for format completeness |

A numeric text with a leading `+`/`-`, surrounding whitespace, `0x`, a letter,
or a value outside the C width is malformed. Leading zeros are accepted. A Y/N
override of any other text (including lowercase `y`/`n`, `yes`, or `1`) is
malformed. Numeric values are not validated against the InfoType's enumerated
value set (for example `SQL_GROUP_BY` accepts any `SQLUSMALLINT`); the operator
owns semantic correctness.

**Effective with Slice 1 (ADR 0031),** `SQL_SUBQUERIES`/`SQL_UNION` overrides
are ASCII decimal `SQLUINTEGER` (0-4294967295) per the existing `Integer`
payload rule; `SQL_KEYWORDS` is literal text per the existing `Text` payload
rule (no new override cap; the 8192-byte cap is the wire advertisement bound,
see "Hello capability advertisement - Validation and fallback" below). The
host does not validate the bitmask bits or parse the keyword list (semantic
correctness is the operator's/sidecar's).

**`SQL_TXN_CAPABLE` payload exception (effective with Slice 1 (ADR 0027)).**
The `SqlGetInfo.SQL_TXN_CAPABLE` payload is ASCII decimal at the InfoType's
`SmallInt` (`SQLUSMALLINT`) format, but it is validated against the five
`SQL_TC_*` values: `SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2,
`SQL_TC_DDL_COMMIT` 3, `SQL_TC_DDL_IGNORE` 4. An out-of-set payload (for
example 5 or 65535) is malformed and ignored: malformed-as-absent, so the
built-in path applies with no SQLSTATE. This is the exception to the generic
rule that numeric values are not validated against the InfoType's enumerated
value set; the wire reply uses the same 0-4 accepted set.

### Scope

The override applies to every InfoType named in `INFO_OVERRIDE_NAMES`: the
host-owned identity values, the capability group, and the reference-default
rows the driver answers itself (for example `SQL_AGGREGATE_FUNCTIONS` and
`SQL_MULT_RESULT_SETS`). It is consulted before the built-in value or the format
default, so a value the driver otherwise reports from its fallback table can be
replaced without a code change.

**Effective with Slice 1 (ADR 0027), `SQL_TXN_CAPABLE` is also in the set**
(the host-owned set plus `SQL_TXN_CAPABLE`): its override is consulted before
the sidecar value and the fallback, and it does not change `is_host_owned` or
availability.

**Effective with Slice 1 (ADR 0031), `SQL_KEYWORDS`, `SQL_SUBQUERIES`, and
`SQL_UNION` are also in the set** (host-owned and override names): their
overrides are consulted before the hello advertisement and the built-in
default.

**Effective with Slice 1 (ADR 0037), `SQL_USER_NAME` is also in the set**
(the host-owned set plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME`): its override
is consulted before the sidecar value and the fallback, and it does not change
`is_host_owned` or availability.

It does **not** apply to:

- `SQL_DBMS_NAME`/`SQL_DBMS_VER`, which the sidecar forwards (other than
  `SQL_TXN_CAPABLE` and `SQL_USER_NAME`, which are in the set effective with
  Slice 1 (ADR 0027)/(ADR 0037));
- the connection-scoped cursor values that depend on the hello bits:
  `SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`, the cursor-attribute pairs,
  `SQL_FETCH_DIRECTION`, `SQL_STATIC_SENSITIVITY`, `SQL_ROW_UPDATES`, and
  `SQL_CURSOR_COMMIT_BEHAVIOR`/`SQL_CURSOR_ROLLBACK_BEHAVIOR`;
- the Driver-Manager-owned handle values such as `SQL_DRIVER_HDBC`, which are
  defined but not named in the set.

A name outside the set is ignored (built-in behavior, unchanged), whether the
name is undefined, numeric, a value symbol such as `SQL_CL_START`, or a defined
InfoType the driver does not answer itself (other than `SQL_TXN_CAPABLE`, which
is in the set effective with Slice 1 (ADR 0027), and `SQL_USER_NAME`, which is
in the set effective with Slice 1 (ADR 0037)).

**Advertisable capability ids (effective with Slice 1 (ADR 0028)).** The
override scope above (`INFO_OVERRIDE_NAMES`) is unchanged by ADR 0028: the 61
advertisable ids are all already override names and no name joins or leaves
the table (76 spellings / 71 distinct ids today; 77 / 72 after ADR 0027
Slice 1). **Effective with Slice 1 (ADR 0031),** the override table grows to
80 spellings / 75 distinct ids: the 64 advertisable ids are all override names
and the three new ids join both sets. **Effective with Slice 1 (ADR 0037),**
`SQL_USER_NAME` (47) joins the override table (78 spellings / 73 distinct ids
on the current tree; 81 / 76 if ADR 0031 Slice 1 lands first) but is not
advertisable: it is not in `capability_value`, so `advertisable_info_type(47)`
is false and a hello entry for 47 is ignored. A separate set, the 64 **advertisable**
capability ids, is the 68 InfoType ids `capability_value` answers minus the
same four host-enforced or conformance ids; an entry for one of the 64 in the
hello advertisement can override the host built-in default, and an entry for
any other id is ignored:

- The 7 early capability arms other than `SQL_MAX_STATEMENT_LEN`:
  `SQL_AGGREGATE_FUNCTIONS`, `SQL_CORRELATION_NAME`, `SQL_IDENTIFIER_CASE`,
  `SQL_QUOTED_IDENTIFIER_CASE`, `SQL_MULT_RESULT_SETS`,
  `SQL_SEARCH_PATTERN_ESCAPE`, `SQL_SQL92_PREDICATES`.
- The 54 rows of the Capability defaults table other than
  `SQL_MAX_IDENTIFIER_LEN`, `SQL_SQL_CONFORMANCE`, and
  `SQL_ODBC_INTERFACE_CONFORMANCE`: `SQL_GROUP_BY`,
  `SQL_MAX_COLUMNS_IN_GROUP_BY`, `SQL_MAX_COLUMNS_IN_ORDER_BY`,
  `SQL_MAX_COLUMNS_IN_SELECT`, `SQL_OJ_CAPABILITIES`, `SQL_COLUMN_ALIAS`,
  `SQL_IDENTIFIER_QUOTE_CHAR`, `SQL_SQL92_RELATIONAL_JOIN_OPERATORS`,
  `SQL_SQL92_VALUE_EXPRESSIONS`, `SQL_CONVERT_FUNCTIONS`, the 25
  `SQL_CONVERT_*` ids (`BIGINT`, `BINARY`, `BIT`, `CHAR`, `DATE`, `DECIMAL`,
  `DOUBLE`, `FLOAT`, `INTEGER`, `LONGVARCHAR`, `NUMERIC`, `REAL`, `SMALLINT`,
  `TIME`, `TIMESTAMP`, `TINYINT`, `VARBINARY`, `VARCHAR`, `LONGVARBINARY`,
  `WCHAR`, `INTERVAL_DAY_TIME`, `INTERVAL_YEAR_MONTH`, `WLONGVARCHAR`,
  `WVARCHAR`, `GUID`), `SQL_STRING_FUNCTIONS`, `SQL_NUMERIC_FUNCTIONS`,
  `SQL_TIMEDATE_FUNCTIONS`, `SQL_SYSTEM_FUNCTIONS`,
  `SQL_TIMEDATE_ADD_INTERVALS`, `SQL_TIMEDATE_DIFF_INTERVALS`,
  `SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_CATALOG_NAME`,
  `SQL_CATALOG_NAME_SEPARATOR`, `SQL_CATALOG_LOCATION`, `SQL_CATALOG_USAGE`,
  `SQL_SCHEMA_USAGE`, `SQL_MAX_CATALOG_NAME_LEN`,
  `SQL_MAX_SCHEMA_NAME_LEN`, `SQL_MAX_TABLE_NAME_LEN`,
  `SQL_MAX_COLUMN_NAME_LEN`, `SQL_CATALOG_TERM`, `SQL_SCHEMA_TERM`,
  `SQL_TABLE_TERM`.
- The three ids added by ADR 0031 (effective with Slice 1 (ADR 0031)):
  `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and `SQL_UNION` (96).
  `SQL_KEYWORDS` is data-source-attributed: the sidecar advertises it only
  when the keyword list holds for every connection the environment serves (a
  multi-data-source sidecar omits it).

The four excluded capability ids, and everything else outside the set, is not
advertisable; a hello entry for one is ignored:

- **Host-enforced limits.** `SQL_MAX_IDENTIFIER_LEN` (10005): the host declares
  and enforces `descriptor::MAX_IDENTIFIER_LEN = 128` (`SQLSetDescField`
  `SQL_DESC_NAME` returns `22001` past it). `SQL_MAX_STATEMENT_LEN` (105): the
  host enforces its own statement-text cap (`MAX_STATEMENT_UNITS`). A
  sidecar-advertised value would contradict the host's enforcement. The four
  `SQL_MAX_*_NAME_LEN` rows stay advertisable, bounded by
  `descriptor::MAX_IDENTIFIER_LEN` (128), so they cannot exceed the fixed
  `SQL_MAX_IDENTIFIER_LEN = 128`.
- **Conformance claims.** `SQL_SQL_CONFORMANCE` (118): the SQL-92 Entry claim
  and the transaction policy are the H2 ADR's (ADR 0027 decision 3).
  `SQL_ODBC_INTERFACE_CONFORMANCE` (152): the host's ODBC 3.5 interface
  conformance, a host ABI property.
- **Driver identity:** `SQL_DRIVER_NAME` (6), `SQL_DRIVER_VER` (7),
  `SQL_DRIVER_ODBC_VER` (77).
- **Driver-Manager-only value:** `SQL_ODBC_VER` (10), which the reference
  implements only in the Driver Manager and the host answers at the
  inapplicable empty default.
- **Host ABI properties:** `SQL_MAX_CONCURRENT_ACTIVITIES`/
  `SQL_ACTIVE_STATEMENTS` (1; roadmap D17 one activity),
  `SQL_GETDATA_EXTENSIONS` (81; the host's `SQLGetData`).
- **Cursor values** (ADR 0010 §8; all non-advertisable; capability-gated
  values and standard `SQL_CA1_*`/`SQL_CA2_CRC_*` constants updated by
  `static-cursor-self-update-detection`):
  - bit-derived from `supports_static_cursor`/`supports_bookmarks`/
    `supports_set_pos`: `SQL_SCROLL_OPTIONS`, `SQL_SCROLL_CONCURRENCY`,
    `SQL_FETCH_DIRECTION`, `SQL_STATIC_CURSOR_ATTRIBUTES1`,
    `SQL_STATIC_CURSOR_ATTRIBUTES2`, and `SQL_STATIC_SENSITIVITY`
    (`SQL_SS_UPDATES | SQL_SS_DELETIONS` = `0x6` with static + positioned
    updates) / `SQL_ROW_UPDATES` (`"Y"` with static + positioned updates,
    else `"N"`);
  - fixed host constants in `cursor_value`: the four keyset/dynamic
    cursor-attribute InfoTypes
    (`SQL_KEYSET_CURSOR_ATTRIBUTES1/2`, `SQL_DYNAMIC_CURSOR_ATTRIBUTES1/2`),
    `SQL_CURSOR_COMMIT_BEHAVIOR`, `SQL_CURSOR_ROLLBACK_BEHAVIOR`;
  - `SQL_BOOKMARK_PERSISTENCE` (82), answered at the defined `Integer(0)`
    default.
  Together that is the four cursor-attribute families (eight InfoTypes) plus
  the other cursor values.
- **Connection-scoped/data-source values:** `SQL_DBMS_NAME` (17),
  `SQL_DBMS_VER` (18), `SQL_TXN_CAPABLE` (46; ADR 0027),
  `SQL_USER_NAME` (47; ADR 0037),
  `SQL_DEFAULT_TXN_ISOLATION` (26), `SQL_TXN_ISOLATION_OPTION` (72) (H2-owned;
  ADR 0027 decisions 2-3).
- **Everything else:** DM-owned handle values (`SQL_DRIVER_HDBC`, etc.),
  every other ODBC 3.5-defined InfoType (stays at the reference inapplicable
  default), and the `HY096`/`HYC00` ranges.

**Widening.** The advertisable set can widen in a later ADR without a wire
change (the wire carries numeric ids and the host validates against its own
set); it does not narrow without a new ADR. Slice 1 is limited to the
capability-default table. The named widening candidates are the
driver/implementation SQL-feature InfoTypes the host currently answers at the
inapplicable default and a sidecar can state environment-wide:
`SQL_PROCEDURES` (21), `SQL_CONCAT_NULL_BEHAVIOR` (22), `SQL_SUBQUERIES` (95),
`SQL_UNION` (96), `SQL_BATCH_SUPPORT` (121), `SQL_ASYNC_MODE` (10021), and
`SQL_DESCRIBE_PARAMETER` (10002). A widening ADR extends the host's
advertisable-set predicate and the sidecar contract; the wire does not change.
Phase 5 makes `SQL_ASYNC_MODE` a host-owned capability value (2) rather than a
sidecar-advertised default; it remains non-advertisable (the driver decides
statement-level async mode).

**Effective with Slice 1 (ADR 0031), the set widens from 61 to 64 ids:**
`SQL_SUBQUERIES` (95), `SQL_UNION` (96), and `SQL_KEYWORDS` (89) join the
advertisable set (and `capability_value`, the host-owned set, and
`INFO_OVERRIDE_NAMES`). `SQL_SUBQUERIES` and `SQL_UNION` are named candidates;
`SQL_KEYWORDS` is added under ADR 0028's widening clause read as covering
environment-wide capability values (the reference defines it as "all data
source-specific keywords", so it is data-source-attributed: advertisable only
when the keyword list holds for every connection the environment serves; a
multi-data-source sidecar omits it). The other named candidates
(`SQL_PROCEDURES` 21, `SQL_CONCAT_NULL_BEHAVIOR` 22, `SQL_BATCH_SUPPORT` 121,
`SQL_ASYNC_MODE` 10021, `SQL_DESCRIBE_PARAMETER` 10002) remain
non-advertisable for a later widening ADR; `SQL_ASYNC_MODE` is host-owned with
the fixed value `SQL_AM_STATEMENT` (2) in Phase 5 (see
`docs/test-specs/phase-5/sql-attributes.md`). The wire does not change: the wire
already carries numeric `info_type` ids and typed `GetInfoValue` values; the
host's advertisable-set predicate and validation bounds change host-side only.

### Availability

- The override map is read at `SQLAllocHandle(SQL_HANDLE_ENV)` as part of the
  same `DriverConfig` load that resolves the transport configuration, so it is
  known before `SQLConnect`. It is read once per environment; a later registry
  edit affects only a later environment.
- An environment whose configuration loads and then fails to establish (for
  example `08001`) keeps its override map. A host-only environment created
  because discovery failed (`IM002`/`IM001`) has no loaded configuration and no
  override map and reports the built-in values. An override value is not
  connection configuration: a key whose only values are `SqlGetInfo.*` is
  still `IM002`.
- The override follows the replaced value's availability and changes nothing
  else: host-owned values answer on an allocated-but-never-connected DBC (the
  Windows DM probe path); after a later disconnect the existing `08003` rule
  applies, except for `SQL_ODBC_VER`. The override never relaxes the connection
  rule, the C-width/`HY090`/truncation rules, or the `HY096`/`HYC00` range
  rules.
- **`SQL_TXN_CAPABLE` (effective with Slice 1 (ADR 0027)).** `is_host_owned`
  and availability are unchanged: `SQL_TXN_CAPABLE` still requires an open
  connection, and an override does not relax that. On an
  allocated-but-never-connected DBC and after a later disconnect the call is
  `SQL_ERROR`/`08003`, exactly as for the value it replaces.
- **`SQL_USER_NAME` (effective with Slice 1 (ADR 0037)).** `is_host_owned`
  and availability are unchanged: `SQL_USER_NAME` still requires an open
  connection, and an override does not relax that. On an
  allocated-but-never-connected DBC and after a later disconnect the call is
  `SQL_ERROR`/`08003`, exactly as for the value it replaces.
- `SQLGetInfoW` shares this host path: the same override supplies the same
  value, written as UTF-16LE with byte-counted `BufferLength`/
  `StringLengthPtr` for character output and at the InfoType's ANSI width for
  numeric output.
- **Hello advertisement lifetime (effective with Slice 1 (ADR 0028)).** The
  advertisement is read from the `HelloResponse` of the handshake, validated
  once, and stored on the `Environment` beside the override map as an
  environment-scoped `info_type -> InfoValue` map. It is installed when the
  channel is installed, not at handshake success:
  - establish: `install_sidecar`, called from `finish_establish` after
    `run_handshake` succeeds; a failed establish (`08001`, `HY000`) shuts the
    sidecar down and installs nothing;
  - reopen: the reopen path's `Ok` arm after `finish_reopen` returns `Some`; a
    failed `restore_connections` shuts the new sidecar down and installs no
    channel, so the previous map stays.
  The map is known before `SQLConnect`, like the override map. It is replaced
  when a reopened channel is installed and kept across an idle close/reopen: it
  is environment configuration, not per-session state. The idle close shuts the
  `Sidecar` down and moves the channel to `IdleClosed`, while
  `Environment::capabilities()` returns the default when idle-closed; the
  advertisement must not live on the `Sidecar` session, or a host-owned
  `SQLGetInfo` on a never-connected DBC would flip to the host default after an
  idle timeout and back after reopen. A host-only environment (configuration
  discovery failed, `IM002`/`IM001`) has no handshake and no advertisement and
  answers the host built-in defaults; an environment whose configuration loaded
  but whose establishment failed (`08001` or `HY000`) stores the failure, stays
  host-only, reports that stored failure on every connect precheck, and has no
  advertisement and no later handshake (a new `SQLAllocHandle(SQL_HANDLE_ENV)`
  is required). Availability and the C ABI are unchanged: all 64 ids are
  host-owned (effective with Slice 1 (ADR 0031): the 61 plus `SQL_KEYWORDS`
  89, `SQL_SUBQUERIES` 95, `SQL_UNION` 96), answer on an
  allocated-but-never-connected DBC from the advertisement installed at ENV
  allocation, are `08003` after a later disconnect, and a stale or unknown
  handle is `SQL_INVALID_HANDLE`. That pre-connect answer is the existing
  documented host deviation from the reference's `08003` row; effective with
  Slice 1 (ADR 0031) it extends to 89/95/96 (see "Conflicts / pending"). The
  advertisement never relaxes the connection rule, the C-width/`HY090`/
  truncation rules, or the `HY096`/`HYC00` range rules. `SQLGetInfoW` shares the
  path: the same value is written as UTF-16LE with byte-counted
  `BufferLength`/`StringLengthPtr` for character output (`SQL_KEYWORDS` is
  UTF-16LE text) and at the InfoType's ANSI width for numeric output
  (`SQL_SUBQUERIES`/`SQL_UNION` are 4-byte `SQLUINTEGER`).

### Validation and fallback

Validation is driver-defined (the reference is silent). An override that
cannot be applied is ignored and the built-in path applies (for the 64
advertisable capability ids, the hello advertisement, then the host built-in
default, effective with Slice 1 (ADR 0028) and widened by Slice 1 (ADR 0031);
the host default for the other host-owned values; for `SQL_TXN_CAPABLE`, the
sidecar value or the fallback, effective with Slice 1 (ADR 0027); for
`SQL_USER_NAME`, the sidecar value or the empty-string fallback, effective with
Slice 1 (ADR 0037)): no
SQLSTATE, no diagnostic record, and no connection failure. The cases are:

- unknown/undefined InfoType name;
- a defined InfoType that is not an override name: a forwarded
  (`SQL_DBMS_NAME`/`SQL_DBMS_VER`) or cursor-value name, or a
  Driver-Manager-owned handle name;
- a numeric payload that is unparsable, signed, spaced, `0x`-prefixed, or
  outside the InfoType's C width;
- an out-of-set `SQL_TXN_CAPABLE` payload (anything outside 0-4, for example
  5 or 65535) - malformed-as-absent, effective with Slice 1 (ADR 0027);
- a Y/N payload other than exact `Y`/`N`;
- an empty value (absent, per the driver-key rule);
- a non-string registry type;
- two alias spellings resolving to one InfoType where any spelling is
  malformed or their values disagree (ambiguous).

All spellings that resolve to one InfoType are parsed together: if every one
parses and they are equal, that value applies; otherwise the next source in the
chain applies (for the 64 advertisable capability ids, the hello advertisement,
then the host built-in default; otherwise the host built-in default). Different
InfoTypes are independent.

**Hello advertisement validation and fallback (effective with Slice 1
(ADR 0028)).** For the 64 advertisable capability ids (effective with Slice 1
(ADR 0031)) the fall-through after a malformed or ambiguous override is the
hello advertisement, then the host built-in default. The advertisement itself
is validated once when the handshake's channel is installed (establish or
reopen), and only when `HelloResponse.supports_get_info_advertisement` is true;
a false or absent response bit ignores the list in full. An entry is accepted
only when its `info_type` is in the 64-id advertisable set, its oneof `value`
is present, its variant matches the InfoType's `defined_format` (`text` for a
`Text` format, `number` for `SmallInt`/`Integer`/`Size`), a Y/N InfoType
(`SQL_COLUMN_ALIAS`, `SQL_CATALOG_NAME`, `SQL_ORDER_BY_COLUMNS_IN_SELECT`,
`SQL_MULT_RESULT_SETS`) carries exactly `"Y"` or `"N"` (uppercase), any `Text`
value is at most 128 UTF-8 bytes except `SQL_KEYWORDS` (89), which is at most
8192 UTF-8 bytes (effective with Slice 1 (ADR 0031)), the number fits the
InfoType's C width (`SmallInt` <= 65535, `Integer` <= 4294967295, `Size` any
`uint64`), the four `SQL_MAX_*_NAME_LEN` ids (`SQL_MAX_CATALOG_NAME_LEN` 34,
`SQL_MAX_SCHEMA_NAME_LEN` 32, `SQL_MAX_TABLE_NAME_LEN` 35,
`SQL_MAX_COLUMN_NAME_LEN` 30) are <= 128
(`descriptor::MAX_IDENTIFIER_LEN`), and no other entry has the same `info_type`
(a duplicated id is malformed-as-absent, independent of list order). Effective
with Slice 1 (ADR 0031), `SQL_SUBQUERIES` (95) and `SQL_UNION` (96) are
`Integer` (SQLUINTEGER bitmask): the entry must carry `Number` <= 4294967295
and the host does not validate the bitmask bits; `number: 0` is a valid
advertised value. `SQL_KEYWORDS` (89) is `Text`: the entry must carry `Text`,
an empty string is a valid advertised value, and the host does not parse or
validate the comma-separated keyword list. An entry
that fails is ignored for that id: malformed-as-absent, no SQLSTATE, no
diagnostic record, it does not fail `SQLAllocHandle(SQL_HANDLE_ENV)`, does not
shut the sidecar down, and leaves the remaining valid entries in effect; the id
falls through to the host built-in default (the override above it still wins if
present). A non-advertisable, unknown, undefined, or inapplicable `info_type`,
a DM-owned id, or an id in the `HY096`/`HYC00` ranges is ignored. The host
scans the decoded list once and keeps a map keyed by the 64 advertisable ids
(at most 64 accepted entries); the list is bounded by the existing 64 MiB
`MAX_MESSAGE_SIZE` envelope check. The retained text is at most 8192 bytes for
`SQL_KEYWORDS` and 128 bytes for each other advertisable `Text` id (the 10
other advertisable `Text`/`YesNo` ids: `SQL_MULT_RESULT_SETS`,
`SQL_SEARCH_PATTERN_ESCAPE`, `SQL_COLUMN_ALIAS`, `SQL_CATALOG_NAME`,
`SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_IDENTIFIER_QUOTE_CHAR`,
`SQL_CATALOG_NAME_SEPARATOR`, `SQL_CATALOG_TERM`, `SQL_SCHEMA_TERM`,
`SQL_TABLE_TERM`), so the environment retains at most 8192 + 10*128 = 9472
bytes of advertised text plus the numeric entries. The host does not validate
numeric values against an enumerated set (semantic correctness is the
sidecar's, as for the override).

**Override asymmetry (effective with Slice 1 (ADR 0031)).** The 8192-byte cap
is the wire advertisement validation bound; the ODBCINST override payload for
`SQL_KEYWORDS` remains literal text with no new cap (operator-owned local
registry configuration, existing rule). The host does not truncate an
advertised or overridden `SQL_KEYWORDS` value at the `SQLGetInfo` boundary; the
existing `BufferLength`/`01004` truncation rules apply.

### Implementation touch points

- `sdk/src/config.rs`: enumerate the driver key's `SqlGetInfo.` values (with a
  registry value-enumeration helper behind `sdk/src/platform.rs` if needed),
  parse the name to an InfoType and the payload at its format, and keep the
  result out of `has_any_connection_value` so an override never makes an
  otherwise empty key usable.
- `sdk/src/odbc/info.rs`: the name table for the host-owned (overridable)
  InfoType set plus its ODBC 2.0 aliases, the host-owned scope filter, the
  precedence apply, and the malformed/ambiguous fallback;
  `host_value`/`capability_value` stay the built-in default. Effective with
  Slice 1 (ADR 0027), `SQL_TXN_CAPABLE` joins the name table, its payload is
  validated against 0-4, and the module gains the numeric forward/validate/
  cache/fallback path (see "SQL_TXN_CAPABLE forwarding" below). Effective with
  Slice 1 (ADR 0028), the hello advertisement joins the precedence between the
  override and the built-in default for the advertisable capability ids, and
  the module gains the advertisable-set predicate and the validation helper
  (see "Hello capability advertisement" below). Effective with Slice 1
  (ADR 0031), the three `capability_value` entries (`SQL_KEYWORDS` 89
  `Text("")`, `SQL_SUBQUERIES` 95 `Integer(0)`, `SQL_UNION` 96 `Integer(0)`),
  the three `INFO_OVERRIDE_NAMES` entries, the per-InfoType text cap
  (`SQL_KEYWORDS` 8192 UTF-8 bytes, all other `Text`/`YesNo` 128), the 64-id
  advertisable set, and the doc comments (`sdk/src/odbc/info.rs:282-285`,
  `:384-386`) change; `sdk/src/odbc/mod.rs` gains the `SQL_KEYWORDS`,
  `SQL_SUBQUERIES`, and `SQL_UNION` constants. No proto change.
- `sdk/src/odbc/handles/env.rs`: store the parsed override map on
  `Environment` at allocation and expose it to `info::get_info`.
- `sdk/src/odbc/ffi/`: no behavior change beyond reading the resolved value;
  `SQLGetInfo` and `SQLGetInfoW` keep their existing availability and output
  rules.
- `sdk/abi-tests/tests/connect.rs`: the fixture tests below.
- **Slice 1 (ADR 0027) touch points** are listed in "SQL_TXN_CAPABLE
  forwarding - Test plan for Slice 1" below (`proto/driver.proto`,
  `sdk/src/sidecar.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/handles/connection.rs`, `test-harness/src/lib.rs`, the mock,
  the exhaustive `HelloResponse` literals, and the
  `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs` scenario source).
- **Slice 1 (ADR 0031) touch points** are listed in "Hello capability
  advertisement - Mock fixture switches (Slice 1)" and "Test plan for Slice 1"
  below (`sdk/src/odbc/info.rs`, `sdk/src/odbc/mod.rs`,
  `test-harness/src/bin/mock_sidecar/handlers/info.rs`,
  `test-harness/src/bin/mock_sidecar/mod.rs`, `test-harness/src/lib.rs`, the
  SDK conformance and ABI tests, and the docs). No proto, sample, server-crate,
  scenario, capture, or baseline change.
- **Slice 1 (ADR 0037) touch points** are listed in "SQL_USER_NAME forwarding -
  Test plan for Slice 1" below (`proto/driver.proto`, `sdk/src/sidecar.rs`,
  `sdk/src/odbc/mod.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/handles/env.rs`,
  `test-harness/src/lib.rs`, the mock, the exhaustive `HelloResponse` literals,
  the Rust sample literal, the SDK conformance and ABI tests, the proto wire
  test, and the docs). No server-crate classification, authorization,
  `ServerConfig`, scenario, capture, or baseline change.

### Required tests

**Host unit tests** (`sdk/src/config.rs`, `sdk/src/odbc/info.rs`):

1. `sqlgetinfo_name_parses_to_info_type` - every InfoType name in the
   override set and its ODBC 2.0 aliases map to its numeric InfoType: the
   host-owned set plus `SQL_TXN_CAPABLE` (effective with Slice 1 (ADR 0027))
   and `SQL_USER_NAME` (effective with Slice 1 (ADR 0037)), 75 distinct ids
   and 80 spellings (five ODBC 2.0 alias pairs share ids; effective with
   Slice 1 (ADR 0031), the three new names `SQL_KEYWORDS`, `SQL_SUBQUERIES`,
   and `SQL_UNION` parse to 89/95/96; effective with Slice 1 (ADR 0037),
   `SQL_USER_NAME` parses to 47, giving 73 distinct ids / 78 spellings on the
   current tree, or 76 / 81 if ADR 0031 Slice 1 lands first; the test asserts
   the tree's actual counts). An
   unknown name, a numeric id, a name without `SQL_`, `SQL_CL_START`, and
   representative defined-but-non-host-owned names (`SQL_DBMS_NAME`,
   `SQL_ROW_UPDATES`) do not parse to an override; `SQL_TXN_CAPABLE` moves out
   of the negative list (effective with Slice 1 (ADR 0027)) and `SQL_USER_NAME`
   moves out of it (effective with Slice 1 (ADR 0037)).
2. `sqlgetinfo_name_and_prefix_match_ascii_case_insensitively` -
   `sqlgetinfo.sql_group_by` and `SQLGETINFO.SQL_GROUP_BY` apply.
3. `numeric_payload_parses_at_the_information_type_width` - `SQLUSMALLINT`
   0/65535, `SQLUINTEGER` 0/4294967295, and the `SQLULEN` arm (helper level)
   parse; leading zeros are accepted.
4. `numeric_payload_outside_the_width_is_malformed` - 65536 for a
   `SQLUSMALLINT` InfoType and 4294967296 for a `SQLUINTEGER` InfoType.
5. `malformed_numeric_payloads_fall_back` - `abc`, `-1`, ` 1`, `1 `, `0x10`,
   `+1`, and an empty value each leave the built-in value.
6. `yes_no_payload_accepts_only_uppercase_y_or_n` - `Y`/`N` apply; `y`, `n`,
   `yes`, `1`, and empty leave the built-in value.
7. `character_payload_is_literal_text` - a non-empty literal replaces
   `SQL_CATALOG_TERM`/`SQL_DRIVER_ODBC_VER`; an empty value is absent.
8. `override_takes_precedence_over_the_capability_default` - `SQL_GROUP_BY` 1
   (not 3), `SQL_MAX_COLUMNS_IN_SELECT` 100 (not 255), `SQL_STRING_FUNCTIONS`
   0 (not 6225), `SQL_COLUMN_ALIAS` `"N"` (not `"Y"`), `SQL_CATALOG_TERM`
   `"katalog"` (not `"catalog"`).
9. `absent_override_keeps_every_built_in_value` - an empty map reports the
   current identity, alias, and 60 capability values unchanged (the 57 plus the
   three ADR 0031 ids with their inapplicable defaults empty string / 0 / 0).
10. `non_host_owned_names_are_ignored` - the parser returns no override for
    `SQL_DBMS_NAME`, `SQL_ROW_UPDATES`, `SQL_SCROLL_OPTIONS`, and
    `SQL_CURSOR_COMMIT_BEHAVIOR` (it does not need to recognize them as
    defined); a connected path still returns the built-in value for each.
    `SQL_TXN_CAPABLE` is removed from this list (effective with Slice 1
    (ADR 0027)); the stale comment that labels `SQL_TXN_CAPABLE` with
    InfoType 26 and the `get_info(connection, 26)` assertion are replaced:
    InfoType 26 is `SQL_DEFAULT_TXN_ISOLATION`, a plain `SQLUINTEGER` default
    0, and InfoType 46 (`SQL_TXN_CAPABLE`) falls back to `SmallInt(0)` when the
    sidecar does not advertise the bit. Effective with Slice 1 (ADR 0037),
    `SQL_USER_NAME` is removed from this list too: InfoType 47 falls back to
    the empty string when the sidecar does not advertise `supports_user_name`.
11. `conflicting_alias_spellings_fall_back` -
    `SqlGetInfo.SQL_MAX_CONCURRENT_ACTIVITIES=2` with
    `SqlGetInfo.SQL_ACTIVE_STATEMENTS=3` reports 1; equal 2/2 reports 2; the
    same for `SQL_CATALOG_TERM`/`SQL_QUALIFIER_TERM` (built-in `"catalog"` vs
    equal text). A malformed spelling in the pair also falls back.
12. `override_resolves_on_an_allocated_but_unconnected_dbc` - with the map
    installed on an environment whose DBC was never connected, `get_info`
    returns the override for `SQL_GROUP_BY`, `SQL_DRIVER_ODBC_VER`, and
    `SQL_ODBC_VER`; effective with Slice 1 (ADR 0031), also for
    `SQL_KEYWORDS`, `SQL_SUBQUERIES`, and `SQL_UNION`.
13. `override_does_not_change_the_output_format` - a `SQL_GROUP_BY` override is
    still `SmallInt` (2-byte width) and a character override is still `Text`;
    `numeric_width` is unchanged. Effective with Slice 1 (ADR 0031),
    `SQL_KEYWORDS` is still `Text` and `SQL_SUBQUERIES`/`SQL_UNION` are still
    `Integer` (4-byte width).

**ABI tests** (`sdk/abi-tests/tests/connect.rs`, under
`FLEX_ODBC_ODBCINST_ROOT` via `DriverConfigFixture::with_sidecar`, with every
`set(...)` before the `SQLAllocHandle(ENV)`):

14. `get_info_override_changes_the_reported_value` -
    `set("SqlGetInfo.SQL_GROUP_BY", "1")`; the allocated-but-unconnected DBC
    returns `SQL_SUCCESS`, a 2-byte `1`, and `StringLengthPtr` 2 (not 3).
15. `get_info_absent_override_keeps_the_default` - no `SqlGetInfo.*` value;
    `SQL_MAX_COLUMNS_IN_SELECT` returns 255.
16. `get_info_malformed_override_reports_the_default` -
    `set("SqlGetInfo.SQL_MAX_COLUMNS_IN_SELECT", "not-a-number")` returns 255;
    a second sub-case `"65536"` also returns 255.
17. `get_info_override_is_visible_before_connect_and_in_the_wide_form` -
    `set("SqlGetInfo.SQL_DRIVER_ODBC_VER", "03.60")`; the allocated-but-never-
    connected DBC answers `SQLGetInfo` with exact bytes `"03.60"` and length 5,
    and `SQLGetInfoW` with UTF-16LE `"03.60"` and `StringLengthPtr` 10.
18. `get_info_override_does_not_relax_the_connection_rule` - with
    `set("SqlGetInfo.SQL_GROUP_BY", "1")` and
    `set("SqlGetInfo.SQL_ODBC_VER", "override")`: before connect both answer;
    after connect and a later `SQLDisconnect`, `SQL_GROUP_BY` is
    `SQL_ERROR`/`08003` while `SQL_ODBC_VER` still returns `"override"`.
19. `sqlgetinfo_keywords_subqueries_union_overrides` (effective with Slice 1
    (ADR 0031)) - `SqlGetInfo.SQL_KEYWORDS` literal text (including a
    comma-separated list and an empty value as absent),
    `SqlGetInfo.SQL_SUBQUERIES`/`SqlGetInfo.SQL_UNION` ASCII decimal
    0-4294967295 (4294967296 malformed-as-absent), and the three names parse to
    89/95/96; `INFO_OVERRIDE_NAMES` is 80 spellings / 75 distinct ids.
20. `sqlgetinfo_user_name_override` (effective with Slice 1 (ADR 0037)) -
    `SqlGetInfo.SQL_USER_NAME` literal text (including an empty value as
    absent, so an override cannot force the empty string) applies on a
    connected DBC before the sidecar value and the fallback; the override on an
    allocated-but-never-connected DBC and after a later disconnect is
    `SQL_ERROR`/`08003`; `SQLGetInfoW` returns the same value as UTF-16LE with
    byte-counted `BufferLength`/`StringLengthPtr`.

### Fixture and replay impact

No `ScenarioDefinition` is added to
`tools/sqlserver-baseline/Scenarios/`, no `REQUIRED_SCENARIOS` entry changes,
and `test-data/expected/function-baselines.json`/`query-baselines.json` and
the CSV views are untouched: this is host-local configuration with no SQL
Server capture and no sidecar value. No baseline capture is run. The replay
harness sets no `SqlGetInfo.*` value, so the existing 57 capability scenarios
and every earlier `SQLGetInfo` scenario keep their built-in values and stay
green; `PENDING_REPLAY` is unchanged (`get_info_reserved_undefined_info_type`
stays the permanent reference-over-capture entry), and
`replayable_scenarios_are_the_expected_set` does not change.

**ADR 0027 (effective with Slice 1).** Slice 0 (this fixture commit) adds no
scenario, capture, or baseline change. Effective with Slice 1 (ADR 0027),
Slice 1 adds the return-only `get_info_txn_capable` scenario source to
`tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`; the operator
re-captures the baseline (baselines are never hand-edited), the replay matches
`return` only, and the captured value is recorded, not asserted, so the mock's
default `SQL_TC_NONE` need not match SQL Server's value. No `PENDING_REPLAY`
entry is added.

**ADR 0028 (effective with Slice 1).** Slice 0 (this spec revision) adds no
scenario, capture, `REQUIRED_SCENARIOS`, or `test-data/expected` change. The
mock advertises the mechanism by default with an empty list, so every existing
scenario keeps the host built-in defaults and stays green; no `PENDING_REPLAY`
entry is added or removed.

**ADR 0031 (effective with Slice 1).** Slice 0 (this spec revision) adds no
scenario, capture, `REQUIRED_SCENARIOS`, or `test-data/expected` change. The
mock's `GET_INFO_FIXTURE` grows from 61 to 64 entries and gains
`MOCK_SIDECAR_GET_INFO_KEYWORDS`; the default mock advertises no values, so
every existing scenario keeps the host built-in defaults and stays green; no
`PENDING_REPLAY` entry is added or removed. The advertised values are
host/sidecar contract values, not SQL Server captures.

**ADR 0037 (effective with Slice 1).** Slice 0 (this spec revision) adds no
scenario, capture, `REQUIRED_SCENARIOS`, or `test-data/expected` change. No
`SQL_USER_NAME` baseline scenario is added: the value is connection-scoped and
a SQL Server capture would record the capture login, not a portable
expectation. The mock advertises `supports_user_name` by default and answers
`"mock_user"`; existing scenarios do not call `SQLGetInfo(47)`, so they stay
green; no `PENDING_REPLAY` entry is added or removed. A return-only
`get_info_user_name` scenario source with an operator re-capture can be added
later if baseline parity with `get_info_txn_capable` is wanted.

The sidecar hello capability advertisement is no longer deferred: ADR 0028
defines the contract, effective with Slice 1 (ADR 0028) (see "Hello capability
advertisement (effective with Slice 1 (ADR 0028))" below). This spec revision
changes no proto, mock, server crate, sample, or `PROTOCOL_VERSION`. ADR 0028
extends ADR 0027 decision 1: it reuses `supports_txn_capable = 19`, adds no
second independent gate for `SQL_TXN_CAPABLE`, exercises ADR 0027's delegated
scope decision for environment-wide values, carries no connection-scoped
data-source values in `hello`, and is limited to environment-wide values.

## SQL_TXN_CAPABLE forwarding (effective with Slice 1 (ADR 0027))

Effective with Slice 1 (ADR 0027), this section is the phase-4 contract for
the forwarded `SQL_TXN_CAPABLE` value. Slice 0 (this fixture commit) changes
only this spec: no proto, SDK, mock, sample, server-crate, scenario, or
baseline change lands until Slice 1. Until Slice 1 lands, `SQL_TXN_CAPABLE`
(46) stays a defined-but-inapplicable `SQLUSMALLINT` default (0 at 2 bytes)
and the current-slice override rules and tests above remain the contract.

`SQL_TXN_CAPABLE` is InfoType 46 (`SQLUSMALLINT`); InfoType 26 is
`SQL_DEFAULT_TXN_ISOLATION` (`SQLUINTEGER`), a separate plain-value InfoType,
and is unchanged by ADR 0027. The wire value is the raw ODBC `SQLUSMALLINT`:
`SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2, `SQL_TC_DDL_COMMIT` 3,
`SQL_TC_DDL_IGNORE` 4. Slice 1 adds the `SQL_TXN_CAPABLE: SQLUSMALLINT = 46`
constant and the five `SQL_TC_*` constants to `sdk/src/odbc/mod.rs` and
replaces the literal `46` in `defined_format` with the constant; the coder
confirms the header values against the local Windows SDK headers, as the spec
requires for the other ODBC constants.

### Wire (effective with Slice 1 (ADR 0027))

- Additive optional bool `HelloResponse.supports_txn_capable = 19` (field 17
  is `supports_raw_sql` (ADR 0022), field 18 is claimed by the pending ADR 0026
  draft; the host sets no `HelloRequest` bit).
- No `PROTOCOL_VERSION` bump and no new request/response message.
- The value rides the existing governed connection-scoped `get_info` request
  (`Request.get_info = 23` at `proto/driver.proto:40`) with `info_type = 46`
  and the existing `GetInfoResponse.number` arm. `get_info` is already
  governed and `crates/flex-odbc-server/src/authorization.rs:174` already
  extracts `connection_id`; `ServerConfig` is unchanged (no classification,
  authorization, generated-operation, or `ServerConfig` change).
- The host sends `get_info` InfoType 46 only when the connected sidecar
  advertised `HelloResponse.supports_txn_capable = true`. A proto3 `false` or
  absent bit is the absence semantics: an old sidecar omits field 19, so the
  host uses the fallback and sends no request; an old host ignores field 19
  and never sends InfoType 46.

### Host reply validation (effective with Slice 1 (ADR 0027))

- `success = true` with `value = Number(n)` and `0 <= n <= 4` ->
  `InfoValue::SmallInt(n as SQLUSMALLINT)`.
- `success = true` with `value = Text`, no value, or `Number(n)` outside
  `0..=4` -> `InfoError::Malformed` -> `SQL_ERROR`/`HY000`.
- `success = false` -> `SQL_ERROR` with the reply's SQLSTATE/diagnostics (an
  empty SQLSTATE becomes `HY000`).
- Transport failure, timeout, or an unexpected response body -> the existing
  mapping (`08S01`, `HYT01`, or `HY000`; a server failure is `HY000`).

### Cache (effective with Slice 1 (ADR 0027))

- The first successful sidecar reply is cached on the `Connection` alongside
  the DBMS name/version cache (`DbmsCache` in
  `sdk/src/odbc/handles/connection.rs`, cleared on disconnect/teardown) and
  reused on later calls without a request.
- A failure or malformed reply caches nothing.
- The override is consulted before the cache on every call.

### C ABI (effective with Slice 1 (ADR 0027))

Unchanged: `SQLGetInfo` and `SQLGetInfoW` share the path; numeric output is 2
bytes with `StringLengthPtr` 2 and ignores `BufferLength`; a null, freed, or
stale handle is `SQL_INVALID_HANDLE`; diagnostics are cleared on entry; an
open connection is required (`08003` before connect and after a later
disconnect), and an override does not relax that.

### Sidecar contract (effective with Slice 1 (ADR 0027))

- The bit is a reporting gate: a sidecar advertises
  `supports_txn_capable = true` only when it answers `get_info` InfoType 46
  with the connection's true `SQL_TXN_CAPABLE` value.
- A real sidecar must not advertise a non-`NONE` value unless it also
  advertises `HelloResponse.supports_transactions` (bit 23, ADR 0036) and
  implements the transaction contract (autocommit OFF, commit, rollback, and
  the `25000` disconnect rule). ADR 0036 Slice 1 lands that forwarding; the
  execution gate is bit 23 alone.
- An autocommit-only sidecar either leaves the bit false (host fallback
  `SQL_TC_NONE`) or advertises it and answers `SQL_TC_NONE`.
- The host does not add an execution guard to `SQL_TXN_CAPABLE`: it validates
  0-4 and trusts the capability contract, as for every other hello bit. The
  execution gate is `HelloResponse.supports_transactions` (bit 23), which is
  independent of this reporting bit.

### Mock fixture switches (Slice 1)

- `MOCK_SIDECAR_WITHHOLD_TXN_CAPABLE=1` withholds the bit.
- `MOCK_SIDECAR_TXN_CAPABLE=<0-4>` sets the numeric value answered; the
  default 0 is `SQL_TC_NONE`, matching the mock's autocommit-only attribute
  policy. A non-zero value is an internal fixture mode, not a conforming
  deployment, and deliberately does not change the attribute policy or
  InfoType 72. With `MOCK_SIDECAR_TRANSACTIONS=1` (ADR 0036) the default is
  `SQL_TC_DML` (1) and the mock advertises `supports_transactions` when the
  host sent the request bit.
- `MOCK_SIDECAR_TXN_CAPABLE_FAIL_SQLSTATE=<state>` with optional
  `MOCK_SIDECAR_TXN_CAPABLE_FAIL_MESSAGE` returns a failure reply with that
  SQLSTATE.
- `MOCK_SIDECAR_TXN_CAPABLE_MALFORMED=<text|missing|out-of-range>` returns a
  malformed success reply.
- The per-InfoType switches are checked before the value/default arm and take
  precedence over the global `get-info-fail`/`get-info-malformed` modes for
  InfoType 46; tests assert the exact SQLSTATE returned. `request_name`
  already maps `GetInfo(_)` to `"get_info"`.

### Test plan for Slice 1

- **Host unit tests** in `sdk/src/odbc/info.rs`: override parse 0-4 accepted,
  5/65535 malformed-as-absent, 65536 malformed; override precedence over the
  sidecar value and the fallback; availability unchanged; fallback without the
  bit; advertised numeric 0-4; text/missing/5 -> `Malformed`; failure mapping;
  cache hit/miss/clear.
- **SDK conformance** in `test-harness/tests/connection_get_info.rs`: the
  default mock returns a 2-byte 0 and sends `get_info`; the withheld bit
  returns a 2-byte 0 with no request; value 2 returns 2; override 1 beats the
  mock's 2; the override on an unconnected DBC is `08003`; malformed variants
  (`text`, `missing`, `out-of-range`) -> `HY000`; the failure switch maps its
  configured SQLSTATE; `08003` before connect, after disconnect, and on a
  host-only environment; `SQLGetInfoW` returns the 2-byte numeric value; a
  cached second call sends no second request. The fixture hook is
  `SidecarConfig::set_driver_value(name, value)` in `test-harness/src/lib.rs`.
- **ABI tests** in `sdk/abi-tests/tests/connect.rs` (override precedence and
  `08003` availability for `SQL_TXN_CAPABLE`).
- **Proto tests** in `crates/flex-odbc-proto/tests/wire.rs`: pin field 19 tag
  `(19 << 3) | 0 = 152` -> varint `0x98 0x01`; encoded `[0x98, 0x01, 0x01]`;
  absent decodes false; the default reply adds no bytes; field 17 is
  `supports_raw_sql` and field 18 is claimed by the pending ADR 0026 draft;
  the schema compatibility guard
  (`PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test
  schema_compat`) must pass.
- **Exhaustive `HelloResponse` literals** gain `supports_txn_capable`:
  `sdk/src/ipc/grpc.rs:1361`, `sdk/src/odbc/connect.rs:845`,
  `sdk/src/odbc/ffi/cancel.rs:453`, `sdk/src/odbc/ffi/env.rs:594`, `:651`,
  `:846`, `crates/flex-odbc-server/src/tests.rs:169`,
  `test-harness/src/bin/mock_sidecar/mod.rs:3661`,
  `test-harness/src/grpc_conformance.rs:616`, `:675`,
  `tools/perf/src/mock/server.rs:343`,
  `samples/rust-sample/src/view/response_factory.rs:218`.
  `SidecarCapabilities` literals use `..Default::default()`; the host hello
  (`sdk/src/sidecar.rs:781`) is unchanged.
- **Baseline:** Slice 1 adds the return-only `get_info_txn_capable` scenario
  source to `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs`; the
  operator re-captures (baselines are never hand-edited); the replay matches
  `return` only; the captured value is recorded, not asserted, so the mock's
  default `SQL_TC_NONE` need not match SQL Server's value.

## SQL_USER_NAME forwarding (effective with Slice 1 (ADR 0037))

Effective with Slice 1 (ADR 0037), this section is the phase-4 contract for
the forwarded `SQL_USER_NAME` value. Slice 0 (this fixture commit) changes
only this spec and the deferred log: no proto, SDK, mock, sample, server-crate,
scenario, or baseline change lands until Slice 1. Until Slice 1 lands,
`SQL_USER_NAME` (47) stays a defined-but-inapplicable `Text` default (empty
string) and the current-slice override rules and tests above remain the
contract.

`SQL_USER_NAME` is InfoType 47 (`Text`, `other char`); the reference defines
it as "a character string with the name used in a particular database, which
can be different from the login name". The value is connection-scoped and
data-source-dependent, so the host cannot derive it from the connection
string. Slice 1 adds the `SQL_USER_NAME: SQLUSMALLINT = 47` constant to
`sdk/src/odbc/mod.rs` and replaces the literal `47` in `defined_format` with
the constant; the coder confirms the header value against the local Windows
SDK headers, as the spec requires for the other ODBC constants.

### Wire (effective with Slice 1 (ADR 0037))

- Additive optional bool `HelloResponse.supports_user_name = 24` (field 22 is
  `supports_parameter_arrays`; field 23 is claimed by the pending ADR 0036
  draft `supports_transactions`; the host sets no `HelloRequest` bit).
- No `PROTOCOL_VERSION` bump and no new request/response message.
- The value rides the existing governed connection-scoped `get_info` request
  (`Request.get_info = 23`) with `info_type = 47` and the existing
  `GetInfoResponse.text` arm. `get_info` is already governed and
  `crates/flex-odbc-server/src/authorization.rs` already extracts
  `connection_id`; `ServerConfig` is unchanged (no classification,
  authorization, generated-operation, or `ServerConfig` change).
- The host sends `get_info` InfoType 47 only when the connected sidecar
  advertised `HelloResponse.supports_user_name = true`. A proto3 `false` or
  absent bit is the absence semantics: an old sidecar omits field 24, so the
  host uses the fallback and sends no request; an old host ignores field 24
  and never sends InfoType 47.
- `SQL_USER_NAME` is not advertisable: it is not in `capability_value`, so
  `advertisable_info_type(47)` is false and a hello `get_info_values` entry
  for 47 is ignored. It is not host-owned: `is_host_owned(47)` stays false.

### Host reply validation (effective with Slice 1 (ADR 0037))

- `success = true` with `value = Text(s)` -> `InfoValue::Text(s)`. Any text,
  including the empty string, is a valid `SQL_USER_NAME` reply.
- `success = true` with `value = Number(_)` or no value ->
  `InfoError::Malformed` -> `SQL_ERROR`/`HY000`.
- `success = false` -> `InfoError::Sidecar` -> `SQL_ERROR` with the reply's
  SQLSTATE/diagnostics (an empty SQLSTATE becomes `HY000`). This includes a
  sidecar `HYC00` reply: the host does not treat a failure reply as implicit
  negotiation.
- Transport failure, timeout, or an unexpected response body -> the existing
  mapping (`08S01`, `HYT01`, or `HY000`; a server failure is `HY000`).

### Cache (effective with Slice 1 (ADR 0037))

- The first successful sidecar reply is cached on the `Connection` alongside
  the DBMS name/version and `SQL_TXN_CAPABLE` cache (`DbmsCache` in
  `sdk/src/odbc/handles/connection.rs`) and reused on later calls without a
  request.
- The cache is cleared on disconnect/teardown, on reconnect, and on a
  transparent reopen (`clear_dbms_cache` is called from the disconnect
  teardown, `release`, the connect/reconnect path, and `restore_connections_on`
  after `set_connection_id`, consistent with `connect.rs:580`).
- A failure or malformed reply caches nothing.
- The override is consulted before the cache on every call.
- The database user is fixed for the connection across an auth refresh
  (`request_with_refresh` on `28000`), so the cache is not cleared on refresh.

### C ABI (effective with Slice 1 (ADR 0037))

Unchanged: `SQLGetInfo` and `SQLGetInfoW` share the path; character output is
UTF-16LE for the wide form with byte-counted `BufferLength`/`StringLengthPtr`;
a null, freed, or stale handle is `SQL_INVALID_HANDLE`; diagnostics are cleared
on entry; an open connection is required (`08003` before connect and after a
later disconnect), and an override does not relax that.

### Sidecar contract (effective with Slice 1 (ADR 0037))

- The bit is a reporting gate: a sidecar advertises
  `supports_user_name = true` only when it answers `get_info` InfoType 47 with
  the connection's database user.
- The bit is environment-scoped, so it cannot express per-connection
  availability; the reply carries that. A sidecar that advertises the bit
  answers every connected connection's `get_info` InfoType 47 with
  `success = true` and `Text`: the connection's database user, or the empty
  string when the connection has none (for example an anonymous connection
  with no database user). It never answers `HYC00` for a connected connection;
  the host treats any failure reply, including `HYC00`, as
  `InfoError::Sidecar` -> `SQL_ERROR` with the reply's SQLSTATE.
- A sidecar that knows the database user must advertise the bit; the host
  fallback is the reference's inapplicable-default empty string, not a
  truthful value for a connected data source, and is recorded as a documented
  deviation in `docs/archive/deferred/open.md`.
- For the originating flex-odbc-trino sidecar the expected values are: JWT
  user-login token -> the token's `preferred_username`; JWT client-credentials
  -> the service-account user; Basic auth -> the authenticated user; Anonymous
  -> the connection user (or the sidecar's default). `SELECT current_user` and
  `SQLGetInfo(SQL_USER_NAME)` agree because both read the same database user.
  Those auth-mode acceptance criteria are verified in the flex-odbc-trino
  sidecar's own tests; the host and mock tests in this repository cover the
  forwarding mechanism.
- **Privacy.** The host does not log the `SQL_USER_NAME` value; the sidecar
  must not log the user name either. Diagnostics carry only the sidecar's own
  error message.

### Mock fixture switches (Slice 1)

- `MOCK_SIDECAR_WITHHOLD_USER_NAME=1` withholds the bit.
- `MOCK_SIDECAR_USER_NAME=<text>` sets the text answered; the default is
  `"mock_user"`. The switch reads `std::env::var` directly (not the
  empty-filtering `env_var` helper) so `MOCK_SIDECAR_USER_NAME=` expresses an
  empty-string reply.
- `MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE=<state>` with optional
  `MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE` returns a failure reply with that
  SQLSTATE.
- `MOCK_SIDECAR_USER_NAME_MALFORMED=<number|missing>` returns a malformed
  success reply (a numeric value or no value).
- The per-InfoType switches are checked before the value/default arm and take
  precedence over the global `get-info-fail`/`get-info-malformed` modes for
  InfoType 47; tests assert the exact SQLSTATE returned. `request_name`
  already maps `GetInfo(_)` to `"get_info"`.
- The five switches (`MOCK_SIDECAR_WITHHOLD_USER_NAME`,
  `MOCK_SIDECAR_USER_NAME`, `MOCK_SIDECAR_USER_NAME_FAIL_SQLSTATE`,
  `MOCK_SIDECAR_USER_NAME_FAIL_MESSAGE`, `MOCK_SIDECAR_USER_NAME_MALFORMED`)
  join the `EnvGuard` cleanup list at `test-harness/src/lib.rs:414-462` that
  removes every `MOCK_SIDECAR_*` variable before spawning a sidecar.

### Test plan for Slice 1

- **Host unit tests** in `sdk/src/odbc/info.rs`:
  `sqlgetinfo_name_parses_to_info_type` changes the invariant to the
  host-owned set plus `SQL_TXN_CAPABLE` and `SQL_USER_NAME` (73 distinct ids,
  78 spellings on the current tree; the test asserts the tree's actual
  counts); new tests cover the `SqlGetInfo.SQL_USER_NAME` parse (literal text
  accepted, empty absent), override precedence over the sidecar value and the
  fallback, availability unchanged, fallback without the bit (empty string,
  no request), advertised + text reply, advertised + empty-string reply
  (cached, no second request), number/missing -> `Malformed`, failure mapping,
  the cache (hit, miss, clear on disconnect and on reopen), and that a hello
  advertisement entry for 47 is ignored.
- **SDK conformance** in `test-harness/tests/connection_get_info.rs`: the
  default mock returns `"mock_user"` and sends `get_info` (report line
  present); the withheld bit (`MOCK_SIDECAR_WITHHOLD_USER_NAME=1`) on a
  connected DBC returns the empty string with no request;
  `MOCK_SIDECAR_USER_NAME=alice` returns `"alice"`; `MOCK_SIDECAR_USER_NAME=`
  (empty) returns the empty string and caches it (no second request);
  `SqlGetInfo.SQL_USER_NAME=bob` beats the mock's value; the override on an
  unconnected DBC is `08003`; malformed (`number`, `missing`) is `HY000`; the
  failure switch maps its configured SQLSTATE; `08003` before connect, after
  disconnect, and on a host-only environment; `SQLGetInfoW` returns the
  UTF-16LE text; a cached second call sends no second request;
  disconnect/reconnect clears the cache (a new request is sent after
  reconnect). The fixture hook is `SidecarConfig::set_driver_value(name,
  value)` in `test-harness/src/lib.rs`.
- **ABI tests** in `sdk/abi-tests/tests/connect.rs`: override precedence and
  `08003` availability for `SQL_USER_NAME`, alongside the existing override
  tests.
- **Proto tests** in `crates/flex-odbc-proto/tests/wire.rs`: pin
  `HelloResponse.supports_user_name` field 24 (tag `(24 << 3) | 0 = 192`,
  varint `0xC0 0x01`; encoded `[0xC0, 0x01, 0x01]`), absent decodes false, the
  default reply adds no bytes; this ADR does not claim field 23 (the pending
  ADR 0036 draft claims it), and field 24 is the next free field; the schema
  compatibility guard (`PROTO_COMPAT_BASE=main; cargo test -q -p
  flex-odbc-proto --test schema_compat`) must pass.
- **Exhaustive `HelloResponse` literals** gain `supports_user_name`:
  `sdk/src/ipc/grpc.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/odbc/ffi/env.rs`,
  `crates/flex-odbc-server/src/tests.rs`,
  `test-harness/src/bin/mock_sidecar/mod.rs`,
  `test-harness/src/grpc_conformance.rs`, `tools/perf/src/mock/server.rs`,
  `samples/rust-sample/src/view/response_factory.rs`. The
  `SidecarCapabilities` literals use `..Default::default()` and need no edit;
  the struct and `From<&HelloResponse>` (`sdk/src/sidecar.rs`) add the field.
  The host hello (`sdk/src/sidecar.rs`) is unchanged.
- **`sdk/src/sidecar.rs` tests**: the handshake copies the bit into
  `SidecarCapabilities`; a hello with the bit absent leaves it false.
- **Baseline:** no `SQL_USER_NAME` scenario is added by this change. The value
  is connection-scoped and the SQL Server capture would record the capture
  login, not a portable expectation; the host unit and SDK conformance tests
  pin both paths. A return-only `get_info_user_name` scenario source can be
  added later with an operator re-capture if parity with
  `get_info_txn_capable` is wanted.

## Hello capability advertisement (effective with Slice 1 (ADR 0028))

Effective with Slice 1 (ADR 0028), this section is the phase-4 contract for the
environment-scoped SQLGetInfo capability advertisement carried in the hello
handshake. Slice 0 (this spec revision) changes only this spec: no proto, SDK,
mock, sample, server-crate, scenario, capture, or baseline change lands until
Slice 1. Until Slice 1 lands, the host answers the Capability defaults table
above and the current-slice override rules and tests remain the contract.

**Effective with Slice 1 (ADR 0031),** the advertisable set widens from 61 to
64 ids (`SQL_KEYWORDS` 89, `SQL_SUBQUERIES` 95, `SQL_UNION` 96), the text cap
becomes per-InfoType (`SQL_KEYWORDS` 8192 UTF-8 bytes, all other `Text`/`YesNo`
128), and the mock fixture table grows to 64 entries with a dedicated
`MOCK_SIDECAR_GET_INFO_KEYWORDS` variable. The wire shape, handshake rules,
precedence order, malformed-as-absent rule, and lifetime are unchanged.

### Wire (effective with Slice 1 (ADR 0028))

- Additive optional bool `HelloRequest.supports_get_info_advertisement = 15`
  (field 13 is claimed by the pending ADR 0026 draft, field 14 is
  `supports_certificate_auth`) and, in `HelloResponse`,
  `bool supports_get_info_advertisement = 20` and
  `repeated GetInfoValue get_info_values = 21` (field 17 is `supports_raw_sql`
  (ADR 0022), 18 is claimed by the pending ADR 0026 draft, 19 by ADR 0027).
  The host sets the request bit unconditionally, like every other
  `HelloRequest` bit.
- New message in `proto/connection.proto` beside `GetInfoRequest`/
  `GetInfoResponse` (`driver.proto` already imports `connection.proto`):

  ```proto
  message GetInfoValue {
      uint32 info_type = 1;
      oneof value {
          string text = 2;
          uint64 number = 3;
      }
  }
  ```

  `info_type` is the numeric ODBC InfoType id (aliases share an id; the wire
  carries no name strings). `oneof value` presence is required: `text: ""` and
  `number: 0` are valid advertised values, and a `GetInfoValue` with no `value`
  arm is malformed. `uint64 number` covers every unsigned ODBC numeric width
  (`SQLUSMALLINT` 0-65535, `SQLUINTEGER` 0-4294967295, `SQLULEN`); a negative
  number is not representable. `GetInfoResponse.number` (int64) is unchanged.
- Additive, no `PROTOCOL_VERSION` bump. `hello` stays exempt and ungoverned in
  `crates/flex-odbc-proto/build.rs`: no new `Request.body` entry, no governed
  operation, no `authorization.rs` or `ServerConfig` change.
- Handshake rules:
  - The host sets `HelloRequest.supports_get_info_advertisement = true`
    unconditionally and sends no new request.
  - A sidecar populates `HelloResponse.get_info_values` only when the host's
    request bit is true. An old host omits field 15 and reads nothing; a
    sidecar talking to an old host omits field 21 and leaves the response bit
    false.
  - The sidecar sets `HelloResponse.supports_get_info_advertisement = true`
    when it implements this advertisement, including when the list is empty
    ("I advertise, with no overrides; use the host defaults"). The host reads
    `get_info_values` only when the response bit is true; a false or absent bit
    ignores the list in full, even if non-empty.
  - Absent or false is the absence semantics: an old sidecar omits fields 20-21
    and the host uses its built-in defaults; an old host ignores fields 20-21
    and never sets field 15.
- The request/response bit pair mirrors ADR 0019 (`supports_enumeration`) and
  ADR 0026 (`supports_type_info`): the request bit lets a sidecar omit a
  potentially long list for an old host, and the response bit gates the list
  and distinguishes "no advertisement" from "advertised, no overrides".
- **Effective with Slice 1 (ADR 0031),** the wire does not change: no proto
  field, message, capability bit, `Request.body` entry, governed operation,
  `build.rs` classification, or `PROTOCOL_VERSION` bump. The wire already
  carries numeric `info_type` ids and typed `GetInfoValue` values; the host's
  advertisable-set predicate and validation bounds change host-side only. An
  old sidecar that does not advertise the three ids keeps the host built-in
  defaults; an old host ignores entries for the three ids (they are outside its
  61-id set) and keeps its built-in defaults.

### Precedence (effective with Slice 1 (ADR 0028))

For the 64 advertisable capability InfoTypes (defined in "Per-driver ODBCINST
override - Scope" above; effective with Slice 1 (ADR 0031)), highest first:

1. **Per-driver ODBCINST `SqlGetInfo.<InfoTypeName>` override** - existing
   registry spelling, case-insensitivity, empty-as-absent, malformed-as-absent,
   alias rules, and payload formats unchanged; an absent, malformed, or
   ambiguous override (all spellings resolving to one InfoType are parsed
   together; if any spelling is malformed or their values disagree, the
   override is ambiguous and not applied) falls through to the advertisement,
   then the built-in default.
2. **Hello advertisement** - a valid `GetInfoValue` entry for that `info_type`
   in the environment's hello reply (validated below).
3. **Host built-in default** - the `capability_value` answer (the Capability
   defaults table above).
4. **Connector-side `SQLGetInfo` override** - last resort, implemented in
   flex-powerbi-connector outside this repository; the host never sees it;
   unchanged.

`SQL_TXN_CAPABLE` (46) is not advertisable and its chain is unchanged from
ADR 0027 decision 2: override > sidecar `get_info` when
`supports_txn_capable` > `SQL_TC_NONE` fallback > connector-side. ADR 0028
adds no second gate for it and keeps `supports_txn_capable = 19` as decided.
Effective with Slice 1 (ADR 0031), `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95),
and `SQL_UNION` (96) are advertisable and follow the same chain: ODBCINST
override > hello advertisement > host built-in default (empty string / 0 / 0)
> connector-side override. Non-advertisable InfoTypes are unchanged; a hello
entry for one is ignored. The override table (`INFO_OVERRIDE_NAMES`) and
`is_host_owned` are unchanged by ADR 0028: all 61 advertisable ids are already
override names, all are host-owned, and the host still answers them without
IPC. Effective with Slice 1 (ADR 0031), the table grows to 80 spellings / 75
distinct ids and all 64 advertisable ids are override names and host-owned.

### Sidecar contract (effective with Slice 1 (ADR 0028))

- Advertise a value only when it is the sidecar implementation's
  environment-wide truth: it holds for every connection the sidecar will serve
  under this environment. Omit a value that varies per connection or per data
  source (for example `SQL_IDENTIFIER_CASE` when it depends on the connected
  backend's collation, or a `SQL_CONVERT_*` mask that differs by server
  version); the host built-in default then applies. Effective with Slice 1
  (ADR 0031), `SQL_KEYWORDS` is data-source-attributed: the sidecar advertises
  it only when the keyword list holds for every connection the environment
  serves; a multi-data-source sidecar omits it (the host built-in default empty
  string then applies).
- Advertise only ids the sidecar knows; omit ids it wants the host default for.
  Omission is not an error and falls through to the host built-in default.
- Semantic correctness (enumerated values, bitmask bits, text semantics) is
  owned by the sidecar, the same rule as the ODBCINST override: the host does
  not validate numeric values against the InfoType's enumerated value set (for
  example `SQL_GROUP_BY` accepts any `SQLUSMALLINT` in range). The host
  validates wire well-formedness, widths, and the advertisable set only.
- Where the reference states an implication from the host's fixed
  `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` /
  `SQL_ODBC_INTERFACE_CONFORMANCE = SQL_OIC_CORE` claims to a capability value
  (for example an SQL-92 Entry driver returns `SQL_IC_SENSITIVE` for
  `SQL_QUOTED_IDENTIFIER_CASE`), a sidecar is expected to advertise a value
  consistent with the claim; the host does not validate this. The existing
  tension between the Entry claim and the host's own defaults (for example
  `SQL_GROUP_BY = SQL_GB_NO_RELATION`) is the H2 ADR's (ADR 0027 decision 3)
  and is not changed here. Effective with Slice 1 (ADR 0031), the reference's
  SQL-92 Entry implication for `SQL_SUBQUERIES` (all `SQL_SQ_*` bits) and
  `SQL_UNION` (both `SQL_U_*` bits) is recorded in "Conflicts / pending"; a
  sidecar advertising 95/96 should advertise the full Entry bitmask when its
  backend supports them, or omit the id; the host does not validate the bits.
- Advertised text is UTF-8 (proto `string`). The sidecar sends typed values
  (`text` or `number`), not the ODBCINST override's string payload; the
  override's Y/N and ASCII-decimal text grammar does not apply to the wire
  advertisement (only the Y/N exact-`"Y"`/`"N"` value check and the
  per-InfoType text-length cap apply: 8192 UTF-8 bytes for `SQL_KEYWORDS`, 128
  for every other `Text` id; effective with Slice 1 (ADR 0031)). ANSI/UTF-16
  conversion at the `SQLGetInfo`/`SQLGetInfoW` boundary is unchanged.

### Validation and fallback (effective with Slice 1 (ADR 0028))

The host validates `HelloResponse.get_info_values` once when the handshake's
channel is installed (establish or reopen), when
`HelloResponse.supports_get_info_advertisement` is true. An entry is accepted
only when all of the following hold:

- `info_type` is in the 64-id advertisable set (Scope above; effective with
  Slice 1 (ADR 0031));
- `value` is present (oneof set);
- the variant matches the InfoType's `defined_format`: `Text` for a `Text`
  format (Y/N char and other char), `Number` for `SmallInt`, `Integer`, and
  `Size`;
- for a Y/N InfoType (`SQL_COLUMN_ALIAS`, `SQL_CATALOG_NAME`,
  `SQL_ORDER_BY_COLUMNS_IN_SELECT`, `SQL_MULT_RESULT_SETS`), the text is
  exactly `"Y"` or `"N"` (uppercase); any other text is malformed;
- for any `Text` InfoType, the text is at most 128 UTF-8 bytes, except
  `SQL_KEYWORDS` (89), which is at most 8192 UTF-8 bytes (effective with
  Slice 1 (ADR 0031)); a longer text is malformed. An empty string is a valid
  advertised value (the reference's inapplicable default / no
  data-source-specific keywords; oneof presence). The host does not parse or
  validate the comma-separated keyword list;
- the number fits the InfoType's C width: `SmallInt` <= 65535, `Integer` <=
  4294967295, `Size` any `uint64` (no advertisable id is `Size` today; the
  width check is defined for completeness). Effective with Slice 1 (ADR 0031),
  `SQL_SUBQUERIES` (95) and `SQL_UNION` (96) are `Integer` (SQLUINTEGER
  bitmask): the entry must carry `Number` <= 4294967295 and the host does not
  validate the bitmask bits; `number: 0` is a valid advertised value;
- for the four `SQL_MAX_*_NAME_LEN` ids (`SQL_MAX_CATALOG_NAME_LEN` 34,
  `SQL_MAX_SCHEMA_NAME_LEN` 32, `SQL_MAX_TABLE_NAME_LEN` 35,
  `SQL_MAX_COLUMN_NAME_LEN` 30), the number is <= 128
  (`descriptor::MAX_IDENTIFIER_LEN`); a larger number is malformed (consistent
  with the fixed `SQL_MAX_IDENTIFIER_LEN = 128`);
- no other entry in the list has the same `info_type`: a duplicated id makes
  that id malformed-as-absent, so the result does not depend on list order.

**Bounded.** The host scans the decoded list once and keeps a map keyed by the
64 advertisable ids (at most 64 accepted entries); non-advertisable entries are
not stored, and an id seen twice is marked malformed and removed. The list
itself is bounded by the existing 64 MiB `MAX_MESSAGE_SIZE` envelope check. The
retained text is at most 8192 bytes for `SQL_KEYWORDS` and 128 bytes for each
other advertisable `Text` id (the 10 other advertisable `Text`/`YesNo` ids:
`SQL_MULT_RESULT_SETS`, `SQL_SEARCH_PATTERN_ESCAPE`, `SQL_COLUMN_ALIAS`,
`SQL_CATALOG_NAME`, `SQL_ORDER_BY_COLUMNS_IN_SELECT`,
`SQL_IDENTIFIER_QUOTE_CHAR`, `SQL_CATALOG_NAME_SEPARATOR`, `SQL_CATALOG_TERM`,
`SQL_SCHEMA_TERM`, `SQL_TABLE_TERM`), so the environment retains at most
8192 + 10*128 = 9472 bytes of advertised text plus the numeric entries.

**Override asymmetry (effective with Slice 1 (ADR 0031)).** The 8192-byte cap
is the wire advertisement validation bound; the ODBCINST override payload for
`SQL_KEYWORDS` remains literal text with no new cap (operator-owned local
registry configuration, existing rule). The host does not truncate an
advertised or overridden `SQL_KEYWORDS` value at the `SQLGetInfo` boundary; the
existing `BufferLength`/`01004` truncation rules apply.

**Malformed-as-absent.** An entry that fails validation is ignored for that id:
it posts no SQLSTATE and no diagnostic record, it does not fail
`SQLAllocHandle(SQL_HANDLE_ENV)`, it does not shut the sidecar down, and it
leaves the remaining valid entries in effect. The id falls through to the host
built-in default (the override above it still wins if present). This mirrors
the ODBCINST override's malformed-as-absent rule.

- A non-advertisable, unknown, undefined, or inapplicable `info_type`, a
  DM-owned id, or an id in the `HY096`/`HYC00` ranges is ignored: the id is
  outside the advertisable set, and `SQLGetInfo` behavior for it is unchanged.
- A whole-list gate: `supports_get_info_advertisement` false or absent ignores
  `get_info_values` in full.
- The host trusts well-formed advertised values as it trusts the sidecar's
  other capability bits; it does not validate enumerated sets.
- `supports_txn_capable` and the `get_info` InfoType 46 path are unchanged
  (ADR 0027 decision 2); an entry with `info_type = 46` is non-advertisable
  and ignored.

### Availability and lifetime (effective with Slice 1 (ADR 0028))

- The advertisement is read from the `HelloResponse` of the handshake
  (`sdk/src/sidecar.rs`), validated once, and stored on the `Environment`
  beside `Environment.info_overrides` as an environment-scoped
  `info_type -> InfoValue` map. It is installed when the channel is installed,
  not at handshake success:
  - establish: `install_sidecar`, called from `finish_establish` after
    `run_handshake` succeeds; a failed establish (`08001`, `HY000`) shuts the
    sidecar down and installs nothing;
  - reopen: the reopen path's `Ok` arm after `finish_reopen` returns `Some`; a
    failed `restore_connections` shuts the new sidecar down and installs no
    channel, so the previous map stays.
  The map is known before `SQLConnect`, like the override map.
- It is replaced when a reopened channel is installed and kept across an idle
  close/reopen: it is environment configuration, like the override map, not
  per-session state. The idle close shuts the `Sidecar` down and moves the
  channel to `IdleClosed`, while `Environment::capabilities()` returns the
  default when idle-closed; the advertisement must not live on the `Sidecar`
  session, or a host-owned `SQLGetInfo` on a never-connected DBC would flip to
  the host default after an idle timeout and back after reopen.
- A host-only environment (configuration discovery failed, `IM002`/`IM001`) has
  no handshake and no advertisement and answers the host built-in defaults. An
  environment whose configuration loaded but whose establishment failed
  (`08001` or `HY000`) stores the failure, stays host-only, reports that stored
  failure on every connect precheck, and has no advertisement and no later
  handshake (a new `SQLAllocHandle(SQL_HANDLE_ENV)` is required).
- Availability and the C ABI are unchanged: all 64 are host-owned
  (`is_host_owned`; effective with Slice 1 (ADR 0031): the 61 plus
  `SQL_KEYWORDS` 89, `SQL_SUBQUERIES` 95, `SQL_UNION` 96), answer on an
  allocated-but-never-connected DBC from the advertisement installed at ENV
  allocation, are `08003` after a later disconnect, and a stale or unknown
  handle is `SQL_INVALID_HANDLE`. That pre-connect answer is the existing
  documented host deviation from the reference's `08003` row; effective with
  Slice 1 (ADR 0031) it extends to 89/95/96 (see "Conflicts / pending"). The
  advertisement leaves the host's availability rule unchanged and never relaxes
  the connection rule, the C-width/`HY090`/truncation rules, or the
  `HY096`/`HYC00` range rules. `SQLGetInfoW` shares the path: the same value is
  written as UTF-16LE with byte-counted `BufferLength`/`StringLengthPtr` for
  character output (`SQL_KEYWORDS` is UTF-16LE text) and at the InfoType's ANSI
  width for numeric output (`SQL_SUBQUERIES`/`SQL_UNION` are 4-byte
  `SQLUINTEGER`).
- Per-call precedence, no new cache: override (read at ENV allocation) ->
  advertisement (installed when the channel is installed) -> built-in default.
  No per-connection cache is added for advertised values (they are
  environment-scoped constants); `DbmsCache` for forwarded values and ADR
  0027's per-connection `SQL_TXN_CAPABLE` cache are unchanged.

### Host implementation shape (Slice 1)

- `SidecarCapabilities` (`sdk/src/sidecar.rs`) gains the boolean
  `supports_get_info_advertisement` (it stays `Clone`, no map).
- The handshake records the response bit and the raw `get_info_values` list on
  the `Sidecar`; the `Environment` validates the list through a helper in
  `sdk/src/odbc/info.rs` (where `defined_format` and the advertisable set
  live) and installs the resulting map when the channel is installed.
- `get_info` (`sdk/src/odbc/info.rs`) becomes
  `env.info_override(info_type)` `.or_else(|| env.advertised_info(info_type))`
  `.or_else(|| host_value(...))` `.unwrap_or_else(||
  format.default_value())`.
- `sdk/src/config.rs`, `INFO_OVERRIDE_NAMES`, and `is_host_owned` are
  unchanged by ADR 0028. Effective with Slice 1 (ADR 0031),
  `INFO_OVERRIDE_NAMES` and `is_host_owned` change (the three ids join both),
  `capability_value` gains the three entries, the text cap becomes
  per-InfoType, and the advertisable set is 64; `sdk/src/config.rs` is
  unchanged.

### Mock fixture switches (Slice 1)

- The mock hello reads `HelloRequest.supports_get_info_advertisement`; it sets
  `HelloResponse.supports_get_info_advertisement` and populates
  `get_info_values` only when the request bit is true. The response bit comes
  from a helper in `handlers/info.rs` beside `wide_decimal_advertised` and
  `enumeration_advertised`: advertised by default with an empty
  `get_info_values` list, so every existing test keeps the host defaults;
  withheld by `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1` (response bit false,
  list empty) so the no-advertisement path stays testable.
- `MOCK_SIDECAR_GET_INFO_VALUES=<InfoTypeName>=<payload>[,<InfoTypeName>=<payload>...]`
  (for example `MOCK_SIDECAR_GET_INFO_VALUES=SQL_GROUP_BY=1,SQL_CATALOG_TERM=db`).
  The mock has its own `const` table of the 64 advertisable names (canonical
  ODBC 3.x names, no aliases), ids, and formats in `handlers/info.rs`; it does
  not import the host's `info` module and needs no host visibility change.
  Effective with Slice 1 (ADR 0031), the table grows from 61 to 64 entries:
  `("SQL_KEYWORDS", 89, GetInfoFixtureFormat::Text)`, `("SQL_SUBQUERIES", 95,
  GetInfoFixtureFormat::Integer)`, and `("SQL_UNION", 96,
  GetInfoFixtureFormat::Integer)`. An
  unknown name, or a numeric payload that does not parse as ASCII decimal per
  the ODBCINST override grammar, is a fixture error: the mock prints a stderr
  message and exits non-zero at startup. An empty payload for a `Text` InfoType
  emits `text: ""` (the oneof-presence case); a text payload must not contain a
  comma. For a Y/N InfoType any payload is emitted as the text (including a
  lowercase value, so the host's malformed-as-absent path is reachable through
  this switch too). `SQL_SUBQUERIES`/`SQL_UNION` use the existing `Integer`
  decimal payload (0-4294967295). A comma-free `SQL_KEYWORDS` value (for
  example `SELECT`) is expressible in this variable; a comma-containing keyword
  list is not, because the grammar splits on commas.
- `MOCK_SIDECAR_GET_INFO_KEYWORDS=<text>` (effective with Slice 1 (ADR 0031))
  is the dedicated `SQL_KEYWORDS` variable: its value is the literal keyword
  list (commas allowed), emitted as `GetInfoValue { info_type: 89, text:
  <value> }` when set (including the empty string). The mock reads it with
  `std::env::var` directly, not the `env_var` helper
  (`test-harness/src/bin/mock_sidecar/mod.rs:1852-1854`), which filters empty
  values, so an empty value is distinguishable from unset. If both variables
  supply `SQL_KEYWORDS`, the mock emits two entries for id 89 and the host's
  existing duplicate-id rule treats it as malformed-as-absent (no new mock
  check).
- `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED=<case>` appends one malformed entry
  to the list: `unknown` (an undefined id such as 180), `non-advertisable`
  (`SQL_SQL_CONFORMANCE` 118; ignored, the host default 1 applies),
  `txn-capable` (`SQL_TXN_CAPABLE` 46; ignored, ADR 0027 behavior unchanged),
  `driver-name` (`SQL_DRIVER_NAME` 6; ignored, the host identity
  `flex_odbc.dll` applies), `wrong-variant` (a number for a text InfoType or
  text for a numeric one; InfoType 88 `SQL_GROUP_BY` with `Text`, which does
  not cover 89/95/96), `out-of-width` (65536 for a `SmallInt`),
  `missing-value` (a `GetInfoValue` with no oneof arm), `duplicate` (two
  entries for the same id), `bad-yes-no` (`"y"` for a Y/N InfoType),
  `long-text` (129 bytes of text for `SQL_CATALOG_TERM`; still covers the
  128-byte cap for the other `Text` ids), or `name-len-over-128` (129 for
  `SQL_MAX_TABLE_NAME_LEN`). Effective with Slice 1 (ADR 0031), the cases add
  `long-keywords` (8193 bytes of `SQL_KEYWORDS` text; malformed-as-absent, host
  default empty string applies), `integer-out-of-width` (4294967296 for
  `SQL_SUBQUERIES`; malformed-as-absent, host default 0 applies),
  `keywords-number` (89 with the `Number` variant), `subqueries-text` (95 with
  the `Text` variant), and `union-text` (96 with the `Text` variant).
- The four fixed variable names (`MOCK_SIDECAR_GET_INFO_VALUES`,
  `MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES`,
  `MOCK_SIDECAR_GET_INFO_VALUES_MALFORMED`, and
  `MOCK_SIDECAR_GET_INFO_KEYWORDS`) join the removal list in
  `SidecarConfig::with_config` (`test-harness/src/lib.rs:186-188`); no
  `flex-odbc-test-support` change is needed. The `get_info` dispatch and
  `request_name` are unchanged: advertised capability values never cross the
  wire as a `get_info` request.

### Test plan for Slice 1

- **Host unit tests** in `sdk/src/odbc/info.rs`: the advertisable-set predicate
  (64 ids accepted; the 4 excluded capability ids and the identity/ABI,
  cursor, forwarded, and H2-owned ids rejected); per-format validation
  (`Text`/`Number` mismatch, missing oneof, `SmallInt` 65535 vs 65536,
  `Integer` 4294967295 vs 4294967296, Y/N exact vs lowercase, text of 128 bytes
  accepted vs 129 rejected for the other `Text` ids (for example
  `SQL_CATALOG_TERM`), `SQL_MAX_TABLE_NAME_LEN` 128 accepted vs 129
  rejected, duplicate id); precedence (override beats advertisement;
  advertisement beats built-in default; malformed or ambiguous-alias override
  falls through to the advertisement; malformed advertisement falls through to
  the built-in default); an advertised `SQL_GROUP_BY = 0` and an advertised
  empty string are accepted (oneof presence); `SQL_TXN_CAPABLE` and
  `SQL_SQL_CONFORMANCE` entries ignored; non-advertisable ids keep their
  behavior. Effective with Slice 1 (ADR 0031), the tests add: the advertisable
  set is 64 ids (the 61 plus 89, 95, 96); `SQL_SUBQUERIES`/`SQL_UNION` accept
  `Number` 0, 31/3, 4294967295 and reject 4294967296 and `Text`; `SQL_KEYWORDS`
  accepts `Text` `""` and a comma-separated list of 8192 bytes and rejects 8193
  bytes and `Number`; the 128-byte cap still rejects 129 bytes for
  `SQL_CATALOG_TERM`; `is_host_owned` true for 89/95/96; `INFO_OVERRIDE_NAMES`
  is 80 spellings / 75 distinct ids and parses the three new names; a
  never-connected DBC returns the advertised value (or built-in default) for
  the three ids and `08003` after disconnect. The existing count assertions are
  updated: `host_owned.len()` 71 -> 74 (`info.rs:1386`), `capability.len()`
  65 -> 68 (`:1517`), `advertisable.len()` 61 -> 64 (`:1518`), and
  `expected.len()` 65 -> 68 in
  `capability_values_replace_the_inapplicable_default` (`:1131`, plus the three
  new capability rows).
- **Handshake and environment tests** (`sdk/src/sidecar.rs` and
  `sdk/src/odbc/handles/env.rs`): the host hello sets
  `supports_get_info_advertisement = true`; a reply with the bit true and a
  list installs the validated map; a reply with the bit absent/false leaves it
  empty even with a non-empty list; an idle close keeps the last map and a
  never-connected DBC still answers the advertised value; a reopen replaces the
  map; a failed reopen (handshake or `restore_connections` failure) keeps the
  previous map; a failed establish (`08001`) has no map and a later connect
  reports the stored failure.
- **SDK conformance** (`test-harness/tests/connection_get_info.rs`): the
  default mock (bit true, empty list) returns the host defaults; an advertised
  value (`MOCK_SIDECAR_GET_INFO_VALUES=SQL_GROUP_BY=1`) is returned;
  `SqlGetInfo.SQL_GROUP_BY=2` beats the advertised 1; the withheld bit
  (`MOCK_SIDECAR_WITHHOLD_GET_INFO_VALUES=1`) returns the default with no
  `get_info` request (report line absent); the malformed cases
  `non-advertisable` (118), `wrong-variant`, `out-of-width`, `missing-value`,
  `duplicate`, `bad-yes-no`, `long-text`, and `name-len-over-128` are ignored
  and the host default applies with `SQL_SUCCESS`, while `unknown` (180) is
  ignored and answers `HY096` (the reserved-range response; the normal
  classification applies); `txn-capable` (46) asserts InfoType 46 is not
  advertisable and the hello entry is ignored: on a connected DBC the call
  returns `SmallInt` 0 (the current defined default; with ADR 0027 Slice 1,
  the connected `SQL_TC_NONE` fallback when `supports_txn_capable` is absent)
  and `driver-name` (6) asserts the host identity `flex_odbc.dll`; an
  advertised value on an allocated-but-never-connected DBC is returned (the
  host-owned rule) and is
  `08003` after disconnect; a host-only environment returns the defaults;
  `SQLGetInfoW` returns the same value with UTF-16LE text and the InfoType's
  ANSI numeric width. The override test uses the existing
  `SidecarConfig::set_driver_value(name, value)` in `test-harness/src/lib.rs`
  (the ABI tier already has `DriverConfigFixture::set`). Effective with
  Slice 1 (ADR 0031), the tests add: advertised `SQL_SUBQUERIES=31`,
  `SQL_UNION=3`, `SQL_KEYWORDS=SELECT,FROM,WHERE` are returned; an empty
  `MOCK_SIDECAR_GET_INFO_KEYWORDS` advertises the empty string;
  `SqlGetInfo.SQL_SUBQUERIES=1` beats the advertised 31;
  `SqlGetInfo.SQL_KEYWORDS=...` beats the advertised list; `long-keywords`,
  `integer-out-of-width`, `keywords-number`, `subqueries-text`, and
  `union-text` are ignored with the host defaults (empty string / 0) and
  `SQL_SUCCESS`; `SQLGetInfoW` returns UTF-16LE text for `SQL_KEYWORDS` and
  4-byte numeric for 95/96; a never-connected DBC returns the advertised
  values; `08003` after disconnect.
- **`grpc_conformance`** (`test-harness/src/grpc_conformance.rs`): a raw hello
  with `HelloRequest.supports_get_info_advertisement` false receives a response
  without the response bit and with an empty list, even when the mock's
  `MOCK_SIDECAR_GET_INFO_VALUES` is set.
- **ABI** (`sdk/abi-tests/tests/connect.rs`): an advertised value and the
  override-over-advertisement precedence at the C ABI (via
  `DriverConfigFixture::set`); effective with Slice 1 (ADR 0031), for the
  three ids `SQL_KEYWORDS`, `SQL_SUBQUERIES`, and `SQL_UNION`.
- **Proto** (`crates/flex-odbc-proto/tests/wire.rs`): pin
  `HelloRequest.supports_get_info_advertisement` field 15 (tag `(15 << 3) | 0 =
  120`, varint `0x78`), `HelloResponse.supports_get_info_advertisement` field
  20 (tag `(20 << 3) | 0 = 160`, varint `0xA0 0x01`), and
  `HelloResponse.get_info_values` field 21 (tag `(21 << 3) | 2 = 170`, varint
  `0xAA 0x01`); a `GetInfoValue` round trip with `text` (including `""`) and
  `number` (including `0`) and the absent-value case; absent fields decode to
  false/empty; the new fields collide with no existing field (field 17 is
  `supports_raw_sql`, 18 is claimed by the pending ADR 0026 draft, 19 by
  ADR 0027 Slice 1); the schema compatibility guard (`PROTO_COMPAT_BASE=main;
  cargo test -q -p flex-odbc-proto --test schema_compat`) must pass.
- **Exhaustive `HelloResponse` literals** gain
  `supports_get_info_advertisement: false, get_info_values: Vec::new()`:
  `sdk/src/ipc/grpc.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/odbc/ffi/env.rs` (three literals),
  `crates/flex-odbc-server/src/tests.rs`,
  `test-harness/src/grpc_conformance.rs` (two literals),
  `tools/perf/src/mock/server.rs`,
  `samples/rust-sample/src/view/response_factory.rs`. The mock's literal
  (`test-harness/src/bin/mock_sidecar/mod.rs`) is excluded from that
  false/empty rule: it sets `supports_get_info_advertisement` from the helper
  and `get_info_values` from the fixture. The host hello gains
  `supports_get_info_advertisement: true`, and the exhaustive `HelloRequest`
  literals in `sdk/src/ipc/grpc.rs` and `crates/flex-odbc-server/src/tests.rs`
  gain the field. The server crate's `hello` is exempt and ungoverned; the
  pending ADR 0023 `Capabilities` struct and hello mapping gain the fields if
  ADR 0023 lands first. The samples leave the bits false/empty (Slice 2
  adopts).
- **Baseline:** no scenario, capture, `REQUIRED_SCENARIOS`, or
  `test-data/expected` change; the advertised values are host/sidecar contract
  values, not SQL Server captures.

### Docs impact (Slice 1)

`docs/developer/sidecar-guide.md` §5 (capability table row for
`supports_get_info_advertisement` and the `get_info_values` contract) and §6
(hello request/response table); `docs/developer/conformance-matrix.md`
(SQLGetInfo row: hello advertisement precedence); `docs/test-specs/phase-4/
sql-get-info.md` (this contract, marked "effective with Slice 1 (ADR 0028)").
The wire-protocol and ODBC-behavior rule updates are delivered as an
operator-applied draft under `docs/archive/agent-changes/` if the implementation lane
cannot write `.claude/`. No `test-data/expected` edit.

Effective with Slice 1 (ADR 0031), the docs impact adds:
`docs/developer/sidecar-guide.md` §5 (advertisable set 61 -> 64;
`SQL_KEYWORDS` 8192-byte cap; the three ids) and §6 (hello table unchanged);
`docs/developer/conformance-matrix.md` (SQLGetInfo row: 64 advertisable ids,
`SQL_KEYWORDS` cap); `BUILD.md` §`SQLGetInfo` overrides (the three new override
names and `SQL_TXN_CAPABLE`); `sdk/src/odbc/info.rs` doc comments
(`:282-285`, `:384-386`). No wire-protocol rule change (the wire is unchanged);
no `docs/archive/deferred/open.md` or archive edit in this task (lane 2 owns them).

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
- `get_info_default_search_pattern_escape` - `SQL_SEARCH_PATTERN_ESCAPE` (14), other-character category; the host reports `"\"` with length 1 (Phase 10).
- `get_info_default_max_driver_connections` - `SQL_MAX_DRIVER_CONNECTIONS` (0), `SQLUSMALLINT` category; inapplicable default is 0 at 2 bytes.
- `get_info_default_string_functions` - `SQL_STRING_FUNCTIONS` (50), `SQLUINTEGER` bitmask; retained as the former default-category capture. The same InfoType is captured again as the capability scenario `get_info_string_functions`; only the return is asserted in both.
- `get_info_default_async_mode` - `SQL_ASYNC_MODE` (10021, ODBC 3.0), plain `SQLUINTEGER` (not in the fallback table); Phase 5 host-local value `SQL_AM_STATEMENT` (2) at 4 bytes (`StringLengthPtr` 4), available pre-connect and `08003` after disconnect, no `get_info` request. The captured value is 2 and the scenario matches only the return; no recapture.
- `get_info_default_driver_hdbc` - `SQL_DRIVER_HDBC` (3, ODBC 1.0), `SQLULEN` (not in the fallback table); architect default 0 at 8 bytes. The Driver Manager implements this type alone, so the capture never reaches the driver and the scenario never replays; the host direct-FFI default is pinned by the host-only test.
- `get_info_reserved_undefined_info_type` - 999, a literal value in the ODBC-reserved low block 0-999 (`SQL_INFO_LAST` is 114 and `SQL_INFO_DRIVER_START` is 1000), undefined by ODBC 3.5; the reference requires `SQL_ERROR`/`HY096`.
- `get_info_driver_specific_info_type` - `SQL_INFO_DRIVER_START` (1000), the first driver-specific value, unsupported; `SQL_ERROR`/`HYC00`.
- `get_info_group_by` - `SQL_GROUP_BY` (88, `SQLUSMALLINT`); host reports `SQL_GB_NO_RELATION`.
- `get_info_max_columns_in_group_by` - `SQL_MAX_COLUMNS_IN_GROUP_BY` (97, `SQLUSMALLINT`); host 64.
- `get_info_max_columns_in_order_by` - `SQL_MAX_COLUMNS_IN_ORDER_BY` (99, `SQLUSMALLINT`); host 64.
- `get_info_max_columns_in_select` - `SQL_MAX_COLUMNS_IN_SELECT` (100, `SQLUSMALLINT`); host 255.
- `get_info_oj_capabilities` - `SQL_OJ_CAPABILITIES` (115, bitmask); host 63.
- `get_info_column_alias` - `SQL_COLUMN_ALIAS` (87, Y/N char); host `"Y"`.
- `get_info_max_identifier_len` - `SQL_MAX_IDENTIFIER_LEN` (10005, `SQLUSMALLINT`); host 128.
- `get_info_identifier_quote_char` - `SQL_IDENTIFIER_QUOTE_CHAR` (29, other char); host `"`.
- `get_info_sql92_relational_join_operators` - `SQL_SQL92_RELATIONAL_JOIN_OPERATORS` (161, bitmask); host 346.
- `get_info_sql92_value_expressions` - `SQL_SQL92_VALUE_EXPRESSIONS` (165, bitmask); host 15.
- `get_info_convert_functions` - `SQL_CONVERT_FUNCTIONS` (48, bitmask); host `SQL_FN_CVT_CAST`.
- `get_info_convert_bigint` - `SQL_CONVERT_BIGINT` (53, bitmask); numeric-family mask.
- `get_info_convert_binary` - `SQL_CONVERT_BINARY` (54, bitmask); binary-source mask.
- `get_info_convert_bit` - `SQL_CONVERT_BIT` (55, bitmask); numeric-family mask.
- `get_info_convert_char` - `SQL_CONVERT_CHAR` (56, bitmask); character-source mask.
- `get_info_convert_date` - `SQL_CONVERT_DATE` (57, bitmask); date-source mask.
- `get_info_convert_decimal` - `SQL_CONVERT_DECIMAL` (58, bitmask); numeric-family mask.
- `get_info_convert_double` - `SQL_CONVERT_DOUBLE` (59, bitmask); numeric-family mask.
- `get_info_convert_float` - `SQL_CONVERT_FLOAT` (60, bitmask); numeric-family mask.
- `get_info_convert_integer` - `SQL_CONVERT_INTEGER` (61, bitmask); numeric-family mask.
- `get_info_convert_longvarchar` - `SQL_CONVERT_LONGVARCHAR` (62, bitmask); character-source mask.
- `get_info_convert_numeric` - `SQL_CONVERT_NUMERIC` (63, bitmask); numeric-family mask.
- `get_info_convert_real` - `SQL_CONVERT_REAL` (64, bitmask); numeric-family mask.
- `get_info_convert_smallint` - `SQL_CONVERT_SMALLINT` (65, bitmask); numeric-family mask.
- `get_info_convert_time` - `SQL_CONVERT_TIME` (66, bitmask); time-source mask.
- `get_info_convert_timestamp` - `SQL_CONVERT_TIMESTAMP` (67, bitmask); timestamp-source mask.
- `get_info_convert_tinyint` - `SQL_CONVERT_TINYINT` (68, bitmask); numeric-family mask.
- `get_info_convert_varbinary` - `SQL_CONVERT_VARBINARY` (69, bitmask); binary-source mask.
- `get_info_convert_varchar` - `SQL_CONVERT_VARCHAR` (70, bitmask); character-source mask.
- `get_info_convert_longvarbinary` - `SQL_CONVERT_LONGVARBINARY` (71, bitmask); binary-source mask.
- `get_info_convert_wchar` - `SQL_CONVERT_WCHAR` (122, bitmask); character-source mask.
- `get_info_convert_interval_day_time` - `SQL_CONVERT_INTERVAL_DAY_TIME` (123, bitmask); own interval bit.
- `get_info_convert_interval_year_month` - `SQL_CONVERT_INTERVAL_YEAR_MONTH` (124, bitmask); own interval bit.
- `get_info_convert_wlongvarchar` - `SQL_CONVERT_WLONGVARCHAR` (125, bitmask); character-source mask.
- `get_info_convert_wvarchar` - `SQL_CONVERT_WVARCHAR` (126, bitmask); character-source mask.
- `get_info_convert_guid` - `SQL_CONVERT_GUID` (173, bitmask); GUID-source mask.
- `get_info_string_functions` - `SQL_STRING_FUNCTIONS` (50, bitmask); host 6225.
- `get_info_numeric_functions` - `SQL_NUMERIC_FUNCTIONS` (49, bitmask); host 4200993.
- `get_info_timedate_functions` - `SQL_TIMEDATE_FUNCTIONS` (52, bitmask); host 1998116.
- `get_info_system_functions` - `SQL_SYSTEM_FUNCTIONS` (51, bitmask); host 4.
- `get_info_timedate_add_intervals` - `SQL_TIMEDATE_ADD_INTERVALS` (109, bitmask); host 350.
- `get_info_timedate_diff_intervals` - `SQL_TIMEDATE_DIFF_INTERVALS` (110, bitmask); host 350.
- `get_info_order_by_columns_in_select` - `SQL_ORDER_BY_COLUMNS_IN_SELECT` (90, Y/N char); host `"N"`.
- `get_info_sql_conformance` - `SQL_SQL_CONFORMANCE` (118, plain `SQLUINTEGER`); host `SQL_SC_SQL92_ENTRY`.
- `get_info_odbc_interface_conformance` - `SQL_ODBC_INTERFACE_CONFORMANCE` (152, plain `SQLUINTEGER`); host `SQL_OIC_CORE`.
- `get_info_catalog_name` - `SQL_CATALOG_NAME` (10003, Y/N char); host `"Y"`.
- `get_info_catalog_name_separator` - `SQL_CATALOG_NAME_SEPARATOR` (41, other char); host `"."`.
- `get_info_catalog_location` - `SQL_CATALOG_LOCATION` (114, `SQLUSMALLINT`); host `SQL_CL_START` (`SQL_CL_START` is this InfoType's value, not its own InfoType).
- `get_info_catalog_usage` - `SQL_CATALOG_USAGE` (92, bitmask); host 5.
- `get_info_schema_usage` - `SQL_SCHEMA_USAGE` (91, bitmask); host 5.
- `get_info_max_catalog_name_len` - `SQL_MAX_CATALOG_NAME_LEN` (34, `SQLUSMALLINT`); host 128.
- `get_info_max_schema_name_len` - `SQL_MAX_SCHEMA_NAME_LEN` (32, `SQLUSMALLINT`); host 128.
- `get_info_max_table_name_len` - `SQL_MAX_TABLE_NAME_LEN` (35, `SQLUSMALLINT`); host 128.
- `get_info_max_column_name_len` - `SQL_MAX_COLUMN_NAME_LEN` (30, `SQLUSMALLINT`); host 128.
- `get_info_catalog_term` - `SQL_CATALOG_TERM` (42, other char); host `"catalog"`.
- `get_info_schema_term` - `SQL_SCHEMA_TERM` (39, other char); host `"schema"`.
- `get_info_table_term` - `SQL_TABLE_TERM` (45, other char); host `"table"`.
- `get_info_txn_capable` - `SQL_TXN_CAPABLE` (46, `SQLUSMALLINT`); the host reports `SQL_TC_NONE` today and forwards the sidecar value after ADR 0027 Slice 1; the captured value is recorded, not asserted.

Effective with Slice 1 (ADR 0031), no scenario is added: `SQL_KEYWORDS` (89),
`SQL_SUBQUERIES` (95), and `SQL_UNION` (96) are host/sidecar contract values,
not SQL Server captures.

## Expected outcomes

The existing records come from the baseline's `SQLSRV32.DLL` capture; the
capability records were captured through `ODBC Driver 18 for SQL Server`
against a SQL Server 2022 container. The `Match` column is the fixture's
matcher policy; `result` is never matched.

Effective with Slice 1 (ADR 0031), no scenario is added for `SQL_KEYWORDS`
(89), `SQL_SUBQUERIES` (95), or `SQL_UNION` (96): the advertised values are
host/sidecar contract values, not SQL Server captures; the host built-in
defaults (empty string / 0 / 0) are pinned by the host-only tests.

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
| `get_info_group_by` | 88 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_columns_in_group_by` | 97 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_columns_in_order_by` | 99 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_columns_in_select` | 100 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_oj_capabilities` | 115 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_column_alias` | 87 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_identifier_len` | 10005 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_identifier_quote_char` | 29 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_sql92_relational_join_operators` | 161 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_sql92_value_expressions` | 165 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_functions` | 48 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_bigint` | 53 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_binary` | 54 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_bit` | 55 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_char` | 56 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_date` | 57 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_decimal` | 58 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_double` | 59 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_float` | 60 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_integer` | 61 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_longvarchar` | 62 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_numeric` | 63 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_real` | 64 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_smallint` | 65 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_time` | 66 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_timestamp` | 67 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_tinyint` | 68 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_varbinary` | 69 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_varchar` | 70 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_longvarbinary` | 71 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_wchar` | 122 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_interval_day_time` | 123 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_interval_year_month` | 124 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_wlongvarchar` | 125 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_wvarchar` | 126 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_convert_guid` | 173 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_string_functions` | 50 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_numeric_functions` | 49 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_timedate_functions` | 52 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_system_functions` | 51 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_timedate_add_intervals` | 109 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_timedate_diff_intervals` | 110 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_order_by_columns_in_select` | 90 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_sql_conformance` | 118 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_odbc_interface_conformance` | 152 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_catalog_name` | 10003 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_catalog_name_separator` | 41 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_catalog_location` | 114 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_catalog_usage` | 92 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_schema_usage` | 91 | 4 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_catalog_name_len` | 34 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_schema_name_len` | 32 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_table_name_len` | 35 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_max_column_name_len` | 30 | 2 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_catalog_term` | 42 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_schema_term` | 39 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_table_term` | 45 | 256 | `SQL_SUCCESS` | - | return | flex / portable |
| `get_info_txn_capable` | 46 | 2 | `SQL_SUCCESS` | - | return | flex / portable |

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
| `get_info_group_by` | value 2 (`SQL_GB_GROUP_BY_CONTAINS_SELECT`), `stringLength` 2 |
| `get_info_max_columns_in_group_by` | value 0, `stringLength` 2 |
| `get_info_max_columns_in_order_by` | value 0, `stringLength` 2 |
| `get_info_max_columns_in_select` | value 4096, `stringLength` 2 |
| `get_info_oj_capabilities` | value 127, `stringLength` 4 |
| `get_info_column_alias` | text `"Y"`, `stringLength` 1 |
| `get_info_max_identifier_len` | value 128, `stringLength` 2 |
| `get_info_identifier_quote_char` | text `"`, `stringLength` 1 |
| `get_info_sql92_relational_join_operators` | value 858, `stringLength` 4 |
| `get_info_sql92_value_expressions` | value 15, `stringLength` 4 |
| `get_info_convert_functions` | value 3, `stringLength` 4 |
| `get_info_convert_bigint` | value 10517887, `stringLength` 4 |
| `get_info_convert_binary` | value 10775839, `stringLength` 4 |
| `get_info_convert_bit` | value 10517887, `stringLength` 4 |
| `get_info_convert_char` | value 31883135, `stringLength` 4 |
| `get_info_convert_date` | value 0, `stringLength` 4 |
| `get_info_convert_decimal` | value 10517887, `stringLength` 4 |
| `get_info_convert_double` | value 0, `stringLength` 4 |
| `get_info_convert_float` | value 10514815, `stringLength` 4 |
| `get_info_convert_integer` | value 10517887, `stringLength` 4 |
| `get_info_convert_longvarchar` | value 14680833, `stringLength` 4 |
| `get_info_convert_numeric` | value 10517887, `stringLength` 4 |
| `get_info_convert_real` | value 10514815, `stringLength` 4 |
| `get_info_convert_smallint` | value 10517887, `stringLength` 4 |
| `get_info_convert_time` | value 0, `stringLength` 4 |
| `get_info_convert_timestamp` | value 10620161, `stringLength` 4 |
| `get_info_convert_tinyint` | value 10517887, `stringLength` 4 |
| `get_info_convert_varbinary` | value 10775839, `stringLength` 4 |
| `get_info_convert_varchar` | value 31883135, `stringLength` 4 |
| `get_info_convert_longvarbinary` | value 265216, `stringLength` 4 |
| `get_info_convert_wchar` | value 31883135, `stringLength` 4 |
| `get_info_convert_interval_day_time` | value 0, `stringLength` 4 |
| `get_info_convert_interval_year_month` | value 0, `stringLength` 4 |
| `get_info_convert_wlongvarchar` | value 14680833, `stringLength` 4 |
| `get_info_convert_wvarchar` | value 31883135, `stringLength` 4 |
| `get_info_convert_guid` | value 27263233, `stringLength` 4 |
| `get_info_string_functions` | value 5242879, `stringLength` 4 |
| `get_info_numeric_functions` | value 16777215, `stringLength` 4 |
| `get_info_timedate_functions` | value 2097151, `stringLength` 4 |
| `get_info_system_functions` | value 7, `stringLength` 4 |
| `get_info_timedate_add_intervals` | value 511, `stringLength` 4 |
| `get_info_timedate_diff_intervals` | value 511, `stringLength` 4 |
| `get_info_order_by_columns_in_select` | text `"N"`, `stringLength` 1 |
| `get_info_sql_conformance` | value 1 (`SQL_SC_SQL92_ENTRY`), `stringLength` 4 |
| `get_info_odbc_interface_conformance` | value 3 (`SQL_OIC_LEVEL2`), `stringLength` 4 |
| `get_info_catalog_name` | text `"Y"`, `stringLength` 1 |
| `get_info_catalog_name_separator` | text `"."`, `stringLength` 1 |
| `get_info_catalog_location` | value 1 (`SQL_CL_START`), `stringLength` 2 |
| `get_info_catalog_usage` | value 7, `stringLength` 4 |
| `get_info_schema_usage` | value 31, `stringLength` 4 |
| `get_info_max_catalog_name_len` | value 128, `stringLength` 2 |
| `get_info_max_schema_name_len` | value 128, `stringLength` 2 |
| `get_info_max_table_name_len` | value 128, `stringLength` 2 |
| `get_info_max_column_name_len` | value 128, `stringLength` 2 |
| `get_info_catalog_term` | text `"database"`, `stringLength` 8 |
| `get_info_schema_term` | text `"owner"`, `stringLength` 5 |
| `get_info_table_term` | text `"table"`, `stringLength` 5 |
| `get_info_txn_capable` | value 2 (`SQL_TC_ALL`), `stringLength` 2 |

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
  `SQL_ASYNC_MODE` is a plain `SQLUINTEGER` value; in Phase 5 it is
  host-owned and returns `SQL_AM_STATEMENT` (2) with `StringLengthPtr` 4.
  `SQL_DRIVER_HDBC` is `SQLULEN`. Effective with Slice 1 (ADR 0031), `SQL_KEYWORDS` is a
  null-terminated character string and `SQL_SUBQUERIES`/`SQL_UNION` are
  `SQLUINTEGER` bitmasks.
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
  connect. Effective with Slice 1 (ADR 0031), the host-owned pre-connect answer
  extends to `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and `SQL_UNION` (96);
  the reference's `08003` row requires an open connection, so this is the
  existing documented deviation extended to the three ids.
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
- **Default-slice PENDING_REPLAY entries have landed.** An earlier revision
  added five explicit entries because the host still returned
  `SQL_ERROR`/`HYC00` for the inapplicable-default scenarios
  (`get_info_default_row_updates_yn`,
  `get_info_default_search_pattern_escape`,
  `get_info_default_max_driver_connections`,
  `get_info_default_string_functions`, and `get_info_default_async_mode`).
  Those defaults landed; the entries are gone and the scenarios are golden.
- **`get_info_reserved_undefined_info_type` stays `PENDING_REPLAY` forever.**
  Its reason is the reference-over-capture deviation: the host returns
  `HY096` where the SQLSRV32 capture recorded `HYC00`. It is not a
  pending-implementation entry and is never removed when the defaults slices
  land.
- **`get_info_driver_odbc_ver` stays golden, no entry changes.** Its `match`
  is `["return"]` only, so the host's new `"03.50"` answer does not disturb the
  captured `"03.52"` (SQL Server's value); the client-simulator also does not
  compare `SQLGetInfo` text. No `PENDING_REPLAY` entry is added.
- **Closeout `DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the`
  (reference-first).** The reference makes `SQL_DRIVER_ODBC_VER`
  driver-defined and requires 3.8+ only for a driver with C data type
  extensibility; this driver targets ODBC 3.5, so the host answers `"03.50"`
  (length 5). The SQLSRV32 `"03.52"` capture stays as a documented deviation in
  `get_info_driver_odbc_ver` (match `["return"]` only); no scenario, capture,
  `PENDING_REPLAY`, or baseline changes. Pinned by
  `test-harness/tests/connection_get_info.rs` `connection_get_info` (exact ANSI
  `"03.50"`/length 5, pre-connect answer, `08003` after disconnect),
  `sdk/abi-tests/tests/connect.rs` `get_info_w_through_the_dll` (exact wide
  `"03.50"`), `sdk/src/odbc/info.rs`
  `host_values_cover_the_implemented_information_types`, the DM check in
  `test-harness/src/dm.rs` `run_with_baselines`, and the installed driver key
  `DriverODBCVer = '03.50'` in `scripts/build-sdk.ps1`. No new test is needed.
- **The earlier catalog audit added no scenario and no `PENDING_REPLAY`
  entry.** That slice (122/125/126, landed in #682) was host-local: there is no
  capture for those three ids, and the catalog is pinned by the unit and ABI
  tests. This capability slice does add 57 scenarios, listed below.
- **No PENDING_REPLAY entries removed.** `get_info_invalid_info_type` and
  `get_info_driver_specific_info_type` are already golden.
- **This fixture adds 57 capability scenarios, all golden and portable.** They
  are listed in the Scenarios and Expected-outcomes tables above
  (`get_info_group_by` through `get_info_table_term`, including
  `get_info_string_functions`). Each matches `["return"]` only. Every one is
  replay-green now and after the slice: the host already answers `SQL_SUCCESS`
  for these defined InfoTypes (the reference default today, the capability
  value after), and the SQL Server values are recorded but never matched. The
  set is therefore added to `replayable_scenarios_are_the_expected_set`; no
  `PENDING_REPLAY` entry is added or removed. `get_info_default_string_functions`
  stays golden and records the same InfoType 50 call as
  `get_info_string_functions`.
- **This fixture adds `get_info_txn_capable` (ADR 0027 Slice 1).** The
  return-only `get_info_txn_capable` scenario source is added to
  `tools/sqlserver-baseline/Scenarios/InfoScenarios.cs` and the baseline is
  re-captured (insertion-only); the replay matches `return` only and the
  captured value is recorded, not asserted, so the mock's default
  `SQL_TC_NONE` need not match SQL Server's value. `info_type_code` gains
  `SQL_TXN_CAPABLE => 46` so the captured `infoTypeName` validates. The host
  already answers `SQL_SUCCESS` for InfoType 46 today, so the scenario is
  replay-green now and after Slice 1; it is added to the golden list
  (`replayable_scenarios_are_the_expected_set`) and no `PENDING_REPLAY` entry
  is added.
- **Replay decoding.** `info_type_code` in
  `test-harness/src/function_baseline_replay.rs` gains each capability
  InfoType's symbolic name so the captured `infoTypeName` validates against
  `infoType`. `get_info_result` keeps decoding only the previously listed
  numeric ids; for the new numeric ids it falls back to the character shape,
  which is harmless because `result` is never in `match`.
- **Mock/sidecar.** The capability values are host-local and never cross the
  wire as a `get_info` request; effective with Slice 1 (ADR 0028) the
  advertisable ids may cross the hello handshake as an environment-scoped
  advertisement (see "Hello capability advertisement" above), and the forwarded
  `SQL_DBMS_NAME`/`SQL_DBMS_VER` path is unchanged. Effective with Slice 1
  (ADR 0031), the 64 advertisable ids include `SQL_KEYWORDS` (89),
  `SQL_SUBQUERIES` (95), and `SQL_UNION` (96); no scenario, capture,
  `REQUIRED_SCENARIOS`, or `test-data/expected` change; the advertised values
  are host/sidecar contract values, not SQL Server captures.
- **ADR 0031 adds no scenario and no `PENDING_REPLAY` entry.** The three ids
  are host/sidecar contract values; the mock's default advertises no values, so
  every existing scenario keeps the host built-in defaults and stays green;
  `replayable_scenarios_are_the_expected_set` does not change.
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
| `get_info_default_row_updates_yn` | green | green; the reference `"N"` is unchanged |
| `get_info_default_search_pattern_escape` | green | green; the reference `""` is unchanged |
| `get_info_default_max_driver_connections` | green | green; the reference 0 is unchanged |
| `get_info_default_string_functions` | green | green; InfoType 50 now reports the capability value, which is not matched |
| `get_info_default_async_mode` | green | green; Phase 5 host-local value `SQL_AM_STATEMENT` (2) matches the captured value 2, and the scenario matches only the return |
| `get_info_default_driver_hdbc` | never replays (dm) | never replays; host-only test pins the `SQLULEN` default |
| `get_info_reserved_undefined_info_type` (999) | green (`HYC00` matched the capture before the range rule) | permanent `PENDING_REPLAY`: the host follows the reference `HY096`; the SQLSRV32 `HYC00` capture is the documented deviation |
| `get_info_driver_specific_info_type` (1000) | green | green (`HYC00`) |
| `get_info_txn_capable` (46) | green | green; host `SQL_TC_NONE` today and the forwarded value after Slice 1; the captured 2 is not matched |

Capability scenarios (all `replay: "flex"`, `portability: "portable"`, `match`
`["return"]`): green now and green after the slice, because the captured SQL
Server value is recorded but never matched and the host already answers
`SQL_SUCCESS` for a defined InfoType.

| Scenario | Now | After this slice lands |
|---|---|---|
| `get_info_group_by` | green | green; host 3 |
| `get_info_max_columns_in_group_by` | green | green; host 64 |
| `get_info_max_columns_in_order_by` | green | green; host 64 |
| `get_info_max_columns_in_select` | green | green; host 255 |
| `get_info_oj_capabilities` | green | green; host 63 |
| `get_info_column_alias` | green | green; host `"Y"` |
| `get_info_max_identifier_len` | green | green; host 128 |
| `get_info_identifier_quote_char` | green | green; host `"` |
| `get_info_sql92_relational_join_operators` | green | green; host 346 |
| `get_info_sql92_value_expressions` | green | green; host 15 |
| `get_info_convert_functions` | green | green; host 2 |
| `get_info_convert_bigint` | green | green; host 14709759 |
| `get_info_convert_binary` | green | green; host 265216 |
| `get_info_convert_bit` | green | green; host 14709759 |
| `get_info_convert_char` | green | green; host 14939135 |
| `get_info_convert_date` | green | green; host 14844673 |
| `get_info_convert_decimal` | green | green; host 14709759 |
| `get_info_convert_double` | green | green; host 14709759 |
| `get_info_convert_float` | green | green; host 14709759 |
| `get_info_convert_integer` | green | green; host 14709759 |
| `get_info_convert_longvarchar` | green | green; host 14939135 |
| `get_info_convert_numeric` | green | green; host 14709759 |
| `get_info_convert_real` | green | green; host 14709759 |
| `get_info_convert_smallint` | green | green; host 14709759 |
| `get_info_convert_time` | green | green; host 14877441 |
| `get_info_convert_timestamp` | green | green; host 14910209 |
| `get_info_convert_tinyint` | green | green; host 14709759 |
| `get_info_convert_varbinary` | green | green; host 265216 |
| `get_info_convert_varchar` | green | green; host 14939135 |
| `get_info_convert_longvarbinary` | green | green; host 265216 |
| `get_info_convert_wchar` | green | green; host 14939135 |
| `get_info_convert_interval_day_time` | green | green; host 1048576 |
| `get_info_convert_interval_year_month` | green | green; host 524288 |
| `get_info_convert_wlongvarchar` | green | green; host 14939135 |
| `get_info_convert_wvarchar` | green | green; host 14939135 |
| `get_info_convert_guid` | green | green; host 31458049 |
| `get_info_string_functions` | green | green; host 6225 |
| `get_info_numeric_functions` | green | green; host 4200993 |
| `get_info_timedate_functions` | green | green; host 1998116 |
| `get_info_system_functions` | green | green; host 4 |
| `get_info_timedate_add_intervals` | green | green; host 350 |
| `get_info_timedate_diff_intervals` | green | green; host 350 |
| `get_info_order_by_columns_in_select` | green | green; host `"N"` |
| `get_info_sql_conformance` | green | green; host 1 |
| `get_info_odbc_interface_conformance` | green | green; host 1 |
| `get_info_catalog_name` | green | green; host `"Y"` |
| `get_info_catalog_name_separator` | green | green; host `"."` |
| `get_info_catalog_location` | green | green; host 1 |
| `get_info_catalog_usage` | green | green; host 5 |
| `get_info_schema_usage` | green | green; host 5 |
| `get_info_max_catalog_name_len` | green | green; host 128 |
| `get_info_max_schema_name_len` | green | green; host 128 |
| `get_info_max_table_name_len` | green | green; host 128 |
| `get_info_max_column_name_len` | green | green; host 128 |
| `get_info_catalog_term` | green | green; host `"catalog"` |
| `get_info_schema_term` | green | green; host `"schema"` |
| `get_info_table_term` | green | green; host `"table"` |

Effective with Slice 1 (ADR 0031), no scenario is added for `SQL_KEYWORDS`
(89), `SQL_SUBQUERIES` (95), or `SQL_UNION` (96); the host built-in defaults
(empty string / 0 / 0) are unchanged and the advertised values are pinned by
the host-only tests.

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
  `SQL_SEARCH_PATTERN_ESCAPE` -> `"\"` with length 1;
  `SQL_MAX_DRIVER_CONNECTIONS` -> `SQLUSMALLINT` 0 with length 2;
  `SQL_ASYNC_MODE` -> plain `SQLUINTEGER` `SQL_AM_STATEMENT` (2) with length 4
  (Phase 5 host-owned capability value, not the inapplicable default 0; see
  `docs/test-specs/phase-5/sql-attributes.md`);
  `SQL_DRIVER_HDBC` -> `SQLULEN` 0 with length 8 (direct FFI; the DM intercepts
  this type in the DM path).
- **Phase 10 capability additions.** Eight defined InfoTypes now report the
  SQL-92 Entry values instead of the inapplicable default, at the widths the
  reference names: `SQL_AGGREGATE_FUNCTIONS` (169) `SQLUINTEGER` 127;
  `SQL_CORRELATION_NAME` (74) `SQLUSMALLINT` 2 (`SQL_CN_ANY`);
  `SQL_IDENTIFIER_CASE` (28) `SQLUSMALLINT` 4 (`SQL_IC_MIXED`);
  `SQL_QUOTED_IDENTIFIER_CASE` (93) `SQLUSMALLINT` 3 (`SQL_IC_SENSITIVE`);
  `SQL_MULT_RESULT_SETS` (36) `"Y"` length 1;
  `SQL_SEARCH_PATTERN_ESCAPE` (14) `"\"` length 1;
  `SQL_MAX_STATEMENT_LEN` (105) `SQLUINTEGER` 33,521,664 on both entrypoints
  (the dedicated `get_info_max_statement_len_is_driver_wide` test and the
  capability table both expect `33_521_664`);
  `SQL_SQL92_PREDICATES` (160) `SQLUINTEGER` 16,135. No sidecar type-info
  request is added. Effective with Slice 1 (ADR 0027), `SQL_TXN_CAPABLE` (46)
  becomes a capability-gated forwarded value with a per-driver override and a
  `SQL_TC_NONE` (0) fallback (see "SQL_TXN_CAPABLE forwarding" above); Slice 0
  adds no baseline or scenario change.
- **Capability values replace the default for the 68 InfoTypes
  `capability_value` answers (the 65 plus `SQL_KEYWORDS` 89, `SQL_SUBQUERIES`
  95, `SQL_UNION` 96; effective with Slice 1 (ADR 0031)).** Add one assertion
  per row in
  `test-harness/tests/connection_get_info.rs` at the row's named C width:
  `SQLUSMALLINT` rows (`GROUP_BY` 3, the three max-column values 64/64/255,
  `MAX_IDENTIFIER_LEN` 128, `CATALOG_LOCATION` 1, and the four name lengths
  128) read 2 bytes and report `StringLengthPtr` 2; `SQLUINTEGER` bitmask and
  plain rows (the conversion masks, `OJ_CAPABILITIES` 63,
  `SQL92_RELATIONAL_JOIN_OPERATORS` 346, `SQL92_VALUE_EXPRESSIONS` 15,
  `CONVERT_FUNCTIONS` 2, the four function masks 6225/4200993/1998116/4, the
  two interval masks 350, `SQL_SQL_CONFORMANCE` 1,
  `SQL_ODBC_INTERFACE_CONFORMANCE` 1, `CATALOG_USAGE` 5, `SCHEMA_USAGE` 5,
  `SQL_SUBQUERIES` 0, `SQL_UNION` 0) read 4 bytes and report 4; character rows
  (`COLUMN_ALIAS` `"Y"`, `IDENTIFIER_QUOTE_CHAR` `"`,
  `ORDER_BY_COLUMNS_IN_SELECT` `"N"`, `CATALOG_NAME` `"Y"`,
  `CATALOG_NAME_SEPARATOR` `"."`, `CATALOG_TERM` `"catalog"`, `SCHEMA_TERM`
  `"schema"`, `TABLE_TERM` `"table"`, `SQL_KEYWORDS` `""`) use a 256-byte
  buffer and report the untruncated ANSI byte count.
- **ADR 0031 widening (effective with Slice 1).** Pin the advertised
  `SQL_SUBQUERIES=31`, `SQL_UNION=3`, `SQL_KEYWORDS=SELECT,FROM,WHERE`; an
  empty `MOCK_SIDECAR_GET_INFO_KEYWORDS` advertises the empty string;
  `SqlGetInfo.SQL_SUBQUERIES=1` beats the advertised 31;
  `SqlGetInfo.SQL_KEYWORDS=...` beats the advertised list; the five malformed
  cases (`long-keywords`, `integer-out-of-width`, `keywords-number`,
  `subqueries-text`, `union-text`) are ignored with the host defaults (empty
  string / 0) and `SQL_SUCCESS`; `SQLGetInfoW` returns UTF-16LE text for
  `SQL_KEYWORDS` and 4-byte numeric for 95/96; a never-connected DBC returns
  the advertised values; `08003` after disconnect. The ABI tier pins an
  advertised value and the override-over-advertisement precedence for the
  three ids via `DriverConfigFixture::set`.
- **Existing default assertion to update.** The current
  `test-harness/tests/connection_get_info.rs` block asserts
  `SQL_STRING_FUNCTIONS` is `SQLUINTEGER` 0 at 4 bytes; it must become 6225.
  `SQL_NUMERIC_FUNCTIONS`, `SQL_TIMEDATE_FUNCTIONS`, and
  `SQL_SYSTEM_FUNCTIONS` are new assertions in the same block at 4 bytes.
- **Capability availability.** The capability values are host-owned, so they
  answer with `SQL_SUCCESS` on an allocated-but-never-connected DBC and after
  a later disconnect they are `SQL_ERROR`/`08003`, like the other host-owned
  values. Effective with Slice 1 (ADR 0031), `SQL_KEYWORDS` (89),
  `SQL_SUBQUERIES` (95), and `SQL_UNION` (96) join the host-owned set and
  follow the same availability rule. `sdk/src/odbc/info.rs` unit tests pin the
  host value map; the `sdk/abi-tests` wide path pins one representative
  numeric and one character capability value.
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
- **Per-driver `SqlGetInfo.*` override.** Enumerated in "Per-driver ODBCINST
  override - Required tests" above. It adds no capture, scenario, or
  `PENDING_REPLAY` change; the assertions in this section are unchanged because
  the test fixtures set no override value. Effective with Slice 1 (ADR 0027),
  the `SQL_TXN_CAPABLE` override and forwarding tests are listed in
  "SQL_TXN_CAPABLE forwarding - Test plan for Slice 1" above.

### InfoType catalog audit (InfoTypes 110-173)

Every id in 110-173 is covered by `defined_format()` at the reference format
(the 122/125/126 bitmask arm landed in #682); 135 (driver handle) is `Size`,
170 is plain `Integer`, and 171 is `Text`. The audit found no omission, so this
slice changes only the host value map, not the format table, and adds no
`defined_format()` test beyond the existing
`catalog_matches_the_odbc_35_table` and
`wide_conversion_information_types_are_uint_bitmasks` unit tests. The new
replay scenarios for 122, 123, 124, 125, 126, and 173 (`get_info_convert_wchar`,
`..._interval_day_time`, `..._interval_year_month`, `..._wlongvarchar`,
`..._wvarchar`, `..._guid`) confirm each id is defined: the host answers
`SQL_SUCCESS`, which the golden `["return"]` match asserts.

This fixture adds 57 `ScenarioDefinition` entries and 57 baseline records; see
the Scenarios, Expected-outcomes, and Replay-plan sections above.

Effective with Slice 1 (ADR 0031), `defined_format()` already classifies
`SQL_KEYWORDS` (89) as `Text` and `SQL_SUBQUERIES` (95)/`SQL_UNION` (96) as
`Integer` (SQLUINTEGER bitmask), so the widening changes no format-table row;
the catalog stays 181 ids and no `defined_format()` test is added beyond the
existing `catalog_matches_the_odbc_35_table` and
`wide_conversion_information_types_are_uint_bitmasks` unit tests.

## Conflicts / pending

- **`SQL_DRIVER_ODBC_VER`: capture is `"03.52"`, host is `"03.50"`
  (`DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the`).** The
  reference makes the driver choose the value and requires 3.8 (or higher) only
  for a driver that supports C data type extensibility; this driver targets ODBC
  3.5, so the host-owned value is `"03.50"`. The SQL Server capture (SQLSRV32)
  recorded its own `"03.52"`. `get_info` matches only `["return"]`, and the
  client-simulator never compares `SQLGetInfo` text, so the scenario stays green
  with a `"03.50"` host; no `PENDING_REPLAY` entry is needed. Recorded in
  `docs/archive/deferred.md`.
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
  Recorded in `docs/archive/deferred.md`.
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
  (`SQLUINTEGER`, ODBC 3.0) was previously an architect default 0 at 4 bytes;
  Phase 5 makes it the host-owned value `SQL_AM_STATEMENT` (2) at 4 bytes (the
  reference's statement-level async mode; `SQL_AM_CONNECTION`/`SQL_AM_NONE` are
  not returned). `SQL_DRIVER_HDBC` (`SQLULEN`) defaults to 0 at 8 bytes by
  decision and is DM-only, so only the host-only test can pin it.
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
  (`test-harness/tests/connection_get_info.rs`). The `docs/archive/deferred.md` entry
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
  values stay pre-connect only. Recorded in the `docs/archive/deferred.md` entry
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
  2689641324720 are recorded but never asserted. `SQL_ASYNC_MODE` 2 now also
  matches the Phase 5 host-local value, but the scenario still matches only the
  return and does not assert the captured number. The same holds for every
  capability capture: `SQL_GROUP_BY` 2, `SQL_MAX_COLUMNS_IN_SELECT` 4096,
  `SQL_OJ_CAPABILITIES` 127, `SQL_CONVERT_DATE`/`_TIME`/`_DOUBLE` 0,
  `SQL_CONVERT_CHAR` 31883135, `SQL_STRING_FUNCTIONS` 5242879,
  `SQL_SQL_CONFORMANCE` 1, `SQL_ODBC_INTERFACE_CONFORMANCE` 3,
  `SQL_CATALOG_USAGE` 7, `SQL_SCHEMA_USAGE` 31, `SQL_CATALOG_TERM`
  `"database"`, `SQL_SCHEMA_TERM` `"owner"`, and the rest of the Capability
  defaults table's capture column. The scenarios match `["return"]` only, so
  each host value above is free to differ.
- **`SQL_GROUP_BY` 3 vs the reference's SQL-92 Entry floor.** The reference
  says an SQL-92 Entry-level driver "will always return"
  `SQL_GB_GROUP_BY_EQUALS_SELECT` (1), while the host reports
  `SQL_GB_NO_RELATION` (3) so a DirectQuery client can fold grouping without
  the select-list constraint. The host also reports
  `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY`. This is a deliberate,
  architect-approved deviation for folding; if it is retained it belongs in
  `docs/archive/deferred.md` (the architect files it), and the spec records the
  tension rather than claiming strict Entry grouping. No capture or replay
  assertion depends on the value.
- **`SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` and the dynamic SQL-92
  tension (effective with Slice 1 (ADR 0027)).** The reference says an SQL-92
  conformant driver (any level) never returns `SQL_TC_NONE` for
  `SQL_TXN_CAPABLE`; the host constant `SQL_SQL_CONFORMANCE` stays
  `SQL_SC_SQL92_ENTRY` (C4-2/H2 owns the conformance claim). The phase-4
  capability slice left `SQL_TXN_CAPABLE` (46),
  `SQL_TXN_ISOLATION_OPTION` (72), `SQL_SUBQUERIES` (95), and `SQL_UNION`
  (96) at the defined-inapplicable default 0. With the ADR 0027 path,
  `SQL_TXN_CAPABLE` can be 0-4 when a sidecar advertises
  `HelloResponse.supports_txn_capable = true`, while the companion InfoTypes
  `SQL_TXN_ISOLATION_OPTION` (72), `SQL_SUBQUERIES` (95), and `SQL_UNION`
  (96) stay at 0 until the H2 transaction-policy ADR decides, and the fallback
  (no advertised bit) stays `SQL_TC_NONE` (0). **Effective with Slice 1
  (ADR 0031),** `SQL_SUBQUERIES` (95) and `SQL_UNION` (96) become advertisable
  and may be non-zero when a sidecar advertises; the host built-in defaults
  stay 0 and `SQL_TXN_ISOLATION_OPTION` (72) stays at 0 until the H2
  transaction-policy ADR decides; the H2 ADR still owns the conformance claim.
  The reference says an SQL-92 Entry level-conformant driver always returns all
  `SQL_SQ_*` bits set for `SQL_SUBQUERIES` and both `SQL_U_UNION`/
  `SQL_U_UNION_ALL` bits set for `SQL_UNION`; the host's fixed
  `SQL_SQL_CONFORMANCE = SQL_SC_SQL92_ENTRY` while its built-in defaults for
  95/96 are 0 is a tension the H2 ADR owns. A sidecar advertising 95/96 should
  advertise the full Entry bitmask when its backend supports them, or omit the
  id; the host does not validate the bits. The H2 transaction-policy ADR
  owns the final transaction capability shape and may redefine, extend, or
  reserve `supports_txn_capable` (ADR 0017 precedent) with no second
  independent gate. `SQL_SQL_CONFORMANCE`, `SQLEndTran`,
  `SQL_ATTR_AUTOCOMMIT`, and `SQL_ATTR_TXN_ISOLATION` are unchanged by
  ADR 0027. Recorded here rather than silently claiming full Entry behavior.
- **Host-owned pre-connect answer extends to 89/95/96 (effective with Slice 1
  (ADR 0031)).** The reference's `08003` row requires an open connection for
  every InfoType except `SQL_ODBC_VER`; the host's existing documented
  deviation answers host-owned values on an allocated-but-never-connected DBC
  (the Windows DM probe path). Effective with Slice 1 (ADR 0031),
  `SQL_KEYWORDS` (89), `SQL_SUBQUERIES` (95), and `SQL_UNION` (96) join the
  host-owned set and inherit that pre-connect answer; after a later disconnect
  they are `08003`, like the other host-owned values. Recorded here rather
  than silently claiming strict reference behavior.
- **`SQL_KEYWORDS` 8192-byte cap is driver-defined (effective with Slice 1
  (ADR 0031)).** The reference states no maximum length for `SQL_KEYWORDS`;
  the 8192 UTF-8 byte cap is a host validation bound for the wire
  advertisement (the ODBCINST override payload has no new cap). A longer
  advertised text is malformed-as-absent and the host built-in default empty
  string applies. The reference's default-value table gives character string
  (not `"Y"`/`"N"`) the empty string, which is the host built-in default for
  89.
- **`SQL_KEYWORDS` is data-source-attributed (effective with Slice 1
  (ADR 0031)).** The reference defines it as "all data source-specific
  keywords"; the sidecar advertises it only when the keyword list holds for
  every connection the environment serves, and a multi-data-source sidecar
  omits it (the host built-in default empty string applies). The host does not
  parse or validate the comma-separated list.
- **Usage bits are conservative below the reference's Entry floor.**
  `SQL_CATALOG_USAGE` and `SQL_SCHEMA_USAGE` report 5
  (`SQL_CU_DML_STATEMENTS | SQL_CU_TABLE_DEFINITION`) where the reference's
  SQL-92 Entry floor also names `SQL_SU_PRIVILEGE_DEFINITION` (16). The ANSI
  sidecar contract does not exercise `GRANT`/`REVOKE`, so advertising the bit
  would be unproven. This under-reports a capability rather than claiming one
  the sidecar rejects; record it as a known conservative choice.
- **Capability bit values are derived from the ODBC headers, not fetched.**
  An external fetch of the MinGW `sqlext.h` was denied in this environment, so
  the `SQL_CVT_*`/`SQL_OJ_*`/`SQL_SRJO_*`/`SQL_SVE_*`/`SQL_FN_*`/`SQL_SC_*`/
  `SQL_OIC_*`/`SQL_CL_*` constants are the stable public header values
  (cross-checked against the reference's prose). The coder should confirm them
  against the local Windows SDK headers while implementing; a mismatch is a
  constant correction, not a behavior change.
- **`SQL_CL_START` is a value, not an InfoType.** The reference defines
  `SQL_CL_START`/`SQL_CL_END` as the `SQLUSMALLINT` answers of
  `SQL_CATALOG_LOCATION`, not as information types; the capture scenario is
  `get_info_catalog_location` (host 1 = `SQL_CL_START`) and there is no
  `get_info_cl_start` scenario.
- **Duplicate InfoType 50 capture.** `get_info_default_string_functions` and
  `get_info_string_functions` both capture InfoType 50; the first predates this
  slice and is retained because the baseline merge cannot drop a record. The
  golden list contains both names. `get_info_default_string_functions` now
  records the capability value, not the old default, in the capture column.
- **`SQL_CATALOG_TERM`/`SQL_SCHEMA_TERM` differ from the capture.**
  SQL Server calls the catalog a "database" and the schema an "owner"; the host
  uses the ODBC-standard terms `"catalog"` and `"schema"`. The reference leaves
  the term driver-defined, so this is not a deviation.
- **The W conversion InfoTypes are a reference-page gap, not a deviation.**
  A 2026-12-15 Power BI ODBC DM trace showed `SQLGetInfoW` returning `HY096`
  for InfoTypes 122, 125, and 126 (12 times each) because `defined_format`
  omitted them, while InfoType 180 legitimately returned `HY096`. The ODBC 3.0
  header block defines 122 (`SQL_CONVERT_WCHAR`), 125
  (`SQL_CONVERT_WLONGVARCHAR`), and 126 (`SQL_CONVERT_WVARCHAR`) as
  `SQLUINTEGER` bitmasks; the Learn "Information Types" table and its
  "Conversion Information" prose omit them. The host follows the
  header/reference definition: `SQL_SUCCESS`, `SQLUINTEGER` at the character
  source's capability mask (`0xE3F3FF` = 14939135), `StringLengthPtr` 4. This
  fixture adds a capture scenario for each (`get_info_convert_wchar`,
  `get_info_convert_wlongvarchar`, `get_info_convert_wvarchar`); the values
  stay host-designed capability defaults.
- **Audited version cells.** The reference page's merged `SQL_CONVERT_*` row
  is labeled 1.0, but its own `SQL_CVT_*` labels make
  `SQL_CONVERT_INTERVAL_DAY_TIME` 123 and `SQL_CONVERT_INTERVAL_YEAR_MONTH`
  124 ODBC 3.0 and `SQL_CONVERT_GUID` 173 ODBC 3.5; the header block agrees.
  The table now records 3.0/3.0/3.5. The page also describes
  `SQL_POS_OPERATIONS` 79 as an `SQLINTEGER` bitmask; the default is still a
  4-byte zero, so the host keeps `InfoFormat::Integer` and only the table
  label changes.
- **Audit result.** The 110-173 re-check found no omission; 122, 125, and 126
  are already defined from #682 and none of the 181 catalog rows is
  misclassified. Catalog size 181, matching the test count. InfoType 180 stays
  outside the catalog and answers `HY096`.
- **Per-driver `SqlGetInfo.*` overrides have no SQL Server capture.** This is
  host-local configuration; the reference page describes no configuration
  override, so validation and fallback are explicitly driver-defined and frozen
  in "Per-driver ODBCINST override" above. There is no scenario, no
  `PENDING_REPLAY` change, and no baseline edit in Slice 0. The sidecar hello
  capability advertisement is no longer deferred: ADR 0028 defines the contract,
  effective with Slice 1 (ADR 0028), in "Hello capability advertisement
  (effective with Slice 1 (ADR 0028))" above. It extends ADR 0027 decision 1:
  it reuses `supports_txn_capable = 19`, adds no second independent gate for
  `SQL_TXN_CAPABLE`, exercises ADR 0027's delegated scope decision for
  environment-wide values, carries no connection-scoped data-source values in
  `hello`, and is limited to environment-wide values. Slice 0 (ADR 0028) adds
  no scenario, capture, or `test-data/expected` change. Effective with Slice 1
  (ADR 0031), the three new ids (`SQL_KEYWORDS` 89, `SQL_SUBQUERIES` 95,
  `SQL_UNION` 96) are also host/sidecar contract values with no SQL Server
  capture; Slice 0 adds no scenario, capture, or `test-data/expected` change.
- **`SQL_USER_NAME` fallback is a documented deviation (effective with Slice 1
  (ADR 0037)).** The reference defines `SQL_USER_NAME` as the database user
  for the connection. When a connected sidecar does not advertise
  `HelloResponse.supports_user_name = true`, the host returns the reference's
  inapplicable-default empty string and sends no request; a sidecar that knows
  the database user must advertise the bit and answer `get_info` InfoType 47.
  The fallback is recorded in `docs/archive/deferred/open.md`
  (`DEF-2026-12-22-sql-user-name-empty-fallback`). No SQL Server baseline
  scenario is added because a capture would record the capture login, not a
  portable expectation; the host unit and SDK conformance tests pin both
  paths.
