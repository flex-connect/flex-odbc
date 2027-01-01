# Type binding conformance (phase-10)

Five host-owned conformance fixes in one change set, from
`docs/audits/compliance/agreed-findings.md` C4-17 (B4), C4-18 (F1), C4-19 (F2),
C4-22 (F5), and C4-23 (F6):

1. **F1 (Critical)** — accept `SQL_C_LONG` (4), `SQL_C_SHORT` (5), and
   `SQL_C_TINYINT` (-6) as output C targets in `SQLGetData`, `SQLBindCol`
   (including column 0), and the ARD concise-type setter.
2. **F5 (Medium)** — report ODBC 2.x datetime SQL types (9/10/11) under
   `SQL_OV_ODBC2`, keep both datetime type families in `SQLGetTypeInfo`, and
   report binary precision for approximate numerics under ODBC 2.x.
3. **F6 (Medium)** — ANSI type names and a complete basic-type fallback table,
   valid enumerated `SQLGetInfo` values consistent with the advertised SQL-92
   Entry conformance, and an ODBCINST.INI override that reaches defaulted
   InfoTypes.
4. **B4 + F2 (Medium)** — separate indicator and octet-length buffers, ARD
   record bindings written through `SQLSetDescRec`/`SQLSetDescField`, and the
   APD `SQL_DESC_ARRAY_SIZE` gate: an effective array size above one with a
   bound parameter is `HYC00` before any request against a sidecar without
   `HelloResponse.supports_parameter_arrays`, and executes as a parameter
   array with the capability (ADR 0029; see
   `docs/test-specs/phase-3/sql-bind-parameter.md`).
5. **`SQL_ARD_TYPE` / `SQL_APD_TYPE`** — the descriptor-driven pseudo C types
   for `SQLGetData` and `SQLBindParameter`.

There are **no new SQL Server baseline scenarios** for this task. Every
behavior here is host-defined (the C-type gate, the ODBC-version type mapping,
the host fallback type table, the `SQLGetInfo` capability defaults, descriptor
bookkeeping, and the capability-gated APD array path from ADR 0029). The
sidecar-backed catalog functions only carry the sidecar's value through the
host mapping, which is what the scenarios below pin. `test-data/expected/*`,
`tools/sqlserver-baseline/`, and `REQUIRED_SCENARIOS` are unchanged, and no
capture is the oracle for any expectation in this spec.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/c-data-types-in-odbc?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdata-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribeparam-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolumns-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgettypeinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprocedurecolumns-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlstatistics-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlspecialcolumns-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size?view=sql-server-ver17

The brief's "Datetime Data Type Changes" URL
(`.../appendixes/datetime-data-type-changes?view=sql-server-ver17`) returns
HTTP 404. The same rule is stated verbatim on `SQLDescribeCol` and
`SQLDescribeParam` (quoted in the digest below), and the ODBC 3.x column-size
values are on the Column Size appendix page. Those pages are the authority.

`SQL_ARD_TYPE` (-99) and `SQL_APD_TYPE` (-100) are the Windows SDK values in
`sql.h`; the reference pages use the names. `SQLGetData` defines the
`SQL_ARD_TYPE`/`SQL_APD_TYPE` behavior (verbatim below).

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### C Data Types — footnote [j]

> `_SQL_C_SHORT, SQL_C_LONG, and SQL_C_TINYINT` have been replaced in ODBC by
> signed and unsigned types: `SQL_C_SSHORT` and `SQL_C_USHORT`,
> `SQL_C_SLONG` and `SQL_C_ULONG`, and `SQL_C_STINYINT` and `SQL_C_UTINYINT`.
> An ODBC 3.x driver that should work with ODBC 2.x applications should
> support `SQL_C_SHORT`, `SQL_C_LONG`, and `SQL_C_TINYINT`, because when they
> are called, the Driver Manager passes them through to the driver.

### SQLGetData — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_NO_DATA, SQL_STILL_EXECUTING,
SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLGetData — TargetType (SQL_ARD_TYPE / SQL_APD_TYPE)

> If *TargetType* is SQL_ARD_TYPE, the driver uses the type identifier
> specified in the SQL_DESC_CONCISE_TYPE field of the ARD. If *TargetType* is
> SQL_APD_TYPE, **SQLGetData** will use the same C data type that was specified
> in **SQLBindParameter**. Otherwise, the C data type specified in
> **SQLGetData** overrides the C data type specified in **SQLBindParameter**.
> If it is SQL_C_DEFAULT, the driver selects the default C data type based on
> the SQL data type of the source.

### SQLGetData — SQLSTATE rows

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | ... (DM) The *TargetType* argument was SQL_ARD_TYPE, and the *Col_or_Param_Num* descriptor record in the ARD failed the consistency check. (DM) The *TargetType* argument was SQL_ARD_TYPE, and the value in the SQL_DESC_COUNT field of the ARD was less than the *Col_or_Param_Num* argument. |
| HY003 | Program type out of range | (DM) The argument *TargetType* was not a valid data type, SQL_C_DEFAULT, SQL_ARD_TYPE (in case of retrieving column data), or SQL_APD_TYPE (in case of retrieving parameter data). (DM) The argument *Col_or_Param_Num* was 0, and the argument *TargetType* was not SQL_C_BOOKMARK for a fixed-length bookmark or SQL_C_VARBOOKMARK for a variable-length bookmark. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. The value specified for argument *BufferLength* was less than 4, the *Col_or_Param_Num* argument was set to 0, and the driver was an ODBC 2.x driver. |

### SQLBindCol — Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### SQLBindCol — SQLSTATE rows

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07009 | Invalid descriptor index | The value specified for the argument *ColumnNumber* exceeded the maximum number of columns in the result set. |
| HY003 | Invalid application buffer type | The argument *TargetType* was neither a valid data type nor SQL_C_DEFAULT. |
| HY090 | Invalid string or buffer length | (DM) The value specified for the argument *BufferLength* was less than 0. (DM) The driver was an ODBC 2.x driver, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the *TargetType* argument and the driver-specific SQL data type of the corresponding column. The argument *ColumnNumber* was 0 and the driver does not support bookmarks. ... |

### SQLBindCol — StrLen_or_IndPtr

