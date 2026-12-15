# SQLBindParameter: character C data as a binary SQL input target (Phase 3)

This is a spec-only fixture: it freezes the reference contract for the
`SQLBindParameter` input conversion from the character C sources `SQL_C_CHAR`
(1) and `SQL_C_WCHAR` (-8) to the binary SQL targets `SQL_BINARY` (-2),
`SQL_VARBINARY` (-3), and `SQL_LONGVARBINARY` (-4). It adds no capture,
baseline, wire, mock, sample, export, or `.claude` change and no implementation;
a separate follow-up implements the host input conversion against this file.

The existing host already treats both C types as known at bind time
(`sdk/src/odbc/convert/types.rs`, `is_known_c_type`) and classifies them as
`SourceFamily::Character` (`sdk/src/odbc/convert/parameter.rs`). It defers every
character-to-binary pair to `HYC00` (`pair_is_deferred` returns true for
`Character` with `Binary` or `Interval`). This spec freezes the behavior that
replaces the binary deferral; the character-to-interval pairs remain deferred.

There is no SQL Server capture and none is wanted: the capture tool never
executes parameterized statements, so the Microsoft reference is the sole
oracle. The `docs/deferred.md` entry that records binary parameter values as
`HYC00` in the mock and samples also means the success and truncation rows are
host-local unit tests, not execute-against-mock cases.

## Reference

