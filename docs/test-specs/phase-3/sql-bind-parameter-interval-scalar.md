# SQLBindParameter: character and exact-numeric C data as interval SQL input targets (Phase 3)

This is a spec-only fixture: it freezes the `SQLBindParameter` input conversion
from the character C sources `SQL_C_CHAR` (1) and `SQL_C_WCHAR` (-8), and from
the exact-numeric C sources `SQL_C_STINYINT` (-26), `SQL_C_UTINYINT` (-28),
`SQL_C_SSHORT` (-15), `SQL_C_USHORT` (-17), `SQL_C_SLONG` (-16),
`SQL_C_ULONG` (-18), `SQL_C_SBIGINT` (-25), `SQL_C_UBIGINT` (-27), and
`SQL_C_NUMERIC` (2), to the concise SQL interval targets
`SQL_INTERVAL_YEAR`..`SQL_INTERVAL_SECOND` (101..106) and, for character
sources only, `SQL_INTERVAL_YEAR_TO_MONTH`..`SQL_INTERVAL_MINUTE_TO_SECOND`
(107..113). It adds no capture, baseline, wire, mock, sample, export, or
`.claude` change and no implementation; a separate follow-up implements the
host input conversion against this file.

The existing host already treats every C source above as known at bind time
(`sdk/src/odbc/convert/types.rs`, `is_known_c_type`) and classifies 1/-8 as
`SourceFamily::Character`, -26/-28/-15/-17/-16/-18/-25/-27 as
`SourceFamily::ExactNumeric`, and 2 as `SourceFamily::Numeric`
(`sdk/src/odbc/convert/parameter.rs`, `source_family` at 154). It defers every
defined pair in this slice to `HYC00`: `pair_is_deferred` (300) returns true for
`Character -> Interval`, `ExactNumeric -> Interval`, and `Numeric -> Interval`.
`pair_is_defined` (209) makes the exact-numeric and `SQL_C_NUMERIC` sources
reach only a single-field interval target (`check_pair` at 316 applies
`is_single_field_interval_sql_type` at 198), while the character source reaches
all thirteen interval targets. `convert` (919) has no `TargetFamily::Interval`
arm, so an interval target falls into the unsupported `_` arm at 948. The
`SQL_INTERVAL_STRUCT` parser already exists for the output direction
(`sdk/src/odbc/convert/interval.rs`, `parse` at 205, `parse_value` at 264,
`parse_field` at 343, `parse_second` at 323, `IntervalValue` at 52); the
Phase-2 `numeric_to_fixed` (124) is the model for mapping an exact numeric value
into a single interval field.

There is no SQL Server capture and none is wanted: the capture tool never
executes parameterized statements, so the Microsoft reference is the sole
oracle. The wire has no interval value variant, so interval-target success rows
are host-local unit tests (see "Frozen wire scope").

## Reference

