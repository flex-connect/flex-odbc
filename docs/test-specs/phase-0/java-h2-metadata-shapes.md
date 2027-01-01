# SQLColAttribute / SQLDescribeCol — Java H2 arbitrary-SQL metadata shapes (Phase 0, task `java-h2-metadata-shapes`)

`H2Backend.deriveSchema` describes an arbitrary (catalog-miss) result set from
`java.sql.ResultSetMetaData`. H2 reports JDBC shapes: `INTEGER` precision 32,
`SMALLINT` 16, `BIGINT` 64, `TINYINT` 8, `TIMESTAMP` 29; the wire `Column`
must instead carry the ODBC concise type and column size that the host turns
into the SQL Server descriptor shape (`INTEGER` 10/11, `SMALLINT` 5/6,
`BIGINT` 19/20, `TIMESTAMP(3)` 23/23, ...). This spec fixes the JDBC → ODBC
map for every basic type. The checked-in catalog stays authoritative for every
recognised fixture query and every catalog/metadata operation; only the
arbitrary fallback is remapped. Nullability is the ODBC tri-state: the fallback
maps JDBC `columnNoNulls`/`columnNullable`/`columnNullableUnknown` to
`SQL_NO_NULLS` (0)/`SQL_NULLABLE` (1)/`SQL_NULLABLE_UNKNOWN` (2), so only a
catalog-miss query can produce 2; a recognised `QueryCatalog` entry keeps its
captured known 0/1 shape.

This is sample-only. There is no new SQL Server capture and no
`tools/sqlserver-baseline/Scenarios/` change; the descriptor oracle is the
existing `col_attribute_core_*` and `describe_col_*` captures. The Java JUnit
suite is the acceptance. No `sdk/`, `proto/`, `test-harness/`, wire, or export
change. The test SQL is H2/ANSI (`cast`, `timestamp`, `time`, `x'..'`), never
T-SQL, and no statement is captured.

The `TINYINT` row is revised by Phase 10 `java-signed-tinyint`
(`docs/test-specs/phase-10/java-signed-tinyint.md`): JDBC `TINYINT` now maps
to `SQL_TINYINT` (-6), column size 3, decimal digits 0, and the host accepts
the union range `-128..=255` for `SQL_TINYINT` cells and parameters.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/decimal-digits?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/display-size?view=sql-server-ver17

## Reference digest

Verbatim from the SQLColAttribute page above.

### Returns

```text
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or SQL_INVALID_HANDLE.
```

### SQLSTATE

```text
| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer *CharacterAttributePtr was not large enough to return the entire string value, so the string value was truncated. The length of the untruncated string value is returned in *StringLengthPtr. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07005 | Prepared statement not a cursor-specification | The statement associated with the StatementHandle did not return a result set and FieldIdentifier was not SQL_DESC_COUNT. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for ColumnNumber was equal to 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was SQL_UB_OFF. The value specified for the argument ColumnNumber was greater than the number of columns in the result set. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by SQLGetDiagField from the diagnostic data structure describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the StatementHandle. The function was called, and before it completed execution, SQLCancel or SQLCancelHandle was called on the StatementHandle. Then the function was called again on the StatementHandle. The function was called, and before it completed execution, SQLCancel or SQLCancelHandle was called on the StatementHandle from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the StatementHandle. This asynchronous function was still executing when SQLColAttribute was called. (DM) SQLExecute, SQLExecDirect, or SQLMoreResults was called for the StatementHandle and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) The function was called prior to calling SQLPrepare, SQLExecDirect, or a catalog function for the StatementHandle. (DM) An asynchronously executing function (not this one) was called for the StatementHandle and was still executing when this function was called. (DM) SQLExecute, SQLExecDirect, SQLBulkOperations, or SQLSetPos was called for the StatementHandle and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) *CharacterAttributePtr is a character string, and BufferLength was less than 0 but not equal to SQL_NTS. |
| HY091 | Invalid descriptor field identifier | The value specified for the argument FieldIdentifier was not one of the defined values and was not an implementation-defined value. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYC00 | Driver not capable | The value specified for the argument FieldIdentifier was not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through SQLSetConnectAttr, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the StatementHandle does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | SQLCompleteAsync has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, SQLCompleteAsync must be called on the handle to do post-processing and complete the operation. |
```

