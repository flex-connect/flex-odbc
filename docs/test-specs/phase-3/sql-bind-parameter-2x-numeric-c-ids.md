# SQLBindParameter: ODBC 2.x Numeric C Identifiers (SQL_C_LONG, SQL_C_SHORT, SQL_C_TINYINT) (Phase 3)

This is a spec-only fixture: it freezes the reference contract for the three
ODBC 2.x numeric C identifiers `SQL_C_LONG` (4), `SQL_C_SHORT` (5), and
`SQL_C_TINYINT` (-6). It adds no capture, baseline, mock, sample, export, or
implementation. A separate follow-up implements the host aliasing this spec
defines.

## Reference

- C to SQL: Numeric (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-numeric?view=sql-server-ver17
- SQL to C: Numeric (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17
- C Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- SQLBindParameter (SVR17 view; `HY003` and the *ValueType* argument rule are
  reproduced in the frozen spec `docs/test-specs/phase-3/sql-bind-parameter.md`
  and quoted below):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- Converting Data from C to SQL Data Types (SVR17 view; the pair and 07006
  contract is reproduced in the frozen spec and quoted below):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- Frozen phase-3 spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md`, sections "Table selection
  and ODBC 2.x aliasing" and "Frozen C-to-SQL input-conversion matrix".

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### C to SQL: Numeric — identifiers and conversion table

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-numeric?view=sql-server-ver17.

"The identifiers for the numeric ODBC C data types are:

SQL\_C\_STINYINT

SQL\_C\_SLONG

SQL\_C\_UTINYINT

SQL\_C\_ULONG

SQL\_C\_TINYINT

SQL\_C\_LONG

SQL\_C\_SSHORT

SQL\_C\_FLOAT

SQL\_C\_USHORT

SQL\_C\_DOUBLE

SQL\_C\_SHORT

SQL\_C\_NUMERIC

SQL\_C\_SBIGINT

SQL\_C\_UBIGINT

The following table shows the ODBC SQL data types to which numeric C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR SQL\_VARCHAR SQL\_LONGVARCHAR | Number of digits &lt;= Column byte length Number of digits &gt; Column byte length | n/a 22001 |
| SQL\_WCHAR SQL\_WVARCHAR SQL\_WLONGVARCHAR | Number of characters &lt;= Column character length Number of characters &gt; Column character length | n/a 22001 |
| SQL\_DECIMAL[b] SQL\_NUMERIC[b] SQL\_TINYINT[b] SQL\_SMALLINT[b] SQL\_INTEGER[b] SQL\_BIGINT[b] | Data converted without truncation or with truncated of fractional digits Data converted with truncation of whole digits | n/a 22003 |
| SQL\_REAL SQL\_FLOAT SQL\_DOUBLE | Data is within the range of the data type to which the number is being converted Data is outside the range of the data type to which the number is being converted | n/a 22003 |
| SQL\_BIT | Data is 0 or 1 Data is greater than 0, less than 2, and not equal to 1 Data is less than 0 or greater than or equal to 2 | n/a 22001 22003 |
| SQL\_INTERVAL\_YEAR[a] SQL\_INTERVAL\_MONTH[a] SQL\_INTERVAL\_DAY[a] SQL\_INTERVAL\_HOUR[a] SQL\_INTERVAL\_MINUTE[a] SQL\_INTERVAL\_SECOND[a] | Data not truncated. Data truncated. | n/a 22015 |

[a] "These conversions are supported only for the exact numeric data types (SQL\_C\_STINYINT, SQL\_C\_UTINYINT, SQL\_C\_SSHORT, SQL\_C\_USHORT, SQL\_C\_SLONG, SQL\_C\_ULONG, or SQL\_C\_NUMERIC). They are not supported for the approximate numeric data types (SQL\_C\_FLOAT or SQL\_C\_DOUBLE). Exact numeric C data types cannot be converted to an interval SQL type whose interval precision is not a single field."

[b] "For the "n/a" case, a driver may optionally return SQL\_SUCCESS\_WITH\_INFO and 01S07 when there is a fractional truncation."

"The driver ignores the length/indicator value when converting data from the numeric C data types and assumes that the size of the data buffer is the size of the numeric C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### SQL to C: Numeric — identifiers and conversion table

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-to-c-numeric?view=sql-server-ver17.

"The identifiers for the numeric ODBC SQL data types are the following:

- SQL\_DECIMAL
- SQL\_BIGINT
- SQL\_NUMERIC
- SQL\_REAL
- SQL\_TINYINT
- SQL\_FLOAT
- SQL\_SMALLINT
- SQL\_DOUBLE SQL\_INTEGER

The following table shows the ODBC C data types to which numeric SQL data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from SQL to C Data Types](converting-data-from-sql-to-c-data-types)."

| C type identifier | Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- | --- |
| SQL\_C\_CHAR | Character byte length &lt; *BufferLength* Number of whole (as opposed to fractional) digits &lt; *BufferLength* Number of whole (as opposed to fractional) digits &gt;= *BufferLength* | Data Truncated data Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01004 22003 |
| SQL\_C\_WCHAR | Character length &lt; *BufferLength* Number of whole (as opposed to fractional) digits &lt; *BufferLength* Number of whole (as opposed to fractional) digits &gt;= *BufferLength* | Data Truncated data Undefined | Length of data in characters Length of data in characters Undefined | n/a 01004 22003 |
| SQL\_C\_STINYINT SQL\_C\_UTINYINT SQL\_C\_TINYINT SQL\_C\_SBIGINT SQL\_C\_UBIGINT SQL\_C\_SSHORT SQL\_C\_USHORT SQL\_C\_SHORT SQL\_C\_SLONG SQL\_C\_ULONG SQL\_C\_LONG SQL\_C\_NUMERIC | Data converted without truncation[a] Data converted with truncation of fractional digits[a] Conversion of data would result in loss of whole (as opposed to fractional) digits[a] | Data Truncated data Undefined | Size of the C data type Size of the C data type Undefined | n/a 01S07 22003 |
| SQL\_C\_FLOAT SQL\_C\_DOUBLE | Data is within the range of the data type to which the number is being converted[a] Data is outside the range of the data type to which the number is being converted[a] | Data Undefined | Size of the C data type Undefined | n/a 22003 |
| SQL\_C\_BIT | Data is 0 or 1[a] Data is greater than 0, less than 2, and not equal to 1[a] Data is less than 0 or greater than or equal to 2[a] | Data Truncated data Undefined | 1[b] 1[b] Undefined | n/a 01S07 22003 |
| SQL\_C\_BINARY | Byte length of data &lt;= *BufferLength* Byte length of data &gt; *BufferLength* | Data Undefined | Length of data Undefined | n/a 22003 |
| SQL\_C\_INTERVAL\_MONTH[c] SQL\_C\_INTERVAL\_YEAR[c] SQL\_C\_INTERVAL\_DAY[c] SQL\_C\_INTERVAL\_HOUR[c] SQL\_C\_INTERVAL\_MINUTE[c] SQL\_C\_INTERVAL\_SECOND[c] | Data not truncated Fractional seconds portion truncated Whole part of number truncated | Data Truncated data Undefined | Length of data in bytes Length of data in bytes Undefined | n/a 01S07 22015 |
| SQL\_C\_INTERVAL\_YEAR\_TO\_MONTH SQL\_C\_INTERVAL\_DAY\_TO\_HOUR SQL\_C\_INTERVAL\_DAY\_TO\_MINUTE SQL\_C\_INTERVAL\_DAY\_TO\_SECOND SQL\_C\_INTERVAL\_HOUR\_TO\_MINUTE SQL\_C\_INTERVAL\_HOUR\_TO\_SECOND | Whole part of number truncated | Undefined | Undefined | 22015 |

[a] "The value of *BufferLength* is ignored for this conversion. The driver assumes that the size of \**TargetValuePtr* is the size of the C data type."

[b] "This is the size of the corresponding C data type."

[c] "This conversion is supported only for the exact numeric data types (SQL\_DECIMAL, SQL\_NUMERIC, SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, and SQL\_BIGINT). It is not supported for the approximate numeric data types (SQL\_REAL, SQL\_FLOAT, or SQL\_DOUBLE)."

The page's SQL\_C\_NUMERIC / SQLSetDescField section does not apply to the
three identifiers this spec covers and is omitted.

### C Data Types — the ODBC 2.x numeric C names (footnote [j])

Verbatim excerpts from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17.

"The C data type is specified in the **SQLBindCol** and **SQLGetData** functions with the *TargetType* argument and in the **SQLBindParameter** function with the *ValueType* argument. It can also be specified by calling **SQLSetDescField** to set the SQL\_DESC\_CONCISE\_TYPE field of an ARD or APD, or by calling **SQLSetDescRec** with the *Type* argument (and the *SubType* argument if needed) and the *DescriptorHandle* argument set to the handle of an ARD or APD."

"All drivers must support all C data types. This is required because all drivers must support all C types to which SQL types that they support can be converted, and all drivers support at least one character SQL type. Because the character SQL type can be converted to and from all C types, all drivers must support all C types."

The identifiers that footnote [j] marks, with their typedefs and C types:

| C type identifier | ODBC C typedef | C type |
| --- | --- | --- |
| SQL\_C\_SSHORT[j] | SQLSMALLINT | short int |
| SQL\_C\_USHORT[j] | SQLUSMALLINT | unsigned short int |
| SQL\_C\_SLONG[j] | SQLINTEGER | long int |
| SQL\_C\_ULONG[j] | SQLUINTEGER | unsigned long int |
| SQL\_C\_STINYINT[j] | SQLSCHAR | signed char |
| SQL\_C\_UTINYINT[j] | SQLCHAR | unsigned char |

[j] "\_SQL\_C\_SHORT, SQL\_C\_LONG, and SQL\_C\_TINYINT have been replaced in ODBC by signed and unsigned types: SQL\_C\_SSHORT and SQL\_C\_USHORT, SQL\_C\_SLONG and SQL\_C\_ULONG, and SQL\_C\_STINYINT and SQL\_C\_UTINYINT. An ODBC 3\*.x\* driver that should work with ODBC 2.*x* applications should support SQL\_C\_SHORT, SQL\_C\_LONG, and SQL\_C\_TINYINT, because when they are called, the Driver Manager passes them through to the driver."

### SQLBindParameter — HY003 and the ValueType argument rule

Verbatim from the SQLBindParameter page, as reproduced in
`docs/test-specs/phase-3/sql-bind-parameter.md`:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL_C_DEFAULT. |

- *ValueType* "sets the SQL_DESC_TYPE, SQL_DESC_CONCISE_TYPE, and
  SQL_DESC_DATETIME_INTERVAL_CODE fields of the APD" and must be one of the C
  data types.

### Converting Data from C to SQL Data Types — pair and SQLSTATE contract

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17,
as reproduced in the frozen spec:

- "The tables in the following sections describe how the driver or data source converts data sent to the data source; drivers are required to support conversions from all ODBC C data types to the ODBC SQL data types that they support. ... Data is sent to the data source only if SQL_SUCCESS is returned."
- "If the *ParameterType* argument in **SQLBindParameter** contains the identifier of an ODBC SQL data type that is not shown in the table for a given C data type, **SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute violation). If the *ParameterType* argument contains a driver-specific identifier and the driver does not support the conversion from the specific ODBC C data type to that driver-specific SQL data type, **SQLBindParameter** returns SQLSTATE HYC00 (Optional feature not implemented)."

## Known-C-type set includes 4, 5, and -6

`SQLBindParameter`'s `HY003` row rejects a *ValueType* that "was not a valid C
data type or SQL_C_DEFAULT", and its argument rule says *ValueType* must be one
of the C data types. `SQLBindCol`/`SQLGetData` apply the same known-C-type gate
to *TargetType* (the frozen spec's output-conversion contract: an identifier
outside the table for a given SQL type is `07006`, while the host's
`is_known_c_type` gate answers `HY003` for an identifier it does not know).

`SQL_C_LONG` (4), `SQL_C_SHORT` (5), and `SQL_C_TINYINT` (-6) are valid ODBC C
data type identifiers:

- the C to SQL: Numeric identifier list names `SQL_C_TINYINT`, `SQL_C_LONG`,
  and `SQL_C_SHORT` as numeric ODBC C data types;
- the SQL to C: Numeric C-target row names `SQL_C_TINYINT`, `SQL_C_SHORT`, and
  `SQL_C_LONG` as legal *TargetType* values for a numeric SQL source;
- C Data Types footnote [j] says an ODBC 3.x driver that works with ODBC 2.x
  applications "should support SQL\_C\_SHORT, SQL\_C\_LONG, and
  SQL\_C\_TINYINT, because when they are called, the Driver Manager passes them
  through to the driver."

They are ODBC 2.x names for the same data types as the ODBC 3.x signed numeric
C types (`SQL_C_SLONG` (4-byte `SQLINTEGER`), `SQL_C_SSHORT` (2-byte
`SQLSMALLINT`), `SQL_C_STINYINT` (1-byte `SQLSCHAR`)). They therefore belong in
the driver's known-C-type set and share those types' conversion rows and
behavior. They are distinct values that name the same data type, exactly as the
ODBC 2.x temporal C identifiers `SQL_C_DATE` (9), `SQL_C_TIME` (10), and
`SQL_C_TIMESTAMP` (11) are distinct values that share the rows of
`SQL_C_TYPE_DATE` (91), `SQL_C_TYPE_TIME` (92), and `SQL_C_TYPE_TIMESTAMP` (93)
in the frozen spec's "Table selection and ODBC 2.x aliasing".

Consequences:

- `SQLBindParameter` with `ValueType` 4, 5, or -6 is not `HY003`; the bind
  succeeds when the other argument rules hold.
- `SQLBindCol`/`SQLGetData` with `TargetType` 4, 5, or -6 on a numeric SQL
  source is not `HY003`.
- The host gate must keep checking *ValueType* against the C set and
  *ParameterType* against the SQL set at their own argument positions (see
  "Value overlap" below).

The current host's `is_known_c_type` omits 4/5/-6; that is the known-C-type gap
this spec freezes. A separate follow-up implements the alias.

## Input rows for ValueType 4, 5, and -6

The governing table is C to SQL: Numeric, selected by the C source type. C
Data Types gives the sizes: `SQL_C_LONG` is a 4-byte `SQLINTEGER` (`long int`),
`SQL_C_SHORT` a 2-byte `SQLSMALLINT` (`short int`), and `SQL_C_TINYINT` a 1-byte
`SQLSCHAR` (`signed char`). On the supported 64-bit Windows MSVC platform those
sizes are 4, 2, and 1 bytes. The accepted value range is the C type's own
signed range: -2,147,483,648 through 2,147,483,647 for 4; -32,768 through
32,767 for 5; -128 through 127 for -6. The driver reads exactly that many bytes:
"The driver ignores the length/indicator value when converting data from the
numeric C data types and assumes that the size of the data buffer is the size
of the numeric C data type." No separate range rule is added: a caller cannot
represent a wider value in these buffers. The source is a fixed binary C value,
not text, so the numeric-literal grammar (and its `22018` state) applies only to
a character source; these rows test the bound value's magnitude. A
`SQL_NULL_DATA` indicator binds a NULL parameter without reading the buffer.

One row per target case (C to SQL: Numeric). All three identifiers share every
row, because they are the signed exact numeric C types.

| SQL target family | Test | SQLSTATE |
| --- | --- | --- |
| `SQL_CHAR`/`SQL_VARCHAR`/`SQL_LONGVARCHAR`, `SQL_WCHAR`/`SQL_WVARCHAR`/`SQL_WLONGVARCHAR` | number of digits (characters) <= column byte (character) length | n/a |
| same | number of digits (characters) > column byte (character) length | 22001 |
| `SQL_DECIMAL`/`SQL_NUMERIC`/`SQL_TINYINT`/`SQL_SMALLINT`/`SQL_INTEGER`/`SQL_BIGINT` | data converted without truncation, or with truncation of fractional digits | n/a (footnote [b]: the driver may optionally return `SQL_SUCCESS_WITH_INFO`/`01S07` for a fractional truncation) |
| same | data converted with truncation of whole digits | 22003 |
| `SQL_REAL`/`SQL_FLOAT`/`SQL_DOUBLE` | data is within the range of the target type | n/a |
| same | data is outside the range of the target type | 22003 |
| `SQL_BIT` | data is 0 or 1 | n/a |
| same | data is greater than 0, less than 2, and not equal to 1 | 22001 |
| same | data is less than 0 or greater than or equal to 2 | 22003 |
| `SQL_INTERVAL_YEAR`/`SQL_INTERVAL_MONTH`/`SQL_INTERVAL_DAY`/`SQL_INTERVAL_HOUR`/`SQL_INTERVAL_MINUTE`/`SQL_INTERVAL_SECOND` (footnote [a]) | data not truncated | n/a |
| same | data truncated | 22015 |
| any SQL type not in the table | the pair is undefined | 07006 |

Source-specific reachability, so no case invents an outcome the reference does
not give:

- **Exact numeric, character, and bit targets** are reachable. An integer
  source has no fractional part, so the exact-numeric "truncation of fractional
  digits" case and footnote [b]'s optional `01S07` are not reachable from these
  sources; a decimal target with scale greater than 0 pads zeros. Whole-digit
  loss (`22003`) and character over-length (`22001`) are reachable.
- **Approximate targets:** the `22003` "outside the range" row is not reachable
  from a 1-, 2-, or 4-byte integer source, because every value fits a `REAL`,
  `FLOAT`, or `DOUBLE`'s range; rounding is not "outside the range".
- **Bit:** only the 0-or-1 (`n/a`) and less-than-0-or-at-least-2 (`22003`) rows
  are reachable from an integral source; no integer is greater than 0, less than
  2, and not equal to 1, so the `22001` row is not reachable here.
- **Interval:** footnote [a] limits these conversions to exact numeric C types
  and to single-field interval SQL types. Its parenthetical spells the 3.x
  integer identifiers; 4/5/-6 are the same exact numeric data types, so the row
  applies to them the same way the frozen spec accepts a 2.x concise SQL
  identifier as its 3.x target type. A multi-field interval target is not in
  the table and is `07006`. The frozen host defers the defined single-field
  interval pairs to `HYC00` (exact numeric to single-field interval is in that
  slice's deferred list); the 2.x names reproduce that frozen state.
- **A target outside the table** (for example a date/time/timestamp, binary, or
  GUID SQL type) is `07006`, per the input-conversion contract above.

The character-target length test uses the rendered text, so a leading minus sign
counts as one byte; that is the existing numeric-source-to-character rule the
3.x signed names already use, not a 2.x-specific rule.

Data-at-execution is an input mode, not a separate conversion: when the
indicator is a data-at-execution marker, the assembled 4/2/1-byte value enters
the same family and value checks at the final `SQLParamData`.

## Output targets for TargetType 4, 5, and -6

For a numeric SQL source, the three identifiers select the fixed numeric C row
of SQL to C: Numeric. The row's C-identifier cell names `SQL_C_TINYINT`,
`SQL_C_SHORT`, and `SQL_C_LONG` alongside the 3.x signed and unsigned names, so
they are legal *TargetType* values for `SQLBindCol` and `SQLGetData`, not only
*ValueType* values for `SQLBindParameter`.

The numeric SQL sources are `SQL_DECIMAL`, `SQL_NUMERIC`, `SQL_TINYINT`,
`SQL_SMALLINT`, `SQL_INTEGER`, `SQL_BIGINT`, `SQL_REAL`, `SQL_FLOAT`, and
`SQL_DOUBLE`.

| Test | \**TargetValuePtr* | \**StrLen\_or\_IndPtr* | SQLSTATE |
| --- | --- | --- | --- |
| data converted without truncation | data | size of the C data type (4, 2, or 1) | n/a |
| data converted with truncation of fractional digits | truncated data | size of the C data type (4, 2, or 1) | 01S07 |
| conversion would result in loss of whole (as opposed to fractional) digits | undefined | undefined | 22003 |

Footnote [a] applies: "The value of *BufferLength* is ignored for this
conversion. The driver assumes that the size of \**TargetValuePtr* is the size
of the C data type." So a `SQLBindCol`/`SQLGetData` buffer length smaller than
4/2/1 does not truncate the fixed target; the driver writes the whole C value
and reports 4/2/1 in the indicator.

The 2.x names are distinct values that name the same C data types as
`SQL_C_SLONG`, `SQL_C_SSHORT`, and `SQL_C_STINYINT`; they share this row. This
spec freezes the contract only. A separate follow-up implements the host
aliasing (known-C-type set, fixed size, conversion, and the descriptor size) and
must update the existing `statement_get_data` "unknown target" guard, which uses
the literal `4` as an `HY003` example today, to an identifier outside the known
set once 4 is accepted.

## Value overlap: C reading versus SQL reading

The three values also name SQL data types, so the same number has two meanings
depending on the argument position:

| Value | As *ValueType* (`SQLBindParameter`) / *TargetType* (`SQLBindCol`, `SQLGetData`) | As *ParameterType* (`SQLBindParameter`) |
| --- | --- | --- |
| 4 | `SQL_C_LONG` (4-byte signed integer C buffer) | `SQL_INTEGER` (4-byte SQL integer) |
| 5 | `SQL_C_SHORT` (2-byte signed integer C buffer) | `SQL_SMALLINT` (2-byte SQL integer) |
| -6 | `SQL_C_TINYINT` (1-byte signed integer C buffer) | `SQL_TINYINT` (1-byte SQL integer) |

`SQLBindParameter` interprets the value by argument position: as *ValueType* it
is the 2.x C type; as *ParameterType* it is the concise SQL type. A conversion
row for a C source is selected by the C reading, never the SQL reading, so
`ValueType = 4` selects C to SQL: Numeric's `SQL_C_LONG` rows even when
`ParameterType` is also 4 (`SQL_INTEGER`). This mirrors the frozen spec's
`SQL_C_DATE = 9 = SQL_DATE`, `SQL_C_TIME = 10 = SQL_TIME`, and
`SQL_C_TIMESTAMP = 11 = SQL_TIMESTAMP` precedent.

## Conformance cases

Host-local SDK cases, not baseline captures. Each success case runs against the
mock so the converted value (or a leaked pre-conversion failure) is observable;
each error case asserts the return and SQLSTATE and that no frame reached the
mock. Input cases use `test-harness/tests/statement_parameter_conversions.rs`;
output cases use `test-harness/tests/statement_get_data.rs` and
`test-harness/tests/statement_bind_col.rs`.

| Case | API | C identifier | SQL identifier | Value | Expected return / SQLSTATE |
| --- | --- | --- | --- | --- | --- |
| `bind_parameter_odbc2_long_to_integer` | `SQLBindParameter` | 4 (`SQL_C_LONG`) | `SQL_INTEGER` (4) | 42 | `SQL_SUCCESS` |
| `bind_parameter_odbc2_short_to_smallint` | `SQLBindParameter` | 5 (`SQL_C_SHORT`) | `SQL_SMALLINT` (5) | 42 | `SQL_SUCCESS` |
| `bind_parameter_odbc2_tinyint_to_tinyint` | `SQLBindParameter` | -6 (`SQL_C_TINYINT`) | `SQL_TINYINT` (-6) | 42 | `SQL_SUCCESS` |
| `bind_parameter_odbc2_numeric_c_ids_at_c_range_limits` | `SQLBindParameter` | 4 / 5 / -6 | `SQL_BIGINT` / `SQL_INTEGER` / `SQL_SMALLINT` | i32 min and max / i16 min and max / i8 min and max | `SQL_SUCCESS` |
| `bind_parameter_odbc2_numeric_c_ids_ignore_the_length_indicator` | `SQLBindParameter` | 4 / 5 / -6 | `SQL_BIGINT` | 42 with indicator 0 (and 1) | `SQL_SUCCESS`; the full 4/2/1-byte buffer is read |
| `bind_parameter_odbc2_numeric_c_ids_character_target` | `SQLBindParameter` | 4 / 5 / -6 | `SQL_VARCHAR` | 12345 at ColumnSize 5 / 1234 at 4 / 100 at 3 | `SQL_SUCCESS`; one byte shorter each is `SQL_ERROR` / `22001` |
| `bind_parameter_odbc2_numeric_c_ids_whole_digit_loss` | `SQLBindParameter` | 4 / 5 | `SQL_TINYINT` | 1000 | `SQL_ERROR` / `22003` |
| `bind_parameter_odbc2_long_decimal_target` | `SQLBindParameter` | 4 (`SQL_C_LONG`) | `SQL_DECIMAL(5,2)` | 42 | `SQL_SUCCESS` (42.00) |
| `bind_parameter_odbc2_numeric_c_ids_approximate_target` | `SQLBindParameter` | 4 / 5 / -6 | `SQL_DOUBLE` | 42 / -42 / 42 | `SQL_SUCCESS`; the out-of-range row is unreachable from these sources |
| `bind_parameter_odbc2_long_bit_target` | `SQLBindParameter` | 4 (`SQL_C_LONG`) | `SQL_BIT` | 1 and 0 / 2 and -1 | `SQL_SUCCESS` / `SQL_ERROR` / `22003` |
| `bind_parameter_odbc2_numeric_c_ids_single_field_interval_deferred` | `SQLBindParameter` | 4 / 5 / -6 | `SQL_INTERVAL_DAY` / `SQL_INTERVAL_MONTH` / `SQL_INTERVAL_HOUR` | 42 | `SQL_ERROR` / `HYC00` (defined pair deferred by the frozen host) |
| `bind_parameter_odbc2_numeric_c_id_multifield_interval_undefined` | `SQLBindParameter` | 4 (`SQL_C_LONG`) | `SQL_INTERVAL_DAY_TO_SECOND` | 42 | `SQL_ERROR` / `07006` (footnote [a]) |
| `bind_parameter_odbc2_numeric_c_id_non_numeric_target_undefined` | `SQLBindParameter` | 4 (`SQL_C_LONG`) | `SQL_TYPE_DATE` | 42 | `SQL_ERROR` / `07006` |
| `bind_parameter_odbc2_numeric_c_ids_are_known_c_types` | `SQLBindParameter` | 4 / 5 / -6; 3 and 6 | `SQL_INTEGER` | 42 | `SQL_SUCCESS`; 3 and 6 are `SQL_ERROR` / `HY003` |
| `bind_parameter_odbc2_value_overlap_reads_by_argument_position` | `SQLBindParameter` | (`ValueType`, `ParameterType`) = (4, 5), (5, 4), (-6, -6) | `SQL_SMALLINT`, `SQL_INTEGER`, `SQL_TINYINT` | 42 | `SQL_SUCCESS`; the C reading selects the numeric source rows |
| `get_data_odbc2_long_reads_an_integer_cell` | `SQLGetData` | 4 (`SQL_C_LONG`) | `SQL_INTEGER` 1 | 1 | `SQL_SUCCESS`, indicator 4, bytes 01 00 00 00 |
| `get_data_odbc2_short_reads_an_integer_cell` | `SQLGetData` | 5 (`SQL_C_SHORT`) | `SQL_INTEGER` 1 | 1 | `SQL_SUCCESS`, indicator 2, bytes 01 00 |
| `get_data_odbc2_tinyint_reads_an_integer_cell` | `SQLGetData` | -6 (`SQL_C_TINYINT`) | `SQL_INTEGER` 1 | 1 | `SQL_SUCCESS`, indicator 1, byte 01 |
| `get_data_odbc2_numeric_c_ids_truncate_a_fraction_with_01s07` | `SQLGetData` | 4 / 5 / -6 | `SQL_FLOAT` 4.5 | 4.5 | `SQL_SUCCESS_WITH_INFO` / `01S07`, indicator 4/2/1, whole value 4 |
| `get_data_odbc2_numeric_c_ids_reject_whole_digit_loss_with_22003` | `SQLGetData` | 4 / 5 / -6 | `SQL_BIGINT` 4294967296 / `SQL_INTEGER` 40000 / `SQL_INTEGER` 1000 | as shown | `SQL_ERROR` / `22003` |
| `get_data_odbc2_numeric_c_ids_ignore_the_buffer_length` | `SQLGetData` | 4 / 5 / -6 | `SQL_INTEGER` 1 | 1, BufferLength 1 | `SQL_SUCCESS`, the full 4/2/1-byte value is written, indicator 4/2/1 |
| `get_data_odbc2_numeric_c_ids_are_known_targets` | `SQLGetData` | 4 / 5 / -6; 3 and 6 | `SQL_INTEGER` 1 | 1 | `SQL_SUCCESS`; 3 and 6 are `SQL_ERROR` / `HY003` |
| `bind_col_odbc2_numeric_c_ids_write_the_bound_target` | `SQLBindCol` + `SQLFetch` | 4 / 5 / -6 | `SQL_INTEGER` 1 | 1 | `SQL_SUCCESS`, the full 4/2/1-byte value is written, indicator 4/2/1 |

The mock's `customer_id` column is `SQL_INTEGER` value 1, its `rating` column is
an approximate value 4.5, and its `credit_limit` column is
`SQL_DECIMAL(10,2)`; the whole-digit `22003` sources use `cast(1000 as int)`,
`cast(40000 as int)`, and `cast(4294967296 as bigint)` result expressions in the
test queries. These are SDK test queries, not captured SQL.

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(..., ValueType = 4 / 5 / -6, ParameterType = a numeric SQL type, ...)` | `SQL_SUCCESS` | — | C to SQL: Numeric; the known-C-type set includes 4/5/-6 |
| `SQLBindParameter(..., ValueType = 3 or 6, ...)` | `SQL_ERROR` | `HY003` | SQLBindParameter `HY003`; outside the known C set |
| `SQLBindParameter(4/5/-6 -> exact numeric target, value fits)` | `SQL_SUCCESS` | — | data converted without truncation |
| `SQLBindParameter(4/5 -> SQL_TINYINT, 1000)` | `SQL_ERROR` | `22003` | truncation of whole digits |
| `SQLBindParameter(4/5/-6 -> character target, digits exceed ColumnSize)` | `SQL_ERROR` | `22001` | number of digits > column byte length |
| `SQLBindParameter(4/5/-6 -> approximate target, any C value)` | `SQL_SUCCESS` | — | within the target's range |
| `SQLBindParameter(4 -> SQL_BIT, 0 or 1)` | `SQL_SUCCESS` | — | data is 0 or 1 |
| `SQLBindParameter(4 -> SQL_BIT, 2 or -1)` | `SQL_ERROR` | `22003` | less than 0 or at least 2 |
| `SQLBindParameter(4/5/-6 -> single-field interval)` | `SQL_ERROR` | `HYC00` | defined pair deferred by the frozen host (reference: n/a / `22015`) |
| `SQLBindParameter(4/5/-6 -> multi-field interval)` | `SQL_ERROR` | `07006` | not in the C to SQL: Numeric table (footnote [a]) |
| `SQLBindParameter(4/5/-6 -> date/time/timestamp, binary, or GUID target)` | `SQL_ERROR` | `07006` | target not in the C to SQL: Numeric table |
| `SQLBindCol`/`SQLGetData(TargetType = 4 / 5 / -6, numeric source, value fits)` | `SQL_SUCCESS` | — | data converted without truncation |
| `SQLGetData(TargetType = 4 / 5 / -6, fractional numeric source)` | `SQL_SUCCESS_WITH_INFO` | `01S07` | truncation of fractional digits |
| `SQLGetData(TargetType = 4 / 5 / -6, whole digits lost)` | `SQL_ERROR` | `22003` | loss of whole digits |
| `SQLGetData(TargetType = 4 / 5 / -6, BufferLength smaller than the C size)` | `SQL_SUCCESS` | — | `BufferLength` is ignored; the C size is written and reported |
| `SQLBindCol`/`SQLGetData(TargetType = 3 or 6, numeric source)` | `SQL_ERROR` | `HY003` | outside the known C set |

"Match" is not applicable: this spec adds no captured step, so every row is
host-local and asserted directly rather than through `step_matches`.

## Replay plan

- **DriverApi methods needed:** none new. The `SQLBindParameter`, `SQLBindCol`,
  and `SQLGetData` wrappers exist; the follow-up adds the host constants and the
  aliasing, not a new entrypoint or wire message.
- **Replay test location and scenario filter:** direct SDK tests in
  `test-harness/tests/statement_parameter_conversions.rs` (input cases) and
  `test-harness/tests/statement_get_data.rs` / `statement_bind_col.rs` (output
  cases). Each runs with `SidecarConfig::new` against the mock. There is no
  `--replay` filter, no `ScenarioDefinition`, and no `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Per-case outcome:** every case is a host-local SDK case, expected to fail
  for `ValueType`/`TargetType` 4/5/-6 today (`HY003`) and to become green when
  the follow-up aliasing lands. The 3.x equivalents
  (`SQL_C_SLONG`/`SQL_C_SSHORT`/`SQL_C_STINYINT`) are already green for the
  same rows.
- **Assertions:** return code, `expect_sqlstate` value where the case is an
  error, the indicator (4/2/1 or the character length), and the exact
  little-endian bytes for a successful output conversion. For a successful
  input conversion, the mock-substituted literal selects the expected fixture
  row; for a rejected input conversion, the mock report file is unchanged (no
  frame). No `step_matches`.

## Resolved decisions

Spec revision round 1: the architect settled the four items this spec originally
held open. They are decisions, not conflicts; nothing residual remains open.

- **Signed reading — settled: signed only.** 4/5/-6 are the ODBC 2.x signed C
  types (`SQLINTEGER`/`SQLSMALLINT`/`SQLSCHAR`) and share only the
  `SQL_C_SLONG`/`SQL_C_SSHORT`/`SQL_C_STINYINT` rows; an unsigned reading is a
  different identifier (`SQL_C_ULONG`/`SQL_C_USHORT`/`SQL_C_UTINYINT`). Footnote
  [j] names the signed and unsigned successors but does not create an unsigned
  interpretation of the 2.x names, and the Driver Manager passes the 2.x values
  through unchanged.
- **TargetType legality — settled: legal.** The function-specific SQL to C:
  Numeric table names 4/5/-6 as C type identifiers and footnote [j] directs a
  3.x driver to support them because the DM passes them through; the frozen
  "function-specific table governs" precedence settles it. The canonical C Data
  Types table is a typedef reference, not the exhaustive `TargetType` set.
- **Negative sign on the character-target "number of digits" test — settled: no
  2.x-specific rule.** The alias inherits the existing numeric-source-to-
  character behavior frozen for `SQL_C_SLONG`/`SQL_C_SSHORT`/`SQL_C_STINYINT`
  (rendered text longer than `ColumnSize` is `22001`), so a leading minus sign
  counts as one byte; the character conformance cases stay positive.
- **Single-field interval `HYC00` — settled: frozen host deferral.** The
  reference defines exact-numeric-to-single-field-interval (`n/a` / `22015`) and
  the frozen host defers that pair to `HYC00`; the 2.x aliases reproduce the
  frozen state. This is not a 2.x-specific answer and not a conflict.