- C to SQL: Character (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-character?view=sql-server-ver17
- Converting Data from C to SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17
- SQLBindParameter (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17
- C Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17
- SQL Data Types (SVR17 view):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17
- Frozen phase-3 parent spec this document extends without editing:
  `docs/test-specs/phase-3/sql-bind-parameter.md` (sections "C to SQL: Character
  — conversion table", "SQLSTATE precedence, keyed by the governing C source
  type", "Implemented versus deferred pairs mapped to the current host state",
  and the row `bind_parameter_input_character_binary_deferred`).
- Frozen phase-3 sibling for the structure and rigor of an input-conversion
  spec: `docs/test-specs/phase-3/sql-bind-parameter-guid-c-struct.md`.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### C to SQL: Character — identifiers and the binary target row

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-to-sql-character?view=sql-server-ver17.

"The identifiers for the character ODBC C data type are:

SQL\_C\_CHAR

SQL\_C\_WCHAR

The following table shows the ODBC SQL data types to which C character data may be converted. For an explanation of the columns and terms in the table, see [Converting Data from C to SQL Data Types](converting-data-from-c-to-sql-data-types)."

The page renders each type family as one three-cell row. The binary family row,
reproduced exactly as fetched:

| SQL type identifier | Test | SQLSTATE |
| --- | --- | --- |
| SQL\_BINARY SQL\_VARBINARY SQL\_LONGVARBINARY | (Byte length of data) / 2 &lt;= column byte length (Byte length of data) / 2 &gt; column byte length Data value is not a hexadecimal value | n/a 22001 22018 |

Note

"When character C data is converted to Unicode SQL data, the length of the Unicode data must be an even number."

#### Hex conversion and the odd-length rule

Verbatim from the same page.

"When character C data is converted to binary SQL data, each two bytes of character data are converted to a single byte (8 bits) of binary data. Each two bytes of character data represent a number in hexadecimal form. For example, "01" is converted to a binary 00000001 and "FF" is converted to a binary 11111111."

"The driver always converts pairs of hexadecimal digits to individual bytes and ignores the null-termination byte. Because of this, if the length of the character string is odd, the last byte of the string (excluding the null-termination byte, if any) is not converted."

Note

"Application developers are discouraged from binding character C data to a binary SQL data type. This conversion is usually inefficient and slow."

### Converting Data from C to SQL Data Types — pair contract and length terms

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/converting-data-from-c-to-sql-data-types?view=sql-server-ver17.

"The tables in the following sections describe how the driver or data source converts data sent to the data source; drivers are required to support conversions from all ODBC C data types to the ODBC SQL data types that they support. For a given ODBC C data type, the first column of the table lists the legal input values of the *ParameterType* argument in **SQLBindParameter**. The second column lists the outcomes of a test that the driver performs to determine if it can convert the data. The third column lists the SQLSTATE returned for each outcome by **SQLExecDirect**, **SQLExecute**, **SQLBulkOperations**, **SQLSetPos**, or **SQLPutData**. Data is sent to the data source only if SQL\_SUCCESS is returned."

"If the *ParameterType* argument in **SQLBindParameter** contains the identifier of an ODBC SQL data type that is not shown in the table for a given C data type, **SQLBindParameter** returns SQLSTATE 07006 (Restricted data type attribute violation). If the *ParameterType* argument contains a driver-specific identifier and the driver does not support the conversion from the specific ODBC C data type to that driver-specific SQL data type, **SQLBindParameter** returns SQLSTATE HYC00 (Optional feature not implemented)."

- "**Byte length of data** - Number of bytes of SQL data available to send to the data source, whether or not the data will be truncated before it is sent to the data source. For string data, this does not include space for the null-termination character."
- "**Column byte length** - Number of bytes required to store the data at the data source."

### SQLBindParameter — Returns, SQLSTATE, and the length arguments

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindparameter-function?view=sql-server-ver17.

"SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE."

"*BufferLength* [Input/Output] Length of the *ParameterValuePtr* buffer in bytes."

"For character and binary C data, the *BufferLength* argument specifies the length of the \**ParameterValuePtr* buffer (if it is a single element) or the length of an element in the \**ParameterValuePtr* array (if the value in the SQL\_ATTR\_PARAMSET\_SIZE statement attribute is greater than 1). This argument sets the SQL\_DESC\_OCTET\_LENGTH record field of the APD. If the application specifies multiple values, *BufferLength* is used to determine the location of values in the \**ParameterValuePtr* array, both on input and on output. For input/output and output parameters, it is used to determine whether to truncate character and binary C data on output:"

- "For character C data, if the number of bytes available to return is greater than or equal to *BufferLength*, the data in \**ParameterValuePtr* is truncated to *BufferLength* less the length of a null-termination character and is null-terminated by the driver."

"For all other types of C data, the *BufferLength* argument is ignored. The length of the \**ParameterValuePtr* buffer (if it is a single element) or the length of an element in the \**ParameterValuePtr* array (if the application calls **SQLSetStmtAttr** with an *Attribute* argument of SQL\_ATTR\_PARAMSET\_SIZE to specify multiple values for each parameter) is assumed to be the length of the C data type."

"The *StrLen\_or\_IndPtr* argument points to a buffer that, when **SQLExecute** or **SQLExecDirect** is called, contains one of the following. (This argument sets the SQL\_DESC\_OCTET\_LENGTH\_PTR and SQL\_DESC\_INDICATOR\_PTR record fields of the application parameter pointers.)"

- "The length of the parameter value stored in \**ParameterValuePtr*. This is ignored except for character or binary C data."
- "SQL\_NTS. The parameter value is a null-terminated string."
- "SQL\_NULL\_DATA. The parameter value is NULL."
- "SQL\_DEFAULT\_PARAM. A procedure is to use the default value of a parameter, instead of a value retrieved from the application. ..."
- "The result of the SQL\_LEN\_DATA\_AT\_EXEC(*length*) macro. The data for the parameter will be sent with **SQLPutData**. ..."

"If *StrLen\_or\_IndPtr* is a null pointer, the driver assumes that all input parameter values are non-NULL and that character and binary data is null-terminated."

The SQLSTATE rows relevant to a valid bind, verbatim from the same page:

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 07006 | Restricted data type attribute violation | The data type identified by the *ValueType* argument cannot be converted to the data type identified by the *ParameterType* argument. Notice that this error may be returned by **SQLExecDirect**, **SQLExecute**, or **SQLPutData** at execution time, instead of by **SQLBindParameter**. |
| HY003 | Invalid application buffer type | The value specified by the argument *ValueType* was not a valid C data type or SQL\_C\_DEFAULT. |
| HY004 | Invalid SQL data type | The value specified for the argument *ParameterType* was neither a valid ODBC SQL data type identifier nor a driver-specific SQL data type identifier supported by the driver. |
| HY009 | Invalid argument value | (DM) The argument *ParameterValuePtr* was a null pointer, the argument *StrLen\_or\_IndPtr* was a null pointer, and the argument *InputOutputType* was not SQL\_PARAM\_OUTPUT. (DM) SQL\_PARAM\_OUTPUT, where the argument *ParameterValuePtr* was a null pointer, the C type was char or binary, and the BufferLength (*cbValueMax*) was greater than 0. |
| HY090 | Invalid string or buffer length | (DM) The value in *BufferLength* was less than 0. (See the description of the SQL\_DESC\_DATA\_PTR field in **SQLSetDescField**.) |
| HY104 | Invalid precision or scale value | The value specified for the argument *ColumnSize* or *DecimalDigits* was outside the range of values supported by the data source for a column of the SQL data type specified by the *ParameterType* argument. |
| HY105 | Invalid parameter type | (DM) The value specified for the argument *InputOutputType* was invalid. (See "Comments.") |
| HYC00 | Optional feature not implemented | The driver or data source does not support the conversion specified by the combination of the value specified for the argument *ValueType* and the driver-specific value specified for the argument *ParameterType*. The value specified for the argument *ParameterType* was a valid ODBC SQL data type identifier for the version of ODBC supported by the driver but was not supported by the driver or data source. ... |

The SQLBindParameter page does **not** list `22001` or `22018`. Those are
conversion-time SQLSTATEs from the C to SQL: Character table; the Converting
Data page says they are returned by `SQLExecDirect`, `SQLExecute`,
`SQLBulkOperations`, `SQLSetPos`, or `SQLPutData`, not by the bind itself.

### C Data Types — SQL_C_CHAR and SQL_C_WCHAR

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/c-data-types?view=sql-server-ver17.

"ODBC C data types indicate the data type of C buffers used to store data in the application."

"All drivers must support all C data types. This is required because all drivers must support all C types to which SQL types that they support can be converted, and all drivers support at least one character SQL type. Because the character SQL type can be converted to and from all C types, all drivers must support all C types."

| C type identifier | ODBC C typedef | C type |
| --- | --- | --- |
| SQL\_C\_CHAR | SQLCHAR \* | unsigned char \* |
| SQL\_C\_WCHAR | SQLWCHAR \* | wchar\_t \* |

On the supported Windows MSVC target `SQLWCHAR` is a 16-bit UTF-16 unit
(project rule, `.claude/rules/odbc-behavior.md`).

### SQL Data Types — the binary SQL types

Verbatim from
https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/sql-data-types?view=sql-server-ver17.

| SQL type identifier[1] | Typical SQL datatype[2] | Typical type description |
| --- | --- | --- |
| SQL\_BINARY | BINARY(*n*) | Binary data of fixed length *n*.[9] |
| SQL\_VARBINARY | VARBINARY(*n*) | Variable length binary data of maximum length *n*. The maximum is set by the user.[9] |
| SQL\_LONGVARBINARY | LONG VARBINARY | Variable length binary data. Maximum length is data source-dependent.[9] |

[1] "This is the value returned in the DATA\_TYPE column by a call to **SQLGetTypeInfo**."

## Known-C-type arm and value overlap

Both C sources are already known: `SQL_C_CHAR` is 1 and `SQL_C_WCHAR` is -8
(`sdk/src/odbc/convert/types.rs`), and both are in `is_known_c_type`, so
`SQLBindParameter` with either `ValueType` is not `HY003`: the bind stores APD
state and sends no frame. `HY003` is the SQLBindParameter row for a `ValueType`
that "was not a valid C data type or SQL\_C\_DEFAULT"; an identifier outside
the known set (for example 3) still answers `HY003`.

The identifiers overlap by value; a conversion row is selected by the
*argument position*, never by the shared number:

| Value | As *ValueType* (`SQLBindParameter`) | As *ParameterType* (`SQLBindParameter`) |
| --- | --- | --- |
| 1 | `SQL_C_CHAR` (byte string) | `SQL_CHAR` (SQL character type) |
| -8 | `SQL_C_WCHAR` (UTF-16 unit string) | `SQL_WCHAR` (SQL wide character type) |
| -2 | `SQL_C_BINARY` (byte string) | `SQL_BINARY` (SQL binary type) |
| -3 | — | `SQL_VARBINARY` |
| -4 | — | `SQL_LONGVARBINARY` |

`source_family` maps 1 and -8 to `SourceFamily::Character` and `target_family`
maps -2, -3, and -4 to `TargetFamily::Binary`. A bind of
`(ValueType, ParameterType) = (1, -2)` is `SQL_SUCCESS` at the known-type gates
(both identifiers pass `is_known_c_type`/`is_known_sql_type`), so the pair
proves both argument positions resolve independently; the contract below adds
that bind test. This mirrors the frozen value-overlap precedent in the parent
spec and the GUID sibling.

## Input value and descriptor semantics

- **C buffer layout.** `SQL_C_CHAR` is a `SQLCHAR *` (`unsigned char *`); one
  byte is one character in the active code page (`decode_ansi`, `CP_ACP`).
  `SQL_C_WCHAR` is a `SQLWCHAR *`; on the supported Windows target each
  16-bit unit is one UTF-16 code unit, read little-endian (`wchar_t *` is
  16-bit). The host decodes both sources to `InputValue::Text` in
  `read_input` (`parameter.rs:649`); `SQL_C_WCHAR` assembles the bytes into
  `u16` units and then `String::from_utf16_lossy` (`parameter.rs:694-702`).
- **Data length.** The host reads `StrLen_or_IndPtr` and uses it as the data
  length, never as something the conversion may exceed:
  - A null indicator pointer reads the value as NUL-terminated (`SQL_NTS`) for
    a character source (`parameter.rs:651-656`).
  - `SQL_NTS` scans `character_bytes` (`parameter.rs:791`) to the terminator and
    excludes it: one NUL byte for `SQL_C_CHAR`, one NUL `SQLWCHAR` (two zero
    bytes) for `SQL_C_WCHAR`. The terminator is not data and is not counted.
  - A non-negative explicit length is the byte count for both sources (host
    convention; the page calls `BufferLength` "in bytes", and the parent spec's
    character rule says "the length indicator is bytes for both"). For
    `SQL_C_WCHAR` the host reads that many bytes and chunks them into 16-bit
    units, so the unit count is `indicator / 2`; an incomplete trailing byte is
    not a unit.
  - `BufferLength` is not the conversion length and never truncates the value
    to the target column. The existing read guard is unchanged: an indicator
    longer than a positive `BufferLength` is `HY090` (`invalid_length`), and a
    negative `BufferLength` is the existing bind-time `HY090`.
- **Hex decode.** Let `D` be the number of C units the data length describes:
  bytes for `SQL_C_CHAR`, 16-bit units for `SQL_C_WCHAR`. The driver converts
  pairs of hexadecimal digits, so `N = floor(D / 2)` bytes are produced:
  - each pair is one byte: `"01"` -> `0x01`, `"FF"` -> `0xFF`; case is not
    significant (`0-9`, `A-F`, `a-f` are hex digits);
  - a trailing odd unit is not converted: with `D` odd, only the first
    `2 * floor(D / 2)` units are paired, and the last unit is neither converted
    nor validated;
  - `D = 0` and `D = 1` produce an empty binary value;
  - a NUL unit inside an explicit-length buffer is data, not a terminator, and
    is not a hex digit; a non-ASCII `SQL_C_CHAR` character or a non-ASCII
    `SQLWCHAR` unit is not a hex digit.
- **Truncation.** The produced byte count is `N = floor(D / 2)`. The reference
  tests `N <= ColumnSize` (n/a) and `N > ColumnSize` (`22001`). This is a hard
  column-byte-length test: `ColumnSize` 0 with non-empty data (`N > 0`) is
  `22001`, and the existing `binary_bytes_target` helper's `limit > 0` sentinel
  (`parameter.rs:1474-1486`, the `if limit > 0 && ...` on line 1479) must not
  carry into this row. `D = 0` or `D = 1` (`N = 0`) succeeds even at
  `ColumnSize` 0. `ColumnSize` is the tested length; `BufferLength` and the
  indicator are not the target column.
- **Invalid value.** A pair that contains any unit that is not a hexadecimal
  digit is `22018`. The odd trailing unit is not converted, so it is not
  validated (see decision (a)). An interior NUL unit and any non-ASCII unit are
  not hex digits, so they are `22018`.
- **NULL and default.** `SQL_NULL_DATA` is a NULL binary parameter with no
  buffer read (a null `ParameterValuePtr` is permitted); `SQL_DEFAULT_PARAM` is
  the existing `07S01`. A data-at-execution marker enters the existing
  streaming path; the assembled bytes are converted by the same rule.
- **Host value shape.** The wire value is `value::Kind::Binary(bytes)`: the
  produced bytes in order, with no proto change. The target's SQL type is
  carried separately as the app's `ParameterType`. The result-cell family check
  is not involved (this is a request parameter, not a result).
- **Current host state.** `pair_is_deferred` (`parameter.rs:300`) answers
  `HYC00` today for `SourceFamily::Character` with `TargetFamily::Binary` (or
  `Interval`). The follow-up removes `Binary` from that arm and adds the hex
  conversion; the success value is `value::Kind::Binary`, which the wire already
  carries. The mock and samples answer `HYC00` for a binary parameter value
  (`docs/deferred.md`), so success and truncation are host-local unit tests.

## Pair matrix and SQLSTATE precedence

The governing table is C to SQL: Character, selected by `ValueType` 1 or -8.
Exactly one family row applies per target: the binary family row.

| SQL target family | Reference test (verbatim, in table order) | Frozen host outcome |
| --- | --- | --- |
| `SQL_BINARY`/`SQL_VARBINARY`/`SQL_LONGVARBINARY` | `(Byte length of data) / 2 <= column byte length`: n/a; `(Byte length of data) / 2 > column byte length`: `22001`; Data value is not a hexadecimal value: `22018` | `floor(D/2) <= ColumnSize`: success with `floor(D/2)` bytes; `floor(D/2) > ColumnSize`: `22001`; a converted-pair non-hex unit: `22018` |
| `SQL_CHAR`/`SQL_WCHAR`/numeric/approximate/bit/date/time/timestamp | the character table's other rows | outside this slice; governed by the parent spec |
| `SQL_GUID` | not in the C to SQL: Character table | `07006` |
| Any unrecognized SQL identifier (this host defines no driver-specific SQL types) | not in the table | `HY004` at the bind gate (`is_known_sql_type`); out of scope for this conversion row |

Precedence, in order:

1. **Bind-time gates.** Unchanged from the parent spec: unknown C type `HY003`;
   an invalid or unrecognized SQL type `HY004` (this host defines no
   driver-specific SQL types); a null `StrLen_or_IndPtr` with a non-null value
   is accepted for every kind (character data is read NUL-terminated); both
   `ParameterValuePtr` and `StrLen_or_IndPtr` null is `HY009` unless the kind
   is `SQL_PARAM_OUTPUT`, which discards the output; negative `BufferLength`
   `HY090`; oversized `ColumnSize` or negative `DecimalDigits` `HY104`; invalid
   parameter kind `HY105`. A bind stores APD state and sends no frame.
2. **Indicator read.** The indicator is read before the family check. A
   data-at-execution marker enters the streaming path; `SQL_DEFAULT_PARAM` is
   `07S01` before the family check (`read_input`, `parameter.rs:669-673`); a
   negative indicator other than `SQL_NTS` is the existing `HY090`. The read
   uses the indicator (or the `SQL_NTS` scan) as the data length.
3. **Family check.** `Character -> Binary` is defined, so it is never `07006`.
   A target outside the character table is `07006`; the family check precedes
   the `SQL_NULL_DATA` value, so an undefined pair with `SQL_NULL_DATA` is
   `07006`. A defined pair the host defers is `HYC00`; today that is the
   character-to-binary pair itself and the character-to-interval pair.
4. **Length test (`22001`).** With the pair defined and not deferred, compute
   `N = floor(D/2)` and compare it with `ColumnSize`. This test precedes the hex
   validity test: the reference table lists the two length outcomes before the
   "not a hexadecimal value" outcome, and `N` is arithmetic on the unit count,
   independent of whether the units are valid digits. An over-length value is
   therefore `22001` even when it also contains a non-hex unit; at a sufficient
   `ColumnSize` the same value is `22018`. This is the host's frozen reading of
   the table order (the reference states the outcomes but not their precedence).
   `ColumnSize` 0 is a hard zero-byte column, not an "unlimited" sentinel.
5. **Hex validity (`22018`).** Only the units actually converted (the first
   `N` pairs) are validated. The odd trailing unit is dropped and not
   validated.
6. **Success.** The produced `N` bytes are `value::Kind::Binary`. A successful
   conversion sends one frame at execute; a rejected conversion sends none
   ("Data is sent to the data source only if SQL\_SUCCESS is returned").

## Conformance cases

Host-local SDK cases, not baseline captures. One row per case. Notation:
`D` = C-unit data length (bytes for `SQL_C_CHAR`, 16-bit units for
`SQL_C_WCHAR`); `CS/DD` = `SQLBindParameter` `ColumnSize`/`DecimalDigits`;
"Frame" says whether the mock must receive a request (a bind never sends one; a
rejected conversion sends none; a successful execute would send one, but the
mock answers `HYC00` for a binary parameter value, so the success rows are
host-local). Every case is a direct Rust unit test in `mod tests` of
`sdk/src/odbc/convert/parameter.rs`; the `ValueType` is 1 unless the row says
`SQL_C_WCHAR`. The first row is a bind-gate case in the
`sdk/src/odbc/ffi/statement.rs` tests, not a conversion case in `parameter.rs`.

| Case | ValueType | ParameterType | CS/DD | Value / indicator | Expected conversion | Frame |
| --- | --- | --- | --- | --- | --- | --- |
| `bind_parameter_character_binary_is_a_known_pair` | 1 | `SQL_BINARY` (-2) | 4/0 | `"01FF"` | bind `SQL_SUCCESS`; `ValueType` 3 is `HY003` | no (bind only) |
| `bind_parameter_character_hex_pairs_convert_to_binary` | 1 | `SQL_BINARY` | 2/0 | `"01FF"` | `Ok`; `Binary([0x01, 0xFF])` | host-local |
| `bind_parameter_character_hex_varbinary_and_longvarbinary` | 1 | `SQL_VARBINARY` (-3), `SQL_LONGVARBINARY` (-4) | 2/0 | `"01FF"` | `Ok`; the same two bytes for each target | host-local |
| `bind_parameter_character_hex_is_case_insensitive` | 1 | `SQL_BINARY` | 2/0 | `"01ff"`, `"01Ff"` | `Ok`; the same two bytes each | host-local |
| `bind_parameter_character_hex_drops_an_odd_trailing_unit` | 1 | `SQL_BINARY` | 2/0 | `"01FFA"` and `"01FFG"` | `Ok`; `Binary([0x01, 0xFF])`; the trailing unit is not converted or validated | host-local |
| `bind_parameter_character_hex_ignores_the_nts_terminator` | 1 | `SQL_BINARY` | 2/0 | `"01FF\0"`, indicator `SQL_NTS` | `Ok`; `Binary([0x01, 0xFF])` | host-local |
| `bind_parameter_character_hex_uses_the_explicit_length` | 1 | `SQL_BINARY` | 2/0 | `"01FFGG"`, indicator 4 | `Ok`; `Binary([0x01, 0xFF])`; the bytes past the indicator are not read | host-local |
| `bind_parameter_character_hex_empty_and_one_unit_are_empty_binary` | 1 | `SQL_BINARY` | 0/0 | `""` (indicator 0) and `"A"` (indicator 1) | `Ok`; `Binary([])` each | host-local |
| `bind_parameter_character_hex_column_size_is_a_hard_limit` | 1 | `SQL_BINARY` | 2/0 then 1/0 then 0/0 | `"01FF"` | 2: `Ok`; 1: `Err` `22001`; 0: `Err` `22001` | host-local |
| `bind_parameter_character_hex_non_hexadecimal_is_22018` | 1 | `SQL_BINARY` | 2/0 | `"0G"`, `"0\0"` (interior NUL, indicator 2) | `Err` `22018` each | host-local |
| `bind_parameter_character_hex_non_ascii_byte_is_22018` | 1 | `SQL_BINARY` | 2/0 | bytes `[b'0', 0xFF]`, indicator 2 | `Err` `22018`; pins the non-ASCII ANSI rule | host-local |
| `bind_parameter_character_hex_over_length_precedes_validity` | 1 | `SQL_BINARY` | 0/0 then 1/0 | `"0G"` | 0: `Err` `22001`; 1: `Err` `22018` | host-local |
| `bind_parameter_wide_hex_pairs_convert_like_ansi` | `SQL_C_WCHAR` (-8) | `SQL_VARBINARY` | 2/0 | wide `"01FF"` (4 units, 8 bytes, indicator 8) | `Ok`; `Binary([0x01, 0xFF])` | host-local |
| `bind_parameter_wide_hex_non_ascii_unit_is_22018` | `SQL_C_WCHAR` | `SQL_BINARY` | 2/0 | wide `"0\u{0100}"` (2 units, 4 bytes) | `Err` `22018` | host-local |
| `bind_parameter_character_hex_null_data_is_a_null_parameter` | 1 | `SQL_VARBINARY` | 2/0 | indicator `SQL_NULL_DATA`; null `ParameterValuePtr` | a NULL `Cell`; no buffer read | host-local |
| `bind_parameter_character_hex_default_param_is_07s01` | 1 | `SQL_BINARY` | 2/0 | indicator `SQL_DEFAULT_PARAM` | `Err` `07S01` | no |
| `bind_parameter_character_to_guid_is_07006` | 1 | `SQL_GUID` (-11) | 16/0 | `"01FF"` | `Err` `07006` (undefined pair) | no |
| `bind_parameter_character_to_interval_stays_deferred` | 1 | `SQL_INTERVAL_DAY` (103) | 10/0 | `"01FF"` | `Err` `HYC00` (defined, still deferred) | no |

The bind-time `07006`, `07S01`, and character-to-interval `HYC00` rows are
green today. Every character-to-binary conversion row is red today with
`HYC00` because `pair_is_deferred` defers the pair; they go green in the
follow-up. The non-ASCII ANSI case pins only that a non-ASCII unit is not a hex
digit; it does not pin a byte-count-versus-decoded-character-count divergence,
which is active-code-page dependent and out of scope.

## Expected outcomes

| Call | Return | SQLSTATE | Source |
| --- | --- | --- | --- |
| `SQLBindParameter(ValueType = 1 or -8, ParameterType = SQL_BINARY/VARBINARY/LONGVARBINARY)` | `SQL_SUCCESS` | — | both are known C types; the bind stores APD state and sends nothing |
| `SQLBindParameter(ValueType = 3)` | `SQL_ERROR` | `HY003` | outside the known C set |
| `SQLBindParameter(..., ParameterType = an identifier outside the known ODBC set)` | `SQL_ERROR` | `HY004` | bind gate (`is_known_sql_type`); this host defines no driver-specific SQL types, so the conversion never runs |
| `SQLBindParameter(..., StrLen_or_IndPtr = null, ParameterValuePtr != null)` | `SQL_SUCCESS` | — | the bind accepts a null indicator; character data is read NUL-terminated |
| `SQLBindParameter(..., ParameterValuePtr = null, StrLen_or_IndPtr = null, kind = input/input-output)` | `SQL_ERROR` | `HY009` | both-null input forms |
| `SQLBindParameter(..., ParameterValuePtr = null, StrLen_or_IndPtr = null, kind = SQL_PARAM_OUTPUT)` | `SQL_SUCCESS` | — | output is discarded |
| execute character data to a binary target, `floor(D/2) <= ColumnSize` | `SQL_SUCCESS` | — | length test n/a; `N` bytes converted |
| execute with `floor(D/2) > ColumnSize`, including `ColumnSize` 0 with `N > 0` | `SQL_ERROR` | `22001` | length test row; hard column-byte-length test |
| execute with a non-hex unit in a converted pair | `SQL_ERROR` | `22018` | "Data value is not a hexadecimal value" |
| execute with an odd trailing unit | `SQL_SUCCESS` | — | the trailing unit is not converted |
| execute with `D = 0` or `D = 1` | `SQL_SUCCESS`; empty binary | — | `N = 0`; `ColumnSize` may be 0 |
| execute with `SQL_NTS` | `SQL_SUCCESS` | — | NUL-terminated; the terminator is excluded |
| execute with a non-negative explicit length | `SQL_SUCCESS` | — | the indicator is the data length |
| execute with `SQL_NULL_DATA` | `SQL_SUCCESS`; NULL parameter | — | `StrLen_or_IndPtr` bullet; a null value pointer is permitted |
| execute with `SQL_DEFAULT_PARAM` | `SQL_ERROR` | `07S01` | existing frozen rule |
| execute `SQL_C_CHAR`/`SQL_C_WCHAR -> SQL_GUID` | `SQL_ERROR` | `07006` | target not in the C to SQL: Character table |
| execute `SQL_C_CHAR`/`SQL_C_WCHAR ->` an interval target | `SQL_ERROR` | `HYC00` | defined pair, still deferred by this slice |
| data-at-execution to a binary target | `SQL_NEED_DATA`; conversion at the final `SQLParamData` | same row outcomes | existing streaming path |

## Host-local unit-test contract

These are direct Rust unit tests, not replay scenarios. They go in the existing
`mod tests` of `sdk/src/odbc/convert/parameter.rs` (starts at line 2489). Cite
the real helpers: `character_binding` at 2806 hardcodes `SQL_C_CHAR`;
`byte_binding` at 3325 already takes a `value_type` and a mutable byte buffer;
`materialize_one` at 3347 materializes one binding; `kind_of` at 2505 extracts
the typed value. `materialize_one` panics on a NULL cell (it expects a typed
value), so the NULL test must call `parameter_values` and inspect the `Cell`
directly, as the GUID sibling does.

The follow-up needs a wide-source helper: either a
`character_binding_as(value_type, ...)` that `character_binding` delegates to,
or a `wide_character_binding` that sets `value_type = SQL_C_WCHAR` and a UTF-16
byte buffer whose indicator is in bytes. The integration helper
`Param::wide` (`test-harness/tests/statement_parameter_conversions.rs:106`)
already builds that buffer, but it is not in `parameter.rs`.

| Proposed test | Location | Input | Expected | State today |
| --- | --- | --- | --- | --- |
| `character_binary_is_a_known_pair` | `ffi/statement.rs` tests (bind gate) | bind `(SQL_C_CHAR, SQL_BINARY)`; then `(ValueType 3, SQL_BINARY)` | bind `SQL_SUCCESS`; `ValueType` 3 `HY003` | green (bind gate only) |
| `character_hex_pairs_convert_to_binary` | `parameter.rs` tests | `"01FF"`, `SQL_BINARY`, CS 4 | `Ok`; `Binary([0x01, 0xFF])` | red `HYC00` |
| `character_hex_varbinary_and_longvarbinary_share_the_row` | `parameter.rs` tests | `"01FF"`, `SQL_VARBINARY`/`SQL_LONGVARBINARY`, CS 2 | `Ok`; the same two bytes | red `HYC00` |
| `character_hex_pairs_accept_lowercase` | `parameter.rs` tests | `"01ff"`, CS 2 | `Ok`; `Binary([0x01, 0xFF])` | red `HYC00` |
| `character_hex_pairs_drop_an_odd_trailing_unit` | `parameter.rs` tests | `"01FFA"` and `"01FFG"`, CS 2 | `Ok`; two bytes each | red `HYC00` |
| `character_hex_pairs_ignore_the_nts_terminator` | `parameter.rs` tests | `"01FF\0"`, indicator `SQL_NTS`, CS 2 | `Ok`; two bytes | red `HYC00` |
| `character_hex_pairs_use_the_explicit_length` | `parameter.rs` tests | `"01FFGG"`, indicator 4, CS 2 | `Ok`; two bytes | red `HYC00` |
| `character_hex_empty_and_one_unit_are_empty_binary` | `parameter.rs` tests | `""` (0) and `"A"` (1), CS 0 | `Ok`; `Binary([])` | red `HYC00` |
| `character_hex_column_size_is_a_hard_limit` | `parameter.rs` tests | `"01FF"`, CS 2 then 1 then 0 | `Ok`; `22001`; `22001` | red `HYC00` |
| `character_hex_non_hexadecimal_is_22018` | `parameter.rs` tests | `"0G"`, CS 2; `"0\0"`, indicator 2, CS 2 | `Err` `22018` | red `HYC00` |
| `character_hex_non_ascii_byte_is_22018` | `parameter.rs` tests | bytes `[b'0', 0xFF]`, indicator 2, CS 2 | `Err` `22018`; pins the non-ASCII ANSI rule | red `HYC00` |
| `character_hex_over_length_precedes_validity` | `parameter.rs` tests | `"0G"`, CS 0 then 1 | `22001`; `22018` | red `HYC00` |
| `wide_character_hex_pairs_convert_like_ansi` | `parameter.rs` tests (wide helper) | wide `"01FF"`, indicator 8, `SQL_VARBINARY`, CS 2 | `Ok`; two bytes | red `HYC00` |
| `wide_character_hex_non_ascii_unit_is_22018` | `parameter.rs` tests (wide helper) | wide `"0\u{0100}"`, indicator 4, CS 2 | `Err` `22018` | red `HYC00` |
| `character_hex_null_data_is_a_null_parameter` | `parameter.rs` tests | indicator `SQL_NULL_DATA`, null value pointer | `parameter_values` yields a `Cell` with `null == true`; no `kind_of` | red `HYC00` |
| `character_hex_default_param_is_07s01` | `parameter.rs` tests | indicator `SQL_DEFAULT_PARAM` | `Err` `07S01` | green |
| `character_hex_target_guid_is_07006` | `parameter.rs` tests | `SQL_GUID`, `"01FF"` | `Err` `07006` | green |
| `character_interval_target_stays_deferred` | `parameter.rs` tests | `SQL_INTERVAL_DAY`, `"01FF"` | `Err` `HYC00` | green |

The existing tests the follow-up must update:

- `undefined_and_deferred_pairs_follow_the_family_check` (`parameter.rs:3869`)
  asserts `SQL_C_CHAR -> SQL_BINARY` is `HYC00` at lines 3886-3890; the
  follow-up removes or changes that assertion. Its character-to-interval
  assertion (lines 3892-3899) stays `HYC00`.
- `bind_parameter_deferred_sources_are_hyc00`
  (`test-harness/tests/statement_parameter_conversions.rs:1923`) asserts
  `SQL_C_CHAR -> SQL_BINARY` is `HYC00` at lines 1952-1965; the follow-up
  removes or changes that block. The numeric and GUID blocks in the same test
  stay.
- The parent-spec rows `bind_parameter_input_character_binary_deferred`
  (`sql-bind-parameter.md:1167`) and the line "character sources to the binary
  and interval SQL targets" (`:1087`) stay as written until the follow-up
  lands; this spec is the contract for the binary half and does not edit the
  parent.

The bind-level gates are already covered by existing `ffi/statement.rs` tests
(for example `bind_parameter_validates_column_size_only_for_mapped_types`,
`bind_parameter_validates_decimal_digits_only_for_mapped_types`,
`bind_parameter_accepts_a_null_indicator_with_a_non_null_value`, and
`bind_parameter_rejects_a_null_value_and_indicator_except_output`) and need no
new test.

## Replay plan

- **DriverApi methods needed:** none new. These are host-local unit tests in
  `sdk/src/odbc/convert/parameter.rs`. No entrypoint, wire message, wide form,
  or mock change is part of this fixture or the follow-up's binary conversion.
- **Replay test location and scenario filter:** `mod tests` of
  `sdk/src/odbc/convert/parameter.rs`, extended with the wide-source helper.
  There is no `--replay` filter, no `ScenarioDefinition`, and no
  `REQUIRED_SCENARIOS` entry.
- **`PENDING_REPLAY` entries this spec adds or removes:** none. This fixture
  adds no function-baseline scenario, so it changes neither the golden list nor
  the `PENDING_REPLAY` table and changes no baseline JSON.
- **Classification:** no `ScenarioDefinition` exists for this contract, so
  there is no `replay`/`portability` value to classify; every case is a
  host-local SDK case.
- **Per-case outcome:** green today: the `character_binary_is_a_known_pair`
  bind case, the `07006` case, the `07S01` case, and the
  character-to-interval `HYC00` case. Red today with
  `HYC00` and green in the follow-up: every character-to-binary conversion
  case, including the wide, NULL, truncation, and validity rows.
- **Assertions:** a successful conversion asserts `Ok` and the exact
  `value::Kind::Binary` bytes through `materialize_one`; a rejected
  conversion asserts `Err` and the expected `sql_state`; the NULL case asserts
  the `Cell` from `parameter_values` has `null == true` with no value.
- **Mock observability:** none. The mock and samples answer `HYC00` for a
  binary parameter value (`docs/deferred.md`), so an execute-against-mock
  success case would observe the backend's `HYC00`, not the host conversion.
  All conversion rows are therefore host-local.
- **Validation:** after the follow-up,
  `cargo test -q -p flex-odbc --lib -- --test-threads=1` (PowerShell). This
  fixture changes no code, so it runs no test.

## Resolved decisions

- **(a) The hex pair rule is floor(pair count), and the odd trailing unit is
  neither converted nor validated.** The page says "each two bytes of character
  data are converted to a single byte" and "The driver always converts pairs of
  hexadecimal digits to individual bytes and ignores the null-termination byte.
  Because of this, if the length of the character string is odd, the last byte
  of the string ... is not converted." `N = floor(D / 2)`. The explicit "not
  converted" sentence makes the trailing unit outside the converted value, so
  it is not a validity input either: `"01G"` succeeds with `[0x01]`. The
  alternative reading (validate the whole string) would contradict "is not
  converted"; it is recorded here, not left open.
- **(b) The pair is one C unit pair for the wide source; the indicator is a
  byte count for both sources.** The page's "Byte length of data" and "each two
  bytes of character data" wording is written for SQL data and the ANSI C
  source. The C Data Types table defines `SQL_C_WCHAR` as `SQLWCHAR *`, whose
  unit is a 16-bit UTF-16 code unit on the supported Windows target; one unit
  holds one hexadecimal digit, so a pair is two units. Reading the "byte
  length" literally for a wide source (two bytes per unit) would count `2 * D`
  bytes and produce `D` bytes, twice the correct `floor(D / 2)`, contradicting
  the page's own "pairs of hexadecimal digits" wording and its `"01"` -> one
  byte example. The indicator is a byte count for
  both sources (the SQLBindParameter page calls `BufferLength` "in bytes", the
  parent spec's character rule says "the length indicator is bytes for both",
  and `character_bytes` reads it that way); for `SQL_C_WCHAR` the unit count is
  `indicator / 2`. A valid hexadecimal value is ASCII, so the decoded character
  count equals the unit count on every success path; the frozen unit count
  governs the length test. This is the frozen derivation, not an open question.
- **(c) `ColumnSize` is a hard column-byte-length test with no `limit > 0`
  sentinel.** The reference row's first two outcomes are `N <= ColumnSize`
  (n/a) and `N > ColumnSize` (`22001`). A specified `ColumnSize` of 0 with
  non-empty data is `22001`. The existing `binary_bytes_target` helper's
  `limit > 0` guard treats 0 as "no limit"; that sentinel is correct for the
  binary C source's row and must not carry into this character row. `D = 0` or
  `D = 1` gives `N = 0` and succeeds at any `ColumnSize`, including 0.
- **(d) `22001` precedes `22018`.** The reference table lists the two length
  outcomes before "Data value is not a hexadecimal value". `N` is arithmetic on
  the unit count and does not require valid digits, so the length test can run
  first. A value that is both over-length and non-hex is `22001`; the same
  value at a sufficient `ColumnSize` is `22018`. The reference states the
  outcomes but not their precedence; this is the host's frozen table-order
  reading, stated so the coder does not have to choose.
- **(e) Hex case is not significant; any non-hex unit fails.** `0-9`, `A-F`,
  and `a-f` are hexadecimal digits. An interior NUL unit, a non-ASCII
  `SQL_C_CHAR` character, and a non-ASCII `SQLWCHAR` unit are not hexadecimal
  digits and are `22018`. Uppercase and lowercase produce the same bytes.
- **(f) The family check precedes the NULL value, and the indicator precedes
  the family check.** `read_input` reads `SQL_NULL_DATA` (returning no C value)
  and `SQL_DEFAULT_PARAM`/data-at-execution before `check_pair`; `convert`
  still runs `check_pair` before returning a NULL `Cell`, so an undefined pair
  with `SQL_NULL_DATA` is `07006` and a deferred pair with `SQL_NULL_DATA` is
  `HYC00` today. A defined, non-deferred pair with `SQL_NULL_DATA` is a NULL
  parameter with no buffer read. This is the existing host order and the
  parent spec's rule.
- **(g) `SQL_DEFAULT_PARAM` and data-at-execution are unchanged.**
  `SQL_DEFAULT_PARAM` is `07S01` before the family check. A data-at-execution
  marker enters the streaming path; the assembled bytes are converted by the
  same hex rule, and the family check at the final `SQLParamData` still answers
  `07006` for an undefined pair and `HYC00` for a defined pair the slice
  defers. Character-to-binary is defined, so today that final check is `HYC00`.
- **(h) Success is `value::Kind::Binary`; no proto change.** The produced bytes
  are the request parameter's value, and the target SQL type travels as the
  app's `ParameterType`. The result-cell family check is not involved. The mock
  and samples answer `HYC00` for a binary parameter value, so success and
  truncation are host-local unit tests; no mock or sample change belongs to
  this fixture.
- **(i) `BufferLength` is not the conversion length.** The conversion length is
  the indicator (or the `SQL_NTS` scan). The existing read guard (an indicator
  longer than a positive `BufferLength` is `HY090`) and the bind-time negative
  `BufferLength` `HY090` are unchanged and are not conversion states. The
  target's length test uses `ColumnSize`, never `BufferLength`.

## Conflicts / pending

- **No SQL Server capture.** The capture tool never executes parameterized
  statements, so no capture exists or is wanted; the Microsoft reference is
  the sole oracle. This fixture adds no scenario, no baseline, and no
  `REQUIRED_SCENARIOS` or `PENDING_REPLAY` entry.
- **Mock and sample binary parameter values.** `docs/deferred.md` records that
  the mock and samples answer `HYC00` for a binary parameter value. The
  conversion is therefore proven by host-local unit tests, not an
  execute-against-mock case. A mock/sample change to carry `value::Kind::Binary`
  is a separate task and is out of scope here.
- **The "byte length of data" wording for a wide source (recorded, not open).**
  The page's length term is written for SQL data; the wide source's pairing and
  width are resolved in decision (b). This is recorded so the reviewer sees the
  derivation, not left as an open question.
- **The parent spec's deferred rows (recorded, not open).** The rows
  `bind_parameter_input_character_binary_deferred` and "character sources to
  the binary and interval SQL targets" stay as written until the follow-up
  lands. This spec does not edit the parent; it freezes the binary half so the
  follow-up can implement it.
- **The existing `HYC00` assertions (recorded, not open).** The two tests named
  in "Host-local unit-test contract" currently assert the deferral. The
  follow-up updates them; this fixture changes no test code.