### Argument rules

```text
ColumnNumber [Input] The number of the record in the IRD from which the field value is to be retrieved. This argument corresponds to the column number of result data, ordered sequentially in increasing column order, starting at 1. Columns can be described in any order.

Column 0 can be specified in this argument, but all values except SQL_DESC_TYPE and SQL_DESC_OCTET_LENGTH will return undefined values.

FieldIdentifier [Input] The descriptor handle. This handle defines which field in the IRD should be queried (for example, SQL_COLUMN_TABLE_NAME).

CharacterAttributePtr [Output] Pointer to a buffer in which to return the value in the FieldIdentifier field of the ColumnNumber row of the IRD, if the field is a character string. Otherwise, the field is unused.

If CharacterAttributePtr is NULL, StringLengthPtr will still return the total number of bytes (excluding the null-termination character for character data) available to return in the buffer pointed to by CharacterAttributePtr.

NumericAttributePtr [Output] Pointer to an integer buffer in which to return the value in the FieldIdentifier field of the ColumnNumber row of the IRD, if the field is a numeric descriptor type, such as SQL_DESC_COLUMN_LENGTH. Otherwise, the field is unused. Please note that some drivers may only write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged. Therefore, applications should initialize the value to 0 before calling this function.
```

Verbatim descriptor-field descriptions used by this slice:

```text
SQL_DESC_CONCISE_TYPE (ODBC 1.0) | NumericAttributePtr | The concise data type. For the datetime and interval data types, this field returns the concise data type; for example, SQL_TYPE_TIME or SQL_INTERVAL_YEAR.

SQL_DESC_DISPLAY_SIZE (ODBC 1.0) | NumericAttributePtr | Maximum number of characters required to display data from the column.

SQL_DESC_LENGTH (ODBC 3.0) | NumericAttributePtr | A numeric value that is either the maximum or actual character length of a character string or binary data type. It is the maximum character length for a fixed-length data type, or the actual character length for a variable-length data type. Its value always excludes the null-termination byte that ends the character string.

SQL_DESC_NULLABLE (ODBC 3.0) | NumericAttributePtr | SQL_ NULLABLE if the column can have NULL values; SQL_NO_NULLS if the column does not have NULL values; or SQL_NULLABLE_UNKNOWN if it is not known whether the column accepts NULL values.

SQL_DESC_NUM_PREC_RADIX (ODBC 3.0) | NumericAttributePtr | If the data type in the SQL_DESC_TYPE field is an approximate numeric data type, this SQLINTEGER field contains a value of 2 because the SQL_DESC_PRECISION field contains the number of bits. If the data type in the SQL_DESC_TYPE field is an exact numeric data type, this field contains a value of 10 because the SQL_DESC_PRECISION field contains the number of decimal digits. This field is set to 0 for all non-numeric data types.

SQL_DESC_PRECISION (ODBC 3.0) | NumericAttributePtr | A numeric value that for a numeric data type denotes the applicable precision. For data types SQL_TYPE_TIME, SQL_TYPE_TIMESTAMP, and all the interval data types that represent a time interval, its value is the applicable precision of the fractional seconds component.

SQL_DESC_SCALE (ODBC 3.0) | NumericAttributePtr | A numeric value that is the applicable scale for a numeric data type. For DECIMAL and NUMERIC data types, this is the defined scale. It is undefined for all other data types.

SQL_DESC_TYPE (ODBC 3.0) | NumericAttributePtr | A numeric value that specifies the SQL data type. ... For the datetime and interval data types, this field returns the verbose data type: SQL_DATETIME or SQL_INTERVAL.

SQL_DESC_UNSIGNED (ODBC 1.0) | NumericAttributePtr | SQL_TRUE if the column is unsigned (or not numeric). SQL_FALSE if the column is signed.
```

Verbatim from the ODBC type tables above:

```text
Column Size:
| SQL type identifier | Column size |
| SQL_DECIMAL SQL_NUMERIC | The defined number of digits. For example, the precision of a column defined as NUMERIC(10,3) is 10. |
| SQL_BIT | 1 |
| SQL_TINYINT | 3 |
| SQL_SMALLINT | 5 |
| SQL_INTEGER | 10 |
| SQL_BIGINT | 19 (if signed) or 20 (if unsigned) |
| SQL_REAL | 7 |
| SQL_FLOAT | 15 |
| SQL_DOUBLE | 15 |
| SQL_TYPE_DATE | 10 (the number of characters in the yyyy-mm-dd format). |
| SQL_TYPE_TIME | 8 (the number of characters in the hh-mm-ss format), or 9 + s (the number of characters in the hh:mm:ss[.fff...] format, where s is the seconds precision). |
| SQL_TYPE_TIMESTAMP | 16 (the number of characters in the yyyy-mm-dd hh:mm format) 19 (the number of characters in the yyyy-mm-dd hh:mm:ss format) or 20 + s (the number of characters in the yyyy-mm-dd hh:mm:ss[.fff...] format, where s is the seconds precision). |
| All character and binary types | The defined or maximum column size in characters (binary: bytes) of the column or parameter. |

Display Size:
| SQL type identifier | Display size |
| SQL_DECIMAL SQL_NUMERIC | The precision of the column plus 2 (a sign, precision digits, and a decimal point). |
| SQL_BIT | 1 (1 digit). |
| SQL_TINYINT | 4 if signed (a sign and 3 digits) or 3 if unsigned (3 digits). |
| SQL_SMALLINT | 6 if signed (a sign and 5 digits) or 5 if unsigned (5 digits). |
| SQL_INTEGER | 11 if signed (a sign and 10 digits) or 10 if unsigned (10 digits). |
| SQL_BIGINT | 20 (a sign and 19 digits if signed or 20 digits if unsigned). |
| SQL_REAL | 14 (a sign, 7 digits, a decimal point, the letter E, a sign, and 2 digits). |
| SQL_FLOAT SQL_DOUBLE | 24 (a sign, 15 digits, a decimal point, the letter E, a sign, and 3 digits). |
| All binary types | The defined or maximum length of the column times 2. |
| SQL_TYPE_DATE | 10 (a date in the format yyyy-mm-dd). |
| SQL_TYPE_TIME | 8 (a time in the format hh:mm:ss) - or - 9 + s (a time in the format hh:mm:ss[.fff...], where s is the fractional seconds precision). |
| SQL_TYPE_TIMESTAMP | 19 (for a timestamp in the yyyy-mm-dd hh:mm:ss format) - or - 20 + s (for a timestamp in the yyyy-mm-dd hh:mm:ss[.fff...] format, where s is the fractional seconds precision). |

Decimal Digits:
| SQL type | Decimal digits |
| All exact numeric types other than SQL_DECIMAL and SQL_NUMERIC | 0 |
| All approximate data types | n/a |
| SQL_TYPE_DATE, and all interval types with no seconds component | n/a |
| All datetime types except SQL_TYPE_DATE, and all interval types with a seconds component | The number of digits to the right of the decimal point in the seconds part of the value (fractional seconds). This number cannot be negative. |
```

The descriptor-field/column-size correspondence, verbatim:

```text
| SQL type | Descriptor field corresponding to column or parameter size |
| All character and binary types | LENGTH |
| All numeric types | PRECISION |
| All datetime and interval types | LENGTH |
| SQL_BIT | LENGTH |

| SQL type | Descriptor field corresponding to decimal digits |
| All exact numeric types | SCALE |
| All datetime types | PRECISION |
```

## Capture oracle used

Read by scenario name from `test-data/expected/function-baselines.json`
(never printed or edited):