> If the indicator buffer and the length buffer are separate buffers, the
> indicator buffer can return only SQL_NULL_DATA, whereas the length buffer can
> return all other values.

### SQLBindCol — Argument Mappings

> Sets the SQL_DESC_INDICATOR_PTR field to the value of *StrLen_or_IndPtr*.
> ... Sets the SQL_DESC_OCTET_LENGTH_PTR field to the value of
> *StrLen_or_IndPtr*.

### SQLSetDescField — applicable SQLSTATE rows

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY021 | Inconsistent descriptor information | The SQL_DESC_TYPE and SQL_DESC_DATETIME_INTERVAL_CODE fields do not form a valid ODBC SQL type or a valid driver-specific SQL type (for IPDs) or a valid ODBC C type (for APDs or ARDs). Descriptor information checked during a consistency check was not consistent. (See "Consistency Check" in **SQLSetDescRec**.) |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and *BufferLength* was less than zero but was not equal to SQL_NTS. ... |

> A consistency check is performed by the driver automatically whenever an
> application passes in a value for the SQL_DESC_DATA_PTR field of the ARD,
> APD, or IPD. If any of the fields is inconsistent with other fields,
> **SQLSetDescField** will return SQLSTATE HY021 (Inconsistent descriptor
> information).

### SQLSetStmtAttr — SQL_ATTR_PARAMSET_SIZE

> An SQLULEN value that specifies the number of values for each parameter. If
> SQL_ATTR_PARAMSET_SIZE is greater than 1, SQL_DESC_DATA_PTR,
> SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR of the APD point to
> arrays. The cardinality of each array is equal to the value of this field.
> This attribute is ignored when there is no bound parameter. ... Setting this
> statement attribute sets the SQL_DESC_ARRAY_SIZE field in the APD header.

### SQLSetStmtAttr — Returns and applicable SQLSTATE rows

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01S02 | Option value changed | The driver did not support the value specified in *ValuePtr*, or the value specified in *ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (**SQLGetStmtAttr** can be called to determine the temporarily substituted value.) ... |
| HYC00 | Optional feature not implemented | The value specified for the argument *Attribute* was a valid ODBC statement attribute for the version of ODBC supported by the driver but was not supported by the driver. ... |

### SQLDescribeCol — DataTypePtr

> In ODBC 3.*x*, SQL_TYPE_DATE, SQL_TYPE_TIME, or SQL_TYPE_TIMESTAMP is
> returned in *\*DataTypePtr* for date, time, or timestamp data, respectively;
> in ODBC 2.*x*, SQL_DATE, SQL_TIME, or SQL_TIMESTAMP is returned. The Driver
> Manager performs the required mappings when an ODBC 2.*x* application is
> working with an ODBC 3.*x* driver or when an ODBC 3.*x* application is
> working with an ODBC 2.*x* driver.

### SQLDescribeParam — DataTypePtr

> In ODBC 3.*x*, SQL_TYPE_DATE, SQL_TYPE_TIME, or SQL_TYPE_TIMESTAMP will be
> returned in *\*DataTypePtr* for date, time, or timestamp data, respectively;
> in ODBC 2.*x*, SQL_DATE, SQL_TIME, or SQL_TIMESTAMP will be returned. The
> Driver Manager performs the required mappings when an ODBC 2.*x* application
> is working with an ODBC 3.*x* driver or when an ODBC 3.*x* application is
> working with an ODBC 2.*x* driver.

### SQLColumns — DATA_TYPE and SQL_DATA_TYPE rows

> **DATA_TYPE (ODBC 2.0)** ... For datetime and interval data types, this
> column returns the concise data types (for example, SQL_TYPE_TIME or
> SQL_INTERVAL_YEAR_TO_MONTH).

> **SQL_DATA_TYPE (ODBC 3.0)** ... This column is the same as the DATA_TYPE
> column, except for datetime and interval data types. For datetime and
> interval data types, the SQL_DATA_TYPE field in the result set will return
> SQL_INTERVAL or SQL_DATETIME, and the SQL_DATETIME_SUB field will return the
> subcode for the specific interval or datetime data type.

### SQLProcedureColumns — DATA_TYPE, COLUMN_SIZE, SQL_DATA_TYPE

> **DATA_TYPE (ODBC 2.0)** ... For datetime and interval data types, this
> column returns the concise data types (for example, SQL_TYPE_TIME or
> SQL_INTERVAL_YEAR_TO_MONTH).

> **COLUMN_SIZE (ODBC 2.0)** ... The column size of the procedure column on the
> data source. ... For more information concerning precision, see [Column
> Size...].

> **SQL_DATA_TYPE (ODBC 3.0)** ... For datetime and interval data types, the
> SQL_DATA_TYPE field in the result set will return SQL_INTERVAL or
> SQL_DATETIME, and the SQL_DATETIME_SUB field will return the subcode for the
> specific interval or datetime data type.

### SQLSpecialColumns — DATA_TYPE and COLUMN_SIZE

> **DATA_TYPE (ODBC 1.0)** ... SQL data type. This can be an ODBC SQL data type
> or a driver-specific SQL data type.

> **COLUMN_SIZE (ODBC 1.0)** ... The size of the column on the data source.
> For more information concerning column size, see [Column Size...].

### SQLGetTypeInfo — result set

> The following table lists the columns in the result set. Additional columns
> beyond column 19 (INTERVAL_PRECISION) can be defined by the driver.

`TYPE_NAME`, `DATA_TYPE`, `COLUMN_SIZE`, `LITERAL_PREFIX`, `LITERAL_SUFFIX`,
`CREATE_PARAMS`, `NULLABLE`, `CASE_SENSITIVE`, `SEARCHABLE`,
`UNSIGNED_ATTRIBUTE`, `FIXED_PREC_SCALE`, `AUTO_UNIQUE_VALUE`,
`LOCAL_TYPE_NAME`, `MINIMUM_SCALE`, `MAXIMUM_SCALE`, `SQL_DATA_TYPE`,
`SQL_DATETIME_SUB`, `NUM_PREC_RADIX`, `INTERVAL_PRECISION`.

### SQLGetInfo — Returns and applicable SQLSTATE rows

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01004 | String data, right truncated | The buffer **InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. ... |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |

### SQLGetInfo — InfoType rows

