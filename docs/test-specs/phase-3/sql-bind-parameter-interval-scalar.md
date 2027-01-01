# SQLBindParameter: character C data as interval SQL input targets (Phase 3)

This is a spec-only fixture: it freezes the `SQLBindParameter` input conversion
from the character C sources `SQL_C_CHAR` (1) and `SQL_C_WCHAR` (-8) to the
thirteen concise SQL interval targets `SQL_INTERVAL_YEAR` (101) through
`SQL_INTERVAL_MINUTE_TO_SECOND` (113). D10 implements it: both character
sources convert to all thirteen targets, a successful conversion yields the
target interval literal text (type, sign, and slots), a valid literal whose
field does not fit the target precision is `22015`, and text that is not a
valid interval literal is `22018`. The wire `Cell` has no interval variant, so
the converted value is carried as the target literal text in the text cell
with `sql_type` naming the interval target.

The exact-numeric C sources `SQL_C_STINYINT` (-26), `SQL_C_UTINYINT` (-28),
`SQL_C_SSHORT` (-15), `SQL_C_USHORT` (-17), `SQL_C_SLONG` (-16),
`SQL_C_ULONG` (-18), `SQL_C_SBIGINT` (-25), `SQL_C_UBIGINT` (-27), and
`SQL_C_NUMERIC` (2) stay **defined-but-deferred**: the single-field interval
targets 101..106 keep answering `HYC00`, and the multi-field targets 107..113
answer `07006` (footnote [a]); D3 declines the interval policy for this pass. The
approximate (`SQL_C_FLOAT` 7, `SQL_C_DOUBLE` 8), bit (-7), binary (-2),
date/time/timestamp (the ODBC 3.x 91/92/93 and the ODBC 2.x 9/10/11), and GUID
(-11) sources are absent from both governing tables and stay `07006`.

The host treats every source above as known at bind time
(`sdk/src/odbc/convert/types.rs`, `is_known_c_type`) and classifies 1/-8 as
`SourceFamily::Character`, the integer identifiers as
`SourceFamily::ExactNumeric`, and 2 as `SourceFamily::Numeric` (the
character-interval conversion path is in `sdk/src/odbc/convert/parameter/`).
D10 implements `Character -> Interval`: the literal decoder returns the target
interval literal text or `22018`/`22015`, and the converted value is sent in
the wire text cell with the interval `sql_type`. `ExactNumeric -> Interval` and
`Numeric -> Interval` stay deferred (`HYC00` on the single-field targets 101..106,
`07006` on the multi-field targets 107..113 by footnote [a]). `SQL_C_DEFAULT`
resolves to the matching interval C type before classification (parent spec
D8), so an interval SQL type bound with `SQL_C_DEFAULT` behaves as the matching
interval C source.

The output-side `SQL_INTERVAL_STRUCT` parser already exists
(`sdk/src/odbc/convert/interval.rs`, `text_to_fixed` at 98, `parse` at 118) and
uses a looser form than this input contract: it trims leading whitespace,
accepts a sign inside the quotes, and discards the qualifier's precision. It is
the output direction's helper only; the input path below is stricter and does
not inherit those extensions.

This fixture adds no capture, baseline, wire, mock, sample, export, or
`.claude` change; D10 implements the host input conversion against this file.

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
  C-to-SQL input-conversion matrix", and the deferred rows "character sources to
  the binary and interval SQL targets" / "exact numeric sources to the
  single-field interval SQL targets").
- Frozen phase-3 siblings for structure and rigor:
  `docs/test-specs/phase-3/sql-bind-parameter-interval.md`,
  `docs/test-specs/phase-3/sql-bind-parameter-character-binary.md`,
  `docs/test-specs/phase-3/sql-bind-parameter-guid-c-struct.md`, and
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

The invalid-literal table decides literal validity: a value longer than the
literal's own expressed or implied leading precision, or with a fraction longer
than its expressed or implied seconds precision, is not a valid literal
(`22018`). The function-specific C to SQL: Character row's second outcome is the
different case of a *valid* literal whose field exceeds the *target's* precision
(`22015`). The conformance cases below exercise both sides.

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
section and with the frozen numeric C-struct sibling; see "Recorded notes",
item R1.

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

## Capture evidence and the no-capture rule

Both installed SQL Server drivers (ODBC Driver 18 for SQL Server and the legacy
SQL Server driver) reject every `SQL_INTERVAL_*` parameter target at
`SQLBindParameter` with `SQL_ERROR`/`HYC00`, "Optional feature not implemented".
This includes `SQL_C_SLONG -> SQL_INTERVAL_YEAR` and
`SQL_C_SBIGINT -> SQL_INTERVAL_YEAR`. ODBC Driver 18 accepts
`SQL_C_INTERVAL_YEAR` as a *ValueType* and renders it to `SQL_VARCHAR` as
`INTERVAL +'1' YEAR(2)`, `INTERVAL -'1' YEAR(2)`, and
`INTERVAL +'1-02' YEAR(2) TO MONTH`; that rendering corroborates the literal
form frozen below.

No baseline scenario can pin a character-to-interval pair, because neither
capture server supports the target. This fixture is therefore capture-free:
it adds no scenario, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry,
and no baseline JSON. The behavior is covered by host unit tests and
mock-sidecar wire tests proving the target literal text passes through
unchanged. The Microsoft reference is the sole oracle.

## Known-C-type arms and value overlap

Every C source in this slice is already known (`is_known_c_type`,
`types.rs:102`), so `SQLBindParameter` with one of them is never `HY003`: the
bind stores APD/IPD state and sends no frame. `HY003` is the SQLBindParameter row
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

## Character source value semantics