| Scenario | Captured shape |
|---|---|
| `col_attribute_core_integer` | CONCISE/TYPE 4, PRECISION 10, SCALE 0, LENGTH 10, DISPLAY_SIZE 11, NULLABLE 0 |
| `col_attribute_core_varchar` | 12, PRECISION 2, SCALE 0, LENGTH/DISPLAY 2, NULLABLE 0 |
| `col_attribute_core_wvarchar` | -9, PRECISION 64, SCALE 0, LENGTH/DISPLAY 64, NULLABLE 0 |
| `col_attribute_core_decimal` | 3, PRECISION 10, SCALE 2, DISPLAY 12, NULLABLE 0 |
| `col_attribute_core_timestamp` | 93, PRECISION 3, SCALE 3, LENGTH/DISPLAY 23, NULLABLE 0 |
| `col_attribute_core_bit` | -7, PRECISION 1, SCALE 0, DISPLAY 1, NULLABLE 0 |
| `col_attribute_core_double` | 6 (`SQL_FLOAT`), PRECISION 53 (bits), SCALE 0, DISPLAY 24, NULLABLE 0 |
| `describe_col_date` | 91, column size 10, decimal digits 0, nullable 1 |
| `describe_col_double` | 6, column size 53, decimal digits 0, nullable 0 |
| `describe_col_timestamp` | 93, column size 23, decimal digits 3, nullable 0 |

`describe_col_time` captures SQL Server's `SQL_SS_TIME2` (-154), a
driver-specific native type; see Conflicts / pending. The sample emits the
reference's `SQL_TYPE_TIME` (92).

## JDBC (H2) → ODBC wire mapping the coder must implement

`ColumnSpec` carries the ODBC tri-state `nullability` — `SQL_NO_NULLS` (0),
`SQL_NULLABLE` (1), or `SQL_NULLABLE_UNKNOWN` (2) — instead of a bool, and the
legacy wire `bool nullable` stays consistent: `true` iff the tri-state is 1
(unknown is not nullable for an older host). `H2Backend.odbcNullability` maps
JDBC `metadata.isNullable(i)`: `columnNoNulls` -> 0, `columnNullable` -> 1,
`columnNullableUnknown` -> 2, and any other value -> 2 (unknown). Only the
catalog-miss arbitrary fallback produces 2; a recognised `QueryCatalog` entry
(e.g. the captured date probe) keeps its known 0/1 shape. `s` is
`metadata.getScale(i)`; `p` is `metadata.getPrecision(i)` where noted.

| JDBC type (`java.sql.Types`) | `type_code` | `column_size` | `decimal_digits` | Notes |
|---|---|---|---|---|
| `INTEGER` | 4 `SQL_INTEGER` | 10 | 0 | ODBC column size, not H2's 32 bits |
| `SMALLINT` | 5 `SQL_SMALLINT` | 5 | 0 | not H2's 16 bits |
| `TINYINT` | -6 `SQL_TINYINT` | 3 | 0 | signed or unsigned per the reference; the host accepts the union range -128..=255 (`sdk/src/odbc/convert/value.rs` `integer_in_range`), so H2's signed `TINYINT` keeps the `SQL_TINYINT` shape (see `docs/test-specs/phase-10/java-signed-tinyint.md`) |
| `BIGINT` | -5 `SQL_BIGINT` | 19 | 0 | signed; not H2's 64 bits |
| `REAL` | 7 `SQL_REAL` | 24 | 0 | approximate `SQL_DESC_PRECISION` is binary precision; 24 bits |
| `FLOAT` | 6 `SQL_FLOAT` | 53 | 0 | approximate `SQL_DESC_PRECISION` is binary precision; capture 53. H2 resolves `FLOAT` to JDBC `DOUBLE`, so this row is the contract for a backend that reports `Types.FLOAT` |
| `DOUBLE` | 6 `SQL_FLOAT` | 53 | 0 | capture shape for SQL Server `double precision` |
| `DECIMAL`, `NUMERIC` | 3 `SQL_DECIMAL` | `p` | `s` | |
| `BIT`, `BOOLEAN` | -7 `SQL_BIT` | 1 | 0 | |
| `CHAR` | 1 `SQL_CHAR` | `p` | 0 | declared character length |
| `VARCHAR` | 12 `SQL_VARCHAR` | `p` | 0 | |
| `LONGVARCHAR` | -1 `SQL_LONGVARCHAR` | `p` | 0 | |
| `BINARY` | -2 `SQL_BINARY` | `p` | 0 | declared byte length |
| `VARBINARY` | -3 `SQL_VARBINARY` | `p` | 0 | |
| `LONGVARBINARY` | -4 `SQL_LONGVARBINARY` | `p` | 0 | |
| `DATE` | 91 `SQL_TYPE_DATE` | 10 | 0 | |
| `TIME` | 92 `SQL_TYPE_TIME` | `8 + (s > 0 ? s + 1 : 0)` | `s` | column size is the display length |
| `TIMESTAMP` | 93 `SQL_TYPE_TIMESTAMP` | `19 + (s > 0 ? s + 1 : 0)` | `s` | column size is `SQL_DESC_LENGTH`/DescribeCol size; `s` feeds `SQL_DESC_PRECISION`/`SCALE` |
| `NCHAR`, `NVARCHAR`, `LONGNVARCHAR` | -8, -9, -10 | `p` | 0 | H2 has no wide character type; the fallback never produces these. The catalog keeps -9 for recognised queries |
| any other | — | — | — | keep `HY000` "unsupported result type" |