| Information Type | ODBC Version | Description |
| --- | --- | --- |
| SQL_AGGREGATE_FUNCTIONS | 3.0 | An SQLUINTEGER bitmask enumerating support for aggregation functions: SQL_AF_ALL SQL_AF_AVG SQL_AF_COUNT SQL_AF_DISTINCT SQL_AF_MAX SQL_AF_MIN SQL_AF_SUM A SQL-92 Entry level-conformant driver will always return all of these options as supported. |
| SQL_CORRELATION_NAME | 1.0 | An SQLUSMALLINT value that indicates whether table correlation names are supported: SQL_CN_NONE = Correlation names are not supported. SQL_CN_DIFFERENT = Correlation names are supported but must differ from the names of the tables they represent. SQL_CN_ANY = Correlation names are supported and can be any valid user-defined name. A SQL-92 Entry level-conformant driver will always return SQL_CN_ANY. |
| SQL_IDENTIFIER_CASE | 1.0 | An SQLUSMALLINT value as follows: SQL_IC_UPPER = ... SQL_IC_LOWER = ... SQL_IC_SENSITIVE = Identifiers in SQL are case sensitive and are stored in mixed case in system catalog. SQL_IC_MIXED = Identifiers in SQL are not case-sensitive and are stored in mixed case in system catalog. Because identifiers in SQL-92 are never case-sensitive, a driver that conforms strictly to SQL-92 (any level) will never return the SQL_IC_SENSITIVE option as supported. |
| SQL_QUOTED_IDENTIFIER_CASE | 2.0 | An SQLUSMALLINT value as follows: SQL_IC_UPPER = ... SQL_IC_LOWER = ... SQL_IC_SENSITIVE = Quoted identifiers in SQL are case sensitive and are stored in mixed case in the system catalog. (In a SQL-92-compliant database, quoted identifiers are always case-sensitive.) SQL_IC_MIXED = ... A SQL-92 Entry level-conformant driver will always return SQL_IC_SENSITIVE. |
| SQL_MULT_RESULT_SETS | 1.0 | A character string: "Y" if the data source supports multiple result sets, "N" if it does not. |
| SQL_SEARCH_PATTERN_ESCAPE | 1.0 | A character string specifying what the driver supports as an escape character that allows the use of the pattern match metacharacters underscore (_) and percent sign (%) as valid characters in search patterns. ... If this string is empty, the driver does not support a search-pattern escape character. |
| SQL_MAX_STATEMENT_LEN | 2.0 | An SQLUINTEGER value that specifies the maximum length (number of characters, including white space) of a SQL statement. If there is no maximum length or the length is unknown, this value is set to zero. |
| SQL_SQL92_PREDICATES | 3.0 | An SQLUINTEGER bitmask enumerating the predicates supported in a SELECT statement, as defined in SQL-92. ... SQL_SP_BETWEEN (Entry level) SQL_SP_COMPARISON (Entry level) SQL_SP_EXISTS (Entry level) SQL_SP_IN (Entry level) SQL_SP_ISNOTNULL (Entry level) SQL_SP_ISNULL (Entry level) SQL_SP_LIKE (Entry level) SQL_SP_MATCH_FULL (Full level) SQL_SP_MATCH_PARTIAL (Full level) SQL_SP_MATCH_UNIQUE_FULL (Full level) SQL_SP_MATCH_UNIQUE_PARTIAL (Full level) SQL_SP_OVERLAPS (FIPS Transitional level) SQL_SP_QUANTIFIED_COMPARISON (Entry level) SQL_SP_UNIQUE (Entry level) |

> Applications should determine the general level of supported grammar from
> the SQL_SQL_CONFORMANCE information type and use the other information types
> to determine variations from the stated standards compliance level.

### Column Size appendix — approximate numeric

For approximate numeric types, the ODBC 2.x `COLUMN_SIZE` is the binary
precision (SQL_REAL 24, SQL_FLOAT/SQL_DOUBLE 53). In ODBC 3.x the decimal
precision is 7 for SQL_REAL and 15 for SQL_FLOAT/SQL_DOUBLE. A driver that
reports `NUM_PREC_RADIX` = 2 declares the binary form, which is the pinned
choice below (it satisfies the ODBC 2.x rule and matches the existing
`SQL_DOUBLE` row).

## Part 1 — F1: SQL_C_LONG / SQL_C_SHORT / SQL_C_TINYINT on output

Normalize the three ODBC 2.x signed C identifiers to the 3.x signed layouts
before every output gate, and keep the application's value in the descriptor.

| # | Scenario | Expectation |
| --- | --- | --- |
| 1.1 | `SQLGetData(col 1, SQL_C_LONG 4)` on `SQL_INTEGER` | `SQL_SUCCESS`; 4-byte LE `1`; indicator 4 |
| 1.2 | `SQLGetData(col 1, SQL_C_SHORT 5)` | `SQL_SUCCESS`; 2-byte LE `1`; indicator 2 |
| 1.3 | `SQLGetData(col 1, SQL_C_TINYINT -6)` | `SQL_SUCCESS`; 1 byte `1`; indicator 1 |
| 1.4 | `SQLBindCol(col 1, SQL_C_LONG 4)` then fetch | `SQL_SUCCESS`; buffer `1i32`; indicator 4; ARD `SQL_DESC_CONCISE_TYPE` reads back **4** |
| 1.5 | `SQLBindCol(col 1, SQL_C_SHORT 5)` then fetch | `SQL_SUCCESS`; buffer `1i16`; indicator 2; concise type **5** |
| 1.6 | `SQLBindCol(col 1, SQL_C_TINYINT -6)` then fetch | `SQL_SUCCESS`; buffer `1i8`; indicator 1; concise type **-6** |
| 1.7 | `SQLSetDescField(ARD, 1, SQL_DESC_CONCISE_TYPE, 4)` | `SQL_SUCCESS`; reads back 4 |
| 1.8 | Same for 5 and -6 | `SQL_SUCCESS`; reads back 5 / -6 |
| 1.9 | `SQLGetData(col 1, SQL_ARD_TYPE -99)` after 1.7 | `SQL_SUCCESS`; 4-byte LE `1` (the normalized layout) |
| 1.10 | `SQLBindCol(col 0, SQL_C_LONG)` with bookmarks off | `SQL_ERROR`/`07009` (unchanged; the mock does not enable bookmarks) |
| 1.11 | Unknown target `9999` in `SQLGetData` / `SQLBindCol` | `SQL_ERROR`/`HY003` (the `SQLGetData` sentinel moves from 4 to 9999) |

