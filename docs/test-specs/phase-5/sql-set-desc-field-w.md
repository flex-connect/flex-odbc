# SQLSetDescFieldW (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- ANSI prerequisite and field model: `docs/test-specs/phase-5/sql-set-desc-field.md`
- Wide read counterpart: `docs/test-specs/phase-5/sql-get-desc-field-w.md`

## Reference digest
Verbatim from the page above (fetched once; do not refetch this session). The
page documents **SQLSetDescField**; it names no `SQLSetDescFieldW` form and
contains no "Unicode" or even-`BufferLength` sentence. The wide entrypoint has
the same prototype and the same field model, with a UTF-16LE character
`ValuePtr`; `BufferLength` is a byte count (see *BufferLength* below, and the
units conflict).

### Syntax

```cpp
SQLRETURN SQLSetDescField(  
     SQLHDESC      DescriptorHandle,  
     SQLSMALLINT   RecNumber,  
     SQLSMALLINT   FieldIdentifier,  
     SQLPOINTER    ValuePtr,  
     SQLINTEGER    BufferLength);  
```

### Argument rules

*DescriptorHandle* [Input] Descriptor handle.

*RecNumber* [Input] Indicates the descriptor record containing the field that the application seeks to set. Descriptor records are numbered from 0, with record number 0 being the bookmark record. The *RecNumber* argument is ignored for header fields.

*FieldIdentifier* [Input] Indicates the field of the descriptor whose value is to be set. For more information, see "*FieldIdentifier* Argument" in the "Comments" section.

*ValuePtr* [Input] Pointer to a buffer containing the descriptor information, or an integer value. The data type depends on the value of *FieldIdentifier*. If *ValuePtr* is an integer value, it may be considered as 8 bytes (SQLLEN), 4 bytes (SQLINTEGER) or 2 bytes (SQLSMALLINT), depending on the value of the *FieldIdentifier* argument.

*BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and *ValuePtr* points to a character string or a binary buffer, this argument should be the length of \**ValuePtr*. For character string data, this argument should contain the number of bytes in the string.

If *FieldIdentifier* is an ODBC-defined field and *ValuePtr* is an integer, *BufferLength* is ignored.

If *FieldIdentifier* is a driver-defined field, the application indicates the nature of the field to the Driver Manager by setting the *BufferLength* argument. *BufferLength* can have the following values:

- If *ValuePtr* is a pointer to a character string, then *BufferLength* is the length of the string or SQL\_NTS.
- If *ValuePtr* is a pointer to a binary buffer, then the application places the result of the SQL\_LEN\_BINARY\_ATTR(*length*) macro in *BufferLength*. This places a negative value in *BufferLength*.
- If *ValuePtr* is a pointer to a value other than a character string or a binary string, then *BufferLength* should have the value SQL\_IS\_POINTER.
- If *ValuePtr* contains a fixed-length value, then *BufferLength* is either SQL\_IS\_INTEGER, SQL\_IS\_UINTEGER, SQL\_IS\_SMALLINT, or SQL\_IS\_USMALLINT, as appropriate.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLSetDescField** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DESC and a *Handle* of *DescriptorHandle*. The following table lists the SQLSTATE values commonly returned by **SQLSetDescField** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | The driver did not support the value specified in *\*ValuePtr* (if *ValuePtr* was a pointer) or the value in *ValuePtr* (if *ValuePtr* was an integer value), or *\*ValuePtr* was invalid because of implementation working conditions, so the driver substituted a similar value. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07009 | Invalid descriptor index | The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument referred to an IPD handle. The *RecNumber* argument was less than 0, and the *DescriptorHandle* argument referred to an ARD or an APD. The *RecNumber* argument was greater than the maximum number of columns or parameters that the data source can support, and the *DescriptorHandle* argument referred to an APD or ARD. (DM) The *FieldIdentifier* argument was SQL\_DESC\_COUNT, and *\*ValuePtr* argument was less than 0. The *RecNumber* argument was equal to 0, and the *DescriptorHandle* argument referred to an implicitly allocated APD. (This error does not occur with an explicitly allocated application descriptor, because it is not known whether an explicitly allocated application descriptor is an APD or ARD until execute time.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 22001 | String data, right truncated | The *FieldIdentifier* argument was SQL\_DESC\_NAME, and the *BufferLength* argument was a value larger than SQL\_MAX\_IDENTIFIER\_LEN. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) The *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* with which the *DescriptorHandle* was associated and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLSetDescField** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *DescriptorHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY016 | Cannot modify an implementation row descriptor | The *DescriptorHandle* argument was associated with an IRD, and the *FieldIdentifier* argument was not SQL\_DESC\_ARRAY\_STATUS\_PTR or SQL\_DESC\_ROWS\_PROCESSED\_PTR. |
| HY021 | Inconsistent descriptor information | The SQL\_DESC\_TYPE and SQL\_DESC\_DATETIME\_INTERVAL\_CODE fields do not form a valid ODBC SQL type or a valid driver-specific SQL type (for IPDs) or a valid ODBC C type (for APDs or ARDs). Descriptor information checked during a consistency check was not consistent. (See "Consistency Check" in **SQLSetDescRec**.) |
| HY090 | Invalid string or buffer length | (DM) *\*ValuePtr* is a character string, and *BufferLength* was less than zero but was not equal to SQL\_NTS. (DM) The driver was an ODBC 2\*.x\* driver, the descriptor was an ARD, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY091 | Invalid descriptor field identifier | The value specified for the *FieldIdentifier* argument was not an ODBC-defined field and was not an implementation-defined value. The *FieldIdentifier* argument was invalid for the *DescriptorHandle* argument. The *FieldIdentifier* argument was a read-only, ODBC-defined field. |
| HY092 | Invalid attribute/option identifier | The value in *\*ValuePtr* was not valid for the *FieldIdentifier* argument. The *FieldIdentifier* argument was SQL\_DESC\_UNNAMED, and *ValuePtr* was SQL\_NAMED. |
| HY105 | Invalid parameter type | (DM) The value specified for the SQL\_DESC\_PARAMETER\_TYPE field was invalid. (For more information, see the "*InputOutputType* Argument" section in **SQLBindParameter**.) |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [What's New in ODBC 3.8](../what-s-new-in-odbc-3-8). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *DescriptorHandle* does not support the function. |

### Field R/W tables

Header fields:

| Header field name | Type | R/W | Default |
| --- | --- | --- | --- |
| SQL\_DESC\_ALLOC\_TYPE | SQLSMALLINT | ARD: R APD: R IRD: R IPD: R | ARD: SQL\_DESC\_ALLOC\_AUTO for implicit or SQL\_DESC\_ALLOC\_USER for explicit APD: SQL\_DESC\_ALLOC\_AUTO for implicit or SQL\_DESC\_ALLOC\_USER for explicit IRD: SQL\_DESC\_ALLOC\_AUTO IPD: SQL\_DESC\_ALLOC\_AUTO |
| SQL\_DESC\_ARRAY\_SIZE | SQLULEN | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD:[1] APD:[1] IRD: Unused IPD: Unused |
| SQL\_DESC\_ARRAY\_STATUS\_PTR | SQLUSMALLINT\* | ARD: R/W APD: R/W IRD: R/W IPD: R/W | ARD: Null ptr APD: Null ptr IRD: Null ptr IPD: Null ptr |
| SQL\_DESC\_BIND\_OFFSET\_PTR | SQLLEN\* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL\_DESC\_BIND\_TYPE | SQLINTEGER | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: SQL\_BIND\_BY\_COLUMN APD: SQL\_BIND\_BY\_COLUMN IRD: Unused IPD: Unused |
| SQL\_DESC\_COUNT | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: 0 APD: 0 IRD: D IPD: 0 |
| SQL\_DESC\_ROWS\_PROCESSED\_PTR | SQLULEN\* | ARD: Unused APD: Unused IRD: R/W IPD: R/W | ARD: Unused APD: Unused IRD: Null ptr IPD: Null ptr |

[1] These fields are defined only when the IPD is automatically populated by the driver. If not, they are undefined. If an application attempts to set these fields, SQLSTATE HY091 (Invalid descriptor field identifier) will be returned.

Record fields:

| Record field name | Type | R/W | Default |
| --- | --- | --- | --- |
| SQL\_DESC\_AUTO\_UNIQUE\_VALUE | SQLINTEGER | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_BASE\_COLUMN\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_BASE\_TABLE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_CASE\_SENSITIVE | SQLINTEGER | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_CATALOG\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_CONCISE\_TYPE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: SQL\_C\_ DEFAULT APD: SQL\_C\_ DEFAULT IRD: D IPD: ND |
| SQL\_DESC\_DATA\_PTR | SQLPOINTER | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused[2] |
| SQL\_DESC\_DATETIME\_INTERVAL\_CODE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION | SQLINTEGER | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_DISPLAY\_SIZE | SQLLEN | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_FIXED\_PREC\_SCALE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_INDICATOR\_PTR | SQLLEN \* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL\_DESC\_LABEL | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_LENGTH | SQLULEN | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_LITERAL\_PREFIX | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_LITERAL\_SUFFIX | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_LOCAL\_TYPE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_NULLABLE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_NUM\_PREC\_RADIX | SQLINTEGER | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_OCTET\_LENGTH | SQLLEN | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_OCTET\_LENGTH\_PTR | SQLLEN \* | ARD: R/W APD: R/W IRD: Unused IPD: Unused | ARD: Null ptr APD: Null ptr IRD: Unused IPD: Unused |
| SQL\_DESC\_PARAMETER\_TYPE | SQLSMALLINT | ARD: Unused APD: Unused IRD: Unused IPD: R/W | ARD: Unused APD: Unused IRD: Unused IPD: D=SQL\_PARAM\_INPUT |
| SQL\_DESC\_PRECISION | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_ROWVER | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: ND IPD: ND |
| SQL\_DESC\_SCALE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_SCHEMA\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_SEARCHABLE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_TABLE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |
| SQL\_DESC\_TYPE | SQLSMALLINT | ARD: R/W APD: R/W IRD: R IPD: R/W | ARD: SQL\_C\_DEFAULT APD: SQL\_C\_DEFAULT IRD: D IPD: ND |
| SQL\_DESC\_TYPE\_NAME | SQLCHAR \* | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_UNNAMED | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R/W | ARD: ND APD: ND IRD: D IPD: ND |
| SQL\_DESC\_UNSIGNED | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: R | ARD: Unused APD: Unused IRD: D IPD: D[1] |
| SQL\_DESC\_UPDATABLE | SQLSMALLINT | ARD: Unused APD: Unused IRD: R IPD: Unused | ARD: Unused APD: Unused IRD: D IPD: Unused |

[1] These fields are defined only when the IPD is automatically populated by the driver. If not, they are undefined. If an application attempts to set these fields, SQLSTATE HY091 (Invalid descriptor field identifier) will be returned.

[2] The SQL\_DESC\_DATA\_PTR field in the IPD can be set to force a consistency check. In a subsequent call to **SQLGetDescField** or **SQLGetDescRec**, the driver is not required to return the value that SQL\_DESC\_DATA\_PTR was set to.

### Exercised character-field rules (verbatim)

**SQL\_DESC\_NAME [Implementation descriptors]** This SQLCHAR \* record field in a row descriptor contains the column alias, if it applies. If the column alias does not apply, the column name is returned. In either case, the driver sets the SQL\_DESC\_UNNAMED field to SQL\_NAMED when it sets the SQL\_DESC\_NAME field. If there is no column name or a column alias, the driver returns an empty string in the SQL\_DESC\_NAME field and sets the SQL\_DESC\_UNNAMED field to SQL\_UNNAMED.

An application can set the SQL\_DESC\_NAME field of an IPD to a parameter name or alias to specify stored procedure parameters by name. (For more information, see [Binding Parameters by Name (Named Parameters)](../develop-app/binding-parameters-by-name-named-parameters).) The SQL\_DESC\_NAME field of an IRD is a read-only field; SQLSTATE HY091 (Invalid descriptor field identifier) will be returned if an application attempts to set it.

In IPDs, this field is undefined if the driver does not support named parameters. If the driver supports named parameters and is capable of describing parameters, the parameter name is returned in this field.

**SQL\_DESC\_OCTET\_LENGTH [All]** This SQLLEN record field contains the length, in bytes, of a character string or binary data type. For fixed-length character or binary types, this is the actual length in bytes. For variable-length character or binary types, this is the maximum length in bytes. This value always excludes space for the null-termination character for implementation descriptors and always includes space for the null-termination character for application descriptors. For application data, this field contains the size of the buffer. For APDs, this field is defined only for output or input/output parameters.

**SQL\_DESC\_OCTET\_LENGTH\_PTR [Application descriptors]** This SQLLEN \* record field points to a variable that will contain the total length in bytes of a dynamic argument (for parameter descriptors) or of a bound column value (for row descriptors).

## Host notes from the captures

- The wide entrypoint shares the ANSI descriptor field model: an integer field's
  value is in `ValuePtr` itself, a pointer field's address is in `ValuePtr`, and
  `BufferLength` is ignored for both. The wide capture of the explicit
  descriptor round-trips and the APD `CONCISE_TYPE` write confirm it.
- For a character field `BufferLength` is a UTF-16LE **byte** count, exactly as
  the page's "number of bytes in the string" says. The page defines no even
  rule for this entrypoint; the host accepts an odd byte count and floors it to
  whole UTF-16 units, matching `SQLGetDescFieldW`'s odd-`BufferLength` decision
  (conflict 2).
- IPD `SQL_DESC_NAME` is the only writable character field. SQLSRV32 rejects it
  with `HY092` for every length (conflict 1), so the character success cases are
  uncapturable; the host follows the reference and stores the field.
- The wide entrypoint shares the record set path with the ANSI one, so the
  phase-5 writable numeric record fields in `sql-set-desc-field.md`
  (PRECISION, SCALE, LENGTH, DATETIME_INTERVAL_CODE, NUM_PREC_RADIX, plus the
  IPD-only PARAMETER_TYPE/UNNAMED) are writable through `SQLSetDescFieldW` too.
  `SQL_DESC_DATETIME_INTERVAL_PRECISION` is deferred and excluded. No new W
  scenario is added; the ANSI scenarios exercise the value path, and the
  W-specific difference is argument width.
- A negative `BufferLength` other than `SQL_NTS` surfaces `HY090` through the
  descriptor handle (conflict 3).

## Scenarios
- `set_desc_field_w_ipd_name_bmp_accent` - wide IPD NAME with a BMP accent, BufferLength the 8 UTF-16LE content bytes: SQLSRV32 HY092 (host stores).
- `set_desc_field_w_ipd_name_surrogate_pair` - wide IPD NAME with an astral surrogate pair, BufferLength 16 bytes including the terminator: SQLSRV32 HY092 (host stores).
- `set_desc_field_w_ipd_name_nts` - wide IPD NAME with SQL_NTS: SQLSRV32 HY092 (host accepts).
- `set_desc_field_w_negative_character_buffer_length` - BufferLength -1 (not SQL_NTS) on a wide character field is HY090.
- `set_desc_field_w_odd_character_buffer_length` - odd BufferLength 7 on a wide character field: SQLSRV32 HY092 (host accepts and floors to units).
- `set_desc_field_w_character_buffer_length_includes_terminator` - BufferLength counts the two-byte NUL terminator for "ab": SQLSRV32 HY092 (host counts bytes).
- `set_desc_field_w_explicit_header_round_trip` - header COUNT, ARRAY_SIZE, BIND_TYPE, ARRAY_STATUS_PTR, and BIND_OFFSET_PTR written through the wide entrypoint read back, and the pointer headers reset to null.
- `set_desc_field_w_explicit_record_round_trip` - record 1 CONCISE_TYPE and OCTET_LENGTH plus the DATA/INDICATOR/OCTET_LENGTH pointers written through the wide entrypoint read back; CONCISE_TYPE also sets TYPE.
- `set_desc_field_w_numeric_ignores_buffer_length` - an APD integer field written with BufferLength -1 succeeds and reads back as SQL_C_SLONG (-16).
- `set_desc_field_w_negative_rec_number` - RecNumber -1 on an explicit-descriptor record field is 07009.
- `set_desc_field_w_read_only_alloc_type` - SQL_DESC_ALLOC_TYPE is read-only: HY091.
- `set_desc_field_w_ird_read_only` - setting CONCISE_TYPE on the IRD is HY016.
- `set_desc_field_w_invalid_handle` - a null descriptor handle is SQL_INVALID_HANDLE (Driver Manager; reference-only).

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}`, `{"set": bool}`, `{"text": "...", "stringLength": n}`, `{"handle": "non-null"|"null"}`. A step with `match` `["return"]` asserts only the return code; error steps add `sql_state`; get steps add `result`.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `set_desc_field_w_ipd_name_bmp_accent`: SET IPD rec 1 NAME "café", BufferLength 8 | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_w_ipd_name_surrogate_pair`: SET IPD rec 1 NAME "par😀am", BufferLength 16 | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_w_ipd_name_nts`: SET IPD rec 1 NAME "param", BufferLength SQL_NTS | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_w_negative_character_buffer_length`: SET IPD rec 1 NAME "param", BufferLength -1 | SQL_ERROR | HY090 | return, sql_state |
| `set_desc_field_w_odd_character_buffer_length`: SET IPD rec 1 NAME "param", BufferLength 7 | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_w_character_buffer_length_includes_terminator`: SET IPD rec 1 NAME "ab", BufferLength 6 | SQL_ERROR | HY092 | return, sql_state |
| `set_desc_field_w_explicit_header_round_trip`: SET COUNT 3, ARRAY_SIZE 4, BIND_TYPE 0, ARRAY_STATUS_PTR buffer, BIND_OFFSET_PTR buffer | SQL_SUCCESS | - | return (x5) |
| `set_desc_field_w_explicit_header_round_trip`: GET COUNT, ARRAY_SIZE, BIND_TYPE | SQL_SUCCESS | - | return, result; 3, 4, 0 |
| `set_desc_field_w_explicit_header_round_trip`: GET ARRAY_STATUS_PTR, BIND_OFFSET_PTR | SQL_SUCCESS | - | return, result; set true (x2) |
| `set_desc_field_w_explicit_header_round_trip`: SET ARRAY_STATUS_PTR null, BIND_OFFSET_PTR null; GET both | SQL_SUCCESS | - | return; SET return; GET set false (x2) |
| `set_desc_field_w_explicit_record_round_trip`: SET CONCISE_TYPE 1, OCTET_LENGTH 32, DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS | - | return (x5) |
| `set_desc_field_w_explicit_record_round_trip`: GET CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 1, 32 |
| `set_desc_field_w_explicit_record_round_trip`: GET DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS | - | return, result; set true (x3) |
| `set_desc_field_w_numeric_ignores_buffer_length`: SET APD rec 1 CONCISE_TYPE -16, BufferLength -1; GET it | SQL_SUCCESS | - | return (SET, BufferLength -1); return, result -16 |
| `set_desc_field_w_negative_rec_number`: SET record -1 CONCISE_TYPE 1 | SQL_ERROR | 07009 | return, sql_state |
| `set_desc_field_w_read_only_alloc_type`: SET header ALLOC_TYPE 1 | SQL_ERROR | HY091 | return, sql_state |
| `set_desc_field_w_ird_read_only`: SET IRD record 1 CONCISE_TYPE 1 | SQL_ERROR | HY016 | return, sql_state |
| `set_desc_field_w_invalid_handle`: SET on a null descriptor handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |

Setup (non-asserted) steps: allocate ENV/DBC/STM; connect; SQLAllocHandle(DESC); the owning statement's `SQLGetStmtAttr` descriptor-handle reads; `SQLExecDirect`. Setup return codes are skipped by `step_matches`.

## Replay plan
- `DriverApi` methods needed in `test-harness/src/lib.rs` (matching the capture helpers in `ScenarioContext.cs`):
  - `set_desc_field_numeric_w(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, value: SQLLEN, buffer_length: SQLINTEGER) -> SQLRETURN` - passes `value` in `ValuePtr` and the recorded `buffer_length`.
  - `set_desc_field_pointer_w(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, value: Option<SQLPOINTER>) -> SQLRETURN` - `None` passes a null `ValuePtr`.
  - `set_desc_field_character_w(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, text: &[u16], buffer_length: SQLINTEGER) -> SQLRETURN` - UTF-16LE text with its NUL unit; `buffer_length` is the recorded byte count (including or excluding the terminator as captured).
  - Implement the same methods on both `DriverApi` impls (library and DLL) with the matching `SQLSetDescFieldW` FFI call.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - `SQLSetDescFieldW` is already in `KNOWN_CALLS` (added by the fixture commit so the catalog validates); add it to `SUPPORTED_CALLS` when the methods land.
  - The `SQLSetDescFieldW` arm dispatches by the captured argument shape exactly like the `SQLSetDescField` arm: an integer step (`value` number) -> `set_desc_field_numeric_w`; a pointer step (`value` of `"buffer"`/`"null"`) -> `set_desc_field_pointer_w`; a character step (`text` and `bufferLength`) -> `set_desc_field_character_w` after UTF-16LE encoding. Map `args.field` through the existing `SQL_DESC_*` symbol table. Read diagnostics from `SQL_HANDLE_DESC` on the descriptor handle.
  - Read-back steps use the existing `SQLGetDescFieldW` arm, which is already supported.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -q -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds: five explicit entries, `set_desc_field_w_ipd_name_bmp_accent`, `set_desc_field_w_ipd_name_surrogate_pair`, `set_desc_field_w_ipd_name_nts`, `set_desc_field_w_odd_character_buffer_length`, and `set_desc_field_w_character_buffer_length_includes_terminator`. Each reason records the SQL Server capture as a documented deviation from the ODBC 3.5 reference (conflict 1): SQLSRV32 rejects IPD `SQL_DESC_NAME` with `HY092`, while the host follows the reference and accepts/stores the R/W field. No golden entries are added by this fixture commit.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome:
  - auto-pending now on the unmapped `SQLSetDescFieldW`; green target (then in the golden array) once mapped (7): `set_desc_field_w_negative_character_buffer_length`, `set_desc_field_w_explicit_header_round_trip`, `set_desc_field_w_explicit_record_round_trip`, `set_desc_field_w_numeric_ignores_buffer_length`, `set_desc_field_w_negative_rec_number`, `set_desc_field_w_read_only_alloc_type`, `set_desc_field_w_ird_read_only`.
  - explicit `PENDING_REPLAY` (5): the five IPD `SQL_DESC_NAME` character scenarios above. They stay red after the arm lands; do not add them to the golden array.
  - never replayed (`portability: dm`, reference-only): `set_desc_field_w_invalid_handle`.

## Conflicts / pending
The user decision of 2026-12-06 for `SQLSetDescField` (follow the reference for the IPD `SQL_DESC_NAME` conflict) is inherited; the SQL Server capture is the documented deviation. No capture was changed and `test-data/expected/*` is regenerated only by the baseline tool.

1. `set_desc_field_w_ipd_name_bmp_accent`, `set_desc_field_w_ipd_name_surrogate_pair`, `set_desc_field_w_ipd_name_nts`, `set_desc_field_w_odd_character_buffer_length`, and `set_desc_field_w_character_buffer_length_includes_terminator` (IPD SQL_DESC_NAME) - **resolved, follow the reference.** The reference classifies SQL_DESC_NAME as IPD R/W and says it is undefined only if the driver does not support named parameters; SQLSRV32 returns `SQL_ERROR`/`HY092` for BMP text, an astral surrogate pair, SQL_NTS, an odd byte length, and a length including the terminator. The host accepts and stores the wide field; the five scenarios keep their captured `HY092` and are explicit `PENDING_REPLAY` entries. The captured negative-length `HY090` is unaffected.
2. Units and the even rule - **resolved, follow the reference and the read precedent.** The SQLSetDescField page says a character `BufferLength` "should contain the number of bytes in the string" and contains no `SQLSetDescFieldW` syntax or even-length rule. The wide form therefore takes a UTF-16LE byte count, consistent with `SQLGetDescFieldW`. The queue goal's "SQLWCHAR-unit lengths" wording is superseded. An odd byte count is a caller-precondition gap: the host accepts it and floors to whole units, matching the `SQLGetDescFieldW` odd-`BufferLength` decision (`docs/archive/deferred.md`); no `PENDING_REPLAY` entry.
3. Negative character `BufferLength` (HY090 attribution) - **resolved, follow the capture and the direct-FFI rule.** The reference marks HY090 (DM); the capture surfaces HY090 through the descriptor handle, and a direct-FFI caller must receive it too. The scenario is classified `flex`/`portable`, matching `set_desc_field_negative_character_buffer_length`.
4. Integer/pointer `ValuePtr` convention - **resolved by the capture.** The wide entrypoint carries an integer field's value in `ValuePtr` itself and a pointer field's address in `ValuePtr`; `BufferLength` is ignored (the APD `CONCISE_TYPE -16` write with BufferLength -1 and the explicit-descriptor round-trips prove it).
5. Out of scope (D18): `SQLSetDescRec`, `SQLGetDescRec`, `SQLCopyDesc`, explicit-descriptor binding, and row-wise/array binding remain separate queued functions.
