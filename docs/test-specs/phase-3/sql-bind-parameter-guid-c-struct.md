# SQLBindParameter: SQL_C_GUID as an input C type (Phase 3)

This is a spec-only fixture: it freezes the reference contract for
`SQL_C_GUID` (-11) as an *input* C type (`SQLBindParameter` `ValueType`), with
the 16-byte `SQLGUID` buffer. It adds no capture, baseline, wire, mock, sample,
export, or `.claude` change; the separate follow-up (D12, PR #703) implemented
the host input conversion against this file. No SQL Server capture
exists or is wanted: the capture tool never executes parameterized statements,
so the Microsoft reference is the sole oracle.

The host treats `SQL_C_GUID` as a known C type at bind time
(`sdk/src/odbc/convert/types.rs`, `is_known_c_type`) and classifies it as
`SourceFamily::Guid` (`sdk/src/odbc/convert/parameter.rs`). At the time of
this fixture it deferred every defined pair to `HYC00`; D12 replaced that
deferral: the six character SQL targets and `SQL_GUID` convert, with every
other SQL target remaining `07006`.

## Reference

- C to SQL: GUID (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-guid?view=sql-server-ver17
- C Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- Converting Data from C to SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17
- Frozen phase-3 spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md` (sections "C to SQL: GUID —
  conversion table", "Frozen C-to-SQL input-conversion matrix", and the
  resolved decision "GUID targets: the function-specific table governs
  footnote [k]").
- Frozen phase-3 sibling for the input C-struct shape:
  `docs/test-specs/phase-3/sql-bind-parameter-numeric-c-struct.md`.
- Frozen phase-2 output-side precedent for the 16-byte layout and the
  36-character text: `docs/test-specs/phase-2/sql-get-data-c-data-types.md`
  (section "Remaining SQL-to-C targets", the `SQLGUID` bullet).

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### C to SQL: GUID — identifiers, conversion table, and length rule

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-guid?view=sql-server-ver17.

"The identifier for the GUID ODBC C data type is:

SQL\_C\_GUID

The following table shows the ODBC SQL data types to which GUID C data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

The page renders the table flattened into seven three-cell rows. Reproduced
exactly as fetched:

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_CHAR | Column byte length &gt;= 36 | n/a |
| SQL\_VARCHAR | Column byte length &lt; 36 | 22001 |
| SQL\_LONGVARCHAR | Data value is not a valid GUID | 22018 |
| SQL\_WCHAR | Column character length &gt;= 36 | n/a |
| SQL\_WVARCHAR | Column character length &lt; 36 | 22001 |
| SQL\_WLONGVARCHAR | Data value is not a valid GUID | 22018 |
| SQL\_GUID | None[a] | n/a |

[a] "All hexadecimal values are valid as a GUID."

"The driver ignores the length/indicator value when converting data from the GUID C data type and assumes that the size of the data buffer is the size of the GUID C data type. The length/indicator value is passed in the *StrLen\_or\_Ind* argument in **SQLPutData** and in the buffer specified with the *StrLen\_or\_IndPtr* argument in **SQLBindParameter**. The data buffer is specified with the *DataPtr* argument in **SQLPutData** and the *ParameterValuePtr* argument in **SQLBindParameter**."

#### Recorded mapping and rendering ambiguity

The rendered page flattens what the sibling C-to-SQL tables express as
three-cell rows: the first column names a family, the second holds each test,
and the third each SQLSTATE. The flattened rows pair each SQL type with one
test, which cannot be the intended semantics (a `SQL_CHAR` target cannot have
only the `>= 36` outcome). The mapping read from the page and used below is:

| SQL target family | Tests (all apply to every type in the family) | SQLSTATE |
| --- | --- | --- |
| `SQL_CHAR`, `SQL_VARCHAR`, `SQL_LONGVARCHAR` | Column byte length >= 36 / Column byte length < 36 / Data value is not a valid GUID | n/a / 22001 / 22018 |
| `SQL_WCHAR`, `SQL_WVARCHAR`, `SQL_WLONGVARCHAR` | Column character length >= 36 / Column character length < 36 / Data value is not a valid GUID | n/a / 22001 / 22018 |
| `SQL_GUID` | None[a] | n/a |

This mapping is the reading of the flattened table, not an invented row: each
of the six character types receives the same three-test character family its
sibling tables give character targets, and `SQL_GUID` receives the no-test row.
The page defines "Column byte length" (in the Converting Data page digest
below) but does not define "Column character length"; the wide row's term is
read by analogy with the same page's "Character byte length" as the number of
characters the target column holds, not bytes.

### C Data Types — SQL_C_GUID and footnotes

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17.

"ODBC C data types indicate the data type of C buffers used to store data in the application."

"All drivers must support all C data types. This is required because all drivers must support all C types to which SQL types that they support can be converted, and all drivers support at least one character SQL type. Because the character SQL type can be converted to and from all C types, all drivers must support all C types."

**C type identifier** SQL\_C\_GUID

**ODBC C typedef** SQLGUID

**C type**

```
struct tagSQLGUID {  
   DWORD Data1;  
   WORD Data2;  
   WORD Data3;  
   BYTE Data4[8];  
} SQLGUID;[k]  
```

[k] "SQL\_C\_GUID can be converted only to SQL\_CHAR or SQL\_WCHAR."

### SQLBindParameter — Returns and SQLSTATE

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17.

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE."

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL\_C\_DEFAULT. |
| HY004 | Invalid SQL data type | The value specified for the argument *ParameterType* was neither a valid ODBC SQL data type identifier nor a driver-specific SQL data type identifier supported by the driver. |
| HY009 | Invalid argument value | (DM) The argument *ParameterValuePtr* was a null pointer, the argument *StrLen\_or\_IndPtr* was a null pointer, and the argument *InputOutputType* was not SQL\_PARAM\_OUTPUT. (DM) SQL\_PARAM\_OUTPUT, where the argument *ParameterValuePtr* was a null pointer, the C type was char or binary, and the BufferLength (*cbValueMax*) was greater than 0. |
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. (See the "Consistency Checks" section in **SQLSetDescField**.) The value specified for the argument *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY090 | Invalid string or buffer length | (DM) The value in *BufferLength* was less than 0. (See the description of the SQL\_DESC\_DATA\_PTR field in **SQLSetDescField**.) |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY105 | Invalid parameter type | (DM) The value specified for the argument *InputOutputType* was invalid. (See "Comments.") |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. The value specified for the argument *ParameterType* was a valid ODBC SQL data type identifier for the version of ODBC supported by the driver but was not supported by the driver or data source. The driver supports only ODBC 2.*x* and the argument *ValueType* was one of the following: SQL\_C\_NUMERIC SQL\_C\_SBIGINT SQL\_C\_UBIGINT and all the interval C data types listed in [C Data Types](../appendixes/c-data-types) in Appendix D: Data Types. The driver only supports ODBC versions prior to 3.50, and the argument *ValueType* was SQL\_C\_GUID. |

### SQLBindParameter — argument rules

Verbatim from the SQLBindParameter page.

- *ValueType*: "The *ValueType* argument specifies the C data type of the parameter. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the APD. This must be one of the values in the [C Data Types](../appendixes/c-data-types) section of Appendix D: Data Types."
- *ParameterType*: "This must be one of the values listed in the [SQL Data Types](../appendixes/sql-data-types) section of Appendix D: Data Types, or it must be a driver-specific value. This argument sets the SQL\_DESC\_TYPE, SQL\_DESC\_CONCISE\_TYPE, and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields of the IPD."
- *ColumnSize*: "The *ColumnSize* argument specifies the size of the column or expression that corresponds to the parameter marker, the length of that data, or both. This argument sets different fields of the IPD, depending on the SQL data type (the *ParameterType* argument). The following rules apply to this mapping:"
  - "If *ParameterType* is SQL\_CHAR, SQL\_VARCHAR, SQL\_LONGVARCHAR, SQL\_BINARY, SQL\_VARBINARY, SQL\_LONGVARBINARY, or one of the concise SQL datetime or interval data types, the SQL\_DESC\_LENGTH field of the IPD is set to the value of *ColumnSize*."
  - "If *ParameterType* is SQL\_DECIMAL, SQL\_NUMERIC, SQL\_FLOAT, SQL\_REAL, or SQL\_DOUBLE, the SQL\_DESC\_PRECISION field of the IPD is set to the value of *ColumnSize*."
  - "For other data types, the *ColumnSize* argument is ignored."
- *DecimalDigits*: "If *ParameterType* is SQL\_TYPE\_TIME, SQL\_TYPE\_TIMESTAMP, SQL\_INTERVAL\_SECOND, SQL\_INTERVAL\_DAY\_TO\_SECOND, SQL\_INTERVAL\_HOUR\_TO\_SECOND, or SQL\_INTERVAL\_MINUTE\_TO\_SECOND, the SQL\_DESC\_PRECISION field of the IPD is set to *DecimalDigits*. If *ParameterType* is SQL\_NUMERIC or SQL\_DECIMAL, the SQL\_DESC\_SCALE field of the IPD is set to *DecimalDigits*. For all other data types, the *DecimalDigits* argument is ignored."
- *ParameterValuePtr*: "The *ParameterValuePtr* argument points to a buffer that, when **SQLExecute** or **SQLExecDirect** is called, contains the actual data for the parameter. The data must be in the form specified by the *ValueType* argument. This argument sets the SQL\_DESC\_DATA\_PTR field of the APD. An application can set the *ParameterValuePtr* argument to a null pointer, as long as *\*StrLen\_or\_IndPtr* is SQL\_NULL\_DATA or SQL\_DATA\_AT\_EXEC. (This applies only to input or input/output parameters.)"
- *BufferLength*: "For all other types of C data, the *BufferLength* argument is ignored. The length of the \**ParameterValuePtr* buffer (if it is a single element) or the length of an element in the \**ParameterValuePtr* array (if the application calls **SQLSetStmtAttr** with an *Attribute* argument of SQL\_ATTR\_PARAMSET\_SIZE to specify multiple values for each parameter) is assumed to be the length of the C data type."
- *StrLen\_or\_IndPtr*: "The *StrLen\_or\_IndPtr* argument points to a buffer that, when **SQLExecute** or **SQLExecDirect** is called, contains one of the following. (This argument sets the SQL\_DESC\_OCTET\_LENGTH\_PTR and SQL\_DESC\_INDICATOR\_PTR record fields of the application parameter pointers.)"
  - "The length of the parameter value stored in \**ParameterValuePtr*. This is ignored except for character or binary C data."
  - "SQL\_NTS. The parameter value is a null-terminated string."
  - "SQL\_NULL\_DATA. The parameter value is NULL."
  - "SQL\_DEFAULT\_PARAM. A procedure is to use the default value of a parameter, instead of a value retrieved from the application. ..."
  - "The result of the SQL\_LEN\_DATA\_AT\_EXEC(*length*) macro. The data for the parameter will be sent with **SQLPutData**. ..."
- *StrLen\_or\_IndPtr*, null pointer: "If *StrLen\_or\_IndPtr* is a null pointer, the driver assumes that all input parameter values are non-NULL and that character and binary data is null-terminated."

### Converting Data from C to SQL Data Types — pair and SQLSTATE contract

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17.

- "When an application calls **SQLExecute** or **SQLExecDirect**, the driver retrieves the data for any parameters bound with **SQLBindParameter** from storage locations in the application. ... If necessary, the driver converts the data from the data type specified by the *ValueType* argument in **SQLBindParameter** to the data type specified by the *ParameterType* argument in **SQLBindParameter**,and then sends the data to the data source."
- "The tables in the following sections describe how the driver or data source converts data sent to the data source; drivers are required to support conversions from all ODBC C data types to the ODBC SQL data types that they support. For a given ODBC C data type, the first column of the table lists the legal input values of the *ParameterType* argument in **SQLBindParameter**. The second column lists the outcomes of a test that the driver performs to determine if it can convert the data. The third column lists the SQLSTATE returned for each outcome by **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, **SQLSetPos**, or **SQLPutData**. Data is sent to the data source only if SQL\_SUCCESS is returned."
- "If the *ParameterType* argument in **SQLBindParameter** contains the identifier of an ODBC SQL data type that is not shown in the table for a given C data type, **SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute violation). If the *ParameterType* argument contains a driver-specific identifier and the driver does not support the conversion from the specific ODBC C data type to that driver-specific SQL data type, **SQLBindParameter** returns SQLSTATE HYC00 (Optional feature not implemented)."
- "If the *ParameterValuePtr* and *StrLen\_or\_IndPtr* arguments specified in **SQLBindParameter** are both null pointers, that function returns SQLSTATE HY009 (Invalid use of null pointer). ..."
- "**Byte length of data** - Number of bytes of SQL data available to send to the data source, whether or not the data will be truncated before it is sent to the data source. For string data, this does not include space for the null-termination character."
- "**Column byte length** - Number of bytes required to store the data at the data source."
- "**Character byte length** - Maximum number of bytes needed to display data in character form. This is as defined for each SQL data type in [Display Size](display-size), except character byte length is in bytes, while the display size is in characters."

### SQL Data Types — SQL_GUID

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17.

"The following table lists valid SQL type identifiers for all SQL data types. The table also lists the name and description of the corresponding data type from SQL-92 (if one exists)."

| SQL type identifier[1] | Typical SQL datatype[2] | Typical type description |
| --- | --- | --- |
| SQL\_GUID | GUID | Fixed length GUID. |

[1] "This is the value returned in the DATA\_TYPE column by a call to **SQLGetTypeInfo**."

## Known-C-type arm and value overlap

`SQL_C_GUID` is -11 and `SQL_GUID` is -11
(`sdk/src/odbc/convert/types.rs`). `SQL_C_GUID` is already in
`is_known_c_type`, so `SQLBindParameter` with `ValueType` -11 is not `HY003`:
the bind stores APD state and sends no frame. `HY003` is the SQLBindParameter
row for a `ValueType` that "was not a valid C data type or SQL\_C\_DEFAULT"; an
identifier outside the known set (for example 3) still answers `HY003`.

The value -11 has two meanings, read by argument position:

| Value | As *ValueType* (`SQLBindParameter`) | As *ParameterType* (`SQLBindParameter`) |
| --- | --- | --- |
| -11 | `SQL_C_GUID` (16-byte `SQLGUID`) | `SQL_GUID` (SQL GUID type) |

A conversion row is selected by the C reading, never the SQL reading. The case
`bind_parameter_guid_is_a_known_c_type` binds
`(ValueType, ParameterType) = (-11, -11)` and proves both readings hold at
once. This mirrors the frozen value-overlap precedent for the 2.x temporal and
numeric identifiers in `sql-bind-parameter.md`.

The host already sizes the type: `c_type_size(SQL_C_GUID) = Some(16)`, while
`descriptor_c_type_size(SQL_C_GUID) = None`, so an APD record's
`SQL_DESC_OCTET_LENGTH` consistency check accepts any non-negative length for
it (the frozen phase-5 rule for `SQL_C_NUMERIC`, `SQL_C_GUID`, and the interval
C types).

## Input value and descriptor semantics

- **Buffer layout.** The C buffer is exactly the 16-byte `SQLGUID`: `Data1` is
  a 32-bit unsigned integer in bytes 0..4 stored little-endian, `Data2` a
  16-bit unsigned integer in bytes 4..6 little-endian, `Data3` a 16-bit
  unsigned integer in bytes 6..8 little-endian, and `Data4` an 8-byte array in
  bytes 8..16 unchanged. The fields sum to 16 with no padding (maximum
  alignment 4). The C Data Types page spells the fields `DWORD`/`WORD`/`BYTE`;
  on the supported Windows MSVC target those are `u32`/`u16`/`u8`.
- **Canonical wire form.** `sdk/src/odbc/convert/guid.rs` documents and
  implements the host's canonical form: the 16 wire bytes are big-endian per
  field (`sqlguid_bytes` reorders canonical bytes into the `SQLGUID` layout,
  and `render_text` renders the canonical bytes as the 36-character uppercase
  text). The input conversion is the inverse: the same field reorder applied
  to the `SQLGUID` bytes. The reorder is its own inverse (`sqlguid_bytes` on a
  `SQLGUID` buffer returns the canonical array), so the follow-up can reuse
  the function unchanged. Worked example:

  | Field | C type | `SQLGUID` bytes | Canonical bytes |
  | --- | --- | --- | --- |
  | `Data1` | u32 LE | `FF 19 96 6F` | `6F 96 19 FF` |
  | `Data2` | u16 LE | `86 8B` | `8B 86` |
  | `Data3` | u16 LE | `11 D0` | `D0 11` |
  | `Data4[8]` | `[u8; 8]` | `B4 2D 00 C0 4F C9 64 FF` | same |

  The canonical text of this value is
  `6F9619FF-8B86-D011-B42D-00C04FC964FF` (8-4-4-4-12, hyphens after bytes 4, 6,
  8, and 10 of the canonical array). Uppercase is a host convention shared with
  the phase-2 output path; the reference does not fix the text case.
- **Character targets.** The six character SQL targets receive the
  36-character canonical text. The reference tests the target column length:
  ANSI counts bytes, wide counts characters (36 `SQLWCHAR` units). The
  conversion succeeds at exactly 36 and above; a specified column length of 0
  through 35 is `22001`. There is no NUL terminator in the SQL value, so the
  input-side success length is 36, unlike the phase-2 output-side rule that
  needs 37 units to store 36 characters plus a terminator. `ColumnSize` is the
  tested column length; the C-side `BufferLength` and the length/indicator are
  not the target buffer.
- **`SQL_GUID` target.** The result is the 16 canonical bytes. The table's
  row is "None[a]" / `n/a`: no test can fail. `ColumnSize` and `DecimalDigits`
  are the "other data types" the SQLBindParameter page says are ignored, so
  both are ignored and the target always holds 16 bytes.
- **Length and indicator.** The page says the driver "ignores the
  length/indicator value ... and assumes that the size of the data buffer is
  the size of the GUID C data type." The driver reads the full 16 bytes for
  any non-special indicator: 0, 16, 99, or `SQL_NTS` all read 16 bytes.
  `SQL_NULL_DATA` is a NULL parameter with no buffer read (a null
  `ParameterValuePtr` is permitted). `SQL_DEFAULT_PARAM` is the existing
  `07S01`. A data-at-execution marker (`SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC(length)`) enters the streaming path; at the final
  `SQLParamData` the family check runs before the assembled decode, so an
  undefined target is `07006` and a defined target decodes the same 16 bytes.
  `BufferLength` is ignored by the conversion; the existing bind-time
  validation still rejects a negative `BufferLength` with `HY090`, and a null
  `ParameterValuePtr` with an ordinary indicator is the existing `HY009`.
- **Host value shape.** The follow-up needs a distinct C source value for the
  GUID (a new `InputValue::Guid([u8; 16])` holding canonical bytes, or an
  equivalent variant). It must not reuse `InputValue::Binary`: that path
  routes through `binary_cell`, whose character target decodes the bytes as
  active-code-page text (`binary_text_target`, not the canonical GUID text)
  and which has no `TargetFamily::Guid` arm, so the `SQL_GUID` target is
  `07006`. For the `SQL_GUID`
  target the wire value is the canonical bytes as `value::Kind::Binary`; the
  result-cell family check accepts `SQL_GUID` only with exactly 16 bytes
  (`sdk/src/odbc/convert/value.rs`). No proto or wire change is needed.

## Pair matrix and SQLSTATE precedence

The governing table is C to SQL: GUID, selected by `ValueType = -11`. Exactly
one family row applies per target.

| SQL target family | Reference test (verbatim) | Frozen host outcome | Reachability from a 16-byte struct |
| --- | --- | --- | --- |
| `SQL_CHAR`/`SQL_VARCHAR`/`SQL_LONGVARCHAR` | Column byte length >= 36: n/a; < 36: `22001`; Data value is not a valid GUID: `22018` | 36 or more: n/a; a specified `ColumnSize` 0..=35: `22001`; `22018` unreachable | the `22018` row is unreachable |
| `SQL_WCHAR`/`SQL_WVARCHAR`/`SQL_WLONGVARCHAR` | Column character length >= 36: n/a; < 36: `22001`; Data value is not a valid GUID: `22018` | 36 or more characters: n/a; a specified `ColumnSize` 0..=35: `22001`; `22018` unreachable | the `22018` row is unreachable |
| `SQL_GUID` | None[a]: n/a | n/a; 16 canonical bytes; `ColumnSize`/`DecimalDigits` ignored | reachable, no failing state |
| Any other SQL type (integer/decimal/approximate/bit/binary/date/time/timestamp/interval) | outside the table | `07006` | reachable |

Precedence, in order:

1. **Indicator read.** The indicator is read first. `SQL_NULL_DATA` is a NULL
   parameter; a data-at-execution marker enters the streaming path;
   `SQL_DEFAULT_PARAM` is `07S01` before the family check (the existing
   `read_input` order); every other value is ignored for this fixed-size type.
2. **Family check.** An undefined pair is `07006`; a defined pair the host
   defers is `HYC00`. Every defined GUID pair converts (D12), so `HYC00` never
   applies to a GUID source and is never a substitute for `07006`. This check also precedes
   the NULL value: `SQL_NULL_DATA` suppresses the buffer read, but an undefined
   pair is still `07006`.
3. **NULL and length handling.** `SQL_NULL_DATA` is a NULL parameter; every
   other indicator is ignored and 16 bytes are read.
4. **Value states.** A specified character `ColumnSize` below 36 is `22001`.
   There is no other value state.

There is no reachable `22018` (a 16-byte struct is a GUID by construction; see
decision (b)) and no `22007`/`22008` (no temporal target is in the table). A
successful conversion has no frame until the execute request; a rejected
conversion sends no frame ("Data is sent to the data source only if
SQL\_SUCCESS is returned").

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. Notation: `g` =
the `SQLGUID` bytes `FF 19 96 6F 86 8B 11 D0 B4 2D 00 C0 4F C9 64 FF`;
`CS/DD` = `SQLBindParameter` `ColumnSize`/`DecimalDigits`; "Frame" says whether
the mock must receive a request (a bind never sends one; a rejected conversion
sends none; a successful execute sends one). Every case except the host-local
`SQL_GUID` target conversion lives in
`test-harness/tests/statement_parameter_conversions.rs` with the
`bind_parameter_guid_*` prefix and uses the mock's one-row `nullable_value`
query (`select cast(null as int) as nullable_value where 1 = ?`); the
`SQL_GUID` target case is a direct unit test in `parameter.rs` because the mock
rejects binary parameter literals.

| Case | API | ValueType | ParameterType | CS/DD | Value | Expected return / SQLSTATE | Frame |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_guid_is_a_known_c_type` | `SQLBindParameter` | -11 | `SQL_GUID` (-11) | 16/0 | `g` | `SQL_SUCCESS`; `ValueType` 3 is `SQL_ERROR`/`HY003` | no (bind only) |
| `bind_parameter_guid_character_target_success` | `SQLExecDirect` | -11 | `SQL_VARCHAR` (12) | 36/0 | `g` | `SQL_SUCCESS`; one row; the substituted literal is the canonical text | yes |
| `bind_parameter_guid_character_target_35_is_22001` | `SQLExecDirect` | -11 | `SQL_VARCHAR` (12) | 35/0 | `g` | `SQL_ERROR`/`22001` | no |
| `bind_parameter_guid_character_target_zero_is_22001` | `SQLExecDirect` | -11 | `SQL_CHAR` (1) | 0/0 | `g` | `SQL_ERROR`/`22001` | no |
| `bind_parameter_guid_wide_target_counts_characters` | `SQLExecDirect` | -11 | `SQL_WVARCHAR` (-9) | 36/0 then 35/0 | `g` | 36: `SQL_SUCCESS`; 35: `SQL_ERROR`/`22001` | 36: yes; 35: no |
| `bind_parameter_guid_guid_target_success` | host-local conversion (unit) | -11 | `SQL_GUID` (-11) | 16/0 | `g` | `SQL_SUCCESS`; `value::Kind::Binary` with the 16 canonical bytes | host-unit only (the mock rejects binary parameter literals with `HYC00`) |
| `bind_parameter_guid_ignores_the_length_indicator` | `SQLExecDirect` | -11 | `SQL_VARCHAR` (12) | 36/0 | `g`; indicator 0 then 99 then `SQL_NTS` | `SQL_SUCCESS` each; the 16 bytes are read | yes |
| `bind_parameter_guid_ignores_buffer_length` | `SQLExecDirect` | -11 | `SQL_VARCHAR` (12) | 36/0 | `g`; `BufferLength` 0 then 1 | `SQL_SUCCESS` each; the 16 bytes are read | yes |
| `bind_parameter_guid_null_data_binds_a_null` | `SQLExecDirect` | -11 | `SQL_VARCHAR` (12) | 36/0 | indicator `SQL_NULL_DATA`; null `ParameterValuePtr` | `SQL_SUCCESS`; the mock substitutes `NULL`; one row | yes |
| `bind_parameter_guid_default_param_is_07s01` | `SQLExecDirect` | -11 | `SQL_VARCHAR` (12) | 36/0 | indicator `SQL_DEFAULT_PARAM` | `SQL_ERROR`/`07S01` | no |
| `bind_parameter_guid_integer_target_is_07006` | `SQLExecDirect` | -11 | `SQL_INTEGER` (4) | 10/0 | `g` | `SQL_ERROR`/`07006` | no |
| `bind_parameter_guid_date_target_is_07006` | `SQLExecDirect` | -11 | `SQL_TYPE_DATE` (91) | 10/0 | `g` | `SQL_ERROR`/`07006` | no |
| `bind_parameter_guid_multi_field_interval_is_07006` | `SQLExecDirect` | -11 | `SQL_INTERVAL_DAY_TO_SECOND` (110) | 10/0 | `g` | `SQL_ERROR`/`07006` | no |
| `bind_parameter_guid_data_at_execution_defined_pair` | `SQLExecDirect`, `SQLParamData`, `SQLPutData` | -11 | `SQL_VARCHAR` (12) | 36/0 | indicator `SQL_DATA_AT_EXEC`, then the 16 `g` bytes | `SQL_NEED_DATA`; final `SQLParamData` `SQL_SUCCESS`, one row | yes at the final `SQLParamData` |
| `bind_parameter_guid_data_at_execution_undefined_pair` | `SQLExecDirect`, `SQLParamData`, `SQLPutData` | -11 | `SQL_INTEGER` (4) | 10/0 | indicator `SQL_DATA_AT_EXEC`, then the 16 `g` bytes | `SQL_ERROR`/`07006` at the final `SQLParamData`, no frame | no |

The bind case, the `07006` cases, and the `07S01` case are green today. D12
landed, so every defined `SQL_C_GUID` pair is green as well: the character
targets, the `SQL_GUID` target, the indicator/`BufferLength` ignore cases, and
the NULL case. The `SQL_GUID` target case is a host-local conversion case (the
mock's `parameter_literal` answers `HYC00` for every binary parameter literal).
The data-at-execution defined pair is green through the `SQL_C_GUID` arm in
`input_from_bytes`.

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(ValueType = -11, ParameterType = SQL_GUID/SQL_CHAR/...)` | `SQL_SUCCESS` | — | -11 is a valid C data type; `HY003` is only an unknown C type |
| `SQLBindParameter(ValueType = 3)` | `SQL_ERROR` | `HY003` | outside the known C set |
| `SQLBindParameter(..., BufferLength = -1)` | `SQL_ERROR` | `HY090` | existing bind gate; the conversion itself ignores `BufferLength` |
| execute `SQL_C_GUID ->` one of the six character targets, `ColumnSize >= 36` | `SQL_SUCCESS` | — | character `>= 36` / `n/a` row |
| execute `SQL_C_GUID ->` one of the six character targets, specified `ColumnSize` 0..=35 | `SQL_ERROR` | `22001` | character `< 36` / `22001` row |
| execute `SQL_C_GUID ->` a character target with "Data value is not a valid GUID" | — | — | unreachable: a 16-byte struct is a valid GUID (footnote [a]); decision (b) |
| execute `SQL_C_GUID -> SQL_GUID` | `SQL_SUCCESS` | — | `None[a]` / `n/a`; 16 canonical bytes; `ColumnSize`/`DecimalDigits` ignored |
| execute `SQL_C_GUID ->` an integer, decimal, approximate, bit, binary, date/time/timestamp, or interval target | `SQL_ERROR` | `07006` | target not in the C to SQL: GUID table |
| execute with indicator 0, 99, or `SQL_NTS` | `SQL_SUCCESS` | — | length/indicator paragraph; 16 bytes read |
| execute with `SQL_NULL_DATA` | `SQL_SUCCESS`; NULL parameter | — | `StrLen_or_IndPtr` bullet; `ParameterValuePtr` may be null |
| execute with `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | existing frozen rule |
| data-at-execution to a defined target | `SQL_NEED_DATA`; then `SQL_SUCCESS` | — | `StrLen_or_IndPtr` bullet; existing streaming path |
| data-at-execution to an undefined target | `SQL_ERROR` | `07006` | family check precedes the assembled decode |
| `SQLSetDescField(APD, SQL_DESC_OCTET_LENGTH)` for a `SQL_C_GUID` record | `SQL_SUCCESS` | — | `descriptor_c_type_size(SQL_C_GUID) = None`; a non-negative length is accepted |

## Host-local unit-test contract

These are direct Rust unit tests, not replay scenarios. The decode/conversion
tests go in the existing `mod tests` of `sdk/src/odbc/convert/parameter.rs`
(starts at line 2489; helpers `byte_binding` at 3325, `struct_bytes` at 3338,
and `materialize_one` at 3347). The reorder test goes in the `mod tests` of
`sdk/src/odbc/convert/guid.rs` (lines 36-63). The SDK cases above extend
`FixedParam` in `test-harness/tests/statement_parameter_conversions.rs` (struct
at 927; `raw` at 977; `bind` at 1008). `materialize_one` panics on a NULL cell
(`kind_of` expects a typed value), so the NULL test must call
`parameter_values` and inspect the `Cell` directly.

| Proposed test | Location | Input | Expected |
| --- | --- | --- | --- |
| `sqlguid_bytes_is_its_own_inverse` | `guid.rs` tests | `SQLGUID` bytes `FF 19 96 6F 86 8B 11 D0 B4 2D 00 C0 4F C9 64 FF` | `sqlguid_bytes` returns the canonical `6F 96 19 FF 8B 86 D0 11 B4 2D 00 C0 4F C9 64 FF`; green today |
| `text_is_uppercase_canonical` (existing) | `guid.rs` tests | the canonical bytes | `6F9619FF-8B86-D011-B42D-00C04FC964FF`; green today |
| `guid_struct_reorders_to_canonical` | `parameter.rs` tests | `g`, `SQL_GUID` target, CS/DD 16/0 | `Ok`; `value::Kind::Binary(canonical)` |
| `guid_struct_renders_canonical_uppercase_text` | `parameter.rs` tests | `g`, `SQL_VARCHAR`, CS 36 | `Ok`; `value::Kind::Text("6F9619FF-8B86-D011-B42D-00C04FC964FF")` |
| `guid_character_target_36_succeeds` | `parameter.rs` tests | `g`, `SQL_CHAR`, CS 36 | `Ok`; the 36-character text |
| `guid_character_target_35_is_22001` | `parameter.rs` tests | `g`, `SQL_CHAR`, CS 35 | `Err`; `22001` |
| `guid_character_target_zero_is_22001` | `parameter.rs` tests | `g`, `SQL_CHAR`, CS 0 | `Err`; `22001` (the hard column-length test, not the `limit > 0` sentinel) |
| `guid_wide_character_target_counts_characters` | `parameter.rs` tests | `g`, `SQL_WVARCHAR`, CS 36 then 35 | 36: `Ok`; 35: `Err`; `22001` |
| `guid_input_ignores_indicator_and_buffer_length` | `parameter.rs` tests | `g`, `SQL_VARCHAR`, CS 36; indicator 0 then 99 then `SQL_NTS`; `buffer_length` 0 then 1 | the same `Kind::Text` each time |
| `guid_null_data_is_a_null_parameter` | `parameter.rs` tests | `g`, `SQL_VARCHAR`, CS 36, indicator `SQL_NULL_DATA`, null value pointer | `parameter_values` returns a `Cell` with `null == true` and no value; no `kind_of` |
| `guid_default_param_is_07s01` | `parameter.rs` tests | indicator `SQL_DEFAULT_PARAM` | `Err`; `07S01` |
| `guid_undefined_target_is_07006` | `parameter.rs` tests | `g`, `SQL_INTEGER`, CS 10 | `Err`; `07006` |

At the time of this fixture every conversion case above was red with `HYC00`
because `check_pair` deferred `SourceFamily::Guid`; D12 landed and every
conversion case is now green. The two existing tests
`undefined_and_deferred_pairs_follow_the_family_check` (`parameter.rs` around
3869) and `interval_and_guid_family_boundaries_follow_the_tables` (around
3903) originally asserted `HYC00` for `SQL_C_GUID -> SQL_CHAR`/`SQL_VARCHAR`
and `SQL_C_GUID -> SQL_GUID`; D12 updated those assertions and the integration
tests to the new behavior (`bind_parameter_guid_character_target_success` and
`bind_parameter_guid_data_at_execution_defined_pair`). The
`07006` cases, the bind case, and the `07S01` case are green today.

The follow-up also extends `FixedParam` with a buffer-length and indicator
override: `bind` currently sets `buffer_length = self.buffer.len()` and the
constructor sets `indicator = bytes.len()`, so the ignore tests need to set
both independently. No wire change is needed: the `SQL_GUID` target is
`value::Kind::Binary`, which the wire already carries.

## Replay plan

- **DriverApi methods needed:** none new. `bind_parameter`, `exec_direct`,
  `param_data`/`put_data` (the existing data-at-execution harness), and
  `expect_sqlstate` exist. The follow-up adds host behavior and an
  `InputValue` variant, not an entrypoint, a wire message, a wide form, or a
  mock change.
- **Replay test location and scenario filter:** direct SDK tests in
  `test-harness/tests/statement_parameter_conversions.rs`, extending
  `FixedParam` with a 16-byte GUID builder and the buffer-length/indicator
  overrides. There is no `--replay` filter, no `ScenarioDefinition`, and no
  `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Classification:** no `ScenarioDefinition` exists for this contract, so
  there is no `replay`/`portability` value to classify; every case is a
  host-local SDK case.
- **Per-case outcome:** green today: the bind case, the `07006` cases, the
  `07S01` case, the character-target success and `22001` cases, the
  indicator/`BufferLength` ignore cases, the NULL case, the `SQL_GUID` target
  conversion (host-unit only), and the data-at-execution defined pair (D12
  landed).
- **Assertions:** for a bind, `SQL_SUCCESS` plus `config.reported()` unchanged
  (the bind is host-local); for a rejected conversion, `SQL_ERROR`,
  `expect_sqlstate` of the expected state, and `config.reported()` unchanged
  (no frame); for a successful execute, `SQL_SUCCESS` plus `assert_one_row`,
  and for the character success the substituted literal
  `6F9619FF-8B86-D011-B42D-00C04FC964FF` in `config.reported()`. The
  `SQL_GUID` target case asserts `value::Kind::Binary(canonical)` through
  `materialize_one`, because the mock rejects a binary parameter literal with
  `HYC00`.
- **Mock observability:** the mock report records the request and the
  parameter-substituted SQL. A character success plus one row proves the
  converted `Text` reached the mock and routed. No mock logging change is part
  of this fixture.
- **Validation:** after the follow-up,
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` and
  `cargo test -q -p flex-odbc-test-harness --test statement_parameter_conversions -- --test-threads=1`
  (PowerShell). This fixture changes no code, so it runs no test.

## Resolved decisions

- **(a) The character row is a hard length test at 36, with no terminator.** The
  function-specific table tests "Column byte length >= 36" (ANSI) and "Column
  character length >= 36" (wide). The SQL value is exactly 36 characters; the
  NUL terminator belongs to the C buffer, not the SQL column. The input-side
  success threshold is therefore 36, unlike the phase-2 output-side rule
  (`docs/test-specs/phase-2/sql-get-data-c-data-types.md`) that needs 37
  units to store 36 characters plus a terminator. A specified `ColumnSize` of
  0..=35 is `22001`; the existing `text_target`/`check_character_length`
  `limit > 0` sentinel is not applied to this row, because the reference
  defines the row as a column length and a passed 0 is below 36. `ColumnSize`
  is the tested length; `BufferLength` and the length/indicator are not the
  target buffer.
- **(b) `22018` is unreachable from a structured `SQL_C_GUID` source.** The
  source is a 16-byte `SQLGUID`; footnote [a] states "All hexadecimal values
  are valid as a GUID", and the `SQL_GUID` row has no test. The character
  rows' "Data value is not a valid GUID -> `22018`" row cannot fire for a
  struct source. Parsing character text into `SQL_GUID` is a different
  direction (the C to SQL: Character table's `SQL_GUID` target), which is not
  fetched or in scope for this slice. `22018` is therefore never the host
  expectation on this table.
- **(c) The function-specific table governs footnote [k].** The C Data Types
  footnote [k] says `SQL_C_GUID` "can be converted only to SQL_CHAR or
  SQL_WCHAR", while the C to SQL: GUID table names all six character SQL types
  and `SQL_GUID`. The function-specific table governs, consistent with the
  settled rule in `sql-bind-parameter.md`. All seven pairs are defined; only a
  target outside the table is `07006`.
- **(d) `ColumnSize` and `DecimalDigits` are ignored for the `SQL_GUID`
  target.** The SQLBindParameter page says `ColumnSize` is ignored "for other
  data types" and `DecimalDigits` is ignored "for all other data types", and
  `SQL_GUID` is not in either mapped list. The target always holds 16 bytes;
  no `ColumnSize` or `DecimalDigits` value can fail the conversion.
- **(e) Input byte order is the inverse of the output reorder, and the text is
  uppercase.** `guid.rs` defines the canonical wire order and
  `sqlguid_bytes`/`render_text`; the canonical text is the 36-character
  uppercase form. The input reorder is the same operation (self-inverse) and
  the same rendered text. Uppercase is a host convention shared with the
  phase-2 output path; the reference does not fix case.
- **(f) The family check precedes every post-indicator value and length
  state.** The indicator is classified first: `SQL_DEFAULT_PARAM` is `07S01`
  and the direct data-at-execution path is `HYC00` before the family check,
  while `SQL_NULL_DATA` returns a NULL C value that the family check still
  screens (an undefined pair is `07006`). Then an undefined pair is `07006`
  and a defined pair the host defers is `HYC00` (only the D3
  exact-numeric-to-single-field-interval pair remains; every defined GUID pair
  converts under D12); only then are the character length and value states
  applied. The `HYC00` row is the host's frozen deferral, not the
  SQLBindParameter `HYC00` row's ODBC-2.x/prior-to-3.50 clauses.
- **(g) Data-at-execution follows the current host rule.** `read_input`
  classifies a data-at-execution indicator before the family check (its direct
  path answers `HYC00`), while the streaming path
  (`parameter_values_with_data_at_execution`) runs `check_pair` before
  `input_from_bytes`; an undefined pair is therefore `07006` at the final
  `SQLParamData`. D12 added the `SQL_C_GUID` arm to `input_from_bytes` that
  reads the same 16 bytes; no wire change.
- **(h) `BufferLength` is ignored by the conversion, not by bind validation.**
  The reference says the buffer length is assumed to be the C type's size. The
  existing bind gate still rejects a negative `BufferLength` with `HY090`, and
  a null `ParameterValuePtr` with an ordinary indicator is the existing
  `HY009`; neither is a conversion state.
- **(i) The host value must be distinct from binary.** The input needs a new
  `InputValue::Guid([u8; 16])` (canonical order) or equivalent. Reusing
  `InputValue::Binary` would decode the 16 struct bytes as active-code-page
  text for a character target and answer `07006` for the `SQL_GUID` target,
  whose `binary_cell` has no GUID arm. The `SQL_GUID` target's wire value is
  `value::Kind::Binary`, which the result-cell family check accepts only at
  exactly 16 bytes.

## Conflicts / pending

- **Table rendering ambiguity (recorded, not open).** The C to SQL: GUID page
  renders its three-cell rows flattened into seven rows, pairing each SQL type
  with one test. The mapping used above (each of the six character types has
  all three character tests; `SQL_GUID` has none) is the reading recorded in
  "Recorded mapping and rendering ambiguity". It is not an invented row: it
  matches the sibling C-to-SQL character tables' family shape.
- **Footnote [k] versus the function-specific table (resolved).** Resolved in
  decision (c) by the function-specific table, consistent with the frozen rule
  in `sql-bind-parameter.md`.
- **The `22018` row (resolved).** Unreachable for a structured source; resolved
  in decision (b), not left open.
- **No SQL Server capture.** The capture tool never executes parameterized
  statements, so no capture exists or is wanted; the Microsoft reference is
  the sole oracle.
- **Mock binary literals.** The mock's `parameter_literal` answers `HYC00` for
  every binary parameter literal, so the `SQL_GUID` target is covered by a
  host-local conversion test, not an execute-against-mock case. This mirrors
  the existing binary-to-binary success rows. No mock change is required by
  this fixture; an execute case would need a coder-side mock change and is out
  of scope here.
