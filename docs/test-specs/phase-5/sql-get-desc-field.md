# SQLGetDescField (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- Field classification: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- Descriptor-handle attributes: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17

## Reference digest
Verbatim from the SQLGetDescField page above (fetched once; do not refetch this session).

### Syntax

```cpp
SQLRETURN  SQLGetDescField(
     SQLHDESC        DescriptorHandle,
     SQLSMALLINT     RecNumber,
     SQLSMALLINT     FieldIdentifier,
     SQLPOINTER      ValuePtr,
     SQLINTEGER      BufferLength,
     SQLINTEGER *    StringLengthPtr);
```

### Argument rules
- *DescriptorHandle* [Input] Descriptor handle.
- *RecNumber* [Input] Indicates the descriptor record from which the application seeks information. Descriptor records are numbered from 0, with record number 0 being the bookmark record. If the *FieldIdentifier* argument indicates a header field, *RecNumber* is ignored. If *RecNumber* is less than or equal to SQL_DESC_COUNT but the row does not contain data for a column or parameter, a call to **SQLGetDescField** will return the default values of the fields.
- *FieldIdentifier* [Input] Indicates the field of the descriptor whose value is to be returned. For more information, see the "*FieldIdentifier* Argument" section in [SQLSetDescField](sqlsetdescfield-function).
- *ValuePtr* [Output] Pointer to a buffer in which to return the descriptor information. The data type depends on the value of *FieldIdentifier*. If *ValuePtr* is integer type, applications should use a buffer of SQLULEN and initialize the value to 0 before calling this function as some drivers may only write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged. If *ValuePtr* is NULL, *StringLengthPtr* will still return the total number of bytes (excluding the null-termination character for character data) available to return in the buffer pointed to by *ValuePtr*.
- *BufferLength* [Input] If *FieldIdentifier* is an ODBC-defined field and *ValuePtr* points to a character string or a binary buffer, this argument should be the length of **ValuePtr*. If *FieldIdentifier* is an ODBC-defined field and **ValuePtr* is an integer, *BufferLength* is ignored. If the value in **ValuePtr* is of a Unicode data type (when calling **SQLGetDescFieldW**), the *BufferLength* argument must be an even number.
- *StringLengthPtr* [Output] Pointer to the buffer in which to return the total number of bytes (excluding the number of bytes required for the null-termination character) available to return in **ValuePtr*.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or SQL_INVALID_HANDLE.

SQL_NO_DATA is returned if *RecNumber* is greater than the current number of descriptor records.

SQL_NO_DATA is returned if *DescriptorHandle* is an IRD handle and the statement is in the prepared or executed state but there was no open cursor associated with it.

### SQLSTATE
When **SQLGetDescField** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLGetDescField** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer **ValuePtr* was not large enough to return the entire descriptor field, so the field was truncated. The length of the untruncated descriptor field is returned in **StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | (DM) The *RecNumber* argument was equal to 0, the SQL_ATTR_USE_BOOKMARK statement attribute was SQL_UB_OFF, and the *DescriptorHandle* argument was an IRD handle. (This error can be returned for an explicitly allocated descriptor only if the descriptor is associated with a statement handle.) The *FieldIdentifier* argument was a record field, the *RecNumber* argument was 0, and the *DescriptorHandle* argument was an IPD handle. The *RecNumber* argument was less than 0. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the **MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate the memory required to support execution or completion of the function. |
| HY007 | Associated statement is not prepared | *DescriptorHandle* was associated with a *StatementHandle* as an IRD, and the associated statement handle had not been prepared or executed. |
| HY010 | Function sequence error | (DM) *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) *DescriptorHandle* was associated with a *StatementHandle* for which **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLGetDescField** function was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY021 | Inconsistent descriptor information | The SQL_DESC_TYPE and SQL_DESC_DATETIME_INTERVAL_CODE fields do not form a valid ODBC SQL type, a valid driver-specific SQL type (for IPDs), or a valid ODBC C type (for APDs or ARDs). |
| HY090 | Invalid string or buffer length | (DM) **ValuePtr* was a character string, and *BufferLength* was less than zero. |
| HY091 | Invalid descriptor field identifier | *FieldIdentifier* was not an ODBC-defined field and was not an implementation-defined value.*FieldIdentifier* was undefined for the *DescriptorHandle*. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about the suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *DescriptorHandle* does not support the function. |