Display size is host-derived (`sdk/src/odbc/descriptor.rs` `display_size` /
`datetime_length`), not a wire field: the tests assert the wire `ColumnSpec`
above. Resulting host display sizes: INTEGER 11, SMALLINT 6, TINYINT 4, BIGINT 20,
REAL 14, FLOAT/DOUBLE 24, DECIMAL/NUMERIC `p + 2`, BIT 1, character
`column_size`, binary `2 * column_size`, DATE 10, TIME `8 + (s > 0 ? s + 1 : 0)`,
TIMESTAMP `20 + s`.

## Scenarios and tests

One line per scenario. Every scenario is an in-process JUnit 5 test; a fresh
`H2Backend.load(TestData.dataDir())` isolates each test. `_` below is the
`ColumnSpec` tuple `(name, type_code, column_size, decimal_digits, nullability)`,
where `nullability` is 0 `SQL_NO_NULLS`, 1 `SQL_NULLABLE`, or 2
`SQL_NULLABLE_UNKNOWN`.

| # | Scenario / test | File | What it proves |
|---|---|---|---|
| 1 | `arbitraryFallbackMapsEveryBasicTypeToItsOdbcShape` (new) | `H2MetadataShapeTest` | every basic type in the mapping table emits its exact wire `ColumnSpec` |
| 2 | `arbitraryFallbackKeepsJdbcNullability` (new) | `H2MetadataShapeTest` | a NOT NULL fixture column stays `SQL_NO_NULLS` (0); an expression is `SQL_NULLABLE_UNKNOWN` (2) |
| 3 | `arbitraryFallbackCarriesDecimalPrecisionAndScale` (new) | `H2MetadataShapeTest` | `DECIMAL(18,4)` and `NUMERIC(12,3)` keep `p`/`s` exactly |
| 4 | `arbitraryFallbackCarriesTimeAndTimestampFractionalSeconds` (new) | `H2MetadataShapeTest` | TIME/TIMESTAMP `(0)` and `(7)`/`(3)` sizes and scales |
| 5 | `arbitrarySelectMetadataComesFromJdbc` (revised) | `H2QueryPathTest` | INTEGER column size becomes 10 |
| 6 | `arbitrarySelectMapsJdbcTypesToWireTypes` (revised) | `H2QueryPathTest` | BIGINT 19, SMALLINT 5, TINYINT SQL_TINYINT -6/3/0, TIMESTAMP 23/3, others unchanged |
| 7 | `arbitrarySelectMapsDateAndTimeValues` (revised) | `H2QueryPathTest` | DATE 10/0, TIME(0) 8/0, TIME(7) 16/7 |
| 8 | `arbitraryAggregatesReturnJdbcMetadataAndValues` (revised) | `H2QueryPathTest` | `count(*)` BIGINT column size 19; DECIMAL sums unchanged |
| 9 | `arbitrarySelectReturnsJdbcDerivedMetadata` (revised) | `H2WireBackendTest` | wire `Column.column_size` for INTEGER is 10 |
| 10 | `preparedUnknownSelectReturnsJdbcMetadata` (revised) | `H2WireBackendTest` | prepared-execute wire column size is 10 |
| 11 | catalog path (unchanged) | `H2QueryPathTest` | recognised fixture queries still match `QueryCatalog` (`name` -9/64, `created_at` 93/23/3, ...) |
| 12 | `jdbcNullabilityMapsToTheOdbcTriState`, `arbitraryFallbackCarriesKnownAndUnknownNullability`, `resultProjectionSetsBothWireNullabilityFields` (new) | `H2NullabilityTest` | JDBC 0/1/2/other maps to 0/1/2/2; a NOT NULL column stays 0 and an expression is 2; the projection sets `nullability` 0/1/2 and keeps `nullable` true iff 1 |

