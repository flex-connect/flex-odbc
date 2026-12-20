# SQLBindParameter: interval C data as an input C type (Phase 3)

This is a spec-only fixture: it freezes the reference contract for the thirteen
interval C types (`SQL_C_INTERVAL_*`, 101-113) as the *input* C type
(`SQLBindParameter` `ValueType`), with the 28-byte `SQL_INTERVAL_STRUCT` buffer.
It is the C-to-SQL mirror of the existing SQL-to-C interval work in
`sdk/src/odbc/convert/interval.rs`; that output direction is cited only as the
precedent for the structure layout and the default leading precision, not
described or changed here. This fixture adds no capture, baseline, wire, mock,
sample, export, or `.claude` change and no implementation; a separate follow-up
implements the host input conversion against this file.

There is no SQL Server capture and none is wanted: the capture tool never
executes parameterized statements, so the Microsoft reference is the sole
oracle.

The existing host already treats all thirteen interval C types as known at bind
time (`sdk/src/odbc/convert/types.rs`, `is_known_c_type` at 102) and classifies
them as `SourceFamily::Interval` (`sdk/src/odbc/convert/parameter.rs`,
`source_family` at 154). It defers every defined interval C-source pair to
`HYC00` (`pair_is_deferred` at 300 returns true for `SourceFamily::Interval`).
Its interval family predicate (`pair_is_defined` at 209) currently treats every
interval target as defined for an interval source, so a cross-family pair
(year-month C to day-time SQL, or the reverse) is `HYC00` today where the
reference makes it `07006`; this spec freezes the split.

## Reference