### Comments
An application can call **SQLGetDescField** to return the value of a single field of a descriptor record. A call to **SQLGetDescField** can return the setting of any field in any descriptor type, including header fields, record fields, and bookmark fields. An application can obtain the settings of multiple fields in the same or different descriptors, in arbitrary order, by making repeated calls to **SQLGetDescField**. **SQLGetDescField** can also be called to return driver-defined descriptor fields.

For performance reasons, an application should not call **SQLGetDescField** for an IRD before executing a statement.

The settings of multiple fields that describe the name, data type, and storage of column or parameter data can also be retrieved in a single call to **SQLGetDescRec**. **SQLGetStmtAttr** can be called to return the setting of a single field in the descriptor header that is also a statement attribute. **SQLColAttribute**, **SQLDescribeCol**, and **SQLDescribeParam** return record or bookmark fields.

When an application calls **SQLGetDescField** to retrieve the value of a field that is undefined for a particular descriptor type, the function returns SQL_SUCCESS but the value returned for the field is undefined. For example, calling **SQLGetDescField** for the SQL_DESC_NAME or SQL_DESC_NULLABLE field of an APD or ARD will return SQL_SUCCESS but an undefined value for the field.

When an application calls **SQLGetDescField** to retrieve the value of a field that is defined for a particular descriptor type but that has no default value and has not been set yet, the function returns SQL_SUCCESS but the value returned for the field is undefined.

### Companion rules
- SQLSetDescField classifies SQL_DESC_ALLOC_TYPE, SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR, SQL_DESC_BIND_OFFSET_PTR, SQL_DESC_BIND_TYPE, SQL_DESC_COUNT, and SQL_DESC_ROWS_PROCESSED_PTR as **header fields**; the fields read by these scenarios from record 1 are **record fields**. "The *RecNumber* argument is ignored for header fields."
- SQLSetDescField field table, verbatim: `SQL_DESC_ROWS_PROCESSED_PTR` = `SQLULEN *`, `IRD: R/W IPD: R/W`, `IRD: Null ptr IPD: Null ptr` (ARD/APD: Unused). An unset IRD/IPD header therefore reads as a null pointer with SQL_SUCCESS.
- SQLGetStmtAttr returns SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE. "The following statement attributes are read-only, so can be retrieved by **SQLGetStmtAttr**, but not set by **SQLSetStmtAttr**: SQL_ATTR_IMP_PARAM_DESC, SQL_ATTR_IMP_ROW_DESC, SQL_ATTR_ROW_NUMBER."