Scenarios 1–4 are the new focused coverage; 5–10 revise the existing
JDBC-shaped expectations; 11 is the existing guard that the catalog path does
not move; 12 is the new tri-state nullability coverage.

## Expected outcomes

`_` is `(name, type_code, column_size, decimal_digits, nullability)`, with
`nullability` 0 `SQL_NO_NULLS`, 1 `SQL_NULLABLE`, or 2 `SQL_NULLABLE_UNKNOWN`.

| # | Expected |
|---|---|
| 1 | `integer _ (4,10,0,2)`, `smallint _ (5,5,0,2)`, `tinyint _ (-6,3,0,2)`, `bigint _ (-5,19,0,2)`, `real _ (7,24,0,2)`, `float _ (6,53,0,2)`, `double _ (6,53,0,2)`, `decimal _ (3,10,2,2)`, `numeric _ (3,12,3,2)`, `flag _ (-7,1,0,2)`, `fixed_chars _ (1,2,0,2)`, `varying_chars _ (12,5,0,2)`, `fixed_bytes _ (-2,2,0,2)`, `varying_bytes _ (-3,4,0,2)`, `d _ (91,10,0,2)`, `t0 _ (92,8,0,2)`, `t7 _ (92,16,7,2)`, `ts0 _ (93,19,0,2)`, `ts3 _ (93,23,3,2)` |
| 2 | `customer_id _ (4,10,0,0)`, `expr _ (-5,19,0,2)` for `select customer_id, cast(1 as bigint) as expr from customers` |
| 3 | `d184 _ (3,18,4,2)`, `n123 _ (3,12,3,2)` |
| 4 | `t0 _ (92,8,0,2)`, `t7 _ (92,16,7,2)`, `ts0 _ (93,19,0,2)`, `ts3 _ (93,23,3,2)` |
| 5 | `(customer_ref 4/10/0/0, customer_name 12/64/0/0)`; paging and rows unchanged |
| 6 | `(big -5/19/0, small 5/5/0, tiny -6/3/0, r 7/24/0, ch 1/2/0, num 3/10/2, vb -3/2/0, ts 93/23/3, b -7/1/0)`, all `SQL_NULLABLE_UNKNOWN` (2); cells unchanged (negative `cast(-1 as tinyint)` delivers -1 under `SQL_TINYINT`) |
| 7 | `d 91/10/0/1`, `t 92/8/0/2`, `t 92/16/7/2`; cells unchanged. The date probe matches the `QueryCatalog` entry and keeps the captured `SQL_NULLABLE` (1) instead of H2's unknown |
| 8 | `n -5/19/0/2` row `6`; `total 3/20/2/2` row `19001.25`; grouped `(country 12/2/0/0, total 3/20/2/2)` |
| 9 | `customer_ref 4/10/0/0`, `customer_name 12/64/0/0` |
| 10 | `customer_ref 4/10/0/0`, `customer_name 12/64/0/0` |
| 11 | equals `QueryCatalog.lookup(sql).schema()` for every recognised key (`name -9/64/0/0`, `created_at 93/23/3/0`, `credit_limit 3/10/2/0`, `active -7/1/0/0`, `rating 6/53/0/0`) |
| 12 | `odbcNullability` 0/1/2/other -> 0/1/2/2; `customer_id 4/10/0/0`, `expr -5/19/0/2`; `toColumn` sets `nullability` 0/1/2 and `nullable` true only for 1 |

## Replay plan

- `DriverApi` methods needed: none. This is a sample-only JUnit fixture, not a
  baseline replay; no `tools/sqlserver-baseline/Scenarios/` entry and no
  `REQUIRED_SCENARIOS` change.