The parameter input path is unchanged: `is_known_parameter_c_type` already
accepts 4/5/-6.

## Part 2 — F5: ODBC 2.x datetime types and binary precision

One host mapping `sql_type_for_app(env, t)`: 91→9, 92→10, 93→11 under
`SQL_OV_ODBC2`, identity under `SQL_OV_ODBC3`.

| # | Scenario | Expectation |
| --- | --- | --- |
| 2.1 | ODBC2 `SQLDescribeCol` of `customers.created_at` (wire 93) | data type **11**, size 23, digits 3 |
| 2.2 | ODBC3 `SQLDescribeCol` of the same column | data type **93** (unchanged) |
| 2.3 | ODBC2 `SQLColAttribute(SQL_DESC_CONCISE_TYPE)` of `created_at` | **11** |
| 2.4 | ODBC3 `SQLColAttribute(SQL_DESC_CONCISE_TYPE)` | **93** (unchanged) |

`SQL_DESC_TYPE_NAME` remains the data-source name `datetime` (length 8) in
both versions; only the concise type is version-mapped.
| 2.5 | ODBC2 `SQLColumns` `created_at` / `order_ts` DATA_TYPE | **11**; SQL_DATA_TYPE stays **9**; SQL_DATETIME_SUB stays **3** |
| 2.6 | ODBC3 `SQLColumns` DATA_TYPE | **93** (unchanged) |
| 2.7 | `SQLGetTypeInfo(SQL_ALL_TYPES)` under ODBC2 and ODBC3 — **fallback-only** | 18 rows including **9, 10, 11** and **91, 92, 93** |
| 2.8 | `SQLGetTypeInfo(9)` / `(10)` / `(11)` — **fallback-only** | one row each (previously zero rows) |
| 2.9 | ODBC2 `SQLColumns` approximate-numeric COLUMN_SIZE | `rating` (DOUBLE) **53**; binary precision |
| 2.10 | ODBC2 `SQLGetTypeInfo` REAL / DOUBLE COLUMN_SIZE — **fallback-only** | **24** / **53**, `NUM_PREC_RADIX` 2 |
| 2.11 | ODBC2 `SQLDescribeParam` of a datetime wire type | **11** — not reachable through the mock (it reports VARCHAR); coder unit test in `sdk/` |
| 2.12 | ODBC2 `SQLProcedureColumns` / `SQLSpecialColumns` approximate-numeric COLUMN_SIZE | binary precision — not reachable through the mock (its rows are INTEGER); coder unit test in `sdk/` |
| 2.13 | ODBC3 `SQLColumns` approximate-numeric COLUMN_SIZE | the sidecar's value **passes through unchanged** (the binary mapping is ODBC2-only) — not reachable through the mock (its DOUBLE `COLUMN_SIZE` is already 53, so pass-through and mapping agree); coder unit test in `sdk/` |

The approximate-numeric `COLUMN_SIZE` mapping is a catalog-install step under
`SQL_OV_ODBC2` only: an ODBC 3.x application receives the sidecar's
`COLUMN_SIZE` byte for byte. The mock's DOUBLE column reports 53, so a
distinguishing ODBC3 case is a coder unit test (`map_catalog_page` with an
ODBC3 environment and a non-53 DOUBLE size stays that value).

**ADR 0026 amendment (fallback-only).** Scenarios 2.7, 2.8, and 2.10 describe
the host-local fallback table (`SQLGetTypeInfo` with the sidecar capability
withheld, `MOCK_SIDECAR_TYPE_INFO=0`). On the sidecar-backed path
(`HelloResponse.supports_type_info` true, the mock default) the backend owns
the version-family table and the ODBC 2.x approximate-numeric `COLUMN_SIZE`
(24/53), and the host does not remap type-info rows: the backend reports one
datetime family per effective ODBC version (ODBC 3.x 91/92/93, ODBC 2.x
9/10/11) and the phase-4 parity invariant is one-directional (every
`SQLColumns` `TYPE_NAME` resolves to a `SQLGetTypeInfo` row with `SEARCHABLE`
2 or 3, and the `DATA_TYPE` families agree for the effective ODBC version).
The sidecar-backed counterparts are listed in the ADR 0026 Slice 1 test plan
in `docs/test-specs/phase-4/sql-get-type-info.md`.

`SQLStatistics` has no DATA_TYPE/COLUMN_SIZE column in its 13-column result,
so no change is testable there; the mapping is applied at catalog install for
the functions that do.

## Part 3 — F6: type names, capability values, and the override

The host fallback table is 18 rows in `DATA_TYPE` order:
`-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11, 12, 91, 92, 93`.