## Scenarios
- `get_desc_field_alloc_type_implicit` - SQL_DESC_ALLOC_TYPE on all four implicit descriptors is SQL_DESC_ALLOC_AUTO (1); the handles come from SQLGetStmtAttr.
- `get_desc_field_alloc_type_explicit` - SQL_DESC_ALLOC_TYPE on an SQLAllocHandle(DESC) descriptor is SQL_DESC_ALLOC_USER (2).
- `get_desc_field_header_defaults` - ARD/APD header defaults (COUNT 0, ARRAY_SIZE 1, BIND_TYPE 0, null ARRAY_STATUS_PTR/BIND_OFFSET_PTR); IPD COUNT 0 and null ARRAY_STATUS_PTR; the unset IPD ROWS_PROCESSED_PTR is SQL_SUCCESS with a null pointer (reference; the capture's HY091 is a documented deviation). The unset IRD ROWS_PROCESSED_PTR default is the same host rule but is uncaptured.
- `get_desc_field_header_with_rec_number` - a header-field read with RecNumber 7 returns SQL_SUCCESS with the ARD SQL_DESC_COUNT header value (0); RecNumber is ignored for header fields (reference; the capture's SQL_NO_DATA is a documented deviation, see conflict 1).
- `get_desc_field_explicit_descriptor_empty` - a fresh explicit descriptor has header defaults and no records; record 1 reads are SQL_NO_DATA.
- `get_desc_field_ird_metadata_after_execute` - IRD record 1 metadata after SQLExecDirect for the seven-column customer query.
- `get_desc_field_ird_names_after_execute` - IRD record 1 name/label/type-name/source/literal/unnamed fields after SQLExecDirect.
- `get_desc_field_ird_after_prepare` - the IRD record is populated by SQLPrepare alone (CONCISE_TYPE -9 for `name`).
- `get_desc_field_ird_after_close_cursor` - after SQLExecDirect and SQLCloseCursor, an IRD record read is SQL_NO_DATA with HY007.
- `get_desc_field_ird_before_prepare` - before prepare, an IRD record read is SQL_NO_DATA with HY007.
- `get_desc_field_ard_binding_after_bind_col` - SQLBindCol populates ARD record 1 (C type, OCTET_LENGTH, DATA/INDICATOR/OCTET_LENGTH pointers).
- `get_desc_field_ard_count_after_bind` - ARD SQL_DESC_COUNT rises to the bound column and falls to 0 when that column is unbound.
- `get_desc_field_apd_binding_after_bind_param` - SQLBindParameter populates APD record 1 (SQL_C_SLONG, OCTET_LENGTH 4, pointer fields).
- `get_desc_field_ipd_parameter_type_after_bind_param` - SQLBindParameter sets IPD SQL_DESC_COUNT 1 and SQL_DESC_PARAMETER_TYPE 1.
- `get_desc_field_invalid_handle` - a null descriptor handle is SQL_INVALID_HANDLE (Driver Manager, reference-only).
- `get_desc_field_wrong_handle_type` - a statement handle passed as a descriptor is SQL_INVALID_HANDLE (Driver Manager, reference-only).
- `get_desc_field_negative_rec_number` - a negative RecNumber on a record field is SQL_ERROR/07009.
- `get_desc_field_bookmark_rec_number_ird` - RecNumber 0 on an IRD record field with bookmarks off is SQL_ERROR/07009.
- `get_desc_field_unknown_field_identifier` - an unknown FieldIdentifier on a populated ARD record is SQL_ERROR/HY091.
- `get_desc_field_negative_buffer_length` - a negative BufferLength on a character field is SQL_ERROR/HY090.
- `get_desc_field_character_truncation` - a short BufferLength on SQL_DESC_TYPE_NAME truncates with SQL_SUCCESS_WITH_INFO/01004; the host reports the untruncated ANSI byte count (8), the capture says 16 (permanent documented capture deviation, `PENDING_REPLAY`, see conflict 7).
- `get_stmt_attr_implicit_descriptor_handles` - SQLGetStmtAttr returns a non-null handle for APP_ROW_DESC, APP_PARAM_DESC, IMP_ROW_DESC, and IMP_PARAM_DESC on a connected, unprepared statement.
- `set_stmt_attr_implicit_descriptors_read_only` - SQLSetStmtAttr on IMP_ROW_DESC and IMP_PARAM_DESC is SQL_ERROR/HY017.
- `set_stmt_attr_app_descriptor_assignment` - SQL Server accepts an explicit descriptor for APP_ROW_DESC and APP_PARAM_DESC; the host accepts the assignment and returns SQL_SUCCESS (golden; landed 2026-12-08, see conflict 6).

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}`, `{"set": bool}`, `{"text": "..."|null, "stringLength": n}`, `{"handle": "non-null"|"null"}`.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `get_desc_field_alloc_type_implicit`: SQLGetDescField(ARD/APD/IRD/IPD, 0, SQL_DESC_ALLOC_TYPE) | SQL_SUCCESS | - | return, result; value 1 (x4) |
| `get_desc_field_alloc_type_explicit`: SQLGetDescField(desc, 0, SQL_DESC_ALLOC_TYPE) | SQL_SUCCESS | - | return, result; value 2 |
| `get_desc_field_header_defaults`: ARD/APD COUNT, ARRAY_SIZE, BIND_TYPE | SQL_SUCCESS | - | return, result; COUNT 0, ARRAY_SIZE 1, BIND_TYPE 0 (x2) |
| `get_desc_field_header_defaults`: ARD/APD ARRAY_STATUS_PTR, BIND_OFFSET_PTR; IPD ARRAY_STATUS_PTR | SQL_SUCCESS | - | return, result; set false (x5) |
| `get_desc_field_header_defaults`: IPD COUNT | SQL_SUCCESS | - | return, result; value 0 |
| `get_desc_field_header_defaults`: IPD ROWS_PROCESSED_PTR | SQL_SUCCESS | - | return, result; set false (host rule per the reference; capture says SQL_ERROR/HY091, permanent documented deviation) |
| `get_desc_field_header_with_rec_number`: ARD RecNumber 7 COUNT | SQL_SUCCESS | - | return, result; value 0 (host rule per the reference; capture says SQL_NO_DATA, permanent documented deviation) |
| `get_desc_field_explicit_descriptor_empty`: desc COUNT/ARRAY_SIZE/BIND_TYPE | SQL_SUCCESS | - | return, result; 0 / 1 / 0 |
| `get_desc_field_explicit_descriptor_empty`: desc record 1 CONCISE_TYPE, NAME (256) | SQL_NO_DATA | - | return, sql_state |
| `get_desc_field_ird_metadata_after_execute`: 14 IRD record-1 field reads | SQL_SUCCESS | - | return, result; CONCISE 4, TYPE 4, LENGTH 10, OCTET_LENGTH 4, PRECISION 10, SCALE 0, DISPLAY_SIZE 11, NULLABLE 0, UNSIGNED 0, UPDATABLE 2, AUTO_UNIQUE_VALUE 0, NUM_PREC_RADIX 10, SEARCHABLE 2, FIXED_PREC_SCALE 0 |
| `get_desc_field_ird_names_after_execute`: 12 IRD record-1 field reads | SQL_SUCCESS | - | return, result; NAME "customer_id"(11), LABEL "customer_id"(11), TYPE_NAME "int"(3), LOCAL_TYPE_NAME "int"(3), SCHEMA/CATALOG/TABLE/BASE_COLUMN/BASE_TABLE/LITERAL_PREFIX/LITERAL_SUFFIX ""(0), UNNAMED 0 |
| `get_desc_field_ird_after_prepare`: IRD record 1 CONCISE_TYPE | SQL_SUCCESS | - | return, result; value -9 |
| `get_desc_field_ird_after_close_cursor`: IRD record 1 CONCISE_TYPE | SQL_NO_DATA | HY007 | return, sql_state |
| `get_desc_field_ird_before_prepare`: IRD record 1 CONCISE_TYPE | SQL_NO_DATA | HY007 | return, sql_state |
| `get_desc_field_ard_binding_after_bind_col`: ARD record 1 | SQL_SUCCESS | - | return, result; CONCISE 1, TYPE 1, OCTET_LENGTH 32, DATA_PTR set, INDICATOR_PTR set, OCTET_LENGTH_PTR set |
| `get_desc_field_ard_count_after_bind`: ARD COUNT after bind, after unbind | SQL_SUCCESS | - | return, result; 1 then 0 |
| `get_desc_field_apd_binding_after_bind_param`: APD record 1 | SQL_SUCCESS | - | return, result; CONCISE -16, TYPE -16, OCTET_LENGTH 4, DATA_PTR set, INDICATOR_PTR set, OCTET_LENGTH_PTR set |
| `get_desc_field_ipd_parameter_type_after_bind_param`: IPD COUNT, record 1 PARAMETER_TYPE | SQL_SUCCESS | - | return, result; 1 and 1 |
| `get_desc_field_invalid_handle`: null handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `get_desc_field_wrong_handle_type`: statement handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `get_desc_field_negative_rec_number`: ARD RecNumber -1 CONCISE_TYPE | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_field_bookmark_rec_number_ird`: IRD RecNumber 0 CONCISE_TYPE | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_field_unknown_field_identifier`: ARD record 1 FieldIdentifier 9999 | SQL_ERROR | HY091 | return, sql_state |
| `get_desc_field_negative_buffer_length`: IRD record 1 NAME, BufferLength -1 | SQL_ERROR | HY090 | return, sql_state |
| `get_desc_field_character_truncation`: IRD record 1 TYPE_NAME, BufferLength 4 | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "nva", stringLength 8 (host rule; capture says 16, permanent documented deviation) |
| `get_stmt_attr_implicit_descriptor_handles`: SQLGetStmtAttr x4 | SQL_SUCCESS | - | return, result; handle non-null (x4) |
| `set_stmt_attr_implicit_descriptors_read_only`: IMP_ROW_DESC, IMP_PARAM_DESC with null | SQL_ERROR | HY017 | return, sql_state (x2) |
| `set_stmt_attr_app_descriptor_assignment`: APP_ROW_DESC, APP_PARAM_DESC with desc | SQL_SUCCESS | - | return, sql_state (x2); golden (capture matches the host) |

The IRD record field `SQL_DESC_NULLABLE` is the wire tri-state (`SQL_NO_NULLS` 0,
`SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2), materialized with the IRD; an
absent wire value derives 0/1 from the legacy `nullable` bool. Every captured
column is 0/1, so `get_desc_field_ird_metadata_after_execute` keeps `NULLABLE 0`
and no scenario asserts 2.