- Replay test location and scenario filter:
  `samples/java-sample/src/test/java/dev/flexconnect/odbc/backend/H2MetadataShapeTest.java`
  and `H2NullabilityTest.java` (new) plus the revised `H2QueryPathTest` and
  `H2WireBackendTest`; run
  `mvn -q -f samples/java-sample/pom.xml test` from the repository root.
- Classification: every scenario is `replay: n/a`, `portability: sample`.
  There is no SQL Server capture and no `PENDING_REPLAY` entry; none is added
  or removed.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: exact `ResultSchema` equality (seam) and exact proto `Column`
  fields (wire); no `step_matches` (no baseline steps).
- Red expectation (verified against the current `H2Backend`): scenario 1 fails
  on INTEGER (`32` vs `10`), SMALLINT (`16` vs `5`), TINYINT (`8/5` vs
  `-6/3`), BIGINT (`64` vs `19`), FLOAT/DOUBLE (type `8/53` vs `6/53`), and
  TIMESTAMP digits (`0` vs `3`; column size is already 23); scenario 2 fails on
  the same sizes; scenario 4 fails on TIMESTAMP digits only; scenario 3 already
  passes (DECIMAL precision/scale was correct); scenarios 5–10 fail on the old
  sizes. TINYINT's `-6/3/0` also depends on the Phase 10 `java-signed-tinyint`
  host range widening (`docs/test-specs/phase-10/java-signed-tinyint.md`).
  The full suite runs 256 tests with 8 failing test methods
  (`H2MetadataShapeTest` 3, `H2QueryPathTest` 3, `H2WireBackendTest` 2);
  everything else, including the catalog and query-fixture tiers, stays green.
  The run is green only after the coder implements the mapping.

## Conflicts / pending

- Approximate-numeric column size: the appendix "Column Size" table lists
  SQL_REAL 7 and SQL_FLOAT/SQL_DOUBLE 15 decimal digits, but the
  `describe_col_double` capture reports column size 53 for SQL Server
  `float(53)`, and `SQLDescribeCol`'s `ColumnSize` is the data-source size
  (binary precision for approximate numerics; `SQL_DESC_NUM_PREC_RADIX` is 2).
  The mapping therefore uses REAL 24 and FLOAT/DOUBLE 53 bits, consistent with
  the capture; display size stays host-derived (REAL 14, FLOAT/DOUBLE 24).
  The mapping and expectations are unchanged.
- The 2026-12-14 `docs/archive/deferred.md` entry "Java arbitrary-SQL metadata is
  JDBC-shaped — partially resolved (display-size shaping open)" is closed by
  this display-size task. The architect updates that entry at the
  implementation commit; this spec leaves `docs/archive/deferred.md` untouched.
- SQL Server's `describe_col_time` capture reports `SQL_SS_TIME2` (-154), a
  driver-specific native type with no ANSI/ODBC spelling; the reference
  defines `SQL_TYPE_TIME` (92) and the sample emits 92. Already recorded in
  `docs/archive/deferred.md` (2026-12-15, capture deviation); no new entry.
- H2 `TINYINT` is signed; ODBC `SQL_TINYINT` (-6) is signed (`-128..=127`) or
  unsigned (`0..=255`) per the reference. Phase 10 `java-signed-tinyint`
  (`docs/test-specs/phase-10/java-signed-tinyint.md`) widens the host cell and
  parameter range check to the union `-128..=255` and maps JDBC `TINYINT` to
  `SQL_TINYINT` (-6), size 3, decimal digits 0; scenarios 1 and 6 expect the
  `-6/3/0` shape. The deferred entry
  `DEF-2026-12-15-java-h2-signed-tinyint-keeps-the-sql-sma` is resolved by
  that task; the architect updates `docs/archive/deferred/`.
- H2 has no wide character type, so the fallback cannot produce -8/-9/-10;
  the catalog still reports -9 for recognised fixture queries.
- Display size is host-derived and not asserted. `datetime_length` gives
  TIMESTAMP `20 + s`; the reference's display size is 19 when `s = 0`. No wire
  field changes; the existing phase-1 attribute spec documents the host
  formula.