| # | Scenario | Expectation |
| --- | --- | --- |
| 3.1 | `SQLGetTypeInfo(SQL_ALL_TYPES)` row count and names | 18 rows; names `wvarchar, wchar, bit, bigint, varbinary, char, decimal, integer, smallint, real, double precision, date, time, timestamp, varchar, date, time, timestamp` |
| 3.2 | `SQL_WVARCHAR` row | name **wvarchar**, no `N'` literal prefix; prefix `'`, suffix `'`, size 4000 |
| 3.3 | `SQL_WCHAR` row | name **wchar**, size 4000 |
| 3.4 | `SQL_CHAR` / `SQL_VARCHAR` rows | size 8000, prefix/suffix `'`, `CREATE_PARAMS length`, `SEARCHABLE` 3 |
| 3.5 | `SQL_VARBINARY` row | name **varbinary**, size 8000, prefix `X'`, suffix `'` |
| 3.6 | `SQL_BIT` / `SQL_DECIMAL` / `SQL_INTEGER` / `SQL_SMALLINT` / `SQL_BIGINT` | the pinned table below |
| 3.7 | `SQL_REAL` / `SQL_DOUBLE` rows | size 24 / 53, `NUM_PREC_RADIX` 2, `UNSIGNED_ATTRIBUTE` and `AUTO_UNIQUE_VALUE` NULL (see 3.23) |
| 3.8 | `SQL_TYPE_DATE` / `SQL_TIME` / `SQL_TIMESTAMP` rows | SQL_DATA_TYPE 9 with SQL_DATETIME_SUB 1 / 2 / 3 |
| 3.9 | `SQL_DATE` / `SQL_TIME` / `SQL_TIMESTAMP` rows | identical to 3.8 but DATA_TYPE 9 / 10 / 11 |
| 3.10 | Every `SQLColumns` TYPE_NAME resolves to a `SQLGetTypeInfo` name | the sample's name set is a **subset** of the host catalog (14 sample columns, 7 distinct names; the host catalog has 15 distinct names), not equality; the mock's data-source WVARCHAR name must also become **wvarchar** (`test-harness/src/bin/mock_sidecar.rs`, `type_name(SQL_WVARCHAR)`); the SQLColumns golden scenarios match only `return`, not `result`, so the golden suite is unaffected |
| 3.11 | `SQLGetInfo(SQL_AGGREGATE_FUNCTIONS)` | 4 bytes, **127** (`SQL_AF_ALL`: AVG 1, COUNT 2, MAX 4, MIN 8, SUM 16, DISTINCT 32, ALL 64 = `0x7F`; a SQL-92 Entry driver supports all listed options) |
| 3.12 | `SQLGetInfo(SQL_CORRELATION_NAME)` | 2 bytes, **2** (`SQL_CN_ANY`) |
| 3.13 | `SQLGetInfo(SQL_IDENTIFIER_CASE)` | 2 bytes, **4** (`SQL_IC_MIXED`) |
| 3.14 | `SQLGetInfo(SQL_QUOTED_IDENTIFIER_CASE)` | 2 bytes, **3** (`SQL_IC_SENSITIVE`) |
| 3.15 | `SQLGetInfo(SQL_MULT_RESULT_SETS)` | `"Y"`, length 1 |
| 3.16 | `SQLGetInfo(SQL_SEARCH_PATTERN_ESCAPE)` | `"\"`, length 1 |
| 3.17 | `SQLGetInfo(SQL_MAX_STATEMENT_LEN)` (ANSI) | 4 bytes, **33,521,664** (`MAX_STATEMENT_UNITS`) — one driver-wide character count, the encoding-independent maximum |
| 3.18 | `SQLGetInfoW(SQL_MAX_STATEMENT_LEN)` | **33,521,664**, the same driver-wide value (no width-specific plumbing); coder unit test, the harness has no wide `get_info` helper |
| 3.19 | `SQLGetInfo(SQL_SQL92_PREDICATES)` | 4 bytes, **16,135** (`0x3F07`: the nine Entry-level bits) |
| 3.20 | `SqlGetInfo.SQL_AGGREGATE_FUNCTIONS=7` on the driver key, never connected | 7, not 127 — the override is consulted before the built-in default; coder ABI test in `sdk/abi-tests` |
| 3.21 | `SqlGetInfo.SQL_MULT_RESULT_SETS` override | decoded at the YesNo format; `Y`/`N` only |
| 3.22 | An override name outside `INFO_OVERRIDE_NAMES` | silently ignored; the built-in value remains |
| 3.23 | `SQL_DOUBLE` row `UNSIGNED_ATTRIBUTE` / `AUTO_UNIQUE_VALUE` | **NULL / NULL**, moved from 0 / 0: approximate numeric is neither unsigned nor auto-unique, and the reference says NULL when the information does not apply; the new `SQL_REAL` row matches |

The `SQL_DOUBLE` row's two flags move from 0 to NULL as an explicit F6
metadata correction, not a silent table edit; the expected-outcomes table below
already shows NULL for both, on `SQL_REAL` as well.

The SQL-92 Entry bits are `EXISTS 0x1 | ISNOTNULL 0x2 | ISNULL 0x4 |
UNIQUE 0x100 | LIKE 0x200 | IN 0x400 | BETWEEN 0x800 | COMPARISON 0x1000 |
QUANTIFIED_COMPARISON 0x2000 = 0x3F07`.

Existing assertions that pin the old seven-row catalog or the SQL Server
`nvarchar` spelling are updated in `statement_columns`, `statement_bookmarks`,
and `statement_static_cursor` (their expected names and catalog row positions
move to the 18-row table). Under ADR 0026 these host-table assertions run with
the capability withheld (`MOCK_SIDECAR_TYPE_INFO=0`); the sidecar-backed
counterparts install the backend's rows and are listed in the phase-4 ADR
0026 Slice 1 test plan.

**Implementation fallout (deliberate):** publishing `wvarchar` from
`SQLGetTypeInfo` breaks the `SQLColumns`/`SQLGetTypeInfo` parity test unless the
mock's data-source name changes too, so the coder changes
`test-harness/src/bin/mock_sidecar.rs` `type_name(SQL_WVARCHAR)` from
`"nvarchar"` to `"wvarchar"`. The SQLColumns golden scenarios match only
`return`, not `result`, so the golden suite is unaffected; the reviewer should
expect this mock change as part of the slice.

`SQL_TXN_CAPABLE` is unchanged. ADR 0026 (Slice 1) later adds the
capability-gated `get_type_info` request; Part 3's host-table scenarios
(3.1-3.10, 3.23) describe the fallback and run with the capability withheld
(`MOCK_SIDECAR_TYPE_INFO=0`), while the sidecar-backed path installs the
backend's names, families, and `COLUMN_SIZE` verbatim (one-directional parity;
see the phase-4 ADR 0026 test plan).

## Part 4 — B4 + F2: descriptor buffers and the APD array gate