- **Buffer layout.** `SQL_C_CHAR` is a `SQLCHAR *` (`unsigned char *`); one byte
  is one character in the active code page (`decode_ansi`, `CP_ACP`).
  `SQL_C_WCHAR` is a `SQLWCHAR *`; on the supported Windows target each 16-bit
  unit is one UTF-16 code unit, read little-endian. Both decode to
  `InputValue::Text`.
- **Data length.** The host reads `StrLen_or_IndPtr` and uses it as the data
  length:
  - a null indicator pointer reads the value as NUL-terminated (`SQL_NTS`);
  - `SQL_NTS` scans to the terminator and excludes it (one NUL byte for
    `SQL_C_CHAR`, two zero bytes for `SQL_C_WCHAR`);
  - a non-negative explicit length is the byte count for both sources (the host
    convention; the parent spec's character rule says "the length indicator is
    bytes for both"), so for `SQL_C_WCHAR` the unit count is `indicator / 2`;
  - `BufferLength` is not the conversion length; the existing read guard (an
    indicator longer than a positive `BufferLength` is `HY090`) is unchanged.
- **Null, default, and data at execution.** `SQL_NULL_DATA` is a NULL parameter
  with no buffer read (a null `ParameterValuePtr` is permitted);
  `SQL_DEFAULT_PARAM` is the existing `07S01`; a data-at-execution marker enters
  the existing streaming path, and the assembled text enters the same host-local
  literal conversion at the final `SQLParamData`.
- **No blank trimming for interval targets.** The C to SQL: Character page
  ignores leading and trailing blanks only "when character C data is converted
  to numeric, date, time, or timestamp SQL data"; interval is not in that list.
  The literal text is therefore used exactly as supplied: a leading or trailing
  blank is part of the text and makes it invalid (`22018`). The output-side
  parser's `trim_start` (`interval.rs:119`) is not used for the input path for
  this reason.

## Frozen input literal grammar

The character source must be a complete ODBC interval literal, exactly the
reference form:

```
INTERVAL[<sign>] 'value' <interval qualifier>
```

- **Full form required.** The text must start with `INTERVAL`, then an optional
  `+`/`-`, then the quoted interval string, then the qualifier. Bare text
  (`1`, `'1' YEAR`), a missing qualifier (`INTERVAL '1'`), and any other
  spelling are `22018`.
- **Sign position.** The optional sign is outside the quotes and sets
  `interval_sign`; the magnitude inside the quotes is unsigned. The reference
  form is `INTERVAL -'1' YEAR`. A magnitude of zero is positive whatever the
  sign says (the interval sibling's frozen rule). The existing output-side
  parser's inside-quote form (`INTERVAL '-1' YEAR`, `interval.rs:130`) is
  output-only; on input it is not a valid literal (`22018`).
- **Qualifier must name the target.** The literal's qualifier must name the
  same interval type as `ParameterType` (with an optional precision). A
  mismatched qualifier (`INTERVAL '1' MONTH` for `SQL_INTERVAL_YEAR`) and a
  qualifier naming a multi-field interval for a single-field target are
  `22018`. No qualifier is inferred from `ParameterType` and no host extension
  is accepted.
- **Literal validity decides the state.** The literal's *own* expressed or
  implied precision must hold each field:
  - an unspecified leading precision defaults to 2, so `INTERVAL '123' YEAR`
    and `INTERVAL '123.1' SECOND` are invalid literals (`22018`);
  - an unspecified seconds precision defaults to 6, so
    `INTERVAL '1.1234567' SECOND` is invalid (`22018`);
  - a declared precision that is too small is equally invalid
    (`INTERVAL '163' YEAR(2)`, `INTERVAL '223.16' SECOND(2,2)`);
  - a trailing field outside its Gregorian range is invalid
    (`INTERVAL '1-13' YEAR TO MONTH`, `INTERVAL '1 24' DAY TO HOUR`,
    `INTERVAL '1:125' HOUR TO SECOND`, `INTERVAL '163:144' HOUR(3) TO MINUTE`).
- **A valid literal that overflows the target is `22015`.** A literal may
  declare a precision large enough to hold its value but larger than the
  target's precision. `INTERVAL '123' YEAR(3)` is a valid literal; the target's
  leading precision is 2, so the leading field is truncated (`22015`). The same
  split applies to a seconds field: `INTERVAL '1.1234567' SECOND(2,7)` is a
  valid literal, while the target's seconds precision of 6 cannot hold the
  fraction (`22015`); with `DecimalDigits` 7 the value fits.
- **The sign does not count against precision.** The leading precision bounds
  the magnitude's digits; the optional sign is outside the quoted value.

## Pair matrix and SQLSTATE precedence

The governing table is selected by `ValueType`: the character sources use C to
SQL: Character, and the exact-numeric sources (including `SQL_C_NUMERIC`) use C
to SQL: Numeric. Exactly one family row applies per target.

| C source family | Six single-field interval targets 101-106 | Seven multi-field interval targets 107-113 | Any other SQL type |
| --- | --- | --- | --- |
| Character 1, -8 | defined and implemented (D10): success sends the target literal text (`22015` on a valid literal whose field overflows the target, `22018` on an invalid literal; both send no frame) | defined and implemented (D10): the same three outcomes | governed by the parent spec's character table, not this file |
| Exact integer -26, -28, -15, -17, -16, -18, -25, -27 | defined but deferred; `HYC00` (unchanged) | `07006` (footnote [a]: interval precision is not a single field) | governed by the parent spec's exact-numeric rows, not this file |
| `SQL_C_NUMERIC` 2 | defined but deferred; `HYC00` (unchanged) | `07006` (footnote [a]) | parent spec (the numeric C-struct sibling freezes the non-interval pairs) |
| Approximate 7, 8; Bit -7; Binary -2; Date/Time/Timestamp 9/10/11 and 91/92/93; GUID -11 | `07006` (target not in the governing table) | `07006` | parent spec |
| `SQL_C_DEFAULT` 99 | resolved to the SQL type's default C type (the matching interval C type) before classification, per the parent spec's D8 rule | same | parent spec |

`07006` is the undefined-pair state. `HYC00` is the deferral of a *defined*
pair: the exact-numeric and `SQL_C_NUMERIC` input pairs stay deferred (the
character pair is implemented by D10, converting to the target literal text and
sending it as the wire text cell; the interval C sources convert by D13 to
their character/exact-numeric/same-class targets). `HYC00` is never a substitute
for `07006`.

Precedence, in order:

1. **Bind-time gates.** Unchanged from the parent spec: `ParameterNumber` below
   1 `07009`; an unknown kind `HY105` (the streamed kinds bind and return `HYC00`
   at execute after the `07007` check; see
   `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`); an unknown C
   type `HY003`; an unknown SQL type `HY004`; both `ParameterValuePtr` and
   `StrLen_or_IndPtr` null `HY009`; a negative `BufferLength` `HY090`; an
   unrepresentable mapped `ColumnSize` or a mapped negative `DecimalDigits`
   `HY104`. A bind stores APD/IPD state and sends no frame.
2. **Indicator read.** The indicator is read before the family check. A null
   indicator pointer reads a character source as `SQL_NTS`; `SQL_NULL_DATA`
   produces no C value; a data-at-execution marker enters the streaming path;
   `SQL_DEFAULT_PARAM` is `07S01` (even for an undefined pair, because this check
   precedes the family check); another negative indicator other than `SQL_NTS`
   is the existing `HY090` for a character source.
3. **Family check.** A target not in the governing table is `07006`; the exact
   numeric and `SQL_C_NUMERIC` sources reach only a single-field target
   (footnote [a]) and stay deferred (`HYC00`). For the character source every
   interval target is defined; the follow-up implements its host-local
   conversion, but a converted non-NULL value has no wire variant (item 7).
   `07006` wins over `HYC00` for an undefined target even on a deferred source.
4. **NULL.** On the defined character pair, `SQL_NULL_DATA` is a NULL parameter
   with no buffer read. On an undefined pair the family check still runs in
   `convert`, so `SQL_NULL_DATA` is `07006`.
5. **Literal validity (`22018`).** With the defined character pair, the
   host-local conversion parses the text against the frozen grammar. Text that
   is not a valid interval literal is `22018`: a missing `INTERVAL` keyword, a
   missing or mismatched qualifier, a sign inside the quotes, malformed or
   missing separators, a non-digit field, more or fewer fields than the
   qualifier declares, a trailing field outside its Gregorian range, an implied
   or declared precision too small for the literal's own value, and leading or
   trailing blanks.
6. **Field precision (`22015`).** A valid literal whose field does not fit the
   *target's* precision is `22015` in the host-local conversion: the leading
   field beyond 2 digits, or a fraction beyond the target seconds precision (6,
   or `DecimalDigits` for a seconds-bearing target). This is the split above,
   not a second literal-validity test.
7. **Success.** The conversion yields the target interval literal text (see
   "Frozen wire scope"); the execute sends that text as the `Parameter`'s text
   cell, with `sql_type` naming the interval target, and succeeds. A rejected
   conversion (`22015`/`22018`) sends no frame either.

There is no `22003` and no `01S07` in the numeric interval row; a value that
does not fit a field is a truncation (`22015`), not a range error. `22015` and
`22018` are conversion-time states, not bind-time states, and `22001` does not
exist for an interval target (see the descriptor section).

## ColumnSize, DecimalDigits, leading precision, and display length

- **`ColumnSize` maps to the IPD `SQL_DESC_LENGTH`.** For a concise interval
  target the SQLBindParameter rule sets `SQL_DESC_LENGTH` to `ColumnSize`. It is
  a descriptor value, not a conversion bound: it does not limit the literal, and
  no `22001` is returned for an interval target. A zero or short `ColumnSize`
  still converts. An unrepresentable `ColumnSize` on a mapped type is the
  bind-time `HY104` (`column_size_is_mapped` in
  `sdk/src/odbc/ffi/statement.rs:1769` includes all thirteen interval types).
- **Leading precision is `SQL_DESC_DATETIME_INTERVAL_PRECISION`, default 2.** The
  SQLBindParameter *ValueType* interval paragraph and the Interval Data Type
  Precision page fix the default interval leading precision at 2. The bind path
  has no leading-precision override, so the follow-up applies 2; a leading field
  of 0..=99 fits and 100 or more is the `22015` target overflow.
- **Seconds precision is `SQL_DESC_PRECISION`, default 6 unless
  `DecimalDigits` sets it.** `DecimalDigits` maps to the IPD
  `SQL_DESC_PRECISION` only for the four seconds-bearing concise types:
  `SQL_INTERVAL_SECOND` (106), `SQL_INTERVAL_DAY_TO_SECOND` (110),
  `SQL_INTERVAL_HOUR_TO_SECOND` (112), and `SQL_INTERVAL_MINUTE_TO_SECOND`
  (113) (`decimal_digits_is_mapped` at `statement.rs:1812`). For every other
  interval target it is ignored and `SQL_DESC_PRECISION` stays 6. A negative
  `DecimalDigits` on a mapped target is the bind-time `HY104` (unchanged from the
  interval sibling); on an ignored target it binds `SQL_SUCCESS`.
- **IPD read-back.** After a bind, `SQLGetDescField` on the implicit IPD
  (`SQL_ATTR_IMP_PARAM_DESC`) at the parameter's record reports `SQL_DESC_LENGTH`
  as `ColumnSize`, `SQL_DESC_DATETIME_INTERVAL_PRECISION` as 2, and
  `SQL_DESC_PRECISION` as 6 or the `DecimalDigits` of a seconds-bearing target.
  Today the IPD read falls through to column-derived metadata and has no
  datetime-interval-precision field, so the follow-up must set and expose these
  three fields (`descriptor_numeric` at `sdk/src/odbc/descriptor.rs:476`).
- **Identifier-26 collision (implementation constraint).** `SQL_DESC_DATETIME_INTERVAL_PRECISION`
  is 26, the same numeric identifier as the `SQL_DESC_ROWS_PROCESSED_PTR`
  header. The host treats 26 as that header everywhere
  (`sdk/src/odbc/mod.rs:276`), and the 2026-12-06 SQLSetDescField entry in
  `docs/archive/deferred.md` leaves the record field unimplemented. The follow-up must
  resolve 26 kind-aware — record 0 keeps the header meaning and a parameter
  record (>= 1) returns the interval leading precision — for the IPD read-back
  case above. This is a recorded implementation constraint, not an open
  question.
- **Character display length (context only).** The Interval Data Type Length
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

  The formula does not reserve a character for the sign, and the display length
  is not a conversion bound.

## Frozen wire scope

`Parameter` is in `proto/statement.proto:52`, and its `value` field (3) is a
`Cell` (`proto/statement.proto:55`); `Cell` is at `proto/row.proto:13` and its
`Value` (field 4) at `proto/row.proto:22`. `Value` has integer, decimal, double,
bit, text, timestamp, binary, date, and time kinds but no interval kind. D10
therefore carries the converted value as the **target literal text** in the
`Value.text` cell (the interval literal rendered for the target type and
precision), with the `Parameter`'s `sql_type` naming the interval target; the
sidecar receives the text unchanged. No proto variant or protocol bump is
needed. A rejected conversion sends no frame ("Data is sent to the data source
only if SQL\_SUCCESS is returned").

## Scenarios (host-local conformance cases)

Host-local SDK cases, not baseline captures. One row per case. Notation:
`CS/DD` = `SQLBindParameter` `ColumnSize`/`DecimalDigits`; "Frame" says whether
the mock must receive a request (a bind never sends one; a rejected conversion
sends none; a successful interval-target conversion has no wire variant). The
Value column shows the full literal under the frozen grammar. Each Case names
the actual test: a direct Rust test in `mod tests` of
`sdk/src/odbc/convert/parameter/mod.rs`, `sdk/src/odbc/convert/interval.rs`,
`sdk/src/odbc/descriptor/mod.rs`, or `sdk/src/odbc/ffi/statement/mod.rs`, or a
grouped integration test in
`test-harness/tests/statement_parameter_conversions.rs` or
`test-harness/tests/statement_bind_parameter.rs` cited by the parent spec's
grouped tests.

| Case | API | ValueType | ParameterType | CS/DD | Value / indicator | Expected | Frame |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_character_interval_literal_converts_to_the_target_literal` (integration); `bind_parameter_argument_rules_match_the_reference` (parent spec); `wide_character_interval_literal_converts_like_ansi` (unit) | `SQLBindParameter` | 1; -8 | 101 | 32/0 | text | `SQL_SUCCESS`; an unknown `ValueType` (9999) is `HY003`; an unknown `ParameterType` is `HY004` | no (bind only) |
| `bind_parameter_argument_rules_match_the_reference` (parent spec); `bind_parameter_validates_column_size_only_for_mapped_types` and `bind_parameter_validates_decimal_digits_only_for_mapped_types` (unit) | `SQLBindParameter` | 1 | mapped types (`SQL_VARCHAR`, `SQL_INTEGER`, `SQL_DECIMAL`, time/timestamp) | unrepresentable `ColumnSize`; -1 DD | text | unrepresentable mapped `ColumnSize` `HY104`; negative DD on mapped scale/seconds types `HY104`, on unmapped types ignored (`SQL_SUCCESS`); `BufferLength` -1 `HY090` | no |
| `ipd_reports_column_size_and_decimal_digits_for_mapped_types` (`descriptor/mod.rs`) | `SQLBindParameter`, `SQLGetDescField` | 1 | 101..113 | 10/4 each | text | IPD record 1: `SQL_DESC_LENGTH` = `ColumnSize` (10); `SQL_DESC_DATETIME_INTERVAL_PRECISION` = 2 | no |
| `ipd_reports_column_size_and_decimal_digits_for_mapped_types` (`descriptor/mod.rs`) | `SQLBindParameter`, `SQLGetDescField` | 1 | 106; 110; 112; 113; 101 | 10/4 each; 10/0 on 106 | text | IPD record 1 `SQL_DESC_PRECISION` = 4 for seconds-bearing types (106/110/112/113), 0 for 101; 6 by default for 106 with DD 0 | no |
| `character_interval_literal_converts_to_all_thirteen_targets` | conversion | 1 | 101..113 | 32/0 | `INTERVAL '63' YEAR`; `'11' MONTH`; `'63' DAY`; `'12' HOUR`; `'39' MINUTE`; `'59' SECOND`; `'63-11' YEAR TO MONTH`; `'63 12' DAY TO HOUR`; `'63 12:39' DAY TO MINUTE`; `'63 12:39:59.163' DAY TO SECOND(3)`; `'12:39' HOUR TO MINUTE`; `'12:39:59.163' HOUR TO SECOND(3)`; `'39:59.163' MINUTE TO SECOND(3)` | `Ok`; target literal texts `63`, `11`, `63`, `12`, `39`, `59.000000`, `63-11`, `63 12`, `63 12:39`, `63 12:39:59.163000`, `12:39`, `12:39:59.163000`, `39:59.163000` (D10) | host-local; the mock-sidecar text cell is asserted by `bind_parameter_character_interval_literal_converts_to_the_target_literal` |
| `wide_character_interval_literal_converts_like_ansi` | conversion | `SQL_C_WCHAR` (-8) | 107 | 32/0 | `INTERVAL '63-11' YEAR TO MONTH` in UTF-16 (indicator in bytes) | `Ok`; target literal text `63-11` (D10) | host-local |
| `character_interval_literal_converts_to_all_thirteen_targets` (explicit indicator); `a_null_indicator_reads_character_text_to_its_terminator` (unit; generic `SQL_NTS` path) | conversion | 1 | 101 | 32/0 | `SQL_NTS`; explicit length | `Ok`; the same value | host-local |
| `character_interval_literal_requires_the_full_form_and_uppercase_keyword` | conversion | 1 | 101 | 32/0 | `INTERVAL '63'`; `INTERVAL 63 YEAR`; `INTERVAL '63' YEAR(2) TO MONTH`; `interval '63' YEAR` | `Err 22018` each | no |
| `character_interval_literal_sign_is_outside_the_quotes` | conversion | 1 | 101 | 32/0 | `INTERVAL -'63' YEAR`; `INTERVAL '-63' YEAR` | `Ok` text `-63`; `Err 22018` | host-local; no |
| `character_interval_literal_requires_the_full_form_and_uppercase_keyword` (blank-trimming inputs) | conversion | 1 | 101 | 32/0 | ` INTERVAL '63' YEAR`; `INTERVAL '63' YEAR ` | `Err 22018` each | no |
| `bind_parameter_character_interval_invalid_is_22018` (integration; parent spec); `unparsable_text_and_a_mismatched_qualifier_are_invalid` (phase-2 unit) | conversion | 1 | 101 | 32/0 | `INTERVAL '1' MONTH` to YEAR (integration); `INTERVAL '11' MONTH` to YEAR, `INTERVAL 'abc' YEAR`, `not an interval` (unit) | `Err 22018` each | integration: mock sidecar; unit: no |
| `character_interval_literal_calendar_trailing_field_is_22018` | conversion | 1 | 107 | 32/0 | `INTERVAL '163-13' YEAR(3) TO MONTH` | `Err 22018` | no |
| `character_interval_literal_implied_precision_overflow_is_22018` | conversion | 1 | 101; 106 | 32/0; 32/6 | `INTERVAL '123' YEAR`; `INTERVAL '1.1234567' SECOND` | `Err 22018` each (implied leading 2 / seconds 6) | no |
| `character_interval_literal_declared_precision_overflow_is_22015` | conversion | 1 | 101; 106; 106; 107 | 32/0 | `INTERVAL '123' YEAR(3)`; `INTERVAL '123.1' SECOND(3,1)`; `INTERVAL '1.1234567' SECOND(2,7)`; `INTERVAL '123-01' YEAR(3) TO MONTH` | `Err 22015` each (valid literal, target leading 2 / seconds 6) | no |
| `character_interval_literal_fits_the_target_precision` | conversion | 1 | 106; 106 | 32/4; 32/3 | `INTERVAL '1.1234' SECOND(2,4)` | `Ok`; `Err 22015` | host-local; no |
| `character_interval_column_size_is_not_a_conversion_bound` | conversion | 1 | 101 | 1/0 | `INTERVAL '1' YEAR` | `Ok`; no `22001` | host-local |
| `character_interval_null_data_is_a_null_parameter` (char -> 103 defined); `interval_null_data_is_null` (interval C source variant: `SQL_C_INTERVAL_YEAR -> SQL_VARCHAR` defined, `SQL_C_INTERVAL_YEAR -> SQL_REAL` undefined) | conversion | 1; `SQL_C_INTERVAL_YEAR` | 103 (defined); `SQL_VARCHAR` (defined); `SQL_REAL` (undefined) | 32/0 | `SQL_NULL_DATA`; null value pointer | defined: NULL `Cell` (`SQL_SUCCESS`); undefined: `Err 07006` | defined: host-local; undefined: no |
| `conversion_states_follow_the_reference_tables` (unit; `SQL_C_CHAR -> SQL_INTEGER`, `SQL_DEFAULT_PARAM` -> `07S01`); `interval_default_param_is_07s01` (unit; `SQL_C_INTERVAL_YEAR -> SQL_VARCHAR`) | conversion | 1; `SQL_C_INTERVAL_YEAR` | `SQL_INTEGER`; `SQL_VARCHAR` | 32/0 | `SQL_DEFAULT_PARAM` | `Err 07S01` each (the default check precedes the family check) | no |
| `interval_data_at_execution_pair_check` (unit; interval C source defined `SQL_C_INTERVAL_YEAR -> SQL_VARCHAR` and undefined `-> SQL_REAL`); `bind_parameter_data_at_execution_is_input_in_parts` and `bind_parameter_data_at_execution_pair_check_precedes_the_deferred_c_type` (parent spec; streaming assembly and final-`SQLParamData` pair check) | `SQLExecDirect`/`SQLExecute`, `SQLParamData`, `SQLPutData` | `SQL_C_CHAR` / `SQL_C_INTERVAL_YEAR` / `SQL_C_NUMERIC` | `SQL_VARCHAR` (defined); `SQL_TYPE_DATE` (undefined) | 32/0 | `SQL_DATA_AT_EXEC`, then the literal or assembled struct | defined: `SQL_NEED_DATA` at execute with no frame; the assembled value passes the pair check at the final `SQLParamData` and converts to the target literal text (`22018`/`22015` on an invalid/overflowing literal) or executes with the text cell; undefined: `Err 07006` at the final `SQLParamData`, no frame. The character -> interval data-at-execution path follows this same assembly and pair check. | defined: unit host-local / integration mock sidecar; undefined: no |
| `bind_parameter_numeric_struct_single_field_interval_is_hyc00`, `bind_parameter_odbc2_numeric_c_ids_single_field_interval_deferred`, `bind_parameter_exact_numeric_to_multi_field_interval_is_undefined`, `bind_parameter_numeric_struct_multi_field_interval_is_07006` (parent spec); `interval_and_guid_family_boundaries_follow_the_tables` and `undefined_and_deferred_pairs_follow_the_family_check` (unit) | conversion | -16; 2; each of -26/-28/-15/-17/-16/-18/-25/-27 | 101; 110 | 32/0 | a fixed value; a 19-byte struct | 101: `Err HYC00` each (defined-but-deferred); 110: `Err 07006` each | no |
| `bind_parameter_approximate_to_interval_is_undefined`, `bind_parameter_guid_multi_field_interval_is_07006`, `bind_parameter_deferred_sources_still_reject_undefined_targets` (parent spec); `bit_to_interval_is_undefined` and `interval_and_guid_family_boundaries_follow_the_tables` (unit) | conversion | 7, 8, -7, -2, 9, 10, 11, 91, 92, 93, -11 | 101 | 32/0 | one value each | `Err 07006` each | no |

## Expected outcomes

The Return and SQLSTATE columns are the reference's conversion outcomes. A
successful character-to-interval conversion (D10) sends the target literal text
as the wire text cell and succeeds.

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(ValueType = 1/-8, ParameterType = an interval SQL type)` | `SQL_SUCCESS` | — | both identifiers are known; the bind stores APD/IPD state and sends nothing |
| `SQLBindParameter(..., ValueType = 3)` | `SQL_ERROR` | `HY003` | outside the known C set |
| `SQLBindParameter(..., an unrepresentable mapped ColumnSize)` | `SQL_ERROR` | `HY104` | mapped concise interval target |
| `SQLBindParameter(..., DecimalDigits < 0)` on a seconds-bearing interval target (106/110/112/113) | `SQL_ERROR` | `HY104` | mapped seconds precision |
| `SQLBindParameter(..., DecimalDigits < 0)` on any other interval target | `SQL_SUCCESS` | — | ignored; `SQL_DESC_PRECISION` stays 6 |
| IPD record read after a character bind, `SQL_DESC_LENGTH` and `SQL_DESC_DATETIME_INTERVAL_PRECISION` | — | — | `SQL_DESC_LENGTH` = `ColumnSize`; `SQL_DESC_DATETIME_INTERVAL_PRECISION` = 2 |
| IPD record read after a character bind, `SQL_DESC_PRECISION` | — | — | 6 by default; `DecimalDigits` for 106/110/112/113 only |
| host-local conversion of character data to 101..113, valid literal, no field exceeds the target precision | `Ok`; target literal text | — | C to SQL: Character interval row, first test; D10 carries the text |
| execute character data to an interval target with a valid literal that fits the target precision | `SQL_SUCCESS`; the wire text cell carries the target literal text | — | D10: the target literal text rides the text cell with `sql_type` naming the interval. An invalid or overflowing literal is `22018`/`22015` before this boundary. |
| host-local conversion of character data to an interval target, valid literal whose field exceeds the target precision | `SQL_ERROR` | `22015` | interval row, second test; literal validity decides the target-precision split |
| host-local conversion of character data to an interval target, not a valid interval literal | `SQL_ERROR` | `22018` | interval row, third test; includes bare text, a missing or mismatched qualifier, an inside-quote sign, an implied/declared literal precision that is too small, a calendar-invalid trailing field, and blanks |
| execute an exact integer or `SQL_C_NUMERIC` source to 101..106 | `SQL_ERROR` | `HYC00` | defined-but-deferred; unchanged by the follow-up |
| execute an exact integer or `SQL_C_NUMERIC` source to 107..113 | `SQL_ERROR` | `07006` | footnote [a]: interval precision is not a single field |
| execute an approximate, bit, binary, date, time, timestamp, or GUID source to any interval target | `SQL_ERROR` | `07006` | target not in the governing table |
| host-local conversion with `SQL_NTS` or an explicit length | `Ok`; interval value | — | the indicator is the data length |
| execute with `SQL_NULL_DATA` on the character interval pair | `SQL_SUCCESS`; NULL parameter | — | family check precedes the NULL value; a NULL `Cell` is representable on the wire |
| execute with `SQL_NULL_DATA` on an undefined pair | `SQL_ERROR` | `07006` | family check precedes the NULL value |
| execute with `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | existing frozen rule |
| data-at-execution to the character interval pair | `SQL_NEED_DATA`; then the assembled literal converts and the final `SQLParamData` executes with the target literal text; an invalid or overflowing literal is `22018`/`22015` | — | existing streaming path; D10 text cell |
| data-at-execution to an undefined pair | `SQL_ERROR` | `07006` | family check at the final `SQLParamData` |

## Host-local test contract

These are direct Rust tests, not replay scenarios. They live in the existing
`mod tests` of `sdk/src/odbc/convert/parameter/mod.rs` (starts at 1496); the IPD
read-back rows also exercise the descriptor tests. Cite the real helpers:
`binding` at 1524, `kind_of` at 1539, `character_binding` at 2015 (hardcodes
`SQL_C_CHAR`), `materialize_one` at 3064, and `parameter_values` at 546.
`read_input` is at 961, `input_from_bytes` at 824, `convert` at 1160,
`check_pair` at 428, `pair_is_defined` at 301, and `pair_is_deferred` at 394.
`materialize_one` panics on a NULL cell, so the NULL cases call
`parameter_values` and inspect the `Cell` directly.

The character tests use a wide-source helper (`wide_character_binding` sets
`value_type = SQL_C_WCHAR` and a UTF-16 byte buffer whose indicator is in
bytes). Because the wire `Cell` has no interval variant, the success rows
assert the converted target literal text in the `Value.text` cell with
`sql_type` naming the interval target; the error rows assert
`ConvertError::sql_state` (`22015`/`22018`), and the undefined-pair `07006`
through `materialize_one`.

Existing tests the follow-up extends or updates:

- `undefined_and_deferred_pairs_follow_the_family_check`: its
  character-to-interval assertion is the D10 conversion to the target literal
  text cell. The numeric (D11), GUID (D12), and character-to-binary (D9)
  blocks converted in their own slices; only the exact-numeric interval
  deferral (D3) stays unchanged.
- `interval_and_guid_family_boundaries_follow_the_tables`: it asserts `HYC00`
  for `SQL_C_SLONG -> SQL_INTERVAL_YEAR`; that exact-numeric pair stays `HYC00`,
  so the assertion is unchanged. The character D10 assertions and the IPD
  read-back assertions live in the dedicated tests above.
- `bit_to_interval_is_undefined` (`parameter/mod.rs:4779`) is unchanged; it
  guards the bit-source side and the C to SQL: Bit table has no interval row.
- Integration tests in
  `test-harness/tests/statement_parameter_conversions.rs`:
  `bind_parameter_numeric_struct_single_field_interval_is_hyc00` covers the
  remaining D3 exact-numeric deferral;
  `bind_parameter_deferred_sources_still_reject_undefined_targets`
  (2472) stays `07006`; `bind_parameter_exact_numeric_to_multi_field_interval_is_undefined`
  (2915) stays `07006`; and
  `bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets`
  (2938) is an interval *source* test and stays. The D10 integration cases
  against the mock (`bind_parameter_character_interval_literal_converts_to_the_target_literal`,
  `bind_parameter_character_interval_overflow_is_22015`, and
  `bind_parameter_character_interval_invalid_is_22018`) assert the text cell
  carries the target literal text with the interval `sql_type`. Only the D3
  exact-numeric-to-single-field interval pairs stay `HYC00` (for example
  `bind_parameter_odbc2_numeric_c_ids_single_field_interval_deferred`); D11,
  D12, and D9 converted the other formerly deferred families.
- The parent spec's deferred rows drop "character sources to the interval SQL
  targets" (implemented by D10); the exact-numeric row remains deferred.

## Replay plan

- **DriverApi methods needed:** none new. `bind_parameter`, `exec_direct`,
  `param_data`/`put_data`, and `expect_sqlstate` exist. D10 adds the character
  literal decoder with `22015`/`22018`, three IPD field values, and the target
  literal text cell; there is no entrypoint, wire message, or wide form change.
  The mock receives the target literal text in the existing text cell.
- **Replay test location and scenario filter:** `mod tests` of
  `sdk/src/odbc/convert/parameter/mod.rs`, with the wide-source helper, plus
  the descriptor read-back tests. The data-at-execution defined and undefined
  rows use the existing streaming harness in
  `test-harness/tests/statement_parameter_conversions.rs` only for the pair
  check; their success conversion is host-local. There is no `--replay` filter,
  no `ScenarioDefinition`, and no `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Classification:** no `ScenarioDefinition` exists for this contract, so there
  is no `replay`/`portability` value to classify; every case is a host-local SDK
  case. No capture is possible (see "Capture evidence and the no-capture rule").
- **Per-case outcome:** green today: every bind-gate row, every `07006` row,
  the exact-numeric/`SQL_C_NUMERIC` `HYC00` row (deferred per D3), `07S01`, and
  the undefined-pair NULL and data-at-execution rows. Red today (`HYC00`) and
  green once D10 lands: the character conversion rows (target literal text,
  `22015`, `22018`), the character-pair NULL and data-at-execution rows, and
  the IPD read-back rows (`SQL_DESC_LENGTH` mapping, default leading precision,
  seconds precision, kind-aware identifier-26 read).
- **Assertions:** a successful conversion asserts the target literal text in
  the `Value.text` cell with the interval `sql_type`; a rejected conversion
  asserts the expected `sql_state`; the NULL case asserts the `Cell` from
  `parameter_values` has `null == true` with no value. A mock sidecar asserts
  the received text cell.
- **Mock observability:** interval-target success sends the target literal text
  as text, so the mock's `parameter_literal` quotes it; a rejected conversion
  sends no frame, and the existing `config.reported()` unchanged assertion
  covers that.
- **Validation:** after the follow-up,
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` and
  `cargo test -q -p flex-odbc-test-harness --test statement_parameter_conversions -- --test-threads=1`
  (PowerShell). This fixture changes no code, so it runs no test.

## Resolved decisions

- **(a) Character sources convert to all thirteen interval targets.** C to SQL:
  Character's "All SQL interval types" row gives the character sources all
  thirteen targets; D10 implements the conversion to the target literal text
  with `22015`/`22018`. The exact numeric and `SQL_C_NUMERIC` sources reach only
  the six single-field targets and stay defined-but-deferred: `HYC00` for
  101..106 and `07006` for 107..113 (footnote [a]; `check_pair` in
  `sdk/src/odbc/convert/parameter/mod.rs`). The approximate, bit, binary,
  date, time, timestamp, and GUID sources are absent from both tables, so they
  are `07006`. The interval C sources convert by D13.
- **(b) `07006` is undefined; `HYC00` is the deferral of a defined pair.** D10
  carries the target literal text in the wire text cell, so a valid character
  conversion executes successfully. The exact-numeric and `SQL_C_NUMERIC`
  input interval pairs stay deferred (D3); `SQL_C_NUMERIC` input to its other
  targets (D11), `SQL_C_GUID` input (D12), and character-to-binary (D9) landed
  in their own slices. `HYC00` is never a substitute for `07006`.
- **(c) `ColumnSize` is not a conversion bound.** The SQLBindParameter rule maps
  it to the IPD `SQL_DESC_LENGTH` for the concise interval types; it does not
  limit the literal and no `22001` exists for an interval target. The interval
  row's outcomes are a closed list (n/a / `22015` / `22018`). The bind-time
  `HY104` for an unrepresentable `ColumnSize` is unchanged.
- **(d) Leading precision is `SQL_DESC_DATETIME_INTERVAL_PRECISION`, default
  2.** The SQLBindParameter *ValueType* interval paragraph and the Interval Data
  Type Precision page fix the default. The bind path has no leading-precision
  override, so the target leading precision is 2 in this slice.
- **(e) Seconds precision is `SQL_DESC_PRECISION`, default 6 unless
  `DecimalDigits` sets it.** `DecimalDigits` maps only to the four
  seconds-bearing targets (106, 110, 112, 113); on every other interval target
  it is ignored and the precision stays 6. A negative `DecimalDigits` on a
  mapped target is the bind-time `HY104`.
- **(f) The character source must be a full interval literal.** The text is
  `INTERVAL[<sign>] 'value' <qualifier>`, the sign is outside the quotes, and
  the qualifier must name the same interval type as `ParameterType`. Bare text,
  a missing or mismatched qualifier, an inside-quote sign, and any other
  spelling are `22018`; no host extension is accepted. The existing parser's
  inside-quote and `trim_start` forms are output-side only.
- **(g) Literal validity decides the state; target-precision overflow is
  `22015`.** A literal whose own expressed or implied precision cannot hold its
  value is invalid (`22018`): `INTERVAL '123' YEAR` has an implied leading
  precision of 2, and `INTERVAL '1.1234567' SECOND` an implied seconds precision
  of 6. A valid literal whose field exceeds the *target's* precision is a
  truncated field (`22015`): `INTERVAL '123' YEAR(3)` at target leading 2, or
  `INTERVAL '1.1234567' SECOND(2,7)` at target seconds 6. The same split applies
  to the leading and seconds fields.
- **(h) Trailing fields follow the Gregorian calendar.** A trailing month 13,
  hour 24, or minute/second above 59 makes the literal invalid (`22018`), while
  the leading field is unconstrained by the calendar. A valid literal whose
  leading field is long is the target-overflow `22015` case.
- **(i) Character sources use the indicator, and its length is bytes for both
  ANSI and wide.** `SQL_NTS` scans to the terminator and excludes it; an
  explicit non-negative length is a byte count, so a wide source's unit count is
  `indicator / 2`. `BufferLength` is not the conversion length. Interval targets
  do not trim blanks: a leading or trailing blank makes the text invalid
  (`22018`).
- **(j) The family check precedes every value state.** The indicator is
  classified first: `SQL_DEFAULT_PARAM` is `07S01` even for an undefined pair,
  and `SQL_NULL_DATA` returns no C value but the family check in `convert` still
  screens it. A data-at-execution marker enters the existing streaming path, and
  the assembled text reaches `input_from_bytes`, where the same family check
  applies. Then an undefined pair is `07006` and a deferred pair is `HYC00`;
  only a defined character pair reaches the host-local literal validity
  (`22018`) and field precision (`22015`).
- **(k) Text-cell success; no proto change.** D10 carries the converted target
  literal text in the existing `Value.text` cell with `sql_type` naming the
  interval target; no proto variant is added. Data-at-execution enters the same
  conversion at the final `SQLParamData`, after the family check; a rejected
  pair sends no frame.

## Recorded notes

### R1 — `SQL_C_NUMERIC` struct precision/scale (recorded, resolved)

The fetched C Data Types footnote [f] says the struct's precision and scale
fields "are used for input from an application and for output from the driver to
the application." The KB222831 page linked from the same section says "The
precision and scale fields of the numeric structure are never used for input
from an application, only for output from the driver to the application," and
the SQLBindParameter *ValueType* rule says the APD's precision/scale (default
scale 0) are used. The numeric C-struct sibling resolves this for the input
direction: the struct's precision and scale bytes are ignored; the APD's
precision/scale describe the value. D11 landed: `SQL_C_NUMERIC` input converts
to its defined targets (character, exact numeric, approximate, bit), while the
single-field interval target stays `HYC00` per D3 and every target outside the
C to SQL: Numeric table is `07006`.

### Other recorded items (not open)

- **Capture evidence.** Both installed SQL Server drivers reject interval
  parameter targets at bind with `HYC00` and ODBC Driver 18 renders interval C
  values in the frozen literal form; see "Capture evidence and the no-capture
  rule". No baseline scenario can pin this pair.
- **Wire scope.** `Parameter` is in `proto/statement.proto:52` and its `value`
  field is a `Cell` (`proto/statement.proto:55`); `Cell`/`Value` are in
  `proto/row.proto:13` and `:22` with no interval variant. D10 carries the
  target literal text in the text cell with `sql_type` naming the interval
  target; no proto or wire change.
- **The existing `HYC00` assertions.**
  `undefined_and_deferred_pairs_follow_the_family_check` asserted the
  character-to-interval `HYC00` and is updated to D10's
  success/`22015`/`22018` behavior.
  `interval_and_guid_family_boundaries_follow_the_tables` asserts the
  `SQL_C_SLONG -> SQL_INTERVAL_YEAR` deferral (exact numeric, D3), which is
  unchanged. The GUID (D12), character-to-binary (D9), and exact-numeric
  assertions were updated by their own slices; the exact-numeric D3 assertion
  stays.
- **Identifier-26 collision.** `SQL_DESC_DATETIME_INTERVAL_PRECISION` shares 26
  with `SQL_DESC_ROWS_PROCESSED_PTR`; the follow-up must resolve it kind-aware
  for the IPD read-back (see the descriptor section and the 2026-12-06
  SQLSetDescField entry in `docs/archive/deferred.md`).
