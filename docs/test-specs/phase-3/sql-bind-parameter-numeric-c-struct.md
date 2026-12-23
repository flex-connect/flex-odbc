# SQLBindParameter: SQL_C_NUMERIC as an input C type (Phase 3)

This is a spec-only fixture: it freezes the reference contract for
`SQL_C_NUMERIC` (2) as an *input* C type (`SQLBindParameter` `ValueType`), with
the 19-byte `SQL_NUMERIC_STRUCT` buffer. It adds no capture, baseline, wire,
mock, sample, export, or `.claude` change; the separate follow-up (D11,
PR #701) implemented the host input conversion against this file. No SQL Server
capture exists or is wanted: the capture tool never executes parameterized
statements, so the Microsoft reference is the sole oracle. At the time of this
fixture the host deferred every defined `SQL_C_NUMERIC` pair to `HYC00`
(`sdk/src/odbc/convert/parameter.rs`, `SourceFamily::Numeric`); D11 replaced
that deferral except for the single-field interval pairs, which stay deferred
(D3). The same precision/scale rule applies to a
`SQL_C_NUMERIC` **bound column** read by `SQLSetPos` `SQL_UPDATE`: the ARD's
`SQL_DESC_PRECISION`/`SQL_DESC_SCALE` govern, never the struct bytes (see
"Bound-column input (ARD)" below).

## Reference

- C to SQL: Numeric (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-numeric?view=sql-server-ver17
- C Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- Retrieve numeric data with SQL_NUMERIC_STRUCT (KB222831, SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/retrieve-numeric-data-sql-numeric-struct-kb222831?view=sql-server-ver17
- SQLSetDescField (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- Converting Data from C to SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- Frozen phase-3 spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md` (sections "Frozen C-to-SQL
  input-conversion matrix", "Implemented versus deferred pairs mapped to the
  current host state", and "SQLBindParameter — ColumnSize and DecimalDigits
  argument rules").
- Frozen phase-5 descriptor rules this document relies on without editing:
  `docs/test-specs/phase-5/sql-set-desc-field.md` (the numeric consistency
  bullet and its `SQL_C_NUMERIC` 1..=38 / 0..=38 ranges).
- Frozen phase-2 precedent for the struct layout:
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md` (section "Character
  source → SQL_C_NUMERIC full precision").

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

### C Data Types — SQL_NUMERIC_STRUCT and footnotes

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17.

"The C data type is specified in the **SQLBindCol** and **SQLGetData** functions with the *TargetType* argument and in the **SQLBindParameter** function with the *ValueType* argument. It can also be specified by calling **SQLSetDescField** to set the SQL\_DESC\_CONCISE\_TYPE field of an ARD or APD, or by calling **SQLSetDescRec** with the *Type* argument (and the *SubType* argument if needed) and the *DescriptorHandle* argument set to the handle of an ARD or APD."

"All drivers must support all C data types. This is required because all drivers must support all C types to which SQL types that they support can be converted, and all drivers support at least one character SQL type. Because the character SQL type can be converted to and from all C types, all drivers must support all C types."

**C type identifier** SQL\_C\_NUMERIC

**ODBC C typedef** SQL\_NUMERIC\_STRUCT

```
struct tagSQL_NUMERIC_STRUCT {
   SQLCHAR precision;
   SQLSCHAR scale;
   SQLCHAR sign[g];
   SQLCHAR val[SQL_MAX_NUMERIC_LEN];[e], [f]
} SQL_NUMERIC_STRUCT;
```

[e] "A number is stored in the *val* field of the SQL\_NUMERIC\_STRUCT structure as a scaled integer, in little endian mode (the leftmost byte being the least-significant byte). For example, the number 10.001 base 10, with a scale of 4, is scaled to an integer of 100010. Because this is 186AA in hexadecimal format, the value in SQL\_NUMERIC\_STRUCT would be "AA 86 01 00 00 ... 00", with the number of bytes defined by the SQL\_MAX\_NUMERIC\_LEN **#define**."

[f] "The precision and scale fields of the SQL\_C\_NUMERIC data type are used for input from an application and for output from the driver to the application. When the driver writes a numeric value into the SQL\_NUMERIC\_STRUCT, it will use its own driver-specific default as the value for the *precision* field, and it will use the value in the SQL\_DESC\_SCALE field of the application descriptor (which defaults to 0) for the *scale* field. An application can provide its own values for precision and scale by setting the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE fields of the application descriptor."

[g] "The sign field is 1 if positive, 0 if negative."

### SQLBindParameter — Returns and SQLSTATE

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17.

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL\_C\_DEFAULT. |
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. (See the "Consistency Checks" section in **SQLSetDescField**.) The value specified for the argument *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. The value specified for the argument *ParameterType* was a valid ODBC SQL data type identifier for the version of ODBC supported by the driver but was not supported by the driver or data source. The driver supports only ODBC 2.*x* and the argument *ValueType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and all the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *ValueType* was SQL\_C\_GUID. |

### SQLBindParameter — ValueType and ParameterType argument rules

Verbatim from the SQLBindParameter page.

- *ValueType*: "The *ValueType* argument specifies the C data type of the parameter. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the APD. This must be one of the values in the [C Data Types](../appendixes/c-data-types) section of Appendix D: Data Types."
- *ValueType*, the `SQL_C_NUMERIC` sentence: "If the *ValueType* argument is an SQL\_C\_NUMERIC data type, the default precision (which is driver-defined) and the default scale (0), as set in the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE fields of the APD, are used for the data. If the default precision or scale is not appropriate, the application should explicitly set the descriptor field by a call to **SQLSetDescField** or **SQLSetDescRec**."
- *ParameterType*: "This must be one of the values listed in the [SQL Data Types](../appendixes/sql-data-types) section of Appendix D: Data Types, or it must be a driver-specific value. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the IPD."
- *ParameterType*, the sentence beginning with *ValueType* (reproduced as written): "If the *ValueType* argument is a SQL\_NUMERIC data type, the default precision (which is driver-defined) and the default scale (0), as set in the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE fields of the IPD, are used for the data. If the default precision or scale is not appropriate, the application should explicitly set the descriptor field by a call to **SQLSetDescField** or **SQLSetDescRec**."

### SQLBindParameter — ColumnSize and DecimalDigits argument rules

Verbatim from the SQLBindParameter page.

- "If *ParameterType* is SQL\_CHAR, SQL\_VARCHAR, SQL\_LONGVARCHAR, SQL\_BINARY, SQL\_VARBINARY, SQL\_LONGVARBINARY, or one of the concise SQL datetime or interval data types, the SQL\_DESC\_LENGTH field of the IPD is set to the value of *ColumnSize*."
- "If *ParameterType* is SQL\_DECIMAL, SQL\_NUMERIC, SQL\_FLOAT, SQL\_REAL, or SQL\_DOUBLE, the SQL\_DESC\_PRECISION field of the IPD is set to the value of *ColumnSize*."
- "For other data types, the *ColumnSize* argument is ignored."
- "If *ParameterType* is SQL\_TYPE\_TIME, SQL\_TYPE\_TIMESTAMP, SQL\_INTERVAL\_SECOND, SQL\_INTERVAL\_DAY\_TO\_SECOND, SQL\_INTERVAL\_HOUR\_TO\_SECOND, or SQL\_INTERVAL\_MINUTE\_TO\_SECOND, the SQL\_DESC\_PRECISION field of the IPD is set to *DecimalDigits*. If *ParameterType* is SQL\_NUMERIC or SQL\_DECIMAL, the SQL\_DESC\_SCALE field of the IPD is set to *DecimalDigits*. For all other data types, the *DecimalDigits* argument is ignored."

### SQLBindParameter — ParameterValuePtr, BufferLength, and StrLen_or_IndPtr rules

Verbatim from the SQLBindParameter page.

- *ParameterValuePtr*: "The *ParameterValuePtr* argument points to a buffer that, when **SQLExecute** or **SQLExecDirect** is called, contains the actual data for the parameter. The data must be in the form specified by the *ValueType* argument. This argument sets the SQL\_DESC\_DATA\_PTR field of the APD. An application can set the *ParameterValuePtr* argument to a null pointer, as long as *\*StrLen\_or\_IndPtr* is SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC. (This applies only to input or input/output parameters.)"
- *BufferLength*: "For all other types of C data, the *BufferLength* argument is ignored. The length of the \**ParameterValuePtr* buffer (if it is a single element) or the length of an element in the \**ParameterValuePtr* array (if the application calls **SQLSetStmtAttr** with an *Attribute* argument of SQL\_ATTR\_PARAMSET\_SIZE to specify multiple values for each parameter) is assumed to be the length of the C data type."
- *StrLen_or_IndPtr*: "The *StrLen\_or\_IndPtr* argument points to a buffer that, when **SQLExecute** or **SQLExecDirect** is called, contains one of the following. (This argument sets the SQL\_DESC\_OCTET\_LENGTH\_PTR and SQL\_DESC\_INDICATOR\_PTR record fields of the application parameter pointers.)"
  - "The length of the parameter value stored in \**ParameterValuePtr*. This is ignored except for character or binary C data."
  - "SQL\_NULL\_DATA. The parameter value is NULL."
  - "SQL\_DEFAULT\_PARAM. A procedure is to use the default value of a parameter, instead of a value retrieved from the application. ..."
  - "The result of the SQL\_LEN\_DATA\_AT\_EXEC(*length*) macro. The data for the parameter will be sent with **SQLPutData**. ..."

### Retrieve numeric data with SQL_NUMERIC_STRUCT (KB222831) — input guidance and sample

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/retrieve-numeric-data-sql-numeric-struct-kb222831?view=sql-server-ver17.

- "The precision and scale fields of the numeric structure are never used for input from an application, only for output from the driver to the application."
- "The driver uses the default precision (driver-defined) and default scale (0) whenever returning data to the application. Unless the application specifies values for precision and scale, the driver assumes the default and truncates the decimal portion of the numeric data."

The page's SQL\_C\_NUMERIC INSERT sample, relevant block verbatim:

```c
   /*
      Set up the SQL_NUMERIC_STRUCT, NumStr, to hold "123.45".

      First, we need to scale 123.45 to an integer: 12345
      One way to switch the bytes is to convert 12345 to Hex:  0x3039
      Since the least significant byte will be stored starting from the
      leftmost byte, "0x3039" will be stored as "0x3930".

      The precision and scale fields are not used for input to the driver,
      only for output from the driver. The precision and scale will be set
      in the application parameter descriptor later.
   */

   NumStr.sign = 1;   /* 1 if positive, 2 if negative */

   memset (NumStr.val, 0, 16);
   NumStr.val [0] = 0x39;
   NumStr.val [1] = 0x30;

   /* SQLBindParameter needs to be called before SQLSetDescField */
   SQLBindParameter(hstmt,
          1,
          SQL_PARAM_INPUT,
          SQL_C_NUMERIC,
          SQL_NUMERIC,
          5,
          2,
          &NumStr,
          0,
          (SQLINTEGER *) &cbNumStr);

   /* Modify the fields in the implicit application parameter descriptor */
   SQLHDESC   hdesc = NULL;

   SQLGetStmtAttr(hstmt, SQL_ATTR_APP_PARAM_DESC, &hdesc, 0, NULL);
   SQLSetDescField(hdesc, 1, SQL_DESC_TYPE, (SQLPOINTER) SQL_C_NUMERIC, 0);
   SQLSetDescField(hdesc, 1, SQL_DESC_PRECISION, (SQLPOINTER) 5, 0);
   SQLSetDescField(hdesc, 1, SQL_DESC_SCALE, (SQLPOINTER) 2, 0);
   SQLSetDescField(hdesc, 1, SQL_DESC_DATA_PTR, (SQLPOINTER) &NumStr, 0);
```

The same page's output sign note, verbatim:

"NOTE: The ODBC 3.0 spec required drivers to return the sign as 1 for positive numbers and 2 for negative number. This was changed in the ODBC 3.5 spec to return 0 for negative instead of 2."

### SQLSetDescField — precision, scale, and the DATA_PTR consistency check

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17.

- **SQL\_DESC\_PRECISION [All]** "This SQLSMALLINT record field contains the number of digits for an exact numeric type, the number of bits in the mantissa (binary precision) for an approximate numeric type, or the numbers of digits in the fractional seconds component for the SQL\_TYPE\_TIME, SQL\_TYPE\_TIMESTAMP, or SQL\_INTERVAL\_SECOND data type. This field is undefined for all other data types."
- **SQL\_DESC\_SCALE [All]** "This SQLSMALLINT record field contains the defined scale for decimal and numeric data types. The field is undefined for all other data types."
- Initialization default (record-field table): `SQL_DESC_PRECISION` is `ND` for an APD (`ARD: ND APD: ND IRD: D IPD: ND`), and `SQL_DESC_SCALE` is `ND` for an APD (`ARD: ND APD: ND IRD: D IPD: ND`) — that is, no fixed default; the driver-defined APD default is supplied by the `SQL_C_NUMERIC` `ValueType` rule above.
- **SQL\_DESC\_DATA\_PTR [Application descriptors and IPDs]** "Whenever the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD is set, the driver checks that the value in the SQL\_DESC\_TYPE field contains one of the valid ODBC C data types or a driver-specific data type, and that all other fields affecting the data types are consistent."
- **Consistency Checks**: "A consistency check is performed by the driver automatically whenever an application passes in a value for the SQL\_DESC\_DATA\_PTR field of the ARD, APD, or IPD. If any of the fields is inconsistent with other fields, **SQLSetDescField** will return SQLSTATE HY021 (Inconsistent descriptor information)."

### Converting Data from C to SQL Data Types — pair and SQLSTATE contract

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17.

- "The tables in the following sections describe how the driver or data source converts data sent to the data source; drivers are required to support conversions from all ODBC C data types to the ODBC SQL data types that they support. For a given ODBC C data type, the first column of the table lists the legal input values of the *ParameterType* argument in **SQLBindParameter**. The second column lists the outcomes of a test that the driver performs to determine if it can convert the data. The third column lists the SQLSTATE returned for each outcome by **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, **SQLSetPos**, or **SQLPutData**. Data is sent to the data source only if SQL\_SUCCESS is returned."
- "If the *ParameterType* argument in **SQLBindParameter** contains the identifier of an ODBC SQL data type that is not shown in the table for a given C data type, **SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute violation). If the *ParameterType* argument contains a driver-specific identifier and the driver does not support the conversion from the specific ODBC C data type to that driver-specific SQL data type, **SQLBindParameter** returns SQLSTATE HYC00 (Optional feature not implemented)."
- "**Number of digits** - Number of characters used to represent a number, including the minus sign, decimal point, and exponent (if needed)."

## Known-C-type arm and value overlap

`SQL_C_NUMERIC` is 2 (`sdk/src/odbc/convert/types.rs`). It is already in
`is_known_c_type`, so `SQLBindParameter` with `ValueType` 2 is not `HY003`: the
bind stores APD state and sends no frame. `HY003` is the `SQLBindParameter` row
for a `ValueType` that "was not a valid C data type or SQL\_C\_DEFAULT"; an
identifier outside the known set (for example 3) still answers `HY003`.

The value 2 has two meanings, read by argument position:

| Value | As *ValueType* (`SQLBindParameter`) | As *ParameterType* (`SQLBindParameter`) |
| --- | --- | --- |
| 2 | `SQL_C_NUMERIC` (19-byte `SQL_NUMERIC_STRUCT`) | `SQL_NUMERIC` (SQL numeric type) |

A conversion row is selected by the C reading, never the SQL reading. The
case `bind_parameter_numeric_struct_is_a_known_c_type` binds
`(ValueType, ParameterType) = (2, 2)` and proves both readings hold at once.
This mirrors the frozen value-overlap precedent for the 2.x temporal and
numeric identifiers in `sql-bind-parameter.md`.

## Input value and descriptor semantics

- **Buffer layout.** The C buffer is the 19-byte `SQL_NUMERIC_STRUCT`: byte 0
  `precision`, byte 1 signed `scale`, byte 2 `sign`, bytes 3..19 a 16-byte
  little-endian unsigned magnitude (`val[SQL_MAX_NUMERIC_LEN]`, 16). The
  magnitude is a scaled integer: the value is `sign * magnitude / 10^scale`.
  `SQL_MAX_NUMERIC_LEN` is 16, so the buffer is 19 bytes; the host already
  reports `c_type_size(SQL_C_NUMERIC) = Some(19)` and
  `descriptor_c_type_size(SQL_C_NUMERIC) = None` (the descriptor octet-length
  check is not a fixed-size check for this type).
- **Sign.** Byte 2 is 1 for positive and 0 for negative (C Data Types footnote
  [g]; KB222831's struct comment "1 if positive, 0 if negative"). The host reads
  the byte literally: 0 is negative and any nonzero value is positive, so the
  obsolete ODBC 3.0 "2 for negative" encoding reads as positive. No conformance
  case exercises a sign byte other than 0 or 1.
- **The struct's precision and scale bytes are ignored for input.** KB222831:
  "The precision and scale fields of the numeric structure are never used for
  input from an application, only for output from the driver to the
  application." The SQL\_C\_NUMERIC INSERT sample leaves both unset and says
  they "will be set in the application parameter descriptor later." A byte 0 or
  byte 1 value therefore never changes the input conversion or produces an
  error.
- **Source precision and scale come from the APD.** The `SQLBindParameter`
  `ValueType` rule: "the default precision (which is driver-defined) and the
  default scale (0), as set in the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE
  fields of the APD, are used for the data." The application sets them with
  `SQLSetDescField`/`SQLSetDescRec` on the APD (the KB sample order:
  `SQLBindParameter` first, then
  `SQLGetStmtAttr(SQL_ATTR_APP_PARAM_DESC)` and `SQLSetDescField` of
  `SQL_DESC_TYPE = SQL_C_NUMERIC`, `SQL_DESC_PRECISION`, `SQL_DESC_SCALE`, and
  `SQL_DESC_DATA_PTR`). This spec freezes the conversion's unset defaults as
  precision 38 (the `SQL_NUMERIC_STRUCT` maximum) and scale 0: a 0 precision is
  the C API's unset value (the frozen phase-5 numeric bullet), and the
  conversion reads it as 38. The descriptor consistency check validates APD
  precision 1..=38, scale 0..=38, and `scale <= precision`, with 0 = unset; an
  inconsistent set is `HY021`. The source precision declares the value's digit count and does not
  by itself reject a magnitude wider than the declaration: the reference
  defines no SQLSTATE for that, and the frozen checks are the target precision
  and the `i64` domain below. For a `SQL_C_NUMERIC` bound column read by
  `SQLSetPos` `SQL_UPDATE`, the governing descriptor is the ARD, not the APD:
  the ARD record's `SQL_DESC_PRECISION`/`SQL_DESC_SCALE` are used, with the
  same defaults (precision 38, scale 0) and validation; the struct's precision
  and scale bytes are never used for input.
- **Character rendering.** The character targets receive canonical ODBC numeric
  text at the source scale: an optional leading minus, the magnitude digits, and
  a decimal point with exactly `scale` fractional digits when `scale > 0`
  (trailing zeros kept; a leading "0." when the value is below 1 in magnitude,
  for example `0.50`), and no exponent. Scale 0 renders no decimal point. The
  reference's character row tests "Number of digits", and the same Converting
  Data from C to SQL Data Types page defines it as "Number of characters used
  to represent a number, including the minus sign, decimal point, and exponent
  (if needed)." The minus sign and the decimal point therefore count in the
  rendered text length (bytes for ANSI, characters for wide); this host renders
  no exponent, so the count is minus sign + digits + decimal point.
- **Target precision and scale.** `ColumnSize` sets the IPD
  `SQL_DESC_PRECISION` for `SQL_DECIMAL`/`SQL_NUMERIC` (and
  `SQL_FLOAT`/`SQL_REAL`/`SQL_DOUBLE`); `DecimalDigits` sets the IPD
  `SQL_DESC_SCALE` for `SQL_NUMERIC`/`SQL_DECIMAL`. For the character targets,
  `ColumnSize` is the column length (bytes for ANSI, characters for wide). For
  the integer types and `SQL_BIT`, the target type's own range governs and both
  arguments are ignored. A target precision of 0 is the host's "no
  target-precision limit" value, consistent with the existing exact-numeric
  path: per the frozen phase-3 validation scope, `HY104` applies only to a
  mapped value the IPD field cannot represent (a `ColumnSize` that does not fit
  the descriptor's `SQLLEN`) or to a negative `DecimalDigits`. The 38-digit
  bound is the APD source-precision rule (phase 5), not a bound on a mapped IPD
  `ColumnSize`, so 39 for an exact-numeric target binds `SQL_SUCCESS`. An
  ignored value is not validated.
- **Magnitude and representable domain.** The magnitude is a 16-byte
  little-endian unsigned integer (up to 2^128 - 1). This host's exact-decimal
  wire value (`DecimalValue`) is a 64-bit signed unscaled integer, so a
  magnitude whose signed unscaled value does not fit `i64` — for example a
  20-digit magnitude — is `22003` (outside the driver's representable
  exact-decimal domain). The full 38-digit `SQL_NUMERIC_STRUCT` range is not
  representable on the current wire and is a separate widening task; this bound
  is driver-defined, not a reference SQLSTATE. The same `22003` row covers
  whole-digit loss and a value outside the target's range or precision.
- **Length and indicator.** "The driver ignores the length/indicator value when
  converting data from the numeric C data types and assumes that the size of
  the data buffer is the size of the numeric C data type." The driver reads the
  full 19 bytes for an indicator of 0 or any value other than `SQL_NULL_DATA`,
  a data-at-execution marker, or `SQL_DEFAULT_PARAM`. `SQL_NULL_DATA` is a NULL
  parameter with no buffer read (a null `ParameterValuePtr` is permitted).
  Data-at-execution is an input mode: at the final `SQLParamData` the assembled
  19 bytes enter the same family check and decoder; D11 added the
  `SQL_C_NUMERIC` arm to `input_from_bytes` (the data-at-execution input path
  is implemented). `SQL_DEFAULT_PARAM` is the existing `07S01`. `BufferLength`
  is ignored; the buffer is assumed to be the C type's size.

## Pair matrix and SQLSTATE precedence

The governing table is C to SQL: Numeric, selected by `ValueType = 2`. Exactly
one row applies per target.

| SQL target family | Reference test (verbatim) | Frozen host outcome | Reachability from a 19-byte struct |
| --- | --- | --- | --- |
| `SQL_CHAR`/`SQL_VARCHAR`/`SQL_LONGVARCHAR`, `SQL_WCHAR`/`SQL_WVARCHAR`/`SQL_WLONGVARCHAR` | Number of digits <= Column byte length / characters <= Column character length; longer is `22001` | rendered text length <= `ColumnSize` (bytes for ANSI, characters for wide): n/a; longer: `22001` | reachable; the minus sign and decimal point count |
| `SQL_DECIMAL`/`SQL_NUMERIC`/`SQL_TINYINT`/`SQL_SMALLINT`/`SQL_INTEGER`/`SQL_BIGINT` | without truncation or with fractional truncation: n/a; truncation of whole digits: `22003` | no truncation, or only zero fractional digits discarded: n/a; any NONZERO fractional digit discarded: `SQL_SUCCESS_WITH_INFO`/`01S07` (footnote [b] optional warning, host chooses it); whole-digit/precision loss or outside the target's range: `22003` | reachable |
| `SQL_REAL`/`SQL_FLOAT`/`SQL_DOUBLE` | within range: n/a; outside range: `22003` | within range: n/a; `22003` is unreachable: decision (f)'s `i64` domain bound rejects any wider magnitude first, and the `i64` range fits all three approximate types (including `SQL_REAL`'s `f32`) | the `22003` row is unreachable; rounding is not "outside the range" |
| `SQL_BIT` | 0 or 1: n/a; > 0 and < 2 and != 1: `22001`; < 0 or >= 2: `22003` | 0 or 1: n/a; a fractional value such as 1.5: `22001`; < 0 or >= 2: `22003` | reachable (unlike the integral C sources, a fractional value reaches the `22001` row) |
| `SQL_INTERVAL_YEAR`/`MONTH`/`DAY`/`HOUR`/`MINUTE`/`SECOND` (footnote [a]) | not truncated: n/a; truncated: `22015` | defined by the reference for exact numeric C types, but this host's frozen matrix defers every exact-numeric-to-single-field-interval pair to `HYC00` | reachable; `HYC00` is the frozen host deferral, not the reference state |
| A multi-field interval target | outside the table (footnote [a]) | `07006` | reachable |
| Any other SQL type (date/time/timestamp, binary, GUID, ...) | outside the table | `07006` | reachable |

Precedence, in order:

1. **Indicator read.** The indicator is read first. `SQL_DEFAULT_PARAM` is
   `07S01` before the family check (the existing `read_input` order); a
   data-at-execution marker defers the value to the final `SQLParamData`.
2. **Family check.** An undefined pair is `07006`; a defined pair the host
   defers is `HYC00`. `HYC00` is only the frozen single-field interval
   deferral, never a substitute for `07006`. This check also precedes the NULL
   value: `SQL_NULL_DATA` suppresses the buffer read, but an undefined pair is
   still `07006`.
3. **NULL and length handling.** `SQL_NULL_DATA` is a NULL parameter; every
   other indicator is ignored and 19 bytes are read.
4. **Value states.** `01S07` (nonzero fractional truncation), `22001`
   (character over-length or the BIT fractional row), `22003` (whole-digit
   loss, out-of-range, or the driver's `i64` domain bound).

There is no `22018` (the source is a binary struct, not text) and no
`22007`/`22008` (no temporal target is in the table). A successful conversion
has no frame until the execute request; a rejected conversion sends no frame
("Data is sent to the data source only if SQL\_SUCCESS is returned").

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. Notation:
`mag` = the unsigned magnitude stored little-endian in bytes 3..19; `pbyte` /
`sbyte` = the struct's ignored precision/scale bytes; `sign` = the struct sign
byte; `CS/DD` = `SQLBindParameter` `ColumnSize`/`DecimalDigits`; `APD p/s` =
the APD's `SQL_DESC_PRECISION`/`SQL_DESC_SCALE`, either "unset (38/0)" for the
host default or an explicit "(set)" value. "Frame" says whether the mock must
receive a request: a bind never sends one; a rejected conversion sends none; a
successful execute sends one. All cases live in
`test-harness/tests/statement_parameter_conversions.rs` with the
`bind_parameter_numeric_struct_*` prefix.

| Case | API | ValueType | ParameterType | CS/DD | APD p/s (set / unset: 38/0) | Struct value | Expected return / SQLSTATE | Frame |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_numeric_struct_is_a_known_c_type` | `SQLBindParameter` | 2 | `SQL_NUMERIC` (2) | 5/2 | unset (38/0) | mag 12345, pbyte 5, sbyte 2, sign 1 | `SQL_SUCCESS`; `ValueType` 3 is `SQL_ERROR`/`HY003` | no (bind only) |
| `bind_parameter_numeric_struct_exact_numeric_success_at_scale` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 5/2 | 5/2 (set) | mag 12345, sbyte 2, sign 1 | `SQL_SUCCESS`; one row | yes |
| `bind_parameter_numeric_struct_apd_scale_governs_over_the_struct_byte` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 5/2 | 5/2 (set) | mag 12345, sbyte 0 (deliberate), sign 1 | `SQL_SUCCESS`; if the struct's 0 were used the target is `22003` | yes |
| `bind_parameter_numeric_struct_default_source_scale_is_zero` | `SQLExecDirect` | 2 | `SQL_INTEGER` (4) | 10/0 | unset (38/0) | mag 12345, sbyte 3, sign 1 | `SQL_SUCCESS` (no `01S07`) | yes |
| `bind_parameter_numeric_struct_negative_sign` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 5/2 | 5/2 (set) | mag 12345, sbyte 2, sign 0 | `SQL_SUCCESS`; one row | yes |
| `bind_parameter_numeric_struct_fractional_truncation_warns_01s07` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 3/0 | 5/2 (set) | mag 12345, sbyte 2, sign 1 (123.45 -> 123) | `SQL_SUCCESS_WITH_INFO`/`01S07` | yes |
| `bind_parameter_numeric_struct_integer_target_fractional_truncation_warns_01s07` | `SQLExecDirect` | 2 | `SQL_INTEGER` (4) | 10/0 | 5/2 (set) | mag 12345, sbyte 2, sign 1 | `SQL_SUCCESS_WITH_INFO`/`01S07` | yes |
| `bind_parameter_numeric_struct_zero_fraction_is_exact_success` | `SQLExecDirect` | 2 | `SQL_INTEGER` (4) | 10/0 | 5/2 (set) | mag 12300, sbyte 2, sign 1 (123.00 -> 123) | `SQL_SUCCESS` (no warning) | yes |
| `bind_parameter_numeric_struct_whole_digit_loss_is_22003` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 4/0 | 5/0 (set) | mag 12345, sbyte 0, sign 1 | `SQL_ERROR`/`22003` | no |
| `bind_parameter_numeric_struct_magnitude_beyond_i64_is_22003` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 38/0 | 38/0 (set) | mag 12345678901234567890 (20 digits) | `SQL_ERROR`/`22003` (driver-defined domain) | no |
| `bind_parameter_numeric_struct_character_target_success` | `SQLExecDirect` | 2 | `SQL_VARCHAR` (12) | 6/0 | 5/2 (set) | mag 12345, sbyte 2, sign 1 ("123.45", 6 bytes) | `SQL_SUCCESS` | yes |
| `bind_parameter_numeric_struct_character_target_over_length_is_22001` | `SQLExecDirect` | 2 | `SQL_VARCHAR` (12) | 6/0 | 5/2 (set) | mag 12345, sbyte 2, sign 0 ("-123.45", 7 bytes) | `SQL_ERROR`/`22001` | no |
| `bind_parameter_numeric_struct_wide_character_target_counts_characters` | `SQLExecDirect` | 2 | `SQL_WVARCHAR` (-9) | 7/0 then 6/0 | 5/2 (set) | mag 12345, sbyte 2, sign 0 (7 characters) | 7: `SQL_SUCCESS`; 6: `SQL_ERROR`/`22001` | 7 characters: yes; 6 characters: no |
| `bind_parameter_numeric_struct_bit_accepts_zero_and_one` | `SQLExecDirect` | 2 | `SQL_BIT` (-7) | 1/0 | 1/0 (set) | mag 1, sign 1; mag 0, sign 1 | `SQL_SUCCESS` both | yes |
| `bind_parameter_numeric_struct_bit_fraction_is_22001` | `SQLExecDirect` | 2 | `SQL_BIT` (-7) | 1/0 | 2/1 (set) | mag 15, sbyte 1, sign 1 (1.5) | `SQL_ERROR`/`22001` | no |
| `bind_parameter_numeric_struct_bit_out_of_range_is_22003` | `SQLExecDirect` | 2 | `SQL_BIT` (-7) | 1/0 | 1/0 (set) | mag 2, sign 1; mag 1, sign 0 (-1) | `SQL_ERROR`/`22003` both | no |
| `bind_parameter_numeric_struct_approximate_target_success` | `SQLExecDirect` | 2 | `SQL_DOUBLE` (8) | 15/0 | 5/2 (set) | mag 12345, sbyte 2, sign 1 | `SQL_SUCCESS`; the `22003` row is unreachable | yes |
| `bind_parameter_numeric_struct_single_field_interval_is_hyc00` | `SQLExecDirect` | 2 | `SQL_INTERVAL_DAY` (103) | 10/0 | 1/0 (set) | mag 1, sign 1 | `SQL_ERROR`/`HYC00` (defined pair deferred by the frozen host) | no |
| `bind_parameter_numeric_struct_multi_field_interval_is_07006` | `SQLExecDirect` | 2 | `SQL_INTERVAL_DAY_TO_SECOND` (110) | 10/0 | 1/0 (set) | mag 1, sign 1 | `SQL_ERROR`/`07006` (footnote [a]) | no |
| `bind_parameter_numeric_struct_date_target_is_07006` | `SQLExecDirect` | 2 | `SQL_TYPE_DATE` (91) | 10/0 | 1/0 (set) | mag 1, sign 1 | `SQL_ERROR`/`07006` | no |
| `bind_parameter_numeric_struct_ignores_the_length_indicator` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 5/2 | 5/2 (set) | mag 12345, sbyte 2, sign 1; indicator 0 then 1 | `SQL_SUCCESS` both; the full 19 bytes are read | yes |
| `bind_parameter_numeric_struct_null_data_binds_a_null` | `SQLExecDirect` | 2 | `SQL_DECIMAL` (3) | 5/2 | 5/2 (set) | indicator `SQL_NULL_DATA`; null `ParameterValuePtr` | `SQL_SUCCESS`; the mock substitutes `NULL`; one row | yes |

### Bound-column input (ARD): `SQLSetPos` `SQL_UPDATE`

A `SQL_C_NUMERIC` column bound with `SQLBindCol` is an input source for
`SQLSetPos` `SQL_UPDATE`, and its precision/scale come from the **ARD** record
(`SQL_DESC_PRECISION`/`SQL_DESC_SCALE`, set with `SQLSetDescField` or
`SQLSetDescRec` on the ARD, selected by `SQL_ATTR_APP_ROW_DESC`); the
`SQL_NUMERIC_STRUCT` precision/scale bytes are never used for input. Unset
values default to precision 38 and scale 0, and the ARD consistency check
validates precision 1..=38, scale 0..=38, and `scale <= precision` (`HY021`).
There is no baseline scenario for `SQLSetPos` (the baseline tool has no wrapper
for it): this is a host-local SDK contract plus mock-sidecar wire tests for the
`SetPosRequest` value.

| Case | Bound source | ARD p/s | Struct value | Expected return / SQLSTATE | Frame |
| --- | --- | --- | --- | --- | --- |
| `sqlsetpos_update_bound_numeric_uses_ard_scale` | `SQLBindCol` `SQL_C_NUMERIC` column bound to `SQL_DECIMAL` | 5/2 (set) | mag 12345, sbyte 0, sign 1 | `SQL_SUCCESS`; UPDATE cell decimal 123.45 | `SetPosRequest` |
| `sqlsetpos_update_bound_numeric_ignores_struct_precision_and_scale` | `SQLBindCol` `SQL_C_NUMERIC` column | unset (38/0) | mag 12345, pbyte 9, sbyte 7, sign 1 | `SQL_SUCCESS`; UPDATE cell 12345 at scale 0 | `SetPosRequest` |
| `sqlsetpos_update_bound_numeric_whole_digit_loss_is_22003` | `SQLBindCol` `SQL_C_NUMERIC` column bound to `SQL_DECIMAL` target | set wider than target | mag 12345 | `SQL_ERROR`/`22003`; no frame | no |
| `sqlsetpos_update_bound_numeric_null_is_null_cell` | `SQLBindCol` `SQL_C_NUMERIC` column, indicator `SQL_NULL_DATA` | any | null data | `SQL_SUCCESS`; null cell | `SetPosRequest` |

`SQLBindParameter` input with `ValueType = SQL_C_NUMERIC` converted to its
defined targets when D11 landed (`bind_parameter_numeric_struct_*`); only
exact-numeric-to-single-field-interval remains deferred (D3). These
bound-column cases add the `SQLSetPos` UPDATE path.

All cases use the mock's one-row `nullable_value` query
(`select cast(null as int) as nullable_value where 1 = ?`). The two undefined
`07006` cases and the single-field `HYC00` case are green today; the bind case
is green today (the known-C-type set already contains 2). D11 landed, so every
other defined `SQL_C_NUMERIC` input case is green; the single-field interval
case stays `HYC00` per D3.

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(ValueType = 2, ParameterType = SQL_NUMERIC/SQL_DECIMAL/...)` | `SQL_SUCCESS` | — | 2 is a valid C data type; `HY003` is only an unknown C type |
| `SQLBindParameter(ValueType = 3)` | `SQL_ERROR` | `HY003` | `HY003`; outside the known C set |
| execute `SQL_C_NUMERIC -> SQL_NUMERIC`/`SQL_DECIMAL`/integer, value fits | `SQL_SUCCESS` | — | C to SQL: Numeric n/a row; footnote [b] |
| execute the same, a NONZERO fractional digit is discarded | `SQL_SUCCESS_WITH_INFO` | `01S07` | footnote [b]'s optional warning (host chooses it) |
| execute the same, only zero fractional digits are discarded | `SQL_SUCCESS` | — | exact conversion, n/a |
| execute the same, whole digits lost or the value outside the target range/precision | `SQL_ERROR` | `22003` | C to SQL: Numeric `22003` row |
| execute the same, the signed unscaled magnitude does not fit `i64` | `SQL_ERROR` | `22003` | driver-defined representable-domain bound (Resolved decision f) |
| execute `SQL_C_NUMERIC ->` character, rendered text <= `ColumnSize` | `SQL_SUCCESS` | — | character n/a row |
| execute `SQL_C_NUMERIC ->` character, rendered text > `ColumnSize` | `SQL_ERROR` | `22001` | character `22001` row |
| execute `SQL_C_NUMERIC -> SQL_REAL`/`SQL_FLOAT`/`SQL_DOUBLE` | `SQL_SUCCESS` | — | approximate n/a row; the `22003` row is unreachable |
| execute `SQL_C_NUMERIC -> SQL_BIT`, 0 or 1 | `SQL_SUCCESS` | — | bit n/a row |
| execute `SQL_C_NUMERIC -> SQL_BIT`, 1.5 | `SQL_ERROR` | `22001` | bit middle row |
| execute `SQL_C_NUMERIC -> SQL_BIT`, -1 or >= 2 | `SQL_ERROR` | `22003` | bit last row |
| execute `SQL_C_NUMERIC ->` a single-field interval | `SQL_ERROR` | `HYC00` | defined pair deferred by the frozen host (reference: n/a / `22015`) |
| execute `SQL_C_NUMERIC ->` a multi-field interval | `SQL_ERROR` | `07006` | footnote [a]; not in the table |
| execute `SQL_C_NUMERIC ->` date/time/timestamp, binary, or GUID | `SQL_ERROR` | `07006` | target not in the C to SQL: Numeric table |
| execute with indicator 0 or any non-special value | `SQL_SUCCESS` | — | length/indicator paragraph; 19 bytes read; `BufferLength` ignored |
| execute with `SQL_NULL_DATA` | `SQL_SUCCESS`; NULL parameter | — | `StrLen_or_IndPtr` bullet; `ParameterValuePtr` may be null |
| execute with `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | existing frozen rule |
| `SQLSetDescField(APD, SQL_DESC_DATA_PTR)` with precision > 38, scale > 38, scale > precision, or negative | `SQL_ERROR` | `HY021` | SQLSetDescField consistency check; frozen phase-5 numeric bullet |
| `SQLBindParameter` with a mapped `ColumnSize` of 39 for `SQL_NUMERIC` (bind only), or a negative `DecimalDigits` for `SQL_NUMERIC`/`SQL_DECIMAL` | 39: `SQL_SUCCESS`; negative: `SQL_ERROR` | 39: —; negative: `HY104` | frozen phase-3 validation scope: `HY104` is IPD representability, not a 38 bound on a mapped `ColumnSize` |

## Host-local unit-test contract

These are direct Rust unit tests, not replay scenarios. The decode tests go in
the existing `mod tests` of `sdk/src/odbc/convert/parameter.rs`; the APD
override test goes in the `mod tests` of `sdk/src/odbc/descriptor.rs`.
`DecimalValue` is the host's `{ unscaled: i64, scale: i32 }` exact-decimal
value. The 16-byte magnitude is `value.to_le_bytes()` for a `u128` in bytes
3..19.

| Proposed test | Input | Expected |
| --- | --- | --- |
| `numeric_struct_decodes_the_little_endian_magnitude` | pbyte 0, sbyte 0, sign 1, val = 12345 | `Ok`; unscaled 12345, scale 0, positive |
| `numeric_struct_ignores_its_precision_and_scale_bytes` | pbyte 9, sbyte 7, sign 1, val = 12345, APD scale 2 | `Ok`; unscaled 12345, scale 2 (both bytes ignored) |
| `numeric_struct_sign_zero_is_negative` | sign 0, val = 12345 | `Ok`; unscaled -12345 |
| `numeric_struct_zero_magnitude_is_zero` | sign 0 or 1, val = 0 | `Ok`; unscaled 0 |
| `numeric_struct_rejects_a_magnitude_beyond_i64` | val = 12345678901234567890 (20 digits, fits `u128`) | `Err`; out-of-range -> `22003` |
| `numeric_struct_uses_the_apd_scale` | the same 19 bytes decoded with APD scale 0 and with 2 | scale 0 and scale 2 respectively |
| `numeric_struct_reads_nineteen_bytes_whatever_the_indicator` | a binding with indicator 0 and a 19-byte buffer | the same decoded value (the reader ignores the indicator) |
| `numeric_struct_source_precision_and_scale_come_from_the_apd` | an APD record with `SQL_DESC_PRECISION` 38 / `SQL_DESC_SCALE` 2 overrides, then unset | effective 38/2, then the host default 38/0 |
| `numeric_struct_decodes_assembled_data_at_execution_bytes` | the data-at-execution decode of the 19 struct bytes with source scale 2 | `Ok`; the same decoded value (the assembled path shares the decoder) |

The existing `binary_decimal` path (`SQL_C_BINARY` to `SQL_DECIMAL`) reads the
struct's scale byte 1; the `SQL_C_NUMERIC` input decoder must share the 16-byte
little-endian magnitude read but take its scale from the APD, so
`numeric_struct_ignores_its_precision_and_scale_bytes` and
`numeric_struct_uses_the_apd_scale` guard against copying that behavior. The
APD overrides must be threaded from the descriptor record into the execution
snapshot (today `ParameterBinding` carries only `ColumnSize`/`DecimalDigits`,
which the reference maps to the IPD); the source precision and scale are new
inputs to the conversion. D11 added the `SQL_C_NUMERIC` arm to
`input_from_bytes` and the data-at-execution input path is implemented, so the
decoder unit test keeps the assembled path supported.

## Replay plan

- **DriverApi methods needed:** none new. `bind_parameter`,
  `get_stmt_attr_handle(SQL_ATTR_APP_PARAM_DESC)`, `set_desc_field_numeric`,
  `exec_direct`, `fetch`, `num_result_cols`, `row_count`, `close_cursor`, and
  `expect_sqlstate` exist. D11 adds host behavior and constants, not
  an entrypoint, a wire message, or a wide form.
- **Replay test location and scenario filter:** direct SDK tests in
  `test-harness/tests/statement_parameter_conversions.rs`, extending the
  existing `FixedParam` harness with a 19-byte struct builder and using the
  APD from `get_stmt_attr_handle(SQL_ATTR_APP_PARAM_DESC)` plus
  `set_desc_field_numeric` for `SQL_DESC_PRECISION`/`SQL_DESC_SCALE` and
  `set_desc_field_pointer` for `SQL_DESC_DATA_PTR` where the KB sample order is
  exercised. There is no `--replay` filter, no `ScenarioDefinition`, and no
  `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Classification:** no `ScenarioDefinition` exists for this contract, so
  there is no `replay`/`portability` value to classify; every case is a host
  SDK case or a mock-sidecar wire test. The four ARD bound-column cases replay
  green through the host and mock suites; no baseline capture exists because
  `SQLSetPos` has no baseline wrapper.
- **Per-case outcome:** green today: the bind case, the two `07006` cases, and
  every other defined `SQL_C_NUMERIC` input case (D11 landed). Only the
  single-field interval case stays `HYC00` as a green unit assertion (D3,
  policy-declined).
- **Assertions:** for a bind, `SQL_SUCCESS` plus `config.reported()`
  unchanged (the bind is host-local); for a rejected conversion, `SQL_ERROR`,
  `expect_sqlstate` of the expected state, and `config.reported()` unchanged
  (no frame); for a successful execute, `SQL_SUCCESS` (or
  `SQL_SUCCESS_WITH_INFO`/`01S07` where the case expects it) plus
  `assert_one_row`. The exact-fraction and default-scale cases assert no
  `01S07`.
- **Mock observability:** the mock report records the request and, for a
  single statement, the parameter-substituted SQL
  (`exec_direct <connection> <statement> static_cursor=... row_limit=...
  <substituted SQL>`); a multi-statement batch line prints `batch=N` instead.
  `SQL_SUCCESS` plus one row proves the converted `Cell` reached the mock and
  routed: the host sends the value as the SQL type's family variant
  (`DecimalValue` for decimal/numeric, `Integer` for the integer types, `Text`
  for character, `Double` for approximate, `Bit` for bit), the mock substitutes
  it into the query, and the modeled `nullable_value` query answers one row. A
  success case may additionally assert the substituted literal in
  `config.reported()` to pin the rendered text and source scale. No mock
  logging change is part of this fixture.
- **Validation:** after D11,
  `cargo test -q -p flex-odbc-test-harness --test statement_parameter_conversions -- --test-threads=1`
  and `cargo test -q -p flex-odbc --lib` (PowerShell). This fixture changes no
  code, so it runs no test.

## Resolved decisions

- **(a) The struct's precision/scale bytes are ignored for input.** KB222831
  states it directly ("never used for input from an application, only for
  output"), and the SQLBindParameter `ValueType` paragraph routes the source
  precision/scale to the APD (`SQL_DESC_PRECISION`/`SQL_DESC_SCALE`). C Data
  Types footnote [f] says the fields "are used for input from an application
  and for output from the driver to the application", which appears to
  contradict the KB. The function-specific `SQLBindParameter` page and the
  KB's decisive input guidance govern; footnote [f]'s remaining sentences then
  describe only the output side. Neither input byte 0 nor byte 1 can cause an
  error.
- **(b) Sign is 1 positive, 0 negative.** C Data Types footnote [g] and the
  KB struct comment say so. The KB's SQL\_C\_NUMERIC INSERT sample carries the
  stale comment `/* 1 if positive, 2 if negative */`; the same page's output
  note records that the ODBC 3.0 "2 for negative" encoding "was changed in the
  ODBC 3.5 spec to return 0 for negative instead of 2." ODBC 3.5 is this
  project's conformance target, so the host reads byte 2 literally: 0 is
  negative and any nonzero value (including the obsolete 2) is positive. No
  conformance case exercises a sign byte other than 0 or 1, and the reference
  defines no SQLSTATE for the obsolete value.
- **(c) Source scale comes from the APD, not the struct.** The
  SQLBindParameter `ValueType` paragraph names the APD's `SQL_DESC_SCALE`
  (default 0) as "used for the data"; KB222831 has the application set it on
  the APD after `SQLBindParameter`. The struct's scale byte is ignored for
  input by decision (a).
- **(d) `01S07` is chosen for fractional truncation.** The reference's
  footnote [b] makes it optional ("a driver may optionally return
  SQL\_SUCCESS\_WITH\_INFO and 01S07"). This host chooses to return it when a
  NONZERO fractional digit is discarded; discarding only zeros is exact and
  stays `SQL_SUCCESS`. The existing approximate-source exact-numeric path
  succeeds silently, so D11 adds the warning for the
  `SQL_C_NUMERIC` source and its warning channel.
- **(e) The single-field interval `HYC00` is a frozen host deferral.** The
  reference defines exact-numeric-to-single-field-interval (`n/a` / `22015`,
  footnote [a]); the frozen host matrix defers that pair to `HYC00`. The
  `SQL_C_NUMERIC` source reproduces the frozen state; `HYC00` here is not the
  SQLBindParameter `HYC00` row's ODBC-2.x `SQL_C_NUMERIC` clause, which
  applies only to a driver that supports only ODBC 2.x. A multi-field interval
  target is outside the table and stays `07006`.
- **(f) The `i64` representable-domain bound is driver-defined.** The
  magnitude is a 128-bit unsigned integer, but the host's exact-decimal wire
  value is a 64-bit signed unscaled integer. A signed unscaled magnitude that
  does not fit `i64` is `22003` (for example a 20-digit magnitude), the same
  state the reference gives a value outside the target's range. The full
  38-digit `SQL_NUMERIC_STRUCT` range is a separate widening task; no
  reference SQLSTATE is invented for it.
- **ParameterType paragraph note.** The sentence under *ParameterType* that
  begins "If the *ValueType* argument is a SQL\_NUMERIC data type ..." sits
  under the `ParameterType` argument and speaks of the IPD, so it evidently
  means `ParameterType = SQL_NUMERIC`; it agrees with the ColumnSize and
  DecimalDigits bullets. The frozen rule does not depend on the sentence's
  literal wording; the operative source-scale rule is the `ValueType`
  paragraph's `SQL_C_NUMERIC` sentence.

## Conflicts / pending

None. The two intra-reference tensions — C Data Types footnote [f] versus
KB222831 on input precision/scale, and the KB sample's obsolete sign comment
versus footnote [g] and the KB's 3.5 note — are resolved in "Resolved
decisions", not left open. No SQL Server capture exists or is wanted: the
capture tool never executes parameterized statements, so the Microsoft
reference is the sole oracle. Mock-report observability is a test assertion
detail, not a reference conflict.