| # | Scenario | Expectation |
| --- | --- | --- |
| 4.1 | Bind col 1 `SQL_C_SLONG`, then set ARD record 1 `SQL_DESC_OCTET_LENGTH_PTR` to a separate `SQLLEN` | fetch: indicator **0**, octet-length cell **4** |
| 4.2 | Bind col 2 `SQL_C_CHAR(64)`, separate octet-length cell | fetch: buffer `Alice`, indicator **0**, octet-length **5** |
| 4.3 | Bind a NULL cell with a separate octet-length cell | indicator **SQL_NULL_DATA**, octet-length **SQL_NULL_DATA** |
| 4.4 | `SQLSetDescRec(ARD, 2, SQL_C_CHAR, 0, 64, 0, 0, data, null, indicator)` and `SQL_DESC_COUNT` = 2 | `SQL_SUCCESS`; fetch writes `Alice` into the descriptor-bound buffer, indicator 5 |
| 4.5 | `SQLSetDescField(ARD, 2, SQL_DESC_DATA_PTR, ptr)` on a complete record | accepted; the binding is fetched (no write is accepted and ignored) |
| 4.6 | ARD record 0 (bookmark) via `SQLSetDescRec` | unchanged (ADR 0010 decision 12 single-cell binding); covered by the existing `statement_bookmarks` assertions, not re-pinned here |
| 4.7 | Explicit APD with `SQL_DESC_ARRAY_SIZE` = 2, one bound parameter, `SQLExecDirect` | with `HelloResponse.supports_parameter_arrays` (the mock default): `SQL_SUCCESS`; the request carries `Parameter.values` and the reply carries `parameter_rows`; without the capability (`MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`): `SQL_ERROR`/`HYC00` **before any request**; `config.reported()` unchanged |
| 4.8 | Same with `SQLExecute` on a prepared statement | with the capability: `SQL_SUCCESS` and the array executes; without: `SQL_ERROR`/`HYC00` before any request |
| 4.9 | APD `SQL_DESC_ARRAY_SIZE` = 1 or 0 | unchanged: one row executes (0 is treated as one row at execute) |
| 4.10 | APD `SQL_DESC_ARRAY_SIZE` = 10 with **no bound parameter**, `SQLExecDirect`/`SQLPrepare`+`SQLExecute` a statement with no markers | `SQL_SUCCESS`: the reference says the attribute is ignored when there is no bound parameter; no `values` is sent |
| 4.11 | Descriptor-bound column 1 (`SQLSetDescRec`/`SQLSetDescField(SQL_DESC_DATA_PTR)`), column 2 bound with `SQLBindCol` so record 1 is not trimmed, then `SQLBindCol(column 1, NULL)` | unbind succeeds; the next fetch leaves column 1's buffer and indicator untouched and reads `SQL_DESC_DATA_PTR` back as null |
| 4.12 | Descriptor-bound column 1 with one C type, then `SQLBindCol` the same column with a different C type | the fetch uses the `SQLBindCol` C type and buffer; the stale descriptor override does not win |

4.10 pins the reference's "ignored when there is no bound parameter" rule: the
gate rejects an effective APD array size above one only when at least one
parameter is bound. 4.11/4.12 pin that a null-target `SQLBindCol` releases the
data buffer and the record's type, length, and pointer overrides (a direct
`SQL_DESC_DATA_PTR` write included) and that a later `SQLBindCol` replaces the
record's type and pointers instead of the stale descriptor override winning.
The reference also allows an indicator-only binding (a null `TargetValuePtr`
with a valid `StrLen_or_IndPtr`); the host keeps the length/indicator binding
and writes the converted length or `SQL_NULL_DATA` with no data buffer (task
`2-sql-bind-col-indicator-only`).

Chosen disposition for 4.7/4.8 (revised by ADR 0029): the array path is
capability-gated. With `HelloResponse.supports_parameter_arrays` the array
executes (`Parameter.values` on the request, `parameter_rows` on the reply);
without the capability the host rejects with `HYC00` before the round trip and
writes no processed-count or status array because no set is processed. The six
`SQL_ATTR_PARAM*` attributes are host-owned APD/IPD header state (ADR 0029
amends ADR 0012 decision 3); the sidecar's forwarded `HYC00` group keeps the
six ids so an old host still sees `HYC00`, and the new host never forwards
them. The Rust and C# CSV starters keep the bit false and return `HYC00` for
every statement attribute.

## Part 5 — SQL_ARD_TYPE and SQL_APD_TYPE

| # | Scenario | Expectation |
| --- | --- | --- |
| 5.1 | ARD record 1 concise type `SQL_C_CHAR`, `SQLGetData(1, SQL_ARD_TYPE -99)` | `SQL_SUCCESS`; text `1` |
| 5.2 | ARD record 1 concise type `SQL_C_LONG` (4), `SQLGetData(1, -99)` | `SQL_SUCCESS`; 4-byte LE `1` (the 2.x identifier keeps its value in the descriptor and resolves to the `SQL_C_SLONG` layout) |
| 5.3 | `SQLGetData(1, -99)` with an unset concise type (0) | `SQL_ERROR`/`HY003` |
| 5.4 | `SQLGetData(1, SQL_APD_TYPE -100)` on column data | `SQL_ERROR`/`HY003` (APD_TYPE is parameter-data only) |
| 5.5 | APD record 1 concise type `SQL_C_SLONG`, `SQLBindParameter(1, SQL_PARAM_INPUT, SQL_APD_TYPE -100, SQL_INTEGER, 10, 0, &value, 4, &ind)` then execute | `SQL_SUCCESS`; the parameter converts and the lookup returns `Carol` |
| 5.6 | `SQLBindParameter` with `SQL_APD_TYPE` and no APD concise type set | `SQL_ERROR`/`HY003` |

## Expected outcomes

### Type catalog rows (Part 3)