- C to SQL: Character (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-character?view=sql-server-ver17
- C to SQL: Numeric (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-numeric?view=sql-server-ver17
- Interval Literals (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literals?view=sql-server-ver17
- Interval Literal Syntax (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literal-syntax?view=sql-server-ver17
- Interval Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-types?view=sql-server-ver17
- Interval Data Type Precision (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-precision?view=sql-server-ver17
- Interval Data Type Length (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-length?view=sql-server-ver17
- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- Converting Data from C to SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- C Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17
- Frozen phase-3 parent spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md` (sections "C to SQL: Character
  — conversion table", "C to SQL: Numeric — conversion table", "Frozen
  C-to-SQL input-conversion matrix", and the deferred row "character sources to
  the binary and interval SQL targets" / "exact numeric sources to the
  single-field interval SQL targets").
- Frozen phase-3 siblings for structure and rigor:
  `docs/test-specs/phase-3/sql-bind-parameter-interval.md`,
  `docs/test-specs/phase-3/sql-bind-parameter-character-binary.md`, and
  `docs/test-specs/phase-3/sql-bind-parameter-guid-c-struct.md`.
- Frozen phase-3 sibling for the `SQL_C_NUMERIC` source value:
  `docs/test-specs/phase-3/sql-bind-parameter-numeric-c-struct.md`.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### C to SQL: Character — identifiers, interval row, and blank-trimming note

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-character?view=sql-server-ver17.

"The identifiers for the character ODBC C data type are:

SQL\_C\_CHAR

SQL\_C\_WCHAR

The following table shows the ODBC SQL data types to which C character data may
be converted. For an explanation of the columns and terms in the table, see
[Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

The interval row, reproduced exactly as fetched:

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| All SQL interval types | Data value is a valid *interval value*; no truncation occurs Data value is a valid *interval value*; the value in one of the fields is truncated The data value is not a valid interval literal | n/a 22015 22018 |

"When character C data is converted to numeric, date, time, or timestamp SQL
data, leading and trailing blanks are ignored."

The blank-trimming sentence names numeric, date, time, and timestamp SQL data;
it does not name interval. The row's first two outcomes say *interval value* and
its third says *interval literal*; the grammar below defines the literal.

### C to SQL: Numeric — identifiers, interval row, footnote [a], and length rule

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

SQL\_C\_UBIGINT"

The interval row and footnote, reproduced exactly as fetched:

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_INTERVAL\_YEAR[a] SQL\_INTERVAL\_MONTH[a] SQL\_INTERVAL\_DAY[a] SQL\_INTERVAL\_HOUR[a] SQL\_INTERVAL\_MINUTE[a] SQL\_INTERVAL\_SECOND[a] | Data not truncated. Data truncated. | n/a 22015 |

[a] "These conversions are supported only for the exact numeric data types
(SQL\_C\_STINYINT, SQL\_C\_UTINYINT, SQL\_C\_SSHORT, SQL\_C\_USHORT,
SQL\_C\_SLONG, SQL\_C\_ULONG, or SQL\_C\_NUMERIC). They are not supported for
the approximate numeric data types (SQL\_C\_FLOAT or SQL\_C\_DOUBLE). Exact
numeric C data types cannot be converted to an interval SQL type whose interval
precision is not a single field."

"The driver ignores the length/indicator value when converting data from the
numeric C data types and assumes that the size of the data buffer is the size of
the numeric C data type. The length/indicator value is passed in the
*StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with
the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is
specified with the *DataPtr* argument in **SQLPutData** and the
*ParameterValuePtr* argument in **SQLBindParameter**."

### Interval Literals — literal form, string rules, and invalid examples

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literals?view=sql-server-ver17.

"An interval literal is of the form:

```
INTERVAL[<sign>] 'value' <interval qualifier>  
```

where "INTERVAL" indicates that the character literal is an interval. The sign
can be either plus or minus; it is outside the interval string and is optional."

"The interval qualifier can either be a single datetime field or be composed of
two datetime fields, in the form: <*leading field*> TO <*trailing field*>."

- "When the interval is composed of a single field, the single field can be a
  non-second field that may be accompanied by an optional leading precision in
  parentheses. The single datetime field can also be a second field that may be
  accompanied by the optional leading precision, the optional fractional-seconds
  precision in parentheses, or both. If both a leading precision and a
  fractional-seconds precision are present for a seconds field, they are
  separated by commas. If the seconds field has a fractional-seconds precision,
  it must also have a leading precision."
- "When the interval is composed of leading and trailing fields, the leading
  field is a non-second field that may be accompanied by the interval leading
  field precision in parentheses. The trailing field can be either a non-second
  field or a second field that may be accompanied by an interval fractional-
  seconds precision in parentheses."

"The interval string in *value* is enclosed in single quotation marks. It can be
either a year-month literal or a day-time literal. The format of the string in
*value* is determined by the following rules:"

- "The string contains a decimal value for every field that is implied by the
  <*interval qualifier*>."
- "If the interval precision includes the fields YEAR and MONTH, the values of
  these fields are separated by a minus sign."
- "If the interval precision includes the fields DAY and HOUR, the values of
  these fields are separated by a space."
- "If the interval precision includes the field HOUR and the lower order fields
  (MINUTE and SECOND), the values of these fields are separated by a colon."
- "If the interval precision includes a SECOND field and the expressed or
  implied seconds precision is nonzero, the character immediately before the
  first digit of the fractional part of the second is a period."
- "No field can be more than two digits long, except:"
  - "The value of the leading field can be as long as the expressed or implied
    interval leading precision."
  - "The fractional part of the SECOND field can be as long as the expressed or
    implied seconds precision."
  - "The trailing fields follow the usual constraints of the Gregorian
    calendar."

Invalid interval literal examples, reproduced exactly as fetched:

| Literal escape clause | Reason why invalid |
| --- | --- |
| {INTERVAL '163' HOUR(2)} | The interval leading precision is 2, but the value of the leading field is 163. |
| {INTERVAL '223.16' SECOND(2,2)} {INTERVAL '223.16' SECOND(3,1)} | In the first example, the leading precision is too small, and in the second example, the seconds precision is too small. |
| {INTERVAL '223.16' SECOND} {INTERVAL '223' YEAR} | Because the leading precision is unspecified, it defaults to 2, which is too small to hold the specified literal. |
| {INTERVAL '22.1234567' SECOND} | The seconds precision is unspecified, so it defaults to 6. The literal has seven digits after the decimal point. |
| {INTERVAL '163-13' YEAR(3) TO MONTH} {INTERVAL '163 65' DAY(3) TO HOUR} {INTERVAL '163 62:39' DAY(3) TO MINUTE} {INTERVAL '163 12:125:59.163' DAY(3) TO SECOND(3)} {INTERVAL '163:144' HOUR(3) TO MINUTE} {INTERVAL '163:567:234.163' HOUR(3) TO SECOND(4)} {INTERVAL '163:591.163' MINUTE(3) TO SECOND(5)} | The trailing field does not follow the rules of the Gregorian calendar. |

The last row is the invalid-literal page's reading of a *leading-precision* or
*seconds-precision* overflow and of a calendar-invalid trailing field. The
function-specific C to SQL: Character row instead calls a field truncation a
valid interval value with a truncated field (`22015`). This is the tension
recorded as open question Q3.

### Interval Literal Syntax — the BNF

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literal-syntax?view=sql-server-ver17.

"The following syntax is used for interval literals in ODBC."

```
*interval-literal ::= INTERVAL* [+*|*-] *interval-string interval-qualifier*

*interval-string* ::= *quote* { *year-month-literal* | *day-time-literal* }
*quote*

*year-month-literal* ::= *years-value* | [*years-value* -] *months-value*

*day-time-literal* ::= *day-time-interval* | *time-interval*

*day-time-interval* ::= *days-value* [*hours-value* [:*minutes-value*[:*seconds-value*]]]

*time-interval* ::= *hours-value* [:*minutes-value* [:*seconds-value* ] ]

| *minutes-value* [:*seconds-value* ]

| *seconds-value*

*years-value* ::= *datetime-value*

*months-value* ::= *datetime-value*

*days-value* ::= *datetime-value*

*hours-value* ::= *datetime-value*

*minutes-value* ::= *datetime-value*

*seconds-value* ::= *seconds-integer-value* [.[*seconds-fraction*] ]

*seconds-integer-value* ::= *unsigned-integer*

*seconds-fraction* ::= *unsigned-integer*

*datetime-value* ::= *unsigned-integer*

*interval-qualifier* ::= *start-field* TO *end-field* |
*single-datetime-field*

*start-field* ::= *non-second-datetime-field*
[(*interval-leading-field-precision* )]

*end-field* ::= *non-second-datetime-field* |
SECOND[(*interval-fractional-seconds-precision*)]

*single-datetime-field* ::= *non-second-datetime-field*
[(*interval-leading-field-precision*)] |
SECOND[(*interval-leading-field-precision* [,
(*interval-fractional-seconds-precision*)]

*datetime-field* ::= *non-second-datetime-field* | SECOND

*non-second-datetime-field* ::= YEAR | MONTH | DAY | HOUR | MINUTE

*interval-fractional-seconds-precision* ::= *unsigned-integer*

*interval-leading-field-precision* ::= *unsigned-integer*

*quote* ::= '

*unsigned-integer* ::= *digit...*
```

### Interval Data Types — leading/trailing fields and the Gregorian rule

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-types?view=sql-server-ver17.

"An interval consists of a set of fields. There is an implied ordering among the
fields. For example, in a year-to-month interval, the year comes first,
followed by the month. Similarly, in a day-to-minute interval, the fields are in
the order day, hour, and minute. The first field in an interval type is called
the *leading* field, or the *high-order* field. The last field is called the
*trailing* field."

"In all intervals, the leading field is not constrained by rules of the
Gregorian calendar. For example, in an hour-to-minute interval, the hour field
is not constrained to be between 0 and 23 (inclusive), as it normally is. The
trailing fields subsequent to the leading field follow the usual constraints of
the Gregorian calendar."

"There are 13 interval SQL data types and 13 interval C data types. Each of the
interval C data types uses the same structure, SQL\_INTERVAL\_STRUCT, to contain
the interval data."

| Type identifier | Class | Description |
| --- | --- | --- |
| MONTH | Year-Month | Number of months between two dates. |
| YEAR | Year-Month | Number of years between two dates. |
| YEAR\_TO\_MONTH | Year-Month | Number of years and months between two dates. |
| DAY | Day-Time | Number of days between two dates. |
| HOUR | Day-Time | Number of hours between two date/times. |
| MINUTE | Day-Time | Number of minutes between two date/times. |
| SECOND | Day-Time | Number of seconds between two date/times. |
| DAY\_TO\_HOUR | Day-Time | Number of days/hours between two date/times. |
| DAY\_TO\_MINUTE | Day-Time | Number of days/hours/minutes between two date/times. |
| DAY\_TO\_SECOND | Day-Time | Number of days/hours/minutes/seconds between two date/times. |
| HOUR\_TO\_MINUTE | Day-Time | Number of hours/minutes between two date/times. |
| HOUR\_TO\_SECOND | Day-Time | Number of hours/minutes/seconds between two date/times. |
| MINUTE\_TO\_SECOND | Day-Time | Number of minutes/seconds between two date/times. |

### Interval Data Type Precision — default leading 2 and seconds 6

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-precision?view=sql-server-ver17.

"The leading field of an interval is a signed numeric. The maximum number of
digits for the leading field is determined by a quantity called *interval
leading precision,* which is a part of the data type declaration. For example,
the declaration: INTERVAL HOUR(5) TO MINUTE has an interval leading precision of
5; the HOUR field can take values from -99999 through 99999. The interval
leading precision is contained in the SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION
field of the descriptor record."

"Any interval data type that has a SECOND field has a *seconds precision*. This
is the number of decimal digits allowed in the fractional part of the seconds
value. This is different than for other data types, where precision indicates
the number of digits before the decimal point. The seconds precision of an
interval data type is the number of digits after the decimal point. For example,
if the seconds precision is set to 6, the number 123456 in the fraction field
would be interpreted as .123456 and the number 1230 would be interpreted as
.001230. For other data types, this is referred to as scale. Interval seconds
precision is contained in the SQL\_DESC\_PRECISION field of the descriptor."

"When the SQL\_DESC\_CONCISE\_TYPE field is set to an interval data type, the
SQL\_DESC\_TYPE field is set to SQL\_INTERVAL and the
SQL\_DESC\_DATETIME\_INTERVAL\_CODE is set to the code for the interval data
type. The SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field is automatically set to
the default interval leading precision of 2, and the SQL\_DESC\_PRECISION field
is automatically set to the default interval seconds precision of 6. If either
of these values is not appropriate, the application should explicitly set the
descriptor field through a call to **SQLSetDescField**."

### Interval Data Type Length — character display length

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-length?view=sql-server-ver17.

"The following rules are used to determine the length of an interval data type
in characters. Length is expressed in number of characters. The number of bytes
depends upon the character set. The length includes the following values added
together:

- Two characters for every field in the interval that is not the leading field.
- For the leading field, the number of characters that is the express or
  implicit leading precision. If the leading precision is not specified, the
  default value is 2.
- One character for the separator between the fields.
- One plus the express or implied seconds precision. If the seconds precision is
  not specified, the default value is 6."

### SQLBindParameter — Returns and SQLSTATE

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17.

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ParameterNumber* was less than 1. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL\_C\_DEFAULT. |
| HY004 | Invalid SQL data type | The value specified for the argument *ParameterType* was neither a valid ODBC SQL data type identifier nor a driver-specific SQL data type identifier supported by the driver. |
| HY009 | Invalid argument value | (DM) The argument *ParameterValuePtr* was a null pointer, the argument *StrLen\_or\_IndPtr* was a null pointer, and the argument *InputOutputType* was not SQL\_PARAM\_OUTPUT. (DM) SQL\_PARAM\_OUTPUT, where the argument *ParameterValuePtr* was a null pointer, the C type was char or binary, and the BufferLength (*cbValueMax*) was greater than 0. |
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. (See the "Consistency Checks" section in **SQLSetDescField**.) The value specified for the argument *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY090 | Invalid string or buffer length | (DM) The value in *BufferLength* was less than 0. (See the description of the SQL\_DESC\_DATA\_PTR field in **SQLSetDescField**.) |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY105 | Invalid parameter type | (DM) The value specified for the argument *InputOutputType* was invalid. (See "Comments.") |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. The value specified for the argument *ParameterType* was a valid ODBC SQL data type identifier for the version of ODBC supported by the driver but was not supported by the driver or data source. The driver supports only ODBC 2.*x* and the argument *ValueType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and all the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *ValueType* was SQL\_C\_GUID. |

The SQLBindParameter page does **not** list `22001`, `22015`, or `22018`.
Those are conversion-time SQLSTATEs from the C to SQL: Character and Numeric
tables; the Converting Data page says they are returned by `SQLExecDirect`,
`SQLExecute`, `SQLBulkOperations`, `SQLSetPos`, or `SQLPutData`, not by the bind
itself.

### SQLBindParameter — argument rules

Verbatim from the SQLBindParameter page.

- *ValueType*: "The *ValueType* argument specifies the C data type of the
  parameter. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE,
  and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the APD. This must be one of
  the values in the [C Data Types](../appendixes/c-data-types) section of
  Appendix D: Data Types."
- *ValueType*, interval identifiers: "If the *ValueType* argument is one of the
  interval data types, the SQL\_DESC\_TYPE field of the *ParameterNumber* record
  of the APD is set to SQL\_INTERVAL, the SQL\_DESC\_CONCISE\_TYPE field of the
  APD is set to the concise interval data type, and the
  SQL\_DESC\_DATETIME\_INTERVAL\_CODE field of the *ParameterNumber* record is
  set to a subcode for the specific interval data type. ... The default interval
  leading precision (2) and default interval seconds precision (6), as set in
  the SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION and SQL\_DESC\_PRECISION fields
  of the APD, respectively, are used for the data."
- *ValueType*, `SQL_C_NUMERIC`: "If the *ValueType* argument is an
  SQL\_C\_NUMERIC data type, the default precision (which is driver-defined) and
  the default scale (0), as set in the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE
  fields of the APD, are used for the data."
- *ParameterType*: "This must be one of the values listed in the [SQL Data
  Types](../appendixes/sql-data-types) section of Appendix D: Data Types, or it
  must be a driver-specific value. This argument sets the SQL\_DESC\_TYPE,
  SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of
  the IPD."
- *ParameterType*, interval identifiers: "If *ParameterType* is one of the
  interval identifiers, the SQL\_DESC\_TYPE field of the IPD is set to
  SQL\_INTERVAL, the SQL\_DESC\_CONCISE\_TYPE field of the IPD is set to the
  concise SQL interval data type, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE
  field of the IPD is set to the appropriate interval subcode. The
  SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field of the IPD is set to the
  interval leading precision, and the SQL\_DESC\_PRECISION field is set to the
  interval seconds precision, if applicable. ..."
- *ColumnSize*: "If *ParameterType* is SQL\_CHAR, SQL\_VARCHAR,
  SQL\_LONGVARCHAR, SQL\_BINARY, SQL\_VARBINARY, SQL\_LONGVARBINARY, or one of
  the concise SQL datetime or interval data types, the SQL\_DESC\_LENGTH field
  of the IPD is set to the value of *ColumnSize*." / "If *ParameterType* is
  SQL\_DECIMAL, SQL\_NUMERIC, SQL\_FLOAT, SQL\_REAL, or SQL\_DOUBLE, the
  SQL\_DESC\_PRECISION field of the IPD is set to the value of *ColumnSize*." /
  "For other data types, the *ColumnSize* argument is ignored."
- *DecimalDigits*: "If *ParameterType* is SQL\_TYPE\_TIME,
  SQL\_TYPE\_TIMESTAMP, SQL\_INTERVAL\_SECOND, SQL\_INTERVAL\_DAY\_TO\_SECOND,
  SQL\_INTERVAL\_HOUR\_TO\_SECOND, or SQL\_INTERVAL\_MINUTE\_TO\_SECOND, the
  SQL\_DESC\_PRECISION field of the IPD is set to *DecimalDigits*. If
  *ParameterType* is SQL\_NUMERIC or SQL\_DECIMAL, the SQL\_DESC\_SCALE field of
  the IPD is set to *DecimalDigits*. For all other data types, the
  *DecimalDigits* argument is ignored."
- *BufferLength*: "For all other types of C data, the *BufferLength* argument is
  ignored. The length of the \**ParameterValuePtr* buffer (if it is a single
  element) or the length of an element in the \**ParameterValuePtr* array ... is
  assumed to be the length of the C data type."
- *StrLen\_or\_IndPtr*: "The length of the parameter value stored in
  \**ParameterValuePtr*. This is ignored except for character or binary C
  data." / "SQL\_NTS. The parameter value is a null-terminated string." /
  "SQL\_NULL\_DATA. The parameter value is NULL." / "SQL\_DEFAULT\_PARAM. A
  procedure is to use the default value of a parameter, instead of a value
  retrieved from the application. ..." / "The result of the
  SQL\_LEN\_DATA\_AT\_EXEC(*length*) macro. The data for the parameter will be
  sent with **SQLPutData**. ..."
- *StrLen\_or\_IndPtr*, null pointer: "If *StrLen\_or\_IndPtr* is a null
  pointer, the driver assumes that all input parameter values are non-NULL and
  that character and binary data is null-terminated."

### Converting Data from C to SQL Data Types — pair contract and length terms

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17.

"The tables in the following sections describe how the driver or data source
converts data sent to the data source; drivers are required to support
conversions from all ODBC C data types to the ODBC SQL data types that they
support. For a given ODBC C data type, the first column of the table lists the
legal input values of the *ParameterType* argument in **SQLBindParameter**. The
second column lists the outcomes of a test that the driver performs to determine
if it can convert the data. The third column lists the SQLSTATE returned for
each outcome by **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**,
**SQLSetPos**, or **SQLPutData**. Data is sent to the data source only if
SQL\_SUCCESS is returned."

"If the *ParameterType* argument in **SQLBindParameter** contains the identifier
of an ODBC SQL data type that is not shown in the table for a given C data type,
**SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute
violation). If the *ParameterType* argument contains a driver-specific
identifier and the driver does not support the conversion from the specific ODBC
C data type to that driver-specific SQL data type, **SQLBindParameter** returns
SQLSTATE HYC00 (Optional feature not implemented)."

- "**Byte length of data** - Number of bytes of SQL data available to send to
  the data source, whether or not the data will be truncated before it is sent
  to the data source. For string data, this does not include space for the
  null-termination character."
- "**Column byte length** - Number of bytes required to store the data at the
  data source."
- "**Character byte length** - Maximum number of bytes needed to display data in
  character form. This is as defined for each SQL data type in [Display
  Size](display-size), except character byte length is in bytes, while the
  display size is in characters."

### C Data Types — exact-numeric typedefs and `SQL_NUMERIC_STRUCT`

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17.

"ODBC C data types indicate the data type of C buffers used to store data in the
application."

| C type identifier | ODBC C typedef | C type |
| --- | --- | --- |
| SQL\_C\_CHAR | SQLCHAR \* | unsigned char \* |
| SQL\_C\_WCHAR | SQLWCHAR \* | wchar\_t \* |
| SQL\_C\_SSHORT[j] | SQLSMALLINT | short int |
| SQL\_C\_USHORT[j] | SQLUSMALLINT | unsigned short int |
| SQL\_C\_SLONG[j] | SQLINTEGER | long int |
| SQL\_C\_ULONG[j] | SQLUINTEGER | unsigned long int |
| SQL\_C\_STINYINT[j] | SQLSCHAR | signed char |
| SQL\_C\_UTINYINT[j] | SQLCHAR | unsigned char |
| SQL\_C\_SBIGINT | SQLBIGINT | \_int64[h] |
| SQL\_C\_UBIGINT | SQLUBIGINT | unsigned \_int64[h] |

**C type identifier** SQL\_C\_NUMERIC

**ODBC C typedef** SQL\_NUMERIC\_STRUCT

**C type**

```
struct tagSQL_NUMERIC_STRUCT {  
   SQLCHAR precision;  
   SQLSCHAR scale;  
   SQLCHAR sign[g];  
   SQLCHAR val[SQL_MAX_NUMERIC_LEN];[e], [f]   
} SQL_NUMERIC_STRUCT;  
```

[e] "A number is stored in the *val* field of the SQL\_NUMERIC\_STRUCT structure
as a scaled integer, in little endian mode (the leftmost byte being the
least-significant byte). For example, the number 10.001 base 10, with a scale of
4, is scaled to an integer of 100010. Because this is 186AA in hexadecimal
format, the value in SQL\_NUMERIC\_STRUCT would be "AA 86 01 00 00 ... 00", with
the number of bytes defined by the SQL\_MAX\_NUMERIC\_LEN **#define**."

[f] "The precision and scale fields of the SQL\_C\_NUMERIC data type are used for
input from an application and for output from the driver to the application.
When the driver writes a numeric value into the SQL\_NUMERIC\_STRUCT, it will
use its own driver-specific default as the value for the *precision* field, and
it will use the value in the SQL\_DESC\_SCALE field of the application
descriptor (which defaults to 0) for the *scale* field. An application can
provide its own values for precision and scale by setting the
SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE fields of the application descriptor."

[g] "The sign field is 1 if positive, 0 if negative."

[h] "\_int64 might not be supplied by some compilers."

[j] "\_SQL\_C\_SHORT, SQL\_C\_LONG, and SQL\_C\_TINYINT have been replaced in
ODBC by signed and unsigned types: SQL\_C\_SSHORT and SQL\_C\_USHORT,
SQL\_C\_SLONG and SQL\_C\_ULONG, and SQL\_C\_STINYINT and SQL\_C\_UTINYINT. An
ODBC 3\*.x\* driver that should work with ODBC 2.*x* applications should support
SQL\_C\_SHORT, SQL\_C\_LONG, and SQL\_C\_TINYINT, because when they are called,
the Driver Manager passes them through to the driver."

Footnote [f] as fetched conflicts with the KB222831 page linked from the same
section and with the frozen numeric C-struct sibling (see "Conflicts / pending",
recorded item R1).

### SQL Data Types — the concise interval identifiers

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17.

"The following table lists valid SQL type identifiers for all SQL data types.
The table also lists the name and description of the corresponding data type
from SQL-92 (if one exists)."

| SQL type identifier[1] | Typical SQL datatype[2] | Typical type description |
| --- | --- | --- |
| SQL\_INTERVAL\_MONTH[7] | INTERVAL MONTH(*p*) | Number of months between two dates; *p* is the interval leading precision. |
| SQL\_INTERVAL\_YEAR[7] | INTERVAL YEAR(*p*) | Number of years between two dates; *p* is the interval leading precision. |
| SQL\_INTERVAL\_YEAR\_TO\_MONTH[7] | INTERVAL YEAR(*p*) TO MONTH | Number of years and months between two dates; *p* is the interval leading precision. |
| SQL\_INTERVAL\_DAY[7] | INTERVAL DAY(*p*) | Number of days between two dates; *p* is the interval leading precision. |
| SQL\_INTERVAL\_HOUR[7] | INTERVAL HOUR(*p*) | Number of hours between two date/times; *p* is the interval leading precision. |
| SQL\_INTERVAL\_MINUTE[7] | INTERVAL MINUTE(*p*) | Number of minutes between two date/times; *p* is the interval leading precision. |
| SQL\_INTERVAL\_SECOND[7] | INTERVAL SECOND(*p*,*q*) | Number of seconds between two date/times; *p* is the interval leading precision and *q* is the interval seconds precision. |
| SQL\_INTERVAL\_DAY\_TO\_HOUR[7] | INTERVAL DAY(*p*) TO HOUR | Number of days/hours between two date/times; *p* is the interval leading precision. |
| SQL\_INTERVAL\_DAY\_TO\_MINUTE[7] | INTERVAL DAY(*p*) TO MINUTE | Number of days/hours/minutes between two date/times; *p* is the interval leading precision. |
| SQL\_INTERVAL\_DAY\_TO\_SECOND[7] | INTERVAL DAY(*p*) TO SECOND(*q*) | Number of days/hours/minutes/seconds between two date/times; *p* is the interval leading precision and *q* is the interval seconds precision. |
| SQL\_INTERVAL\_HOUR\_TO\_MINUTE[7] | INTERVAL HOUR(*p*) TO MINUTE | Number of hours/minutes between two date/times; *p* is the interval leading precision. |
| SQL\_INTERVAL\_HOUR\_TO\_SECOND[7] | INTERVAL HOUR(*p*) TO SECOND(*q*) | Number of hours/minutes/seconds between two date/times; *p* is the interval leading precision and *q* is the interval seconds precision. |
| SQL\_INTERVAL\_MINUTE\_TO\_SECOND[7] | INTERVAL MINUTE(*p*) TO SECOND(*q*) | Number of minutes/seconds between two date/times; *p* is the interval leading precision and *q* is the interval seconds precision. |

[1] "This is the value returned in the DATA\_TYPE column by a call to
**SQLGetTypeInfo**."

[7] "For more information about the interval SQL data types, see the [Interval
Data Types](interval-data-types) section, later in this appendix."

## Known-C-type arms and value overlap

Every C source in this slice is already known (`is_known_c_type`,
`types.rs:102`), so `SQLBindParameter` with one of them is never `HY003`: the
bind stores APD state and sends no frame. `HY003` is the SQLBindParameter row
for a `ValueType` that "was not a valid C data type or SQL\_C\_DEFAULT"; an
identifier outside the known set (for example 3) still answers `HY003`.

The identifiers overlap by value; a conversion row is selected by the *argument
position*, never by the shared number:

| Value | As *ValueType* (`SQLBindParameter`) | As *ParameterType* (`SQLBindParameter`) |
| --- | --- | --- |
| 1 | `SQL_C_CHAR` (byte string) | `SQL_CHAR` (SQL character type) |
| -8 | `SQL_C_WCHAR` (UTF-16 unit string) | `SQL_WCHAR` (SQL wide character type) |
| 2 | `SQL_C_NUMERIC` (19-byte `SQL_NUMERIC_STRUCT`) | `SQL_NUMERIC` (SQL numeric type) |
| 101-113 | `SQL_C_INTERVAL_*` (28-byte `SQL_INTERVAL_STRUCT`) | `SQL_INTERVAL_*` (concise SQL interval type) |

The exact-numeric C identifiers -26/-28/-15/-17/-16/-18/-25/-27 do not overlap
the SQL interval codes 101-113. A bind of `(ValueType, ParameterType) =
(SQL_C_CHAR, SQL_INTERVAL_YEAR)` or `(SQL_C_SLONG, SQL_INTERVAL_YEAR)` is
`SQL_SUCCESS` at the known-type gates (both identifiers pass
`is_known_c_type`/`is_known_sql_type`), which proves the two argument positions
resolve independently. The `101-113` row also means a C interval source and an
interval SQL target share a value; this slice's C sources are not interval
types, so that overlap is out of scope here (the interval sibling freezes it).

`c_type_size` (`types.rs:199`) returns the fixed read size: 1 for
`SQL_C_STINYINT`/`SQL_C_UTINYINT`, 2 for `SQL_C_SSHORT`/`SQL_C_USHORT`, 4 for
`SQL_C_SLONG`/`SQL_C_ULONG`, 8 for `SQL_C_SBIGINT`/`SQL_C_UBIGINT`, and 19 for
`SQL_C_NUMERIC`. `descriptor_c_type_size` returns `None` for `SQL_C_NUMERIC`, so
an APD record's `SQL_DESC_OCTET_LENGTH` consistency check accepts any
non-negative length for it; the exact-numeric read still uses the fixed C size.

## C source value and descriptor semantics

- **Character buffer layout.** `SQL_C_CHAR` is a `SQLCHAR *` (`unsigned char *`);
  one byte is one character in the active code page (`decode_ansi`, `CP_ACP`).
  `SQL_C_WCHAR` is a `SQLWCHAR *`; on the supported Windows target each 16-bit
  unit is one UTF-16 code unit, read little-endian. Both decode to
  `InputValue::Text`.
- **Character data length.** The host reads `StrLen_or_IndPtr` and uses it as the
  data length:
  - a null indicator pointer reads the value as NUL-terminated (`SQL_NTS`);
  - `SQL_NTS` scans to the terminator and excludes it (one NUL byte for
    `SQL_C_CHAR`, two zero bytes for `SQL_C_WCHAR`);
  - a non-negative explicit length is the byte count for both sources (the host
    convention; the parent spec's character rule says "the length indicator is
    bytes for both"), so for `SQL_C_WCHAR` the unit count is `indicator / 2`;
  - `BufferLength` is not the conversion length; the existing read guard (an
    indicator longer than a positive `BufferLength` is `HY090`) is unchanged.
- **No blank trimming for interval targets.** The C to SQL: Character page
  ignores leading and trailing blanks only "when character C data is converted
  to numeric, date, time, or timestamp SQL data"; interval is not in that list.
  The interval text is therefore used exactly as supplied: a leading or trailing
  blank is part of the text, and the text is then not a valid interval literal
  (`22018`). The output-side parser's `trim_start` (`interval.rs:206`) is not
  used for the input path for this reason.
- **Character literal grammar.** Open question Q1 decides whether the text is a
  full interval literal `INTERVAL[<sign>] 'value' <interval qualifier>` or only
  the interval-string `value` with `ParameterType` supplying the qualifier. The
  sign rule below follows the literal form: the optional `+`/`-` is outside the
  quoted value and sets `interval_sign`; the magnitude is unsigned.
- **Exact-numeric buffer layout.** Each integer C source is its C typedef's
  fixed size; the value is read as that type (`SQL_C_SLONG` is `long int`, which
  is 32-bit on the supported Windows/MSVC target). `SQL_C_NUMERIC` is the 19-byte
  `SQL_NUMERIC_STRUCT` (byte 0 precision, byte 1 signed scale, byte 2 sign, bytes
  3..19 a 16-byte little-endian magnitude); the numeric C-struct sibling freezes
  that the struct's precision and scale bytes are ignored for input and that
  the APD's precision/scale (default scale 0) describe the source value. The
  value is `sign * magnitude / 10^scale`; a source scale above 0 gives the value
  a fractional part.
- **Exact-numeric length and indicator.** Both tables say the driver "ignores
  the length/indicator value ... and assumes that the size of the data buffer is
  the size of the numeric C data type." The host reads the full fixed size for
  every indicator other than `SQL_NULL_DATA`, a data-at-execution marker, or
  `SQL_DEFAULT_PARAM`; a negative ordinary indicator does not change the fixed
  read, and `BufferLength` does not change it either. The existing bind gates still reject a negative
  `BufferLength` (`HY090`), a both-null input (`HY009`), and a null value pointer
  with an ordinary indicator (`HY009`).
- **Sign and magnitude.** A negative source value sets `interval_sign` and the
  magnitude is unsigned. For an exact numeric, the numeric's sign is the value's
  sign; for character text, the literal's optional sign is. A magnitude of zero
  is positive whatever the sign bit says (the interval sibling's frozen rule).
  For a single-field target, the leading field is the single field.
- **NULL, default, and data at execution.** `SQL_NULL_DATA` is a NULL parameter
  with no buffer read (a null `ParameterValuePtr` is permitted);
  `SQL_DEFAULT_PARAM` is the existing `07S01`; a data-at-execution marker enters
  the existing streaming path, and the assembled value enters the same
  conversion at the final `SQLParamData`. For an exact numeric the assembled
  buffer is the C type's fixed size; for a character source it is the assembled
  text.
- **Current host state.** `read_input` (649) has no `SQL_C_NUMERIC` arm (it falls
  into `other` and answers `HYC00`), and `input_from_bytes` (547) likewise. The
  family check in `check_pair` runs before the value read, so today every
  defined pair in this slice is `HYC00`; a target outside the governing table is
  `07006`. The follow-up adds the `SQL_C_NUMERIC` read arm, the exact-numeric and
  character interval decode, the `TargetFamily::Interval` arm in `convert`, and
  removes `Interval` from the three `pair_is_deferred` arms. A successful
  conversion sends one `Parameter` at execute; a rejected one sends none ("Data
  is sent to the data source only if SQL\_SUCCESS is returned").

## Pair matrix and SQLSTATE precedence

The governing table is selected by `ValueType`: the character sources use C to
SQL: Character, and the exact-numeric sources (including `SQL_C_NUMERIC`) use C
to SQL: Numeric. Exactly one family row applies per target.

| C source family | Six single-field interval targets 101-106 | Seven multi-field interval targets 107-113 | Any other SQL type |
| --- | --- | --- | --- |
| Character 1, -8 | defined; success, `22015` on a truncated field, `22018` on an invalid literal | defined; same three outcomes | governed by the parent spec's character table, not this file |
| Exact integer -26, -28, -15, -17, -16, -18 | defined; success or `22015` on truncation | `07006` (footnote [a]: interval precision is not a single field) | governed by the parent spec's exact-numeric rows, not this file |
| `SQL_C_SBIGINT` -25, `SQL_C_UBIGINT` -27 | open Q4: included (success/`22015`) or excluded (`07006`) | `07006` (footnote [a]) | parent spec |
| `SQL_C_NUMERIC` 2 | defined; success or `22015` on truncation | `07006` (footnote [a]) | parent spec (the numeric C-struct sibling freezes the non-interval pairs) |
| Approximate 7, 8; Bit -7; Binary -2; Date/Time/Timestamp 91/92/93 and 9/10/11; GUID -11 | `07006` (target not in the governing table) | `07006` | parent spec |
| `SQL_C_DEFAULT` 99 | outside this slice; `HYC00` today | same | parent spec |

`07006` is the undefined-pair state. `HYC00` is only the current frozen deferral
for a *defined* pair; the follow-up implements every defined pair in this slice,
so these pairs no longer answer `HYC00`. The other deferred families remain
`HYC00` until their own slices: the interval C sources, `SQL_C_GUID`,
character-to-binary, and the non-interval `SQL_C_NUMERIC` pairs.

Precedence, in order:

1. **Bind-time gates.** Unchanged from the parent spec: `ParameterNumber` below
   1 `07009`; an unknown kind `HY105` (the streamed kinds `HYC00`); an unknown C
   type `HY003`; an unknown SQL type `HY004`; both `ParameterValuePtr` and
   `StrLen_or_IndPtr` null `HY009`; a negative `BufferLength` `HY090`; an
   unrepresentable mapped `ColumnSize` or a mapped negative `DecimalDigits`
   `HY104`. A bind stores APD/IPD state and sends no frame.
2. **Indicator read.** The indicator is read before the family check. A null
   indicator pointer reads a character source as `SQL_NTS` and a fixed one as an
   ordinary length; `SQL_NULL_DATA` produces no C value; a data-at-execution
   marker enters the streaming path; `SQL_DEFAULT_PARAM` is `07S01` (even for an
   undefined pair, because this check precedes the family check); another
   negative indicator other than `SQL_NTS` is the existing `HY090` for a
   character source, while an exact-numeric source ignores the indicator.
3. **Family check.** A target not in the governing table is `07006`; the exact
   numeric and `SQL_C_NUMERIC` sources reach only a single-field target
   (footnote [a]). A defined pair this slice defers is `HYC00` today; the
   follow-up removes that state for this slice. `07006` wins over `HYC00` for an
   undefined target even on a deferred source.
4. **NULL.** On a defined pair, `SQL_NULL_DATA` is a NULL parameter with no
   buffer read. On an undefined pair the family check still runs in `convert`,
   so `SQL_NULL_DATA` is `07006`.
5. **Character literal validity (`22018`).** With a defined, implemented pair,
   the character text is parsed against the target's interval precision. Text
   that is not a valid interval literal is `22018`: malformed or missing
   separators, a non-digit field, more or fewer fields than the target has, a
   trailing field outside its Gregorian-calendar range, a qualifier that does not
   name the target (under Q1 option (a)), and leading or trailing blanks.
6. **Field precision (`22015`).** A valid interval value with a field that does
   not fit the target's precision is `22015`:
   - exact numeric: whole digits beyond the leading precision (default 2, so a
     magnitude of 100 or more), a nonzero fraction on a non-SECOND single-field
     target, or a fraction beyond the seconds precision on `SQL_INTERVAL_SECOND`
     (default 6, or `DecimalDigits`);
   - character: the same field-level overflows, subject to open question Q3 for
     a leading-field overflow.
7. **Success.** The host holds the converted interval value host-locally (see
   "Frozen wire scope"); the wire has no interval value variant, so no frame
   can carry it. A rejected conversion sends no frame either.

There is no `22003` and no `01S07` in the numeric interval row; a value that
does not fit a field is a truncation (`22015`), not a range error. `22015` and
`22018` are conversion-time states, not bind-time states.

## ColumnSize, DecimalDigits, leading precision, and display length

- **Leading precision is the default 2.** SQLBindParameter's *ValueType*
  interval paragraph and the Interval Data Type Precision page both fix the
  default interval leading precision at 2. The bind path has no
  `SQL_DESC_DATETIME_INTERVAL_PRECISION` override, so the follow-up applies 2; a
  leading field of 0..=99 fits, and 100 or more does not.
- **Seconds precision is the default 6 unless `DecimalDigits` sets it.**
  `DecimalDigits` maps to the IPD `SQL_DESC_PRECISION` only for
  `SQL_INTERVAL_SECOND` (106), `SQL_INTERVAL_DAY_TO_SECOND` (110),
  `SQL_INTERVAL_HOUR_TO_SECOND` (112), and `SQL_INTERVAL_MINUTE_TO_SECOND` (113)
  (`decimal_digits_is_mapped`). For every other interval target it is ignored.
  A negative `DecimalDigits` on a mapped target is the bind-time `HY104`
  (unchanged from the interval sibling); on an ignored target it binds
  `SQL_SUCCESS`.
- **`ColumnSize` maps to the IPD `SQL_DESC_LENGTH`, not the leading precision.**
  For a concise interval target it does not bound a field of the value. Open
  question Q2 asks whether it is also a conversion-time display-length test.
  An unrepresentable `ColumnSize` on a mapped type is the bind-time `HY104`
  (`column_size_is_mapped` includes all thirteen interval types).
- **Character display length (context for Q2).** The Interval Data Type Length
  rules give the character count with the defaults (leading 2, seconds 6):

  | Interval type | Length | Form |
  | --- | --- | --- |
  | YEAR, MONTH, DAY, HOUR, MINUTE | 2 | leading field only |
  | SECOND | 9 | `ss.ffffff` |
  | YEAR\_TO\_MONTH | 5 | `yy-mm` |
  | DAY\_TO\_HOUR | 5 | `dd hh` |
  | DAY\_TO\_MINUTE | 8 | `dd hh:mm` |
  | DAY\_TO\_SECOND | 18 | `dd hh:mm:ss.ffffff` |
  | HOUR\_TO\_MINUTE | 5 | `hh:mm` |
  | HOUR\_TO\_SECOND | 15 | `hh:mm:ss.ffffff` |
  | MINUTE\_TO\_SECOND | 12 | `mm:ss.ffffff` |

  The formula does not reserve a character for the sign; the display length is
  not a conversion bound under Q2 option (a).

## Frozen wire scope

`proto/statement.proto` carries `Parameter.value` as a `Cell`, and `Cell`'s
`Value` has integer, decimal, double, bit, text, timestamp, and binary kinds but
no interval kind. A successful conversion to a concise interval SQL target has
no wire representation, so every interval-target success row is a host-local
Rust unit test for the follow-up. This fixture proposes no proto or wire change,
and no protocol decision is required now. A rejected conversion sends no frame
("Data is sent to the data source only if SQL\_SUCCESS is returned"), so the
error rows need no wire representation either.

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. Notation:
`CS/DD` = `SQLBindParameter` `ColumnSize`/`DecimalDigits`; "Frame" says whether
the mock must receive a request (a bind never sends one; a rejected conversion
sends none; a successful interval-target conversion has no wire variant). The
Value column shows the interval-string; under Q1 option (a) each is used inside
`INTERVAL '<value>' <qualifier>` (sign outside the quotes), and under option
(b) it is the value only. Every case is a direct Rust unit test in `mod tests`
of `sdk/src/odbc/convert/parameter.rs` unless a row says otherwise.

| Case | API | ValueType | ParameterType | CS/DD | Value / indicator | Expected | Frame |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_character_interval_is_a_known_pair` | `SQLBindParameter` | 1 | `SQL_INTERVAL_DAY` (103) | 8/0 | text | `SQL_SUCCESS`; `ValueType` 3 is `HY003` | no (bind only) |
| `bind_parameter_exact_numeric_interval_is_a_known_pair` | `SQLBindParameter` | `SQL_C_SLONG` (-16); `SQL_C_NUMERIC` (2) | 101; 106 | 2/0; 2/0 | fixed; 19-byte struct | `SQL_SUCCESS` each | no (bind only) |
| `bind_parameter_interval_scalar_bind_gates` | `SQLBindParameter` | 1 | 106; 101 | oversized; -1 | text | oversized `ColumnSize` `HY104`; negative DD on 106 `HY104`, on 101 ignored (`SQL_SUCCESS`); `BufferLength` -1 `HY090` | no |
| `character_interval_text_to_all_thirteen_targets` | conversion | 1 | 101..113 | target display length / 0 | a valid literal for each target | `Ok`; each target gets its interval value | host-local |
| `wide_character_interval_text_converts_like_ansi` | conversion | `SQL_C_WCHAR` (-8) | 101..113 | target display length / 0 | a valid wide literal for each target (indicator in bytes) | `Ok`; same value as ANSI | host-local |
| `character_interval_text_uses_its_indicator` | conversion | 1 | 101 | 2/0 | `SQL_NTS`; explicit length | `Ok`; the same value | host-local |
| `character_interval_text_is_not_blank_trimmed` | conversion | 1 | 101 | 2/0 | `" 1"`, `"1 "` | `Err 22018` each | no |
| `character_interval_literal_sign_sets_the_sign` | conversion | 1 | 101 | 3/0 | `INTERVAL -'1' YEAR` (Q1 a) | `Ok`; sign 1, magnitude 1 | host-local |
| `character_interval_text_malformed_is_22018` | conversion | 1 | 101; 108 | 8/0 | `"1:2"` for YEAR; missing separator for DAY TO HOUR | `Err 22018` each | no |
| `character_interval_text_calendar_trailing_field_is_22018` | conversion | 1 | 107; 108; 113 | 8/0 | `"1-13"`; `"1 24"`; `"1:125"` | `Err 22018` each | no |
| `character_interval_text_leading_precision_overflow` | conversion | 1 | 101 | 3/0 | `"123"` | OPEN Q3: `22015` (a) or `22018` (b) | no |
| `character_interval_text_seconds_precision_truncation_is_22015` | conversion | 1 | 106 | 2/0 then 2/3 | `"1.1234567"` then `"1.1234"` | default 6: `Err 22015`; DD 3: `Err 22015`; `"1.123"` DD 3: `Ok` | 22015: no; success: host-local |
| `character_interval_column_size_is_not_a_bound` | conversion | 1 | 101 | 0/0 then 1/0 | `"1"` | OPEN Q2: `Ok` (a) or `Err 22001` (b) | host-local / no |
| `exact_numeric_integer_to_the_six_single_field_targets` | conversion | `SQL_C_SLONG` (-16) | 101..106 | 2/0 | 42 | `Ok` for each; 42 in the single field | host-local |
| `exact_numeric_each_integer_c_type_reads_its_fixed_size` | conversion | -26, -28, -15, -17, -16, -18 | 101 | 2/0 | 42 at each C width | `Ok`; the same magnitude | host-local |
| `exact_numeric_numeric_struct_to_a_single_field_target` | conversion | `SQL_C_NUMERIC` (2) | 101..106 | 2/0; 2/2 | 12 (APD scale 0) for 101..105; 12.34 (APD scale 2) for 106 | `Ok` for each of the six | host-local |
| `exact_numeric_leading_precision_overflow_is_22015` | conversion | `SQL_C_SLONG`; `SQL_C_ULONG` | 101 | 2/0 | 100; `u32::MAX` | `Err 22015` each | no |
| `exact_numeric_fraction_to_a_non_second_interval_is_22015` | conversion | `SQL_C_NUMERIC` | 101 | 2/0 | 12.5 (scale 1) | `Err 22015` | no |
| `exact_numeric_fraction_beyond_seconds_precision_is_22015` | conversion | `SQL_C_NUMERIC` | 106 | 2/6 then 2/2 | 1.1234567 (scale 7), then 1.23 (scale 2) | default 6: `Err 22015`; DD 2: `Ok` | 22015: no; success: host-local |
| `exact_numeric_negative_sets_the_sign_and_unsigned_magnitude` | conversion | `SQL_C_SLONG` | 101 | 2/0 | -63; 0 | `Ok` sign 1 magnitude 63; magnitude 0 is positive | host-local |
| `exact_numeric_ignores_indicator_and_buffer_length` | conversion | `SQL_C_SLONG` | 101 | 2/0 | indicator 0, 99, `SQL_NTS`; `BufferLength` 0, 1 | `Ok` each; 4 bytes read | host-local |
| `exact_numeric_multi_field_interval_is_07006` | conversion | `SQL_C_SLONG`; `SQL_C_NUMERIC` | 110; 107..113 | 8/0 | 42; 19-byte struct | `Err 07006` each | no |
| `approximate_bit_binary_temporal_guid_to_interval_is_07006` | conversion | `SQL_C_DOUBLE` (8), `SQL_C_FLOAT` (7), `SQL_C_BIT` (-7), `SQL_C_BINARY` (-2), `SQL_C_TYPE_DATE` (91), `SQL_C_TYPE_TIME` (92), `SQL_C_TYPE_TIMESTAMP` (93), `SQL_C_GUID` (-11) | 101 | 2/0 | one value each | `Err 07006` each | no |
| `character_interval_null_data_is_a_null_parameter` | conversion | 1 | 101 (defined); `SQL_REAL` (undefined) | 2/0 | `SQL_NULL_DATA`; null value pointer | defined: NULL `Cell`; undefined: `Err 07006` | defined: host-local; undefined: no |
| `exact_numeric_interval_null_data_is_a_null_parameter` | conversion | `SQL_C_SLONG` | 101 (defined); 110 (undefined) | 2/0 | `SQL_NULL_DATA`; null value pointer | defined: NULL `Cell`; undefined: `Err 07006` | defined: host-local; undefined: no |
| `interval_scalar_default_param_is_07s01` | conversion | 1; `SQL_C_SLONG` | 101; 110 | 2/0 | `SQL_DEFAULT_PARAM` | `Err 07S01` each (the default check precedes the family check) | no |
| `character_interval_data_at_execution_runs_the_pair_check` | `SQLExecDirect`, `SQLParamData`, `SQLPutData` | 1 | 101 (defined); `SQL_REAL` (undefined) | 2/0 | `SQL_DATA_AT_EXEC`, then the text | defined: `SQL_NEED_DATA`, final `Ok`; undefined: `Err 07006` at the final `SQLParamData`, no frame | defined: host-local; undefined: no |
| `exact_numeric_interval_data_at_execution_runs_the_pair_check` | `SQLExecDirect`, `SQLParamData`, `SQLPutData` | `SQL_C_SLONG` | 101 (defined); 110 (undefined) | 2/0 | `SQL_DATA_AT_EXEC`, then 4 bytes | defined: `SQL_NEED_DATA`, final `Ok`; undefined: `Err 07006`, no frame | defined: host-local; undefined: no |

Green today: every bind-gate row, every `07006` row (multi-field exact numeric,
approximate/bit/binary/temporal/GUID), `07S01`, and the undefined-pair NULL and
data-at-execution rows. Red today with `HYC00` and green in the follow-up: every
defined character and exact-numeric conversion row (success, `22015`, `22018`),
the defined-pair NULL row, and the defined-pair data-at-execution row.

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(ValueType = 1/-8/-26/-28/-15/-17/-16/-18/-25/-27/2, ParameterType = an interval SQL type)` | `SQL_SUCCESS` | — | both identifiers are known; the bind stores APD/IPD state and sends nothing |
| `SQLBindParameter(..., ValueType = 3)` | `SQL_ERROR` | `HY003` | outside the known C set |
| `SQLBindParameter(..., an unrepresentable mapped ColumnSize)` | `SQL_ERROR` | `HY104` | mapped concise interval target |
| `SQLBindParameter(..., DecimalDigits < 0)` on a seconds-bearing interval target | `SQL_ERROR` | `HY104` | mapped seconds precision |
| `SQLBindParameter(..., DecimalDigits < 0)` on a non-seconds-bearing interval target | `SQL_SUCCESS` | — | ignored |
| execute character data to any of 101..113, valid value, no field truncated | `SQL_SUCCESS` | — | C to SQL: Character interval row, first test |
| execute character data to an interval target, a field is truncated | `SQL_ERROR` | `22015` | interval row, second test (leading field subject to Q3) |
| execute character data to an interval target, not a valid literal | `SQL_ERROR` | `22018` | interval row, third test |
| execute exact integer / `SQL_C_NUMERIC` to 101..106, value fits | `SQL_SUCCESS` | — | C to SQL: Numeric interval row, first test |
| execute exact numeric to 101..106, a field is truncated (whole digits, non-SECOND fraction, or seconds fraction) | `SQL_ERROR` | `22015` | interval row, second test |
| execute exact numeric to 107..113 | `SQL_ERROR` | `07006` | footnote [a]: interval precision is not a single field |
| execute `SQL_C_SBIGINT`/`SQL_C_UBIGINT` to 101..106 | `SQL_SUCCESS` (a) / `SQL_ERROR` (b) | — / `07006` (b) | open Q4 |
| execute an approximate, bit, binary, date, time, timestamp, or GUID source to any interval target | `SQL_ERROR` | `07006` | target not in the governing table |
| execute with indicator 0, 99, or `SQL_NTS` on an exact-numeric source | `SQL_SUCCESS` | — | length/indicator paragraph; fixed-size read |
| execute character data with `SQL_NTS` or an explicit length | `SQL_SUCCESS` | — | the indicator is the data length |
| execute with `SQL_NULL_DATA` on a defined pair | `SQL_SUCCESS`; NULL parameter | — | family check precedes the NULL value |
| execute with `SQL_NULL_DATA` on an undefined pair | `SQL_ERROR` | `07006` | family check precedes the NULL value |
| execute with `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | existing frozen rule |
| data-at-execution to a defined pair | `SQL_NEED_DATA`; then `SQL_SUCCESS` | — | existing streaming path; the assembled value enters the same conversion |
| data-at-execution to an undefined pair | `SQL_ERROR` | `07006` | family check at the final `SQLParamData` |

## Host-local unit-test contract

These are direct Rust unit tests, not replay scenarios. They go in the existing
`mod tests` of `sdk/src/odbc/convert/parameter.rs` (starts at 2489). Cite the
real helpers: `binding` at 2492, `kind_of` at 2505, `character_binding` at 2806
(hardcodes `SQL_C_CHAR`), `struct_binding` at 3312, `byte_binding` at 3325
(already takes a `value_type` and a mutable byte buffer), `materialize_one` at
3347, and `parameter_values`. `read_input` is at 649, `input_from_bytes` at 547,
`convert` at 919, `check_pair` at 316, `pair_is_defined` at 209, and
`pair_is_deferred` at 300. `materialize_one` panics on a NULL cell, so the NULL
cases call `parameter_values` and inspect the `Cell` directly.

The character tests need a wide-source helper, as the character-binary sibling
notes: either `character_binding_as(value_type, ...)` or a
`wide_character_binding` that sets `value_type = SQL_C_WCHAR` and a UTF-16 byte
buffer whose indicator is in bytes. The exact-numeric tests use
`struct_binding` (or a small `byte_binding` for `SQL_C_NUMERIC`). Because the
wire has no interval value variant, the success rows assert the host-local
converted interval value through the module-private `convert` (or an equivalent
host-local accessor), never through a wire `Cell` kind; the error rows assert
`ConvertError::sql_state` through `materialize_one`.

| Proposed test | Input | Expected | State today |
| --- | --- | --- | --- |
| `character_interval_is_a_known_pair` | bind `(1, 103)`; `ValueType` 3 | `SQL_SUCCESS`; `HY003` | green (bind gate only) |
| `exact_numeric_interval_is_a_known_pair` | bind `(-16, 101)`, `(2, 106)` | `SQL_SUCCESS` each | green (bind gate only) |
| `interval_scalar_bind_mapped_arguments` | oversized `ColumnSize`; negative DD on 106/101; `BufferLength` -1 | `HY104`; `HY104`/success; `HY090` | green |
| `character_interval_text_converts_to_all_thirteen_targets` | a valid literal for each of 101..113 | `Ok`; each target gets its interval value | red `HYC00` |
| `wide_character_interval_text_converts_like_ansi` | wide literal for each of 101..113, indicator in bytes | `Ok`; same value | red `HYC00` |
| `character_interval_text_uses_its_indicator` | `SQL_NTS` then an explicit length, 101 | the same `Ok` value | red `HYC00` |
| `character_interval_text_is_not_blank_trimmed` | `" 1"`, `"1 "`, 101 | `Err 22018` | red `HYC00` |
| `character_interval_literal_sign_sets_the_sign` | `INTERVAL -'1' YEAR`, 101 (Q1 a) | `Ok`; sign 1, magnitude 1 | red `HYC00` |
| `character_interval_text_malformed_is_22018` | `"1:2"` for YEAR; missing separator for 108 | `Err 22018` | red `HYC00` |
| `character_interval_text_calendar_trailing_field_is_22018` | `"1-13"` (107), `"1 24"` (108), `"1:125"` (113) | `Err 22018` | red `HYC00` |
| `character_interval_text_leading_precision_overflow` | `"123"`, 101 | OPEN Q3: `22015` or `22018` | red `HYC00` |
| `character_interval_text_seconds_precision_truncation_is_22015` | `"1.1234567"` default 6; `"1.1234"` DD 3; `"1.123"` DD 3 | `22015`; `22015`; `Ok` | red `HYC00` |
| `character_interval_column_size_is_not_a_bound` | `"1"`, 101, CS 0 then 1 | OPEN Q2: `Ok` or `22001` | red `HYC00` |
| `exact_numeric_integer_to_the_six_single_field_targets` | 42 as `SQL_C_SLONG`, 101..106 | `Ok` each, 42 in the single field | red `HYC00` |
| `exact_numeric_each_integer_c_type_reads_its_fixed_size` | 42 as each of -26/-28/-15/-17/-16/-18, 101 | `Ok`, the same magnitude | red `HYC00` |
| `exact_numeric_numeric_struct_to_a_single_field_target` | `SQL_NUMERIC_STRUCT` 12 (APD scale 0) to 101..105; 12.34 (APD scale 2) to 106 | `Ok` each | red `HYC00` |
| `exact_numeric_leading_precision_overflow_is_22015` | 100 as `SQL_C_SLONG`, `u32::MAX` as `SQL_C_ULONG`, 101 | `Err 22015` each | red `HYC00` |
| `exact_numeric_fraction_to_a_non_second_interval_is_22015` | 12.5 (scale 1) to 101 | `Err 22015` | red `HYC00` |
| `exact_numeric_fraction_beyond_seconds_precision_is_22015` | 1.1234567 (scale 7) default 6; 1.23 (scale 2) DD 2, 106 | `22015`; `Ok` | red `HYC00` |
| `exact_numeric_negative_sets_the_sign_and_unsigned_magnitude` | -63 and 0 as `SQL_C_SLONG`, 101 | sign 1 magnitude 63; magnitude 0 is positive | red `HYC00` |
| `exact_numeric_ignores_indicator_and_buffer_length` | indicator 0/99/`SQL_NTS`; `BufferLength` 0/1, 101 | the same `Ok` each; 4 bytes read | red `HYC00` |
| `exact_numeric_multi_field_interval_is_07006` | 42 to 110; `SQL_C_NUMERIC` to 107..113 | `Err 07006` each | green |
| `approximate_bit_binary_temporal_guid_to_interval_is_07006` | 7, 8, -7, -2, 91, 92, 93, -11 to 101 | `Err 07006` each | green |
| `character_interval_null_data_is_a_null_parameter` | `SQL_NULL_DATA`, 101 then `SQL_REAL` | NULL `Cell`; `Err 07006` | defined red `HYC00`; undefined green |
| `exact_numeric_interval_null_data_is_a_null_parameter` | `SQL_NULL_DATA`, 101 then 110 | NULL `Cell`; `Err 07006` | defined red `HYC00`; undefined green |
| `interval_scalar_default_param_is_07s01` | `SQL_DEFAULT_PARAM`, 101 and 110 | `Err 07S01` each | green |
| `character_interval_data_at_execution_runs_the_pair_check` | assembled text, 101 then `SQL_REAL` | `Ok`; `Err 07006` | defined red `HYC00`; undefined green |
| `exact_numeric_interval_data_at_execution_runs_the_pair_check` | 4 assembled bytes, 101 then 110 | `Ok`; `Err 07006` | defined red `HYC00`; undefined green |

The existing tests the follow-up must update:

- `undefined_and_deferred_pairs_follow_the_family_check` (`parameter.rs:3869`):
  its character-to-interval assertion (3892-3899) currently asserts `HYC00`;
  the follow-up changes it to the implemented success/`22018` behavior. The
  numeric, GUID, and character-to-binary blocks in the same test are unchanged.
- `interval_and_guid_family_boundaries_follow_the_tables` (`parameter.rs:3903`):
  the exact-numeric `SQL_C_SLONG -> SQL_INTERVAL_YEAR` assertion (3925-3928)
  currently asserts `HYC00`; the follow-up changes it to the implemented
  success/`22015` behavior. The exact `SQL_C_SLONG ->
  SQL_INTERVAL_DAY_TO_SECOND` assertion (3929-3932) stays `07006`, the
  `SQL_C_NUMERIC -> SQL_INTERVAL_DAY_TO_SECOND` assertion (3938-3944) stays
  `07006`, and the GUID and interval-source blocks are unchanged by this spec.
  Add the `SQL_C_NUMERIC -> SQL_INTERVAL_YEAR` success and the character
  success/`22018` assertions here.
- `bit_to_interval_is_undefined` (`parameter.rs:3975`) is unchanged; it guards
  the bit-source side and the C to SQL: Bit table has no interval row.
- Integration tests in
  `test-harness/tests/statement_parameter_conversions.rs`:
  `bind_parameter_deferred_sources_are_hyc00` (1923) has no
  character/exact-numeric-to-interval row, so it stays as written;
  `bind_parameter_deferred_sources_still_reject_undefined_targets` (1969) stays
  `07006`; `bind_parameter_exact_numeric_to_multi_field_interval_is_undefined`
  (2038) stays `07006`; and
  `bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets`
  (2061) is an interval *source* test and stays. No integration success case is
  added: the wire has no interval value variant, so an execute-against-mock
  interval-target success cannot be modeled (see "Frozen wire scope").
- The parent-spec deferred rows
  (`bind_parameter_input_character_binary_deferred` and the lines
  "character sources to the binary and interval SQL targets" / "exact numeric
  sources to the single-field interval SQL targets") stay as written until this
  follow-up lands; this spec does not edit the parent.

## Replay plan

- **DriverApi methods needed:** none new. `bind_parameter`, `exec_direct`,
  `param_data`/`put_data`, and `expect_sqlstate` exist. The follow-up adds host
  conversion logic, a `SQL_C_NUMERIC` read arm, and a host interval value; no
  entrypoint, wire message, wide form, or mock change.
- **Replay test location and scenario filter:** `mod tests` of
  `sdk/src/odbc/convert/parameter.rs`, extended with a wide-source helper and an
  exact-numeric/`SQL_C_NUMERIC` binding helper. The data-at-execution defined
  and undefined rows use the existing streaming harness in
  `test-harness/tests/statement_parameter_conversions.rs` only for the pair
  check; their success conversion is host-local. There is no `--replay` filter,
  no `ScenarioDefinition`, and no `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Classification:** no `ScenarioDefinition` exists for this contract, so
  there is no `replay`/`portability` value to classify; every case is a
  host-local SDK case.
- **Per-case outcome:** green today: every bind-gate row, every `07006` row,
  `07S01`, and the undefined-pair NULL and data-at-execution rows. Red today
  with `HYC00` and green in the follow-up: every defined character and
  exact-numeric conversion row (success, `22015`, `22018`), the defined-pair
  NULL row, and the defined-pair data-at-execution row.
- **Assertions:** a successful conversion asserts `Ok` and the exact host-local
  interval value (type code, sign, and slots) through the module-private
  `convert`; a rejected conversion asserts `Err` and the expected `sql_state`;
  the NULL case asserts the `Cell` from `parameter_values` has `null == true`
  with no value. No mock frame is asserted for an interval-target success
  because the wire carries no interval value.
- **Mock observability:** none for interval-target success. A rejected
  conversion sends no frame, and the existing `config.reported()` unchanged
  assertion covers it. The mock's `parameter_literal` (`mock_sidecar.rs:4710`)
  quotes text and rejects binary, and has no interval literal form, so it cannot
  model a successful interval target.
- **Validation:** after the follow-up,
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` and
  `cargo test -q -p flex-odbc-test-harness --test statement_parameter_conversions -- --test-threads=1`
  (PowerShell). This fixture changes no code, so it runs no test.

## Resolved decisions

- **(a) The pair matrix follows the two function-specific rows.** C to SQL:
  Character's "All SQL interval types" row gives the character sources all
  thirteen interval targets. C to SQL: Numeric's row names only the six
  single-field targets, and footnote [a] says "Exact numeric C data types
  cannot be converted to an interval SQL type whose interval precision is not a
  single field", so an exact numeric or `SQL_C_NUMERIC` source to a multi-field
  target is `07006`. The approximate, bit, binary, date, time, timestamp, and
  GUID sources are absent from both tables, so they are `07006`.
- **(b) `07006` is undefined; `HYC00` is only the deferred state of a defined
  pair.** The follow-up makes the defined pairs in this slice implemented, so
  they no longer answer `HYC00`. The other deferred families (interval C
  sources, GUID, character-to-binary, non-interval `SQL_C_NUMERIC`) keep
  `HYC00` until their own slices. `HYC00` is never a substitute for `07006`.
- **(c) Leading precision is the default 2; seconds precision is 6 unless
  `DecimalDigits` sets it.** The SQLBindParameter *ValueType* interval
  paragraph and the Interval Data Type Precision page fix both defaults. The
  bind path has no leading-precision override, so the follow-up applies 2.
  `DecimalDigits` maps only to the four seconds-bearing targets; on every other
  interval target it is ignored. The bind-time `HY104` for an unrepresentable
  `ColumnSize` or a mapped negative `DecimalDigits` is unchanged and is
  distinct from the conversion-time `22015`.
- **(d) A field that does not fit is `22015`, not `22003` or `01S07`.** The
  numeric interval row's only failing state is "Data truncated."; there is no
  range-error and no fractional-truncation state. For an exact numeric source,
  whole digits beyond the leading precision, a nonzero fraction on a non-SECOND
  single-field target, and a fraction beyond the seconds precision on
  `SQL_INTERVAL_SECOND` are all `22015`. A whole magnitude of 100 or more does
  not fit the default leading precision 2; if Q4 includes `SQL_C_UBIGINT`, a
  value above `i64::MAX` is simply a magnitude above 99, hence `22015`, not
  `22003`.
- **(e) A negative value sets `interval_sign`; the magnitude is unsigned.** The
  Interval Literals page puts the optional sign outside the quoted value, and
  the Interval Data Type Precision page calls the leading field "a signed
  numeric"; the interval sibling freezes the C structure's `interval_sign` as
  `SQL_TRUE` for a negative leading field with an unsigned magnitude. For an
  exact numeric the numeric's sign is used; for character text the literal's
  sign is used. A magnitude of zero is positive.
- **(f) Exact-numeric sources ignore the indicator and `BufferLength`; the read
  is the fixed C size.** The C to SQL: Numeric page, the only interval-relevant
  table with this sentence, says the driver "ignores the length/indicator value
  ... and assumes that the size of the data buffer is the size of the numeric C
  data type." A character source instead uses its indicator (see (g)). The
  fixed sizes are 1/2/4/8 bytes for the integer C types and 19 for
  `SQL_C_NUMERIC`. `SQL_C_NUMERIC`'s source
  precision/scale come from the APD (default scale 0), and its struct precision
  and scale bytes are ignored for input, as the numeric C-struct sibling
  freezes. The existing bind gates still reject a negative `BufferLength`
  (`HY090`) and a null value pointer with an ordinary indicator (`HY009`).
- **(g) Character sources use the indicator, and its length is bytes for both
  ANSI and wide.** `SQL_NTS` scans to the terminator and excludes it; an
  explicit non-negative length is a byte count, so a wide source's unit count is
  `indicator / 2`. `BufferLength` is not the conversion length. The interval
  text is ASCII, so on a success path the character count equals the byte count
  for ANSI and the unit count for wide.
- **(h) Interval targets do not trim blanks.** The C to SQL: Character
  blank-trimming sentence names only numeric, date, time, and timestamp SQL
  data. A leading or trailing blank is part of the interval text and makes it
  invalid (`22018`). The output-side parser's `trim_start` is not used for the
  input path.
- **(i) The family check precedes every value and length state.** The indicator
  is classified first: `SQL_DEFAULT_PARAM` is `07S01` even for an undefined
  pair, and `SQL_NULL_DATA` returns no C value but the family check in
  `convert` still screens it; both keep their current ordering. A
  data-at-execution marker enters the existing streaming path, and the
  assembled bytes reach `input_from_bytes`, where the same family check applies
  (an undefined pair is `07006`; a defined pair is implemented in the
  follow-up). Then an undefined pair is `07006` and a defined pair the slice
  defers is `HYC00`; only then are literal validity (`22018`) and field
  precision (`22015`) applied. For an exact numeric there is no
  literal-validity state.
- **(j) A truncation state presupposes a valid value.** For character text, a
  malformed separator, a non-digit field, the wrong field count, a
  calendar-invalid trailing field, a qualifier mismatch (under Q1 option (a)),
  or a blank makes the text invalid (`22018`); only a well-formed value whose
  field overflows the target precision is `22015`. The leading-field overflow
  is the one contested case (Q3).
- **(k) Host-local success and data-at-execution.** The wire has no interval
  value variant, so an interval-target success is proven host-locally; this
  fixture proposes no proto change. Data-at-execution enters the same conversion
  at the final `SQLParamData`, after the family check; a rejected pair sends no
  frame.

## Conflicts / pending

### Q1 — character literal grammar (OPEN)

The C to SQL: Character row's first two outcomes say "valid *interval value*"
and its third says "not a valid interval literal"; the Interval Literals page
and the BNF define the literal as `INTERVAL[<sign>] 'value' <qualifier>`.

- **(a) Full interval literal (recommended).** The character value must be a
  complete `INTERVAL[<sign>] 'value' <interval qualifier>`. The host already
  parses this form at `sdk/src/odbc/convert/interval.rs:205`, and the table's own
  third outcome uses the literal. Sub-question: must the literal's qualifier
  match `ParameterType`? Recommended: yes, a mismatch is `22018` (the text is a
  valid literal but not a valid value for the target; the output-side
  `text_to_fixed` already answers invalid on a type mismatch).
- **(b) Interval-string value only.** The character value is only the quoted
  `value`, and `ParameterType` supplies the qualifier. The BNF's
  `interval-string` has no sign, so under (b) a negative character value is not
  expressible unless the host accepts a leading `-`/`+` as its own extension;
  that consequence must be decided with the option.
- **Sign position.** The BNF and the Interval Literals examples put the
  optional sign outside the quoted string (`{INTERVAL -'16 ...'}`), while the
  existing output-side parser accepts it inside the quotes
  (`INTERVAL '-63' YEAR`, `sdk/src/odbc/convert/interval.rs:477`). The
  follow-up must accept the reference form (sign outside the quotes); it may
  keep the inside form as a host extension. The conformance cases state the
  form they use.
- **Ask:** which grammar does the character source use, and under (a) must the
  literal qualifier equal `ParameterType` (mismatch -> `22018`) or is it ignored?
  The accepted-text success and `22018` cases depend on this.

### Q2 — `ColumnSize` as a conversion bound (OPEN)

The interval row tests only the value's validity and field precision; it has no
column-length test, unlike the character table's character-target rows.

- **(a) Not a conversion bound (recommended).** `ColumnSize` maps to the IPD
  `SQL_DESC_LENGTH`; it does not bound the value and no `22001` exists for this
  row. The row's outcomes are a closed list (n/a / `22015` / `22018`).
- **(b) Display-length bound -> `22001`.** `ColumnSize` below the interval
  type's character display length (2/5/8/9/12/15/18, plus one for a negative
  sign) is `22001`.
- **Ask:** does a short or zero `ColumnSize` produce `22001`, or is it ignored by
  the conversion? This decides `character_interval_column_size_is_not_a_bound`.

### Q3 — leading-field overflow of character text (OPEN)

The function-specific C to SQL: Character row calls a valid value with a
truncated field `22015`; the Interval Literals invalid-literal table calls a
leading-precision overflow invalid. The two pages conflict for text such as
`'123' YEAR` at the default leading precision 2.

- **(a) `22015` field truncated (recommended).** The function-specific table
  governs the generic literal page (the parent spec's precedence rule). The text
  is syntactically well formed; only the field's precision is exceeded.
- **(b) `22018` invalid literal.** The invalid-literal table's reading: a value
  longer than the expressed or implied leading precision is not a valid literal.
- **Ask:** which SQLSTATE for a well-formed interval text whose leading field
  exceeds the default leading precision? The seconds-precision overflow is
  frozen as `22015` (the text parses, and its fraction is a truncated field);
  this question is limited to the leading field, where `parse_field` currently
  rejects more than two digits outright.

### Q4 — `SQL_C_SBIGINT`/`SQL_C_UBIGINT` (OPEN)

Footnote [a]'s governing sentence says the conversions are supported for "the
exact numeric data types", but its parenthetical list names only
`SQL_C_STINYINT`, `SQL_C_UTINYINT`, `SQL_C_SSHORT`, `SQL_C_USHORT`,
`SQL_C_SLONG`, `SQL_C_ULONG`, and `SQL_C_NUMERIC`. `SQL_C_SBIGINT` and
`SQL_C_UBIGINT` are exact numeric C types (`SourceFamily::ExactNumeric` in the
host) and appear in the C to SQL: Numeric identifier list but not in the
parenthetical.

- **(a) Included (recommended).** The governing clause says "the exact numeric
  data types"; the parenthetical is a list of examples, and the host already
  classifies -25/-27 as exact numeric.
- **(b) Excluded -> `07006`.** The parenthetical is exhaustive for this row, so
  -25/-27 have no interval target.
- **Ask:** are `SQL_C_SBIGINT`/`SQL_C_UBIGINT` included in the interval row? Their
  bind already succeeds; the difference is success/`22015` versus `07006` at
  execute.

### R1 — `SQL_C_NUMERIC` struct precision/scale (recorded, resolved)

The fetched C Data Types footnote [f] says the struct's precision and scale
fields "are used for input from an application and for output from the driver to
the application." The KB222831 page linked from the same section says "The
precision and scale fields of the numeric structure are never used for input
from an application, only for output from the driver to the application," and
the SQLBindParameter *ValueType* rule says the APD's precision/scale (default
scale 0) are used. The numeric C-struct sibling resolves this for the input
direction: the struct's precision and scale bytes are ignored; the APD's
precision/scale describe the value. This spec follows that sibling, so an exact
numeric source's fraction is derived from the APD source scale (default 0). This
is recorded so the reviewer sees the conflict; it is not an open question for
this file.

### Other recorded items (not open)

- **No SQL Server capture.** The capture tool never executes parameterized
  statements, so no capture exists or is wanted; the Microsoft reference is the
  sole oracle. This fixture adds no scenario, no baseline, no `REQUIRED_SCENARIOS`
  entry, and no `PENDING_REPLAY` entry.
- **Wire scope.** `proto/statement.proto` carries `Parameter.value` as a `Cell`
  with no interval variant; interval-target success rows are host-local unit
  tests and this fixture proposes no proto or wire change.
- **The existing `HYC00` assertions.** The two tests named in "Host-local
  unit-test contract" currently assert the deferral for this slice; the follow-up
  updates them. This fixture changes no test code.