The IRD detail fields (`SQL_DESC_TYPE_NAME`, `SQL_DESC_LOCAL_TYPE_NAME`, the
four source-name fields, `SQL_DESC_UPDATABLE`, `SQL_DESC_SEARCHABLE`,
`SQL_DESC_CASE_SENSITIVE`, `SQL_DESC_AUTO_UNIQUE_VALUE`,
`SQL_DESC_FIXED_PREC_SCALE`, `SQL_DESC_UNSIGNED`, and `SQL_DESC_NUM_PREC_RADIX`)
take the Part 3 fallback in `docs/test-specs/phase-10/column-detail-metadata.md`
when the wire `Column.detail` field is absent (the mock default), reproducing
the values in the table above; when a detail field is present and valid, the
IRD reports the supplied value verbatim (ADR 0033 / Phase 10 Slice 1). A
malformed present numeric detail value is `SQL_ERROR`/`HY000` at result
installation.

Setup (non-asserted) steps: allocate ENV/DBC/STM; connect; the owning statement's SQLGetStmtAttr handle reads; SQLExecDirect / SQLPrepare / SQLCloseCursor; SQLBindCol / SQLBindParameter; SQLAllocHandle(DESC). Setup return codes are skipped by `step_matches`.

## Replay plan
- `DriverApi` methods needed in `test-harness/src/lib.rs` (SUPPORTED_CALLS then gains the four call names):
  - `get_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER) -> (SQLRETURN, SQLHDESC)` - SQLGetStmtAttr with a `SQLHDESC`/`SQLULEN` output buffer.
  - `set_stmt_attr_handle(&self, stmt: SQLHSTMT, attribute: SQLINTEGER, value: Option<SQLHDESC>) -> SQLRETURN` - SQLSetStmtAttr; `None` passes a null `ValuePtr`.
  - `bind_parameter(&self, stmt: SQLHSTMT, parameter: SQLUSMALLINT, input_output_type: SQLSMALLINT, value_type: SQLSMALLINT, parameter_type: SQLSMALLINT, column_size: SQLULEN, decimal_digits: SQLSMALLINT, value: bool, indicator: bool) -> SQLRETURN` - `value`/`indicator` false pass null pointers; the buffers are retained like `bind_col` so the APD pointers stay non-null.
  - `get_desc_field_numeric(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT) -> (SQLRETURN, SQLLEN)` - read at the field's documented width (SQLSMALLINT/SQLINTEGER/SQLULEN); zero the pointer-sized buffer first.
  - `get_desc_field_pointer(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT) -> (SQLRETURN, bool)` - whether the returned pointer is non-null.
  - `get_desc_field_character(&self, desc: SQLHDESC, rec: SQLSMALLINT, field: SQLSMALLINT, buffer_length: SQLINTEGER) -> (SQLRETURN, Option<String>, SQLINTEGER)` - ANSI text decoded and the untruncated `StringLengthPtr`.
  - Implement the same methods on both `DriverApi` impls (library and DLL) with the matching FFI calls.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - Add `SQLGetDescField`, `SQLGetStmtAttr`, `SQLSetStmtAttr`, and `SQLBindParameter` to `SUPPORTED_CALLS` (they are already in `KNOWN_CALLS`).
  - `ReplayState` gains `ard`, `apd`, `ird`, `ipd` (`SQLHDESC`); `handle()` resolves those four names plus the existing `desc`/`stmt`/`null`. Do not free them in `teardown`; implicit tokens die with `stmt`.
  - `SQLGetStmtAttr` arm: map `args.attribute` (`SQL_ATTR_APP_ROW_DESC` 10010, `SQL_ATTR_APP_PARAM_DESC` 10011, `SQL_ATTR_IMP_ROW_DESC` 10012, `SQL_ATTR_IMP_PARAM_DESC` 10013) to its code, call `get_stmt_attr_handle`, remember the handle under `args.output` (`ard`/`apd`/`ird`/`ipd`), and report `result: {"handle": "non-null"}` (assert steps only). Read diagnostics from `SQL_HANDLE_STMT`.
  - `SQLSetStmtAttr` arm: resolve `args.handle` (`stmt`), map `args.attribute` and `args.value` (`"null"` -> `None`, `"desc"` -> `Some(state.desc)`), call `set_stmt_attr_handle`, no result. Read diagnostics from `SQL_HANDLE_STMT`.
  - `SQLBindParameter` arm: read `parameter`, `inputOutputType` (`SQL_PARAM_INPUT` 1), `valueType` (`SQL_C_SLONG` -16), `parameterType` (`SQL_INTEGER` 4), `columnSize` 10, `decimalDigits` 0, and `value`/`indicator` (`"buffer"` -> true), then call `bind_parameter`; no result. Read diagnostics from `SQL_HANDLE_STMT`.
  - `SQLGetDescField` arm: resolve `args.handle` (`desc`/`ard`/`apd`/`ird`/`ipd`), `args.recNumber`, and `args.field` (symbol or `FieldIdentifier(N)`). Dispatch on the field's documented width: integer fields -> `{"value": n}`; pointer fields (`SQL_DESC_DATA_PTR`, `SQL_DESC_INDICATOR_PTR`, `SQL_DESC_OCTET_LENGTH_PTR`, `SQL_DESC_ARRAY_STATUS_PTR`, `SQL_DESC_BIND_OFFSET_PTR`) -> `{"set": bool}`; character fields -> `{"text": ..., "stringLength": n}` with `bufferLength` (default 256) and a non-null `valuePtr` buffer. Read SQLSTATE from `SQL_HANDLE_STMT` on the owning statement for the implicit descriptor names (`ard`/`apd`/`ird`/`ipd`/`ipd2`, parent `stmt`/`stmt2`) and from `SQL_HANDLE_DESC` only for an explicit descriptor (`desc`/`src`/`dst`).
  - Need symbol tables for the descriptor fields, statement attributes, C types, and SQL types used by these steps (`SQL_DESC_*`, `SQL_ATTR_*_DESC`, `SQL_C_CHAR`, `SQL_C_SLONG`, `SQL_INTEGER`).
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -p flex-odbc-test-harness -- --test-threads=1`; the golden replay also runs through `--replay` with the mock sidecar.
- `PENDING_REPLAY` entries this spec adds or removes: **adds four at fixture time** and **removes two from the golden array**. `set_stmt_attr_app_descriptor_assignment` ("binding an explicit descriptor as APP_ROW_DESC/APP_PARAM_DESC is deferred to SQLSetStmtAttr/SQLSetDescField work (ADR 0006); the host returns HYC00") moved to the golden set when explicit-descriptor binding landed (2026-12-08, `5-sql-set-stmt-attr-app-desc`). The three remaining entries are permanent documented capture deviations: `get_desc_field_character_truncation` ("SQLSRV32 reports the UTF-16 byte count (16) for a truncated ANSI SQL_DESC_TYPE_NAME; the host follows the reference and SQLColAttribute (8 ANSI bytes)"); `get_desc_field_header_defaults` ("SQL_DESC_ROWS_PROCESSED_PTR is IRD/IPD R/W with a null default in the reference; SQLSRV32 returns HY091 on the IPD; the host follows the reference"); and `get_desc_field_header_with_rec_number` ("the reference says RecNumber is ignored for header fields; SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / SQL_DESC_COUNT; the host follows the reference and returns the header value"). All reasons are recorded in `docs/archive/deferred/archive/2026-12.md`. `get_desc_field_header_defaults` and `get_desc_field_header_with_rec_number` move from the sorted golden array in `replayable_scenarios_are_the_expected_set` to `PENDING_REPLAY`; the other flex/portable scenarios stay in the golden array, and the two `dm` scenarios stay excluded by `replay_policy_allows`.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome:
  - green, in the golden array (19): `get_desc_field_alloc_type_implicit`, `get_desc_field_alloc_type_explicit`, `get_desc_field_explicit_descriptor_empty`, `get_desc_field_ird_metadata_after_execute`, `get_desc_field_ird_names_after_execute`, `get_desc_field_ird_after_prepare`, `get_desc_field_ird_after_close_cursor`, `get_desc_field_ird_before_prepare`, `get_desc_field_ard_binding_after_bind_col`, `get_desc_field_ard_count_after_bind`, `get_desc_field_apd_binding_after_bind_param`, `get_desc_field_ipd_parameter_type_after_bind_param`, `get_desc_field_negative_rec_number`, `get_desc_field_bookmark_rec_number_ird`, `get_desc_field_unknown_field_identifier`, `get_desc_field_negative_buffer_length`, `get_stmt_attr_implicit_descriptor_handles`, `set_stmt_attr_implicit_descriptors_read_only`, `set_stmt_attr_app_descriptor_assignment`.
  - explicit `PENDING_REPLAY` (permanent documented capture deviations; the host follows the reference and the capture stays frozen, so these stay pending by design): `get_desc_field_character_truncation`, `get_desc_field_header_defaults` (reference-first; the capture's IPD HY091 is the deviation), `get_desc_field_header_with_rec_number` (reference-first; the capture's SQL_NO_DATA is the deviation).
  - never replayed (`portability: dm`, reference-only): `get_desc_field_invalid_handle`, `get_desc_field_wrong_handle_type`.
  - diagnostics handle (conflict 8): `get_desc_field_negative_rec_number`, `get_desc_field_bookmark_rec_number_ird`, `get_desc_field_unknown_field_identifier`, `get_desc_field_negative_buffer_length`, `get_desc_field_ird_after_close_cursor`, and `get_desc_field_ird_before_prepare` stay green by reading `SQL_HANDLE_STMT` on the owning statement; `get_desc_field_character_truncation` stays in `PENDING_REPLAY` for its length and also reads `SQL_HANDLE_STMT`. No `PENDING_REPLAY` entry is added or removed, and the capture is unchanged.

## Conflicts / pending
Architect decisions recorded; every capture stays unchanged.

1. `get_desc_field_header_with_rec_number` — **resolved in the reference's favor; the capture is a documented deviation (PENDING_REPLAY).** The *RecNumber* argument rule states, verbatim: "If the *FieldIdentifier* argument indicates a header field, *RecNumber* is ignored." The separate Returns rule "SQL_NO_DATA is returned if *RecNumber* is greater than the current number of descriptor records" is reconciled as applying to record fields only; the explicit header-field rule wins for header fields. The host therefore ignores `RecNumber` for every header field, removes the application-descriptor positive out-of-range gate, and returns SQL_SUCCESS with the ARD SQL_DESC_COUNT header value (0). SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / SQL_DESC_COUNT; that capture stays frozen in the baseline. The negative-`RecNumber` rule is unaffected: the SQLSTATE table's "The *RecNumber* argument was less than 0." (07009) is explicit and the host keeps that check. Recorded in `docs/archive/deferred.md`.
2. `get_desc_field_ird_after_close_cursor` — **resolved, follow the capture (no PENDING_REPLAY).** SQL_NO_DATA + HY007 stays: a directly executed statement returns to idle on SQLCloseCursor in the host state model, so HY007 is accurate.
3. `get_desc_field_ird_before_prepare` — **resolved, follow the capture (no PENDING_REPLAY).** SQL_NO_DATA + HY007 stays; the Returns section permits SQL_NO_DATA and the SQLSTATE table names HY007.
4. `get_desc_field_header_defaults` (IPD SQL_DESC_ROWS_PROCESSED_PTR) — **resolved in the reference's favor; the capture is a documented deviation (PENDING_REPLAY).** The reference's field table types `SQL_DESC_ROWS_PROCESSED_PTR` as `SQLULEN *` with IRD/IPD R/W and a null default, so the host returns SQL_SUCCESS with a null pointer for an unset IRD and IPD header. SQLSRV32 returns SQL_ERROR/HY091 on the IPD; that capture stays frozen in the baseline. The IRD default is uncaptured and is covered by the host unit test, not the replay; the reference classifies it R/W too. Recorded in `docs/archive/deferred.md`.
5. `set_stmt_attr_implicit_descriptors_read_only` — **resolved, follow the capture (no PENDING_REPLAY).** HY017 stays (ADR 0006 corrected from HY092); SQLGetStmtAttr confirms the attributes are read-only.
6. `set_stmt_attr_app_descriptor_assignment` — **resolved; replays green (no `PENDING_REPLAY`).** SQL Server accepts an explicit descriptor for both application-descriptor attributes (SQL_SUCCESS). The host now associates an explicit descriptor on the statement's connection, reports it from `SQLGetStmtAttr`, routes the ARD/APD binds and header attributes through it, and reverts on `SQL_NULL_DESC`, the original implicit handle, or descriptor free (landed 2026-12-08 by `5-sql-set-stmt-attr-app-desc`); the scenario moved from `PENDING_REPLAY` to the golden set.
7. `get_desc_field_character_truncation` — **accepted as a permanent documented capture deviation (`PENDING_REPLAY`).** SQLSRV32 reports the UTF-16 byte count (16) for a truncated ANSI SQL_DESC_TYPE_NAME while writing the ANSI text "nva"; the host follows the reference and SQLColAttribute and reports 8 ANSI bytes. The expected-outcomes row states the host rule; the capture stays 16. The deferred entry closed 2026-12-23 as a documented deviation with no host, baseline, or capture change.
8. Diagnostic handle — **resolved in the reference's favor; the capture is a documented deviation (no `PENDING_REPLAY` change).** The SQLSTATE paragraph states, verbatim: "an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*." The host therefore clears and posts SQLGetDescField diagnostics on the parent statement's diagnostic sink (`SQL_HANDLE_STMT`) for a descriptor associated with a statement — all four implicit descriptors (ARD/APD/IRD/IPD) — and the replay runner reads `SQL_HANDLE_STMT` on the owning statement for `ard`/`apd`/`ird`/`ipd`. An explicitly allocated descriptor that is not bound to any statement has no statement handle, so the host keeps posting on `SQL_HANDLE_DESC` (the descriptor handle) there; that is the documented driver choice where the reference's diagnostic wording presumes an associated statement and names no handle for an unassociated descriptor. The record-index and field rules (including `07009` and `HY091`) are unchanged on the standalone descriptor. SQLSRV32/odbc32 posted the captured SQLSTATEs on `SQL_HANDLE_DESC`; that capture stays frozen in the baseline as a documented deviation, never the host expectation. The affected golden scenarios are `get_desc_field_negative_rec_number`, `get_desc_field_bookmark_rec_number_ird`, `get_desc_field_unknown_field_identifier`, `get_desc_field_negative_buffer_length`, `get_desc_field_ird_after_close_cursor`, and `get_desc_field_ird_before_prepare` (implicit descriptors, SQLSTATE matched); `get_desc_field_character_truncation` is already `PENDING_REPLAY` for its length. They stay green once the host and the replay runner post/read `SQL_HANDLE_STMT`; the capture JSON is unchanged because it records only the SQLSTATE value.
9. Unknown non-null descriptor handles — **resolved, host rule.** They cannot be captured (SQLSRV32/odbc32 access-violates outside the Driver Manager's handle table, 0xC0000005); the host returns SQL_INVALID_HANDLE. Only the null and wrong-type probes are captured. Closed 2026-12-23 in the deferred archive as a documented capture limitation with no host change.