| DATA_TYPE | TYPE_NAME | SIZE | PREFIX | SUFFIX | CREATE_PARAMS | NULLABLE | CASE | SEARCH | UNSIGNED | FIXED | AUTO_UNIQUE | LOCAL | MIN_SCALE | MAX_SCALE | SQL_DATA_TYPE | SUB | RADIX | INTERVAL_PREC |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| -9 | wvarchar | 4000 | ' | ' | length | 1 | 0 | 3 | NULL | 0 | NULL | wvarchar | NULL | NULL | -9 | NULL | NULL | NULL |
| -8 | wchar | 4000 | ' | ' | length | 1 | 0 | 3 | NULL | 0 | NULL | wchar | NULL | NULL | -8 | NULL | NULL | NULL |
| -7 | bit | 1 | NULL | NULL | NULL | 1 | 0 | 2 | NULL | 0 | NULL | bit | 0 | 0 | -7 | NULL | NULL | NULL |
| -5 | bigint | 19 | NULL | NULL | NULL | 1 | 0 | 2 | 0 | 0 | 0 | bigint | 0 | 0 | -5 | NULL | 10 | NULL |
| -3 | varbinary | 8000 | X' | ' | length | 1 | 0 | 3 | NULL | 0 | NULL | varbinary | NULL | NULL | -3 | NULL | NULL | NULL |
| 1 | char | 8000 | ' | ' | length | 1 | 0 | 3 | NULL | 0 | NULL | char | NULL | NULL | 1 | NULL | NULL | NULL |
| 3 | decimal | 38 | NULL | NULL | precision,scale | 1 | 0 | 2 | 0 | 0 | 0 | decimal | 0 | 38 | 3 | NULL | 10 | NULL |
| 4 | integer | 10 | NULL | NULL | NULL | 1 | 0 | 2 | 0 | 0 | 0 | integer | 0 | 0 | 4 | NULL | 10 | NULL |
| 5 | smallint | 5 | NULL | NULL | NULL | 1 | 0 | 2 | 0 | 0 | 0 | smallint | 0 | 0 | 5 | NULL | 10 | NULL |
| 7 | real | 24 | NULL | NULL | NULL | 1 | 0 | 2 | NULL | 0 | NULL | real | NULL | NULL | 7 | NULL | 2 | NULL |
| 8 | double precision | 53 | NULL | NULL | NULL | 1 | 0 | 2 | NULL | 0 | NULL | double precision | NULL | NULL | 8 | NULL | 2 | NULL |
| 9 | date | 10 | ' | ' | NULL | 1 | 0 | 3 | NULL | 0 | NULL | date | NULL | NULL | 9 | 1 | NULL | NULL |
| 10 | time | 8 | ' | ' | NULL | 1 | 0 | 3 | NULL | 0 | NULL | time | 0 | 3 | 9 | 2 | NULL | NULL |
| 11 | timestamp | 23 | ' | ' | NULL | 1 | 0 | 3 | NULL | 0 | NULL | timestamp | 3 | 3 | 9 | 3 | NULL | NULL |
| 12 | varchar | 8000 | ' | ' | length | 1 | 0 | 3 | NULL | 0 | NULL | varchar | NULL | NULL | 12 | NULL | NULL | NULL |
| 91 | date | 10 | ' | ' | NULL | 1 | 0 | 3 | NULL | 0 | NULL | date | NULL | NULL | 9 | 1 | NULL | NULL |
| 92 | time | 8 | ' | ' | NULL | 1 | 0 | 3 | NULL | 0 | NULL | time | 0 | 3 | 9 | 2 | NULL | NULL |
| 93 | timestamp | 23 | ' | ' | NULL | 1 | 0 | 3 | NULL | 0 | NULL | timestamp | 3 | 3 | 9 | 3 | NULL | NULL |

The 19 result columns keep `COLUMN_TYPES` and `COLUMN_SIZES` unchanged.

### InfoType values (Part 3)

| InfoType | id | Width | Value |
| --- | --- | --- | --- |
| SQL_AGGREGATE_FUNCTIONS | 169 | SQLUINTEGER | 127 |
| SQL_CORRELATION_NAME | 74 | SQLUSMALLINT | 2 |
| SQL_IDENTIFIER_CASE | 28 | SQLUSMALLINT | 4 |
| SQL_QUOTED_IDENTIFIER_CASE | 93 | SQLUSMALLINT | 3 |
| SQL_MULT_RESULT_SETS | 36 | character | "Y" |
| SQL_SEARCH_PATTERN_ESCAPE | 14 | character | "\" |
| SQL_MAX_STATEMENT_LEN | 105 | SQLUINTEGER | 33,521,664 (both entrypoints) |
| SQL_SQL92_PREDICATES | 160 | SQLUINTEGER | 16,135 |

## Coder unit-level expectations (`sdk/`)

These cannot be reached through the mock and are implemented and unit-tested by
the coder:

- `convert/types.rs`: `4 → SQL_C_SLONG`, `5 → SQL_C_SSHORT`, `-6 →
  SQL_C_STINYINT` normalization used by every output gate; `is_known_c_type`
  accepts all three; the input gate is unchanged.
- Column-0 gate: `SQLBindCol(0)` must not answer `HY003` for a valid C
  identifier; with bookmarks off the bookmark-mode `07009` check is the
  observable (scenario 1.10), and with bookmarks on the reference's bookmark C
  types remain `SQL_C_BOOKMARK`/`SQL_C_VARBOOKMARK`. No 4/5/-6 acceptance is
  required on column 0 (the `SQLGetData` HY003 digest requires a bookmark C
  type for column 0).
- `descriptor.rs`: the ARD concise-type setter accepts 4/5/-6 and stores the
  original value; `bound_columns()` synthesizes a binding from a per-record
  `DATA_PTR`/`INDICATOR_PTR`/`OCTET_LENGTH_PTR`; `ColumnBinding` gains a
  separate octet-length address and falls back to the indicator when it is 0.
- `result_set.rs`: fetch writes `SQL_NULL_DATA` to the indicator and lengths to
  the octet-length address; fixed targets report the C size, character targets
  the converted length.
- `info.rs`: the eight values above; the override lookup moves above the
  `host_value`/default branch for every defined InfoType;
  `SQL_MAX_STATEMENT_LEN` is one driver-wide 33,521,664 (`MAX_STATEMENT_UNITS`)
  for both entrypoints (no width-specific plumbing); the `info.rs` unit test
  expects `33_521_664` in both the capability-value and expected-table checks.
- `type_info.rs`: the 18-row fallback table above, version-independent; this
  is the host-local fallback (ADR 0026 withheld capability). ODBC2 catalog
  install of `SQLColumns` maps DATA_TYPE 91/92/93 → 9/10/11 and
  approximate-numeric COLUMN_SIZE to binary precision; ADR 0026 keeps
  type-info rows unmapped on the sidecar-backed path.
- `ffi/statement/mod.rs` `map_catalog_page`: the approximate-numeric
  COLUMN_SIZE binary mapping (SQL_REAL 24, SQL_FLOAT/SQL_DOUBLE 53) applies
  under `SQL_OV_ODBC2` only; under `SQL_OV_ODBC3` the sidecar's COLUMN_SIZE
  passes through unchanged (scenario 2.13; not reachable through the mock).
  ADR 0026 decision 4 splits the mapping policy from the sidecar-backed flag
  so sidecar-backed `SQLGetTypeInfo` rows are not remapped.