- C to SQL: Year-Month Intervals (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-year-month-intervals?view=sql-server-ver17
- C to SQL: Day-Time Intervals (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-day-time-intervals?view=sql-server-ver17
- Converting Data from C to SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- C Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- C Interval Structure (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-interval-structure?view=sql-server-ver17
- Interval Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-types?view=sql-server-ver17
- Interval Data Type Precision (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-precision?view=sql-server-ver17
- Interval Data Type Length (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-length?view=sql-server-ver17
- Interval Literals (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literals?view=sql-server-ver17
- SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17
- Frozen phase-3 parent spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md` (sections "C to SQL:
  Year-Month Intervals", "C to SQL: Day-Time Intervals", "SQLSTATE precedence,
  keyed by the governing C source type", and the resolved decision "Exact
  numeric and interval multi-field boundaries").
- Frozen phase-3 siblings for structure and rigor:
  `docs/test-specs/phase-3/sql-bind-parameter-guid-c-struct.md` and
  `docs/test-specs/phase-3/sql-bind-parameter-character-binary.md`.
- Frozen phase-2 output-side precedent for the 28-byte layout and the default
  leading precision 2: `docs/test-specs/phase-2/sql-get-data-c-data-types.md`
  (the `SQL_INTERVAL_STRUCT` bullet) and `sdk/src/odbc/convert/interval.rs`.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### C to SQL: Year-Month Intervals — identifiers and conversion table

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-year-month-intervals?view=sql-server-ver17.

"The identifiers for the year-month interval ODBC C data types are:

SQL\_C\_INTERVAL\_MONTH SQL\_C\_INTERVAL\_YEAR SQL\_C\_INTERVAL\_YEAR\_TO\_MONTH

The following table shows the ODBC SQL data types to which year-month interval C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR[a] SQL\_VARCHAR[a] SQL\_LONGVARCHAR[a] | Column byte length &gt;= Character byte length Column byte length &lt; Character byte length[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_WCHAR[a] SQL\_WVARCHAR[a] SQL\_WLONGVARCHAR[a] | Column character length &gt;= Character length of data Column character length &lt; Character length of data[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_TINYINT[b] SQL\_SMALLINT[b] SQL\_INTEGER[b] SQL\_BIGINT[b] SQL\_NUMERIC[b] SQL\_DECIMAL[b] | Conversion of a single-field interval did not result in truncation of whole digits Conversion resulted in truncation of whole digits | n/a 22003 |
| SQL\_INTERVAL\_MONTH SQL\_INTERVAL\_YEAR SQL\_INTERVAL\_YEAR\_TO\_MONTH | Data value was converted without truncation of any fields One or more fields of data value were truncated during conversion | n/a 22015 |

[a] "All C interval data types can be converted to a character data type."

[b] "If the type field in the interval structure is such that the interval is a single field (SQL\_YEAR or SQL\_MONTH), the interval C type can be converted to any exact numeric (SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, SQL\_BIGINT, SQL\_DECIMAL, or SQL\_NUMERIC)."

"The default conversion of an interval C type is to the corresponding year-month interval SQL type."

"The driver ignores the length/indicator value when converting data from the interval C data type and assumes that the size of the data buffer is the size of the interval C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

### C to SQL: Day-Time Intervals — identifiers, conversion table, and example

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-day-time-intervals?view=sql-server-ver17.

"The identifiers for the day-time interval ODBC C data types are:

SQL\_C\_INTERVAL\_DAY

SQL\_C\_INTERVAL\_HOUR

SQL\_C\_INTERVAL\_MINUTE

SQL\_C\_INTERVAL\_SECOND

SQL\_C\_INTERVAL\_DAY\_TO\_HOUR

SQL\_C\_INTERVAL\_DAY\_TO\_MINUTE

SQL\_C\_INTERVAL\_DAY\_TO\_SECOND

SQL\_C\_INTERVAL\_HOUR\_TO\_MINUTE

SQL\_C\_INTERVAL\_HOUR\_TO\_SECOND

SQL\_C\_INTERVAL\_MINUTE\_TO\_SECOND

The following table shows the ODBC SQL data types to which interval C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR[a] SQL\_VARCHAR[a] SQL\_LONGVARCHAR[a] | Column byte length &gt;= Character byte length Column byte length &lt; Character byte length[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_WCHAR[a] SQL\_WVARCHAR[a] SQL\_WLONGVARCHAR[a] | Column character length &gt;= Character length of data Column character length &lt; Character length of data[a] Data value is not a valid interval literal | n/a 22001 22015 |
| SQL\_TINYINT[b] SQL\_SMALLINT[b] SQL\_INTEGER[b] SQL\_BIGINT[b] SQL\_NUMERIC[b] SQL\_DECIMAL[b] | Conversion of a single-field interval did not result in truncation of whole digits Conversion resulted in truncation of whole digits | n/a 22003 |
| SQL\_INTERVAL\_DAY SQL\_INTERVAL\_HOUR SQL\_INTERVAL\_MINUTE SQL\_INTERVAL\_SECOND SQL\_INTERVAL\_DAY\_TO\_HOUR SQL\_INTERVAL\_DAY\_TO\_MINUTE SQL\_INTERVAL\_DAY\_TO\_SECOND SQL\_INTERVAL\_HOUR\_TO\_MINUTE SQL\_INTERVAL\_HOUR\_TO\_SECOND SQL\_INTERVAL\_MINUTE\_TO\_SECOND | Data value was converted without truncation of any fields One or more fields of data value were truncated during conversion | n/a 22015 |

[a] "All C interval data types can be converted to a character data type."

[b] "If the type field in the interval structure is such that the interval is a single field (SQL\_DAY, SQL\_HOUR, SQL\_MINUTE, or SQL\_SECOND), the interval C type can be converted to any exact numeric (SQL\_TINYINT, SQL\_SMALLINT, SQL\_INTEGER, SQL\_BIGINT, SQL\_DECIMAL, or SQL\_NUMERIC)."

"The default conversion of an interval C type is to the corresponding day-time interval SQL type."

"The driver ignores the length/indicator value when converting data from the interval C data type and assumes that the size of the data buffer is the size of the interval C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

The page's worked example binds `SQL_C_INTERVAL_DAY_TO_SECOND` to
`SQL_INTERVAL_DAY_TO_MINUTE` with `ColumnSize`/`DecimalDigits` 0/0 and
`BufferLength = sizeof(SQL_INTERVAL_STRUCT)`, proving that a multi-field or
cross-type interval target is an ordinary bind and that the conversion may
truncate a field.

### Interval Data Types — leading field, 13 types, two classes

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-types?view=sql-server-ver17.

"An interval consists of a set of fields. There is an implied ordering among the fields. For example, in a year-to-month interval, the year comes first, followed by the month. Similarly, in a day-to-minute interval, the fields are in the order day, hour, and minute. The first field in an interval type is called the *leading* field, or the *high-order* field. The last field is called the *trailing* field."

"In all intervals, the leading field is not constrained by rules of the Gregorian calendar. For example, in an hour-to-minute interval, the hour field is not constrained to be between 0 and 23 (inclusive), as it normally is. The trailing fields subsequent to the leading field follow the usual constraints of the Gregorian calendar."

"There are 13 interval SQL data types and 13 interval C data types. Each of the interval C data types uses the same structure, SQL\_INTERVAL\_STRUCT, to contain the interval data."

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

### C Interval Structure — the 28-byte `SQL_INTERVAL_STRUCT`

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-interval-structure?view=sql-server-ver17.

"Each of the C interval data types listed in the [C Data Types](c-data-types) section uses the same structure to contain the interval data. When **SQLFetch**, **SQLFetchScroll**, or **SQLGetData** is called, the driver returns data into the SQL\_INTERVAL\_STRUCT structure, uses the value that was specified by the application for the C data types (in the call to **SQLBindCol**, **SQLGetData**, or **SQLBindParameter**) to interpret the contents of SQL\_INTERVAL\_STRUCT, and populates the *interval\_type* field of the structure with the *enum* value corresponding to the C type. Note that drivers do not read the *interval\_type* field to determine the type of the interval; they retrieve the value of the SQL\_DESC\_CONCISE\_TYPE descriptor field. When the structure is used for parameter data, the driver uses the value specified by the application in the SQL\_DESC\_CONCISE\_TYPE field of the APD to interpret the contents of SQL\_INTERVAL\_STRUCT, even if the application sets the value of the *interval\_type* field to a different value."

```
typedef struct tagSQL_INTERVAL_STRUCT  
{  
   SQLINTERVAL interval_type;   
   SQLSMALLINT interval_sign;  
   union {  
         SQL_YEAR_MONTH_STRUCT   year_month;  
         SQL_DAY_SECOND_STRUCT   day_second;  
         } intval;  
} SQL_INTERVAL_STRUCT;  
typedef enum   
{  
   SQL_IS_YEAR = 1,  
   SQL_IS_MONTH = 2,  
   SQL_IS_DAY = 3,  
   SQL_IS_HOUR = 4,  
   SQL_IS_MINUTE = 5,  
   SQL_IS_SECOND = 6,  
   SQL_IS_YEAR_TO_MONTH = 7,  
   SQL_IS_DAY_TO_HOUR = 8,  
   SQL_IS_DAY_TO_MINUTE = 9,  
   SQL_IS_DAY_TO_SECOND = 10,  
   SQL_IS_HOUR_TO_MINUTE = 11,  
   SQL_IS_HOUR_TO_SECOND = 12,  
   SQL_IS_MINUTE_TO_SECOND = 13  
} SQLINTERVAL;  
  
typedef struct tagSQL_YEAR_MONTH  
{  
   SQLUINTEGER year;  
   SQLUINTEGER month;   
} SQL_YEAR_MONTH_STRUCT;  
  
typedef struct tagSQL_DAY_SECOND  
{  
   SQLUINTEGER day;  
   SQLUINTEGER hour;  
   SQLUINTEGER minute;  
   SQLUINTEGER second;  
   SQLUINTEGER fraction;  
} SQL_DAY_SECOND_STRUCT;  
```

"The *interval\_type* field of the SQL\_INTERVAL\_STRUCT indicates to the application what structure is held in the union and also what members of the structure are relevant. The *interval\_sign* field has the value SQL\_FALSE if the interval leading field is unsigned; if it is SQL\_TRUE, the leading field is negative. The value in the leading field itself is always unsigned, regardless of the value of *interval\_sign*. The *interval\_sign* field acts as a sign bit."

The C Data Types page's interval row is verbatim:

| C type identifier | ODBC C typedef | C type |
| --- | --- | --- |
| All C interval data types | SQL\_INTERVAL\_STRUCT | See the [C Interval Structure](c-interval-structure) section, later in this appendix. |

### Interval Data Type Precision — default leading and seconds precision

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-precision?view=sql-server-ver17.

"The leading field of an interval is a signed numeric. The maximum number of digits for the leading field is determined by a quantity called *interval leading precision,* which is a part of the data type declaration. For example, the declaration: INTERVAL HOUR(5) TO MINUTE has an interval leading precision of 5; the HOUR field can take values from -99999 through 99999. The interval leading precision is contained in the SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field of the descriptor record."

"Any interval data type that has a SECOND field has a *seconds precision*. This is the number of decimal digits allowed in the fractional part of the seconds value. ... The seconds precision of an interval data type is the number of digits after the decimal point. For example, if the seconds precision is set to 6, the number 123456 in the fraction field would be interpreted as .123456 and the number 1230 would be interpreted as .001230. ... Interval seconds precision is contained in the SQL\_DESC\_PRECISION field of the descriptor."

"When the SQL\_DESC\_CONCISE\_TYPE field is set to an interval data type, the SQL\_DESC\_TYPE field is set to SQL\_INTERVAL and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE is set to the code for the interval data type. The SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field is automatically set to the default interval leading precision of 2, and the SQL\_DESC\_PRECISION field is automatically set to the default interval seconds precision of 6. If either of these values is not appropriate, the application should explicitly set the descriptor field through a call to **SQLSetDescField**."

### Interval Data Type Length — the character display length

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-data-type-length?view=sql-server-ver17.

"The following rules are used to determine the length of an interval data type in characters. Length is expressed in number of characters. The number of bytes depends upon the character set. The length includes the following values added together:

- Two characters for every field in the interval that is not the leading field.
- For the leading field, the number of characters that is the express or implicit leading precision. If the leading precision is not specified, the default value is 2.
- One character for the separator between the fields.
- One plus the express or implied seconds precision. If the seconds precision is not specified, the default value is 6."

### Interval Literals — the value form and the precision-overflow example

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/interval-literals?view=sql-server-ver17.

"An interval literal is of the form:

```
INTERVAL[<sign>] 'value' <interval qualifier>  
```

where "INTERVAL" indicates that the character literal is an interval. The sign can be either plus or minus; it is outside the interval string and is optional."

"The string contains a decimal value for every field that is implied by the &lt;*interval* *qualifier*&gt;. If the interval precision includes the fields YEAR and MONTH, the values of these fields are separated by a minus sign. If the interval precision includes the fields DAY and HOUR, the values of these fields are separated by a space. If the interval precision includes the field HOUR and the lower order fields (MINUTE and SECOND), the values of these fields are separated by a colon. If the interval precision includes a SECOND field and the expressed or implied seconds precision is nonzero, the character immediately before the first digit of the fractional part of the second is a period. No field can be more than two digits long, except: The value of the leading field can be as long as the expressed or implied interval leading precision. The fractional part of the SECOND field can be as long as the expressed or implied seconds precision. The trailing fields follow the usual constraints of the Gregorian calendar."

The invalid-literal table includes:

| Literal escape clause | Reason why invalid |
| --- | --- |
| {INTERVAL '163' HOUR(2)} | The interval leading precision is 2, but the value of the leading field is 163. |
| {INTERVAL '223.16' SECOND(2,2)} {INTERVAL '223.16' SECOND(3,1)} | In the first example, the leading precision is too small, and in the second example, the seconds precision is too small. |
| {INTERVAL '223.16' SECOND} {INTERVAL '223' YEAR} | Because the leading precision is unspecified, it defaults to 2, which is too small to hold the specified literal. |
| {INTERVAL '22.1234567' SECOND} | The seconds precision is unspecified, so it defaults to 6. The literal has seven digits after the decimal point. |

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
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. The value specified for the argument *ParameterType* was a valid ODBC SQL data type identifier for the version of ODBC supported by the driver but was not supported by the driver or data source. ... |

The SQLBindParameter page does **not** list `22001`, `22003`, or `22015`.
Those are conversion-time SQLSTATEs from the two interval tables; the
Converting Data page says they are returned by `SQLExecDirect`, `SQLExecute`,
`SQLBulkOperations`, `SQLSetPos`, or `SQLPutData`, not by the bind itself.

### SQLBindParameter — argument rules

Verbatim from the SQLBindParameter page.

- *ValueType*: "The *ValueType* argument specifies the C data type of the parameter. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the APD. This must be one of the values in the [C Data Types](../appendixes/c-data-types) section of Appendix D: Data Types."
- *ValueType*, interval identifiers: "If the *ValueType* argument is one of the interval data types, the SQL\_DESC\_TYPE field of the *ParameterNumber* record of the APD is set to SQL\_INTERVAL, the SQL\_DESC\_CONCISE\_TYPE field of the APD is set to the concise interval data type, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field of the *ParameterNumber* record is set to a subcode for the specific interval data type. ... The default interval leading precision (2) and default interval seconds precision (6), as set in the SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION and SQL\_DESC\_PRECISION fields of the APD, respectively, are used for the data. If either default precision is not appropriate, the application should explicitly set the descriptor field by a call to **SQLSetDescField** or **SQLSetDescRec**."
- *ParameterType*: "This must be one of the values listed in the [SQL Data Types](../appendixes/sql-data-types) section of Appendix D: Data Types, or it must be a driver-specific value. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the IPD."
- *ParameterType*, interval identifiers: "If *ParameterType* is one of the interval identifiers, the SQL\_DESC\_TYPE field of the IPD is set to SQL\_INTERVAL, the SQL\_DESC\_CONCISE\_TYPE field of the IPD is set to the concise SQL interval data type, and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field of the IPD is set to the appropriate interval subcode. The SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field of the IPD is set to the interval leading precision, and the SQL\_DESC\_PRECISION field is set to the interval seconds precision, if applicable. ..."
- *ColumnSize*: "If *ParameterType* is SQL\_CHAR, SQL\_VARCHAR, SQL\_LONGVARCHAR, SQL\_BINARY, SQL\_VARBINARY, SQL\_LONGVARBINARY, or one of the concise SQL datetime or interval data types, the SQL\_DESC\_LENGTH field of the IPD is set to the value of *ColumnSize*." / "If *ParameterType* is SQL\_DECIMAL, SQL\_NUMERIC, SQL\_FLOAT, SQL\_REAL, or SQL\_DOUBLE, the SQL\_DESC\_PRECISION field of the IPD is set to the value of *ColumnSize*." / "For other data types, the *ColumnSize* argument is ignored."
- *DecimalDigits*: "If *ParameterType* is SQL\_TYPE\_TIME, SQL\_TYPE\_TIMESTAMP, SQL\_INTERVAL\_SECOND, SQL\_INTERVAL\_DAY\_TO\_SECOND, SQL\_INTERVAL\_HOUR\_TO\_SECOND, or SQL\_INTERVAL\_MINUTE\_TO\_SECOND, the SQL\_DESC\_PRECISION field of the IPD is set to *DecimalDigits*. If *ParameterType* is SQL\_NUMERIC or SQL\_DECIMAL, the SQL\_DESC\_SCALE field of the IPD is set to *DecimalDigits*. For all other data types, the *DecimalDigits* argument is ignored."
- *BufferLength*: "For all other types of C data, the *BufferLength* argument is ignored. The length of the \**ParameterValuePtr* buffer ... is assumed to be the length of the C data type."
- *StrLen\_or\_IndPtr*: "The length of the parameter value stored in \**ParameterValuePtr*. This is ignored except for character or binary C data." / "SQL\_NTS. The parameter value is a null-terminated string." / "SQL\_NULL\_DATA. The parameter value is NULL." / "SQL\_DEFAULT\_PARAM. A procedure is to use the default value of a parameter, instead of a value retrieved from the application. ..."
- *StrLen\_or\_IndPtr*, null pointer: "If *StrLen\_or\_IndPtr* is a null pointer, the driver assumes that all input parameter values are non-NULL and that character and binary data is null-terminated."

### SQL Data Types — the concise interval identifiers

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17.

"The following table lists valid SQL type identifiers for all SQL data types. The table also lists the name and description of the corresponding data type from SQL-92 (if one exists)."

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

[1] "This is the value returned in the DATA\_TYPE column by a call to **SQLGetTypeInfo**."

[7] "For more information about the interval SQL data types, see the [Interval Data Types](interval-data-types) section, later in this appendix."

### Converting Data from C to SQL Data Types — pair contract and length terms

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17.

"The tables in the following sections describe how the driver or data source converts data sent to the data source; drivers are required to support conversions from all ODBC C data types to the ODBC SQL data types that they support. For a given ODBC C data type, the first column of the table lists the legal input values of the *ParameterType* argument in **SQLBindParameter**. The second column lists the outcomes of a test that the driver performs to determine if it can convert the data. The third column lists the SQLSTATE returned for each outcome by **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, **SQLSetPos**, or **SQLPutData**. Data is sent to the data source only if SQL\_SUCCESS is returned."

"If the *ParameterType* argument in **SQLBindParameter** contains the identifier of an ODBC SQL data type that is not shown in the table for a given C data type, **SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute violation). If the *ParameterType* argument contains a driver-specific identifier and the driver does not support the conversion from the specific ODBC C data type to that driver-specific SQL data type, **SQLBindParameter** returns SQLSTATE HYC00 (Optional feature not implemented)."

- "**Byte length of data** - Number of bytes of SQL data available to send to the data source, whether or not the data will be truncated before it is sent to the data source. For string data, this does not include space for the null-termination character."
- "**Column byte length** - Number of bytes required to store the data at the data source."
- "**Character byte length** - Maximum number of bytes needed to display data in character form. This is as defined for each SQL data type in [Display Size](display-size), except character byte length is in bytes, while the display size is in characters."

## Known C-type arms and value overlap

All thirteen C identifiers are 101-113 and already pass `is_known_c_type`
(`sdk/src/odbc/convert/types.rs:102`, the interval arm at 128-140), so
`SQLBindParameter` with any of them is never `HY003`: the bind stores APD state
and sends no frame. `c_type_size` returns `Some(28)` for all thirteen
(`types.rs:199-220`); `descriptor_c_type_size` returns `None` for them
(`types.rs:232-248`), so an APD record's `SQL_DESC_OCTET_LENGTH` consistency
check accepts any non-negative length.

The identifiers overlap by value with the concise SQL interval types; a
conversion row is selected by the *argument position*, never by the shared
number:

| Value | As *ValueType* (`SQLBindParameter`) | As *ParameterType* (`SQLBindParameter`) |
| --- | --- | --- |
| 101-113 | `SQL_C_INTERVAL_*` (28-byte `SQL_INTERVAL_STRUCT`) | `SQL_INTERVAL_*` (concise SQL interval type) |

A bind of `(ValueType, ParameterType) = (101, 101)` is `SQL_SUCCESS` at the
known-type gates (both identifiers pass `is_known_c_type`/`is_known_sql_type`).
This mirrors the frozen value-overlap precedent for `SQL_C_GUID`/`SQL_GUID`.

## Interval C value and the 28-byte structure

- **Buffer layout.** The C buffer is the 28-byte `SQL_INTERVAL_STRUCT` the host
  already documents and writes in `sdk/src/odbc/convert/interval.rs:4-8` and
  `IntervalValue::to_struct` (`interval.rs:63-72`): a 4-byte little-endian
  `interval_type` (`SQLINTERVAL` 1..13), a 2-byte little-endian `interval_sign`,
  two bytes of padding, then five 4-byte little-endian union slots at offsets
  8, 12, 16, 20, and 24 (`year`/`day`, `month`/`hour`, `minute`, `second`,
  `fraction` in nanoseconds). The five slots sum to 20 bytes; the maximum
  alignment is 4, so the structure is 28 bytes with no trailing padding.
- **The concise C type governs; the struct's `interval_type` is ignored.** The
  C Interval Structure page says the driver uses the APD's
  `SQL_DESC_CONCISE_TYPE` "even if the application sets the value of the
  *interval\_type* field to a different value." The host already keys the
  family off `value_type` (`source_family` at `parameter.rs:154`,
  `is_single_field_interval_c_type` at 204), so the follow-up reads the 28
  bytes but does not branch on `interval_type`.
- **Single-field versus multi-field is decided by the C type identifier.** The
  C types 101-106 (`YEAR`/`MONTH`/`DAY`/`HOUR`/`MINUTE`/`SECOND`) are the
  single-field structures footnote [b] allows to an exact numeric target; the
  C types 107-113 are multi-field. Footnote [b]'s "type field in the interval
  structure" is read through the governing concise type, not the ignored
  `interval_type` field.
- **Leading slots per type.** The leading field is the first field of the
  interval type (Interval Data Types page): `YEAR` -> slot 0; `MONTH` -> slot
  1; `YEAR_TO_MONTH` -> slot 0; `DAY` -> slot 0; `HOUR` -> slot 1; `MINUTE` ->
  slot 2; `SECOND` -> slot 3 (with slot 4 as the fraction); `DAY_TO_HOUR` ->
  slot 0; `DAY_TO_MINUTE` -> slot 0; `DAY_TO_SECOND` -> slot 0;
  `HOUR_TO_MINUTE` -> slot 1; `HOUR_TO_SECOND` -> slot 1;
  `MINUTE_TO_SECOND` -> slot 2.
- **Sign.** `interval_sign` is the sign bit of the leading field; the slot value
  itself is always unsigned (C Interval Structure page). `SQL_FALSE` (0) is
  positive, `SQL_TRUE` (1) is negative; a negative magnitude of zero is
  positive.
- **Length and indicator.** The interval pages carry the same sentence as the
  GUID page: the driver "ignores the length/indicator value ... and assumes
  that the size of the data buffer is the size of the interval C data type."
  The host therefore reads all 28 bytes for any ordinary indicator; the
  existing bind gates still reject a negative `BufferLength` (`HY090`), a
  both-null input (`HY009`), and a null value pointer with an ordinary
  indicator (`HY009`). `SQL_NULL_DATA` is a NULL parameter with no buffer read;
  `SQL_DEFAULT_PARAM` is the existing `07S01`; a data-at-execution marker enters
  the streaming path and its assembled buffer is 28 bytes
  (`c_type_size(SQL_C_INTERVAL_*) = Some(28)`).
- **Current host state.** `check_pair` (`parameter.rs:316`) runs before
  `read_input` reads the value (`read_input` at 649, the family check at 677),
  and `pair_is_deferred` (`parameter.rs:300`) defers every interval source, so
  today a defined pair is `HYC00` and an undefined pair is `07006`. The
  follow-up adds an interval arm to `read_input`, an interval decode to
  `input_from_bytes` (`parameter.rs:547`), and the target conversion. A
  successful conversion sends one `Parameter` at execute; a rejected one sends
  none ("Data is sent to the data source only if SQL\_SUCCESS is returned").

## Pair matrix and SQLSTATE precedence

The governing table is C to SQL: Year-Month for the three year-month C types and
C to SQL: Day-Time for the ten day-time C types, selected by `ValueType`.
Exactly one family row applies per target.

| C source class | `SQL_CHAR`/`VARCHAR`/`LONGVARCHAR`/`WCHAR`/`WVARCHAR`/`WLONGVARCHAR` | `TINYINT`/`SMALLINT`/`INTEGER`/`BIGINT`/`NUMERIC`/`DECIMAL` | Same-class concise interval SQL types | Any other SQL type |
| --- | --- | --- | --- | --- |
| Year-month (101,102,107) | defined; `22001` on over-length | defined only for the single-field C types 101,102; `22003` on whole-digit truncation | defined: `SQL_INTERVAL_MONTH`/`YEAR`/`YEAR_TO_MONTH`; `22015` on field truncation | `07006` |
| Day-time (103-106,108-113) | defined; `22001` on over-length | defined only for the single-field C types 103-106; `22003` on whole-digit truncation | defined: the ten `SQL_INTERVAL_DAY..MINUTE_TO_SECOND`; `22015` on field truncation | `07006` |

The "Any other SQL type" column is `07006` for the approximate, bit, binary,
date, time, timestamp, and GUID families, and also for the *other* interval
class (a year-month C type to a day-time SQL target, and the reverse). It is
also `07006` for a multi-field C interval to an exact numeric target
(footnote [b] is limited to a single-field structure).

Precedence, in order:

1. **Bind-time gates.** Unchanged from the parent spec: `ParameterNumber` < 1
   `07009`; an unknown kind `HY105` (the streamed kinds bind and return `HYC00`
   at execute after the `07007` check; see
   `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`); an unknown C
   type `HY003`; an unknown SQL type `HY004`; both `ParameterValuePtr` and
   `StrLen_or_IndPtr` null `HY009`; a negative `BufferLength` `HY090`; a mapped
   `ColumnSize` that does not fit `SQLLEN` or a mapped negative
   `DecimalDigits` `HY104`. A bind stores APD/IPD state and sends no frame.
2. **Indicator read.** The indicator is read before the family check.
   `SQL_DEFAULT_PARAM` is `07S01`; a data-at-execution marker enters the
   streaming path; `SQL_NULL_DATA` produces no C value; another negative
   indicator other than `SQL_NTS` is the existing `HY090`.
3. **Family check.** A target not in the governing table is `07006`. A defined
   pair this slice defers is `HYC00` — today every defined interval C-source
   pair. `07006` wins over `HYC00` for an undefined target even on the deferred
   source, and the family check precedes the NULL value, so an undefined pair
   with `SQL_NULL_DATA` is still `07006`. `HYC00` here is the host's frozen
   deferral (the parent spec's rule), not the SQLBindParameter `HYC00` row's
   ODBC-2.x/prior-to-3.50 clauses.
4. **Value and length states (follow-up behavior).**
   - Character target: `ColumnSize` is the tested column length. A
     `ColumnSize` below the interval type's character display length is
     `22001`; ANSI counts bytes in the active code page, wide counts
     characters. The interval text is ASCII, so the two counts coincide.
   - Exact numeric target: a single-field C value that requires more whole
     digits than the target holds is `22003`. A `SQL_NUMERIC`/`SQL_DECIMAL`
     target's precision is its `ColumnSize` and its scale is
     `DecimalDigits`; `TINYINT`/`SMALLINT`/`INTEGER`/`BIGINT` use their own
     ranges. A `SECOND` fraction converted to an exact numeric target is
     dropped; the interval table defines no fractional-truncation state, so
     this is `n/a` (success).
   - Interval target: "One or more fields of data value were truncated during
     conversion" is `22015`. A leading field that needs more digits than the
     target's leading precision (default 2), a seconds fraction beyond the
     target's seconds precision (`DecimalDigits` for the four seconds-bearing
     types, default 6 when unset), or a trailing field the target does not
     carry is a truncated field.
5. **Success.** The converted value is the `Parameter`'s `Cell`; a successful
   conversion sends one frame at execute.

The `ColumnSize`/`DecimalDigits` bind-time `HY104` is a different state from
the conversion-time `22003`/`22015`: `HY104` is decided at bind from the
argument's representability/mapping; `22003`/`22015` are decided at execute
from the value.

## Concise versus verbose interval target

- **Concise `SQL_INTERVAL_*` (101-113) is the `ParameterType` form.** The SQL
  Data Types page lists the thirteen concise identifiers, and SQLBindParameter's
  *ParameterType* argument says it "must be one of the values listed in the SQL
  Data Types section." All thirteen pass `is_known_sql_type`
  (`types.rs:147`, the interval arm at 176-188), so the bind succeeds.
- **The verbose `SQL_INTERVAL` form is descriptor-only in this host.**
  SQLBindParameter's *ParameterType* page says an interval identifier *sets*
  `SQL_DESC_TYPE` to `SQL_INTERVAL` and `SQL_DESC_CONCISE_TYPE` to the concise
  type; `SQL_INTERVAL` is the internal verbose value. The SQL Data Types table
  lists only the concise identifiers. The host has no `SQL_INTERVAL` constant
  in `sdk/src/odbc/convert/types.rs`; the verbose descriptor type is
  `SQL_INTERVAL` = 10 in `sdk/src/odbc/descriptor.rs:60-63`, where
  `SQLSetDescRec` carries the verbose type and the interval code separately.
  SQLBindParameter has no interval-code argument, so this form is out of scope
  for this fixture.
- **`ParameterType = 10` is `SQL_TIME`, not a verbose interval target.** In
  this host 10 is the ODBC 2.x concise `SQL_TIME` (`types.rs:40`), selected by
  argument position (parent spec's 2.x identifier rule).
  `is_known_sql_type` includes `SQL_TIME`, and `target_family`
  (`parameter.rs:175`, `SQL_TIME` arm at 187) maps 10 to
  `TargetFamily::Time`, so an interval C source with `ParameterType = 10`
  binds `SQL_SUCCESS`; its execute-time conversion is an interval source to a
  Time target, which neither interval table lists, so it is `07006` at
  execute. This is resolved, not an open question.
- **"Default" has no wire meaning at SQLBindParameter.** The two tables'
  "default conversion of an interval C type is to the corresponding year-month/
  day-time interval SQL type" describes the natural SQL target of a C interval
  of that class. SQLBindParameter's `ParameterType` is explicit and validated
  at bind (`HY004` for an unknown identifier) and a bind sends no frame, so the
  host never substitutes a target. The sentence fixes only that the two classes
  do not mix: a cross-class target is `07006`.

## ColumnSize, DecimalDigits, and leading precision

- **ColumnSize.** For the thirteen concise interval targets, `ColumnSize` maps
  to the IPD's `SQL_DESC_LENGTH`; it does not set the leading precision and
  does not bound a field of the value. An unrepresentable `ColumnSize` on a
  mapped type is the bind-time `HY104` (`sdk/src/odbc/ffi/statement.rs:1700-1711`,
  `column_size_is_mapped` at 1770 includes all thirteen interval types). For a
  **character** target, `ColumnSize` is the column width tested by the
  character row; for an **exact numeric** target other than
  `SQL_NUMERIC`/`SQL_DECIMAL`, it is ignored; for those two, it is the target
  precision.
- **DecimalDigits.** It maps to the IPD `SQL_DESC_PRECISION` only for
  `SQL_INTERVAL_SECOND`, `SQL_INTERVAL_DAY_TO_SECOND`,
  `SQL_INTERVAL_HOUR_TO_SECOND`, and `SQL_INTERVAL_MINUTE_TO_SECOND`
  (`decimal_digits_is_mapped` at `statement.rs:1813`); it is ignored for every
  other interval target. A negative `DecimalDigits` on a mapped type is the
  bind-time `HY104` (statement.rs:1715). On the four seconds-bearing interval
  targets it is the seconds precision; a C fraction with more digits than that
  is a truncated field (`22015`).
- **Leading precision is the default 2.** SQLBindParameter's *ValueType*
  paragraph and the Interval Data Type Precision page both fix the default
  interval leading precision at 2 (and the default seconds precision at 6).
  The host stores no `SQL_DESC_DATETIME_INTERVAL_PRECISION` override on the
  bind path (the descriptor record has no such field), so the follow-up applies
  2. The leading field per type is listed in "Interval C value and the 28-byte
  structure". A leading field of 0..=99 fits the default; a magnitude of 100 or
  more does not. On an interval target that is a truncated field -> `22015`;
  on an exact numeric target the target's own range governs -> `22003`.
- **Character display length.** The Interval Data Type Length page fixes the
  character count: 2 per non-leading field, the leading precision for the
  leading field, 1 per field separator, and 1 plus the seconds precision for a
  `SECOND` field. With the defaults (2, 6) the display lengths are:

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

  The formula does not reserve a character for the sign; a negative value
  therefore renders one character longer (see decision (f)). The rendering
  convention is host-defined because the reference defines the literal form for
  character-to-C, not C-to-character (decision (e)).

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. Notation: `CS/DD`
= `SQLBindParameter` `ColumnSize`/`DecimalDigits`; "Frame" says whether the
mock must receive a request (a bind never sends one; a rejected conversion
sends none; a successful execute sends one where the mock can model the SQL
literal). Case names are proposed; the first block is in
`sdk/src/odbc/ffi/statement.rs` tests or `parameter.rs` tests, the execute rows
extend `FixedParam` in `test-harness/tests/statement_parameter_conversions.rs`.

| Case | API | ValueType | ParameterType | CS/DD | Value / indicator | Expected | Frame |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_interval_is_a_known_pair` | `SQLBindParameter` | `SQL_C_INTERVAL_YEAR` (101) | `SQL_INTERVAL_YEAR` (101) | 2/0 | 28-byte struct | `SQL_SUCCESS`; `ValueType` 3 is `HY003` | no (bind only) |
| `bind_parameter_sql_time_10_is_an_undefined_target` | `SQLBindParameter`, `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_TIME` (10) | 2/0 | 28-byte struct | bind `SQL_SUCCESS` (10 is `SQL_TIME`, not a verbose interval); execute `SQL_ERROR`/`07006` | no |
| `bind_parameter_interval_bind_gates` | `SQLBindParameter` | 101 | `SQL_INTERVAL_YEAR` | oversized/negative | — | out-of-range `ColumnSize` `HY104`; negative `DecimalDigits` on `SQL_INTERVAL_SECOND` `HY104`, on `SQL_INTERVAL_YEAR` ignored (`SQL_SUCCESS`); `BufferLength` -1 `HY090` | no |
| `interval_character_lengths_follow_the_type` | `SQLExecDirect` | 101..113 | `SQL_VARCHAR`/`SQL_WVARCHAR` | display length then -1 | 28-byte struct | at the display length: `SQL_SUCCESS`; one below: `SQL_ERROR`/`22001` for every type | yes at success; no at `22001` |
| `interval_wide_character_counts_characters` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_WVARCHAR` (-9) | 2 then 1 | struct 63 | 2: `SQL_SUCCESS`; 1: `SQL_ERROR`/`22001` | success yes; `22001` no |
| `interval_negative_character_reserves_the_sign` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_VARCHAR` | 3 then 2 | struct 63, sign 1 | 3: `SQL_SUCCESS`, text `-63`; 2: `SQL_ERROR`/`22001` | success yes; `22001` no |
| `interval_single_field_to_exact_numeric` | `SQLExecDirect` | 101,102,103,104,105,106 | `SQL_INTEGER`/`SQL_TINYINT`/`SQL_DECIMAL` | 2/0, 2/0, 2/0 | struct value 63; sign 0 then 1 | `SQL_SUCCESS`; 63, -63; DECIMAL text `63` | yes |
| `interval_single_field_whole_digit_truncation_is_22003` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_DECIMAL` | 1/0 | struct 99 | `SQL_ERROR`/`22003` | no |
| `interval_single_field_fraction_to_integer_succeeds` | `SQLExecDirect` | `SQL_C_INTERVAL_SECOND` | `SQL_INTEGER` | 2/0 | second 59, fraction 163000000 | `SQL_SUCCESS`; 59 (the table defines no fractional state) | yes |
| `interval_multi_field_to_exact_numeric_is_07006` | `SQLExecDirect` | 107,108,109,110,111,112,113 | `SQL_INTEGER`/`SQL_DECIMAL` | 10/0 | 28-byte struct | `SQL_ERROR`/`07006` | no |
| `interval_same_class_target_succeeds` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR`; `SQL_C_INTERVAL_DAY_TO_SECOND` | `SQL_INTERVAL_YEAR`; `SQL_INTERVAL_DAY_TO_SECOND` | 2/0; 18/6 | struct | `SQL_SUCCESS`; no field truncated | host-local only |
| `interval_field_truncation_is_22015` | `SQLExecDirect` | `SQL_C_INTERVAL_DAY_TO_SECOND` | `SQL_INTERVAL_DAY_TO_MINUTE` (109) | 8/0 | struct with seconds | `SQL_ERROR`/`22015` | no |
| `interval_leading_precision_overflow_is_22015` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_INTERVAL_YEAR` | 2/0 | struct 123 | `SQL_ERROR`/`22015` | no |
| `interval_seconds_precision_truncation_is_22015` | `SQLExecDirect` | `SQL_C_INTERVAL_SECOND` | `SQL_INTERVAL_SECOND` | 2/3 then 2/6 | fraction 123456000 | 3: `SQL_ERROR`/`22015`; 6: `SQL_SUCCESS` | 6: host-local only |
| `interval_cross_class_target_is_07006` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR`; `SQL_C_INTERVAL_DAY` | `SQL_INTERVAL_DAY`; `SQL_INTERVAL_YEAR` | 2/0 | struct | `SQL_ERROR`/`07006` | no |
| `interval_approximate_target_is_07006` | `SQLExecDirect` | `SQL_C_INTERVAL_DAY` | `SQL_REAL`/`SQL_DOUBLE` | 2/0 | struct | `SQL_ERROR`/`07006` | no |
| `interval_bit_binary_temporal_guid_targets_are_07006` | `SQLExecDirect` | `SQL_C_INTERVAL_DAY` | `SQL_BIT`, `SQL_BINARY`, `SQL_TYPE_DATE`, `SQL_TYPE_TIMESTAMP`, `SQL_GUID` | 2/0 | struct | `SQL_ERROR`/`07006` each | no |
| `interval_ignores_indicator_and_buffer_length` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_VARCHAR` | 2/0 | indicator 0 then 99 then `SQL_NTS`; `BufferLength` 0 then 1 | `SQL_SUCCESS` each; 28 bytes read; text `63` | yes |
| `interval_null_data_is_null` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_VARCHAR` (defined) then `SQL_REAL` (undefined) | 2/0 | `SQL_NULL_DATA`; null value pointer | defined: `SQL_SUCCESS`, NULL parameter; undefined: `SQL_ERROR`/`07006` | defined: yes; undefined: no |
| `interval_default_param_is_07s01` | `SQLExecDirect` | `SQL_C_INTERVAL_YEAR` | `SQL_VARCHAR` | 2/0 | `SQL_DEFAULT_PARAM` | `SQL_ERROR`/`07S01` | no |
| `interval_data_at_execution_pair_check` | `SQLExecDirect`, `SQLParamData`, `SQLPutData` | `SQL_C_INTERVAL_YEAR` | `SQL_VARCHAR` (defined) then `SQL_REAL` (undefined) | 2/0 | `SQL_DATA_AT_EXEC`, then 28 bytes | defined: `SQL_NEED_DATA`, final `SQL_SUCCESS`; undefined: `SQL_ERROR`/`07006` at the final `SQLParamData`, no frame | defined at final; undefined no |

Green today: every bind-gate row, every `07006` row
(approximate/bit/binary/temporal/GUID target, multi-field to exact numeric,
undefined pair with `SQL_NULL_DATA` or data-at-execution), and `07S01`. Red
today with `HYC00`: every defined character, exact-numeric, and interval-target
conversion row, the NULL-with-defined-pair row, and the defined data-at-
execution row. Red today with `HYC00` where the reference says `07006`: the
cross-class interval rows, because `pair_is_defined` (`parameter.rs:209`) treats
every interval target as defined for an interval source.

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(ValueType = 101..113, ParameterType = a concise interval SQL type)` | `SQL_SUCCESS` | — | both identifiers are known; the bind stores APD/IPD state and sends nothing |
| `SQLBindParameter(..., ValueType = 3)` | `SQL_ERROR` | `HY003` | outside the known C set |
| `SQLBindParameter(..., ParameterType = 10)` with an interval C source | `SQL_SUCCESS` at bind | `07006` at execute | 10 is ODBC 2.x `SQL_TIME` by argument position; neither interval table lists a time target |
| `SQLBindParameter(..., an unrepresentable ColumnSize)` | `SQL_ERROR` | `HY104` | mapped concise interval target |
| `SQLBindParameter(..., DecimalDigits < 0)` on a seconds-bearing interval target | `SQL_ERROR` | `HY104` | mapped seconds precision |
| `SQLBindParameter(..., DecimalDigits < 0)` on a non-seconds-bearing interval target | `SQL_SUCCESS` | — | ignored |
| execute interval C -> one of the six character targets, `ColumnSize` >= display length | `SQL_SUCCESS` | — | character row, first test |
| execute interval C -> character, `ColumnSize` < display length | `SQL_ERROR` | `22001` | character row, second test |
| execute single-field interval C -> an exact numeric target, value fits | `SQL_SUCCESS` | — | exact numeric row, first test |
| execute single-field interval C -> an exact numeric target, whole digits truncate | `SQL_ERROR` | `22003` | exact numeric row, second test |
| execute multi-field interval C -> an exact numeric target | `SQL_ERROR` | `07006` | footnote [b] limits the row to a single-field structure |
| execute interval C -> a same-class interval target, no field truncated | `SQL_SUCCESS` | — | interval row, first test |
| execute interval C -> a same-class interval target, a field is truncated (including leading/seconds precision) | `SQL_ERROR` | `22015` | interval row, second test |
| execute interval C -> the other interval class | `SQL_ERROR` | `07006` | target not in the governing table |
| execute interval C -> an approximate, bit, binary, date, time, timestamp, or GUID target | `SQL_ERROR` | `07006` | target not in either table |
| execute with indicator 0, 99, or `SQL_NTS` | `SQL_SUCCESS` | — | length/indicator paragraph; 28 bytes read |
| execute with `SQL_NULL_DATA` on a defined pair | `SQL_SUCCESS`; NULL parameter | — | family check precedes the NULL value |
| execute with `SQL_NULL_DATA` on an undefined pair | `SQL_ERROR` | `07006` | family check precedes the NULL value |
| execute with `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | existing frozen rule |
| data-at-execution to a defined pair | `SQL_NEED_DATA`; then `SQL_SUCCESS` | — | existing streaming path; 28 assembled bytes |
| data-at-execution to an undefined pair | `SQL_ERROR` | `07006` | family check at the final `SQLParamData` |

## Host-local unit-test contract

These are direct Rust unit tests, not replay scenarios. They go in the existing
`mod tests` of `sdk/src/odbc/convert/parameter.rs` (starts at line 2489). Cite
the real helpers: `binding` at 2492, `kind_of` at 2505, `struct_binding` at
3312, `byte_binding` at 3325 (already takes a `value_type` and a mutable byte
buffer), and `materialize_one` at 3347. `materialize_one` panics on a NULL cell,
so the NULL cases call `parameter_values` and inspect the `Cell` directly.
`read_input` is at 649, `input_from_bytes` at 547, `convert` at 919, `check_pair`
at 316, `pair_is_defined` at 209, and `pair_is_deferred` at 300.

A `byte_binding(&mut [u8; 28], &mut indicator, SQL_C_INTERVAL_*, target)` is the
interval helper; there is no existing `interval_binding`. Build the 28 bytes at
the documented offsets (or expose a small `interval_struct(value_type, sign,
slots)` test helper). The follow-up adds an interval arm to `read_input`, an
interval decode to `input_from_bytes`, a `TargetFamily::Interval` arm to
`convert` (today it falls into the `_ =>` unsupported arm at 948), and splits
`pair_is_defined`/`pair_is_deferred` by interval class.

| Proposed test | Location | Input | Expected | State today |
| --- | --- | --- | --- | --- |
| `interval_is_a_known_pair` | `ffi/statement.rs` tests (bind gate) | bind `(101, 101)`; `ValueType` 3; bind `(101, 10)` | `SQL_SUCCESS`; `HY003`; `SQL_SUCCESS` (10 is `SQL_TIME`) | green |
| `interval_bind_mapped_arguments` | `ffi/statement.rs` tests | oversized `ColumnSize`; negative `DecimalDigits` on 106/101; `BufferLength` -1 | `HY104`; `HY104`/success; `HY090` | green |
| `interval_character_lengths_follow_the_type` | `parameter.rs` tests | each of 101..113 at CS = display length then -1, `SQL_VARCHAR` | `Ok` then `Err 22001` | red `HYC00` |
| `interval_wide_character_counts_characters` | `parameter.rs` tests | 101, CS 2 then 1, `SQL_WVARCHAR` | `Ok` then `Err 22001` | red `HYC00` |
| `interval_negative_character_reserves_the_sign` | `parameter.rs` tests | 101 sign 1 value 63, CS 3 then 2 | `Ok` text `-63`; `Err 22001` | red `HYC00` |
| `interval_single_field_to_exact_numeric` | `parameter.rs` tests | 101 value 63 sign 0/1 to `SQL_INTEGER`/`SQL_TINYINT`/`SQL_DECIMAL` | `Ok` 63 / -63 / decimal 63 | red `HYC00` |
| `interval_single_field_whole_digit_truncation_is_22003` | `parameter.rs` tests | 101 value 99, `SQL_DECIMAL` CS 1 DD 0 | `Err 22003` | red `HYC00` |
| `interval_single_field_fraction_to_integer_succeeds` | `parameter.rs` tests | 106 second 59 fraction 163000000, `SQL_INTEGER` | `Ok` 59 | red `HYC00` |
| `interval_multi_field_to_exact_numeric_is_07006` | `parameter.rs` tests | 110 to `SQL_INTEGER`/`SQL_DECIMAL` | `Err 07006` | green |
| `interval_same_class_target_succeeds` | `parameter.rs` tests | 101 -> `SQL_INTERVAL_YEAR`; 110 -> `SQL_INTERVAL_DAY_TO_SECOND` | `Ok` | red `HYC00` |
| `interval_field_truncation_is_22015` | `parameter.rs` tests | 110 with seconds -> `SQL_INTERVAL_DAY_TO_MINUTE` | `Err 22015` | red `HYC00` |
| `interval_leading_precision_overflow_is_22015` | `parameter.rs` tests | 101 value 123 -> `SQL_INTERVAL_YEAR` | `Err 22015` | red `HYC00` |
| `interval_seconds_precision_truncation_is_22015` | `parameter.rs` tests | 106 fraction 123456000 -> `SQL_INTERVAL_SECOND` DD 3 then 6 | `Err 22015`; `Ok` | red `HYC00` |
| `interval_cross_class_target_is_07006` | `parameter.rs` tests | 101 -> `SQL_INTERVAL_DAY`; 103 -> `SQL_INTERVAL_YEAR` | `Err 07006` | red `HYC00` (family defect) |
| `interval_approximate_target_is_07006` | `parameter.rs` tests | 103 -> `SQL_REAL`/`SQL_DOUBLE` | `Err 07006` | green |
| `interval_bit_binary_temporal_guid_targets_are_07006` | `parameter.rs` tests | 103 -> `SQL_BIT`, `SQL_BINARY`, `SQL_TYPE_DATE`, `SQL_TIMESTAMP`, `SQL_GUID` | `Err 07006` | green |
| `interval_ignores_indicator_and_buffer_length` | `parameter.rs` tests | 101 to `SQL_VARCHAR`, indicator 0/99/`SQL_NTS`, `BufferLength` 0/1 | the same `Ok` text each time; 28 bytes read | red `HYC00` |
| `interval_null_data_is_null` | `parameter.rs` tests | `SQL_NULL_DATA`, defined then undefined target | defined: NULL `Cell`; undefined: `Err 07006` | defined red `HYC00`; undefined green |
| `interval_default_param_is_07s01` | `parameter.rs` tests | `SQL_DEFAULT_PARAM` | `Err 07S01` | green |
| `interval_data_at_execution_pair_check` | `parameter.rs` tests, `input_from_bytes` | 28 bytes assembled, defined then undefined target | defined: `Ok`; undefined: `Err 07006` | defined red `HYC00`; undefined green |

The existing tests the follow-up must update:

- `interval_and_guid_family_boundaries_follow_the_tables`
  (`parameter.rs:3903`). Its raw `[0u8; 28]` interval binding is at 3948. The
  single-field assertion `SQL_C_INTERVAL_YEAR -> SQL_INTEGER` is `HYC00` at
  3956; the follow-up changes it to the implemented success/`22003` behavior.
  The multi-field assertion `SQL_C_INTERVAL_DAY_TO_SECOND -> SQL_INTEGER` is
  `07006` at 3963 and stays. The GUID assertions at 3909-3919 are unchanged by
  this spec. Add the cross-class `07006` and same-class success assertions here.
- `undefined_and_deferred_pairs_follow_the_family_check`
  (`parameter.rs:3869`): its character-to-interval assertion (3892-3899) is a
  character *source* and stays `HYC00`; this spec adds no interval *source*
  assertion there.
- `bit_to_interval_is_undefined` (`parameter.rs:3975`): unchanged, and it
  guards the exact-numeric-source side, not this spec.
- Integration tests
  `bind_parameter_interval_sources_reject_approximate_and_multi_field_exact_targets`
  (`test-harness/tests/statement_parameter_conversions.rs:2061`) and
  `bind_parameter_deferred_sources_still_reject_undefined_targets` (1969): both
  stay `07006` and are green. `bind_parameter_deferred_sources_are_hyc00`
  (1923) has no interval rows. Add interval character/exact-numeric success
  cases beside `FixedParam` (`struct` at 927, `raw` at 977, `bind` at 1008).

## Replay plan

- **DriverApi methods needed:** none new. `bind_parameter`, `exec_direct`,
  `param_data`/`put_data`, and `expect_sqlstate` exist. The follow-up adds host
  conversion logic and an interval `InputValue`/decode, not an entrypoint, a
  wire message, a wide form, or a mock change.
- **Replay test location and scenario filter:** direct SDK tests in
  `sdk/src/odbc/convert/parameter.rs`, plus execute-against-mock cases in
  `test-harness/tests/statement_parameter_conversions.rs` for the character and
  exact-numeric successes (the mock substitutes a text or numeric literal). The
  interval-target successes are host-local because the wire has no interval
  value variant (frozen scope, "Conflicts / pending"). There is no `--replay`
  filter, no `ScenarioDefinition`, and no `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Classification:** no `ScenarioDefinition` exists for this contract, so
  there is no `replay`/`portability` value to classify; every case is a
  host-local SDK case or an execute-against-mock SDK case.
- **Per-case outcome:** green today: all bind gates (including
  `bind_parameter_sql_time_10_is_an_undefined_target` at bind), every `07006`
  row (including that case at execute), and `07S01`. Red today with `HYC00` and
  green in the follow-up: the character, exact-numeric, and same-class interval
  conversions, the NULL-with-defined-pair row, and the defined data-at-execution
  row. Red today where the reference says `07006`: the cross-class interval
  rows.
- **Assertions:** a successful conversion asserts `Ok` and the exact
  `value::Kind` through `materialize_one`; a rejected conversion asserts `Err`
  and the expected `sql_state`; the NULL case asserts the `Cell` from
  `parameter_values` has `null == true` with no value. An execute case asserts
  `SQL_SUCCESS`, one row, and the mock's substituted literal.
- **Mock observability:** a character success substitutes `'63'` (a valid
  character parameter literal); an exact-numeric success substitutes `63`. A
  same-class interval success has no mock representation today: the mock's
  `parameter_literal` (`test-harness/src/bin/mock_sidecar.rs:4710`) quotes text
  and rejects binary, so it cannot model an interval SQL literal.
- **Validation:** after the follow-up,
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` and
  `cargo test -q -p flex-odbc-test-harness --test statement_parameter_conversions -- --test-threads=1`
  (PowerShell). This fixture changes no code, so it runs no test.

## Resolved decisions

- **(a) The C type identifier, not the struct's `interval_type`, governs.** The
  C Interval Structure page says the driver uses the APD's concise type "even
  if the application sets the value of the *interval\_type* field to a different
  value." Single-field versus multi-field, the class, and the leading slot all
  come from `ValueType`; the field is written for output only.
- **(b) The pair matrix is class-local and single-field-limited.** The
  year-month table lists only the three year-month SQL targets; the day-time
  table lists only the ten day-time targets. Any other SQL type is `07006`,
  including the other interval class. Footnote [b] gives an exact numeric target
  only to a single-field C structure. The default-conversion sentence does not
  let the host infer a target, because `ParameterType` is explicit at
  `SQLBindParameter` and a bind sends no frame.
- **(c) Every defined interval pair is deferred to `HYC00` in this slice, but
  `07006` wins for an undefined target.** The family check precedes the value,
  length, and NULL states. `HYC00` is the host's frozen deferral, not the
  SQLBindParameter `HYC00` row's ODBC-2.x/prior-to-3.50 clauses.
- **(d) The leading precision is the default 2; the trailing/seconds precision
  is 6 unless `DecimalDigits` sets it.** SQLBindParameter's *ValueType*
  paragraph and the Interval Data Type Precision page fix both defaults. The
  bind path has no `SQL_DESC_DATETIME_INTERVAL_PRECISION` override, so the
  follow-up applies 2. A leading field beyond the target's precision on an
  interval target is a truncated field -> `22015`; on an exact numeric target
  the target's range governs -> `22003`. `ColumnSize` is `SQL_DESC_LENGTH`, not
  the leading precision, and `ColumnSize`/`DecimalDigits` bind-time `HY104` is
  distinct from the conversion-time `22003`/`22015`.
- **(e) The character target's text and length are the interval literal's
  value form and the type's display length.** The reference defines the literal
  form for character-to-C and fixes the character length in the Interval Data
  Type Length rules. The host renders the value with the type's separators
  (`-`, space, `:`), the leading field's natural digits, two-digit trailing
  fields, and the seconds fraction at the seconds precision (default 6), and
  tests `ColumnSize` against the display length. The reference does not state a
  C-to-character rendering, so the exact text is the host's convention. The
  display length is 2/5/8/9/12/15/18 per the table above.
- **(f) A negative value's sign is rendered, and the length formula does not
  reserve it.** The interval literal syntax puts the sign outside the quoted
  value; the C structure carries it in `interval_sign`. The host prefixes `-`
  when `interval_sign` is nonzero, so a negative value needs one more column
  position than the formula's length. The frozen character cases use positive
  values except the one sign case, which uses display length + 1.
- **(g) A `SECOND` fraction to an exact numeric target succeeds.** The exact
  numeric row defines only "truncation of whole digits" -> `22003`; the interval
  table defines no fractional-truncation state for this direction. The fraction
  is dropped and the call is `n/a` (success). The SQL-to-C page's `01S07` row is
  the reverse direction and does not apply.
- **(h) `22015` is reachable for a field truncation, not for a well-formed
  character value.** On an interval target, a leading field beyond the target
  precision, a seconds fraction beyond the target's seconds precision, or a
  trailing field the target does not carry is a truncated field -> `22015`. On
  a character target the reference's "not a valid interval literal" state is
  not reached by a structure that is valid for its governing concise type; the
  only failing character state is the column-length `22001`.
- **(i) The 28-byte layout and the ignored length are frozen.** The structure
  is 4 (type) + 2 (sign) + 2 (padding) + 20 (five `SQLUINTEGER` slots) = 28
  bytes, matching `interval.rs:4-8`, `to_struct` (`interval.rs:63-72`), and
  `c_type_size = Some(28)`. Both interval pages say the driver "ignores the
  length/indicator value ... and assumes that the size of the data buffer is the
  size of the interval C data type." `BufferLength` and the ordinary indicator
  do not change the 28-byte read; the existing bind gates still reject a
  negative `BufferLength` (`HY090`) and a null value pointer with an ordinary
  indicator (`HY009`).
- **(j) `ParameterType = 10` is `SQL_TIME`, not a verbose interval target.**
  The host has no `SQL_INTERVAL` constant in
  `sdk/src/odbc/convert/types.rs`; 10 is the ODBC 2.x concise `SQL_TIME`
  (line 40), chosen by argument position (the parent spec's 2.x identifier
  rule). `is_known_sql_type` includes `SQL_TIME` and `target_family`
  (`parameter.rs:175`, with the `SQL_TIME` arm at 187) maps 10 to
  `TargetFamily::Time`; an interval C source with `ParameterType = 10`
  therefore binds `SQL_SUCCESS` and is `07006` at execute because neither
  interval table lists a time target. The verbose `SQL_INTERVAL` form is a
  descriptor value (`descriptor.rs:60-63`), where `SQLSetDescRec` carries the
  interval code separately; SQLBindParameter has no interval-code argument, so
  that form is out of scope for this fixture. Resolved, not open.

## Conflicts / pending

- **No SQL Server capture.** The capture tool never executes parameterized
  statements, so no capture exists or is wanted; the Microsoft reference is the
  sole oracle. This fixture adds no scenario, baseline, `REQUIRED_SCENARIOS`, or
  `PENDING_REPLAY` entry.
- **The wire has no interval value variant (frozen scope).** This spec freezes
  the conversion rules only. `proto/row.proto` defines
  integer/decimal/double/bit/text/timestamp/binary/date/time and no interval
  payload, so a successful conversion to a concise interval SQL target has no
  wire representation. Those interval-target success rows are host-local unit
  tests for the follow-up; this fixture proposes no proto change, and no
  protocol decision is required now.
- **Cross-class interval target is `07006` (frozen, not open).** The current
  `pair_is_defined` (`parameter.rs:209`) treats every interval target as defined
  for an interval source, so today a cross-class pair is `HYC00`; the reference's
  class-specific tables make it `07006`. This is a family-boundary defect the
  follow-up fixes, not a question.
- **Leading-field overflow source state (recorded derivation).** The two
  interval pages do not state a separate C-source "invalid value" state; the
  invalid interval literal examples fix a leading field beyond the declared
  precision as invalid for that literal. This spec applies that as a field
  truncation on an interval target (`22015`) and as whole-digit truncation on an
  exact numeric target (`22003`), and treats a structure valid for its governing
  concise type as valid on the character row. The alternative reading (the C
  source is never invalid; only the target truncation state applies) gives the
  same interval/exact-numeric states and a character row with only `22001`; the
  frozen cases are identical. Recorded, not blocking.
- **C-to-character rendering and the sign (host-defined).** The reference fixes
  the literal form for character-to-C, not C-to-character. Decisions (e) and (f)
  freeze the rendering and the sign convention. A negative value's text is one
  character longer than the length formula; the frozen character cases use
  positive values except the one sign case.
- **`ParameterType = 10` is `SQL_TIME` (resolved).** The earlier reading of 10
  as a verbose `SQL_INTERVAL` `ParameterType` was based on the numeric
  collision; 10 is ODBC 2.x `SQL_TIME` (`types.rs:40`), included in
  `is_known_sql_type` and mapped to `TargetFamily::Time`
  (`parameter.rs:175`, arm at 187). An interval C source bound with
  `ParameterType = 10` is `SQL_SUCCESS` at bind and `07006` at execute. The
  verbose `SQL_INTERVAL` descriptor form is out of scope for SQLBindParameter
  and is not an open question.
- **The parent spec's deferred rows (recorded, not open).** The parent's
  "every defined interval C-source pair is deferred" text and the phase-2
  output-side rules stay as written until the follow-up lands. This spec does
  not edit the parent; it freezes the input half.
- **The existing `HYC00` assertions (recorded, not open).** The two tests named
  in "Host-local unit-test contract" currently assert the deferral. The
  follow-up updates the single-field assertion; this fixture changes no test
  code.