- `sdk/abi-tests/tests/connect.rs`: the `SqlGetInfo.<Name>` override reaches a
  defaulted InfoType (`SQL_AGGREGATE_FUNCTIONS`) and a YesNo InfoType
  (`SQL_MULT_RESULT_SETS`).

## Replay plan

Every scenario in this spec is classified **flex**: the subject is the host
DLL called directly through `flex_odbc_test_harness`, with the mock sidecar as
the backend. None is `capture-only`, `portable`, `dm`, or `server`, because
each pins host-owned mapping, descriptor bookkeeping, or capability defaults
that a Driver Manager or another server cannot reproduce. No scenario is
`PENDING_REPLAY`.

| Test binary | Scenarios |
| --- | --- |
| `statement_get_data` | 1.1–1.3, 1.7–1.9, 1.11, 5.1–5.4 |
| `statement_bind_col` | 1.4–1.6, 1.10, 4.1–4.5, 4.11–4.12 |
| `statement_attributes` | 4.7–4.10 (capability-gated array path; 4.7/4.8 also with `MOCK_SIDECAR_WITHHOLD_PARAMETER_ARRAYS`) |
| `statement_bookmarks` (existing) | 4.6; its catalog bookmark rows move with the 18-row table |
| `statement_static_cursor` (existing) | catalog positions move with the 18-row table (3.1 fallout) |
| `statement_describe_col` | 2.1–2.2 |
| `statement_col_attribute` | 2.3–2.4 |
| `statement_columns` | 2.5–2.6 |
| `statement_get_type_info` | 2.7–2.10, 3.1–3.9, 3.23 (fallback, `MOCK_SIDECAR_TYPE_INFO=0`; ADR 0026 sidecar-backed counterparts are in the phase-4 test plan) |
| `statement_catalog_type_names` | 3.10 (fallback table; default-mock parity per ADR 0026) |
| `connection_get_info` | 3.11–3.17, 3.19 |
| `statement_bind_parameter` | 5.5–5.6 |
| coder unit tests (`sdk/`) | 2.11–2.13, 3.18, 3.20–3.22; bookmark-on gate (4/5/-6) |

Verification while iterating:

```powershell
cargo build -q -p flex-odbc-test-harness
cargo test -q -p flex-odbc-test-harness --test statement_get_data -- --test-threads=1
```

and the same for each edited binary. Each new expectation must fail on its
intended assertion (red), not on a compile error. The full gate runs once at
handoff.

## B1 note

`SQL_MAX_STATEMENT_LEN` reports **33,521,664** (`MAX_STATEMENT_UNITS`) for both
the ANSI and wide entrypoints: the reference asks for the maximum statement
length in characters and the InfoType is driver-wide. Statement text has its
own caps defined in `sdk/src/odbc/statement_text.rs`, used by the statement-text
readers in `sdk/src/odbc/ffi/strings.rs` and by `SQL_MAX_STATEMENT_LEN` in
`sdk/src/odbc/info.rs` (so the domain does not depend on an `ffi/` module,
ADR 0003 §4), derived from the 64 MiB gRPC message
bound (`MAX_MESSAGE_SIZE`) minus envelope headroom: `STATEMENT_HEADROOM` =
64 KiB (65,536 bytes) for the envelope, request fields, and query field
tag/length varint; `MAX_STATEMENT_BYTES` = `MAX_MESSAGE_SIZE -
STATEMENT_HEADROOM` = 67,043,328 bytes; and `MAX_STATEMENT_UNITS` =
`MAX_STATEMENT_BYTES / 2` = 33,521,664 `SQLWCHAR` units. A wide unit is 2 bytes
and a character is at least one unit, so 33,521,664 is the encoding-independent
maximum in characters (ANSI allows up to `MAX_STATEMENT_BYTES` characters).
Other input strings keep `MAX_STRING_BYTES` (1 MiB) / `MAX_STRING_UNITS`
(524,288 units) and `HY090`.

Over-cap statement text is `SQL_ERROR`/`HY000` (GeneralError), not `HY090`: an
explicit `TextLength` above the cap is rejected without reading the buffer, and
a `SQL_NTS` scan that reaches the cap without a NUL is rejected the same way. A
negative `TextLength` other than `SQL_NTS` stays `HY090`; a null `StatementText`
stays `HY009`. The final encoded-request check (`OversizeRequest`) remains
authoritative and already maps to `HY000`. The reader is unit-testable with a
cap parameter (e.g., private `read_bytes_with_cap`/`read_wide_units_with_cap`
helpers) so the `SQL_NTS` scan bound is tested without a 67 MB buffer. This
change resolves the residual B1 defect: an over-cap statement text is rejected
before the round trip with `HY000` rather than a truncation or transport error.

## Conflicts / pending

- The brief's "Datetime Data Type Changes" reference URL is 404; the rule is
  taken verbatim from `SQLDescribeCol` and `SQLDescribeParam` (digest above).
- `SQLDescribeParam` and `SQLProcedureColumns`/`SQLSpecialColumns`
  approximate-numeric ODBC2 behavior is not reachable through the mock
  (VARCHAR and INTEGER metadata only) and is covered by coder unit tests.
- The approximate-numeric `COLUMN_SIZE` pinned here is the binary form (24/53,
  `NUM_PREC_RADIX` 2) under `SQL_OV_ODBC2`; that is what the 2.x rule requires.
  The fallback `SQLGetTypeInfo` declares the binary form in both versions
  through `NUM_PREC_RADIX` 2 (a documented fallback deviation); on the
  sidecar-backed path the backend owns the version family and the ODBC 2.x
  approximate-numeric `COLUMN_SIZE` (ADR 0026 decision 4). A sidecar catalog
  `COLUMN_SIZE` is mapped to the binary form only under `SQL_OV_ODBC2` and
  passes through unchanged under `SQL_OV_ODBC3`; the mock's DOUBLE
  `COLUMN_SIZE` is already 53, so the ODBC3 pass-through is a coder unit test
  (scenario 2.13).
