# SQLGetDescRec (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescrec-function?view=sql-server-ver17
- Field initialization: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17
- Descriptor model: `docs/adr/0006-descriptor-field-api.md` (sections 1 and 3)

## Reference digest
Verbatim from the SQLGetDescRec page above (fetched once; do not refetch this
session).

### Syntax

```cpp
SQLRETURN  SQLGetDescRec(
      SQLHDESC        DescriptorHandle,
      SQLSMALLINT     RecNumber,
      SQLCHAR *       Name,
      SQLSMALLINT     BufferLength,
      SQLSMALLINT *   StringLengthPtr,
      SQLSMALLINT *   TypePtr,
      SQLSMALLINT *   SubTypePtr,
      SQLLEN *        LengthPtr,
      SQLSMALLINT *   PrecisionPtr,
      SQLSMALLINT *   ScalePtr,
      SQLSMALLINT *   NullablePtr);
```

### Argument rules
*DescriptorHandle* [Input] Descriptor handle.

*RecNumber* [Input] Indicates the descriptor record from which the application seeks information. Descriptor records are numbered from 1, with record number 0 being the bookmark record. The *RecNumber* argument must be less than or equal to the value of SQL_DESC_COUNT. If *RecNumber* is less than or equal to SQL_DESC_COUNT but the row does not contain data for a column or parameter, a call to **SQLGetDescRec** will return the default values of the fields. (For more information, see "Initialization of Descriptor Fields" in [SQLSetDescField](sqlsetdescfield-function).)

*Name* [Output] A pointer to a buffer in which to return the SQL_DESC_NAME field for the descriptor record.

If *Name* is NULL, *StringLengthPtr* will still return the total number of characters (excluding the null-termination character for character data) available to return in the buffer pointed to by *Name*.

*BufferLength* [Input] Length of the \**Name* buffer, in characters.

*StringLengthPtr* [Output] A pointer to a buffer in which to return the number of characters of data available to return in the \**Name* buffer, excluding the null-termination character. If the number of characters was greater than or equal to *BufferLength*, the data in \**Name* is truncated to *BufferLength* minus the length of a null-termination character, and is null-terminated by the driver.

*TypePtr* [Output] A pointer to a buffer in which to return the value of the SQL_DESC_TYPE field for the descriptor record.

*SubTypePtr* [Output] For records whose type is SQL_DATETIME or SQL_INTERVAL, this is a pointer to a buffer in which to return the value of the SQL_DESC_DATETIME_INTERVAL_CODE field.

*LengthPtr* [Output] A pointer to a buffer in which to return the value of the SQL_DESC_OCTET_LENGTH field for the descriptor record.

*PrecisionPtr* [Output] A pointer to a buffer in which to return the value of the SQL_DESC_PRECISION field for the descriptor record.

*ScalePtr* [Output] A pointer to a buffer in which to return the value of the SQL_DESC_SCALE field for the descriptor record.

*NullablePtr* [Output] A pointer to a buffer in which to return the value of the SQL_DESC_NULLABLE field for the descriptor record.

### Returns
SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, SQL_NO_DATA, or SQL_INVALID_HANDLE.

SQL_NO_DATA is returned if *RecNumber* is greater than the current number of descriptor records.

SQL_NO_DATA is returned if *DescriptorHandle* is an IRD handle and the statement is in the prepared or executed state but there was no open cursor associated with it.

### SQLSTATE
When **SQLGetDescRec** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_DESC and a *Handle* of *DescriptorHandle*. The following table lists the SQLSTATE values typically returned by **SQLGetDescRec** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer \**Name* was not large enough to return the entire descriptor field. Therefore, the field was truncated. The length of the untruncated descriptor field is returned in \**StringLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07009 | Invalid descriptor index | The *FieldIdentifier* argument was a record field, the *RecNumber* argument was set to 0, and the *DescriptorHandle* argument was an IPD handle. (DM) The *RecNumber* argument was set to 0, and the SQL_ATTR_USE_BOOKMARKS statement attribute was set to SQL_UB_OFF, and the *DescriptorHandle* argument was an IRD handle. The *RecNumber* argument was less than 0. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate the memory that is required to support execution or completion of the function. |
| HY007 | Associated statement is not prepared | *DescriptorHandle* was associated with an IRD, and the associated statement handle was not in the prepared or executed state. |
| HY010 | Function sequence error | (DM) *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) *DescriptorHandle* was associated with a *StatementHandle* for which **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when **SQLGetDescRec** was called. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with *DescriptorHandle* does not support the function. |

### Comments
An application can call **SQLGetDescRec** to retrieve the values of the following descriptor fields for a single column or parameter:

- SQL_DESC_NAME
- SQL_DESC_TYPE
- SQL_DESC_DATETIME_INTERVAL_CODE (for records whose type is SQL_DATETIME or SQL_INTERVAL)
- SQL_DESC_OCTET_LENGTH
- SQL_DESC_PRECISION
- SQL_DESC_SCALE
- SQL_DESC_NULLABLE

**SQLGetDescRec** does not retrieve the values for header fields.

An application can prevent the return of a field's setting by setting the argument that corresponds to the field to a null pointer.

When an application calls **SQLGetDescRec** to retrieve the value of a field that is undefined for a particular descriptor type, the function returns SQL_SUCCESS but the value returned for the field is undefined. For example, calling **SQLGetDescRec** for the SQL_DESC_NAME or SQL_DESC_NULLABLE field of an APD or ARD will return SQL_SUCCESS but an undefined value for the field.

When an application calls **SQLGetDescRec** to retrieve the value of a field that is defined for a particular descriptor type but that has no default value and has not been set yet, the function returns SQL_SUCCESS but the value returned for the field is undefined. For more information, see "Initialization of Descriptor Fields" in [SQLSetDescField](sqlsetdescfield-function).

### Companion rules
- SQLSetDescField initializes ARD/APD SQL_DESC_CONCISE_TYPE and SQL_DESC_TYPE to SQL_C_DEFAULT (99); NAME, NULLABLE, PRECISION, SCALE, OCTET_LENGTH, and DATETIME_INTERVAL_CODE have no default (ND) for application descriptors. NAME and NULLABLE are Unused for ARD/APD.
- Descriptor type is read through SQL_DESC_TYPE, so a datetime record reports SQL_DATETIME (9) in `TypePtr` and SQL_CODE_TIMESTAMP (3) in `SubTypePtr`; an integer record reports 4 and 0.

## Scenarios
- `get_desc_rec_ird_after_prepare` - record 1 (customer_id INT NOT NULL) after SQLPrepare: NAME, TYPE, DATETIME_INTERVAL_CODE, OCTET_LENGTH, PRECISION, SCALE, NULLABLE.
- `get_desc_rec_ird_after_execute` - the same record 1 fields after SQLExecDirect opens a cursor.
- `get_desc_rec_ird_datetime_subtype` - record 6 (created_at DATETIME): TypePtr is SQL_DATETIME (9) and SubTypePtr is SQL_CODE_TIMESTAMP (3).
- `get_desc_rec_ard_after_bind_col` - ARD record 1 after SQLBindCol(SQL_C_CHAR, 32): TypePtr 1, SubTypePtr 0, LengthPtr 32.
- `get_desc_rec_apd_after_bind_param` - APD record 1 after SQLBindParameter(SQL_C_SLONG): TypePtr -16, SubTypePtr 0, LengthPtr 4.
- `get_desc_rec_explicit_round_trip` - explicit descriptor record 1 written with CONCISE_TYPE and OCTET_LENGTH reads TYPE, DATETIME_INTERVAL_CODE, and OCTET_LENGTH back.
- `get_desc_rec_explicit_defaults` - record 2 inside SQL_DESC_COUNT but never written reports the application default TypePtr SQL_C_DEFAULT (99).
- `get_desc_rec_name_truncation` - BufferLength 4 on NAME "customer_id" returns "cus", StringLengthPtr 11, SQL_SUCCESS_WITH_INFO/01004.
- `get_desc_rec_null_output_pointers` - every output pointer null returns SQL_SUCCESS and writes nothing.
- `get_desc_rec_null_name_returns_length` - a null Name still returns the untruncated character count in StringLengthPtr (11).
- `get_desc_rec_undefined_application_fields` - NAME and NULLABLE on ARD and APD records return SQL_SUCCESS with undefined values.
- `get_desc_rec_bookmark_rec_number_ird` - RecNumber 0 on the IRD with bookmarks off is SQL_ERROR/07009.
- `get_desc_rec_bookmark_rec_number_ipd` - a record field on the IPD at the bookmark record is SQL_ERROR/07009.
- `get_desc_rec_bookmark_rec_number_application` - RecNumber 0 on the APD is 07009 and on an explicit descriptor is SQL_SUCCESS; the capture also returns 07009 for the populated implicit ARD, but the host accepts the bookmark record (SQL_SUCCESS) per ADR 0010 decision 14, so the scenario stays `PENDING_REPLAY`.
- `get_desc_rec_negative_rec_number` - RecNumber -1 is SQL_ERROR/07009.
- `get_desc_rec_past_count` - RecNumber past SQL_DESC_COUNT (empty explicit descriptor record 5, executed IRD record 8) is SQL_NO_DATA.
- `get_desc_rec_ird_before_prepare` - an IRD record read before prepare is SQL_NO_DATA in the capture (no SQLSTATE); the host returns HY007 per the reference and SQLGetDescField (conflict 2, resolved).
- `get_desc_rec_ird_after_close_cursor` - an IRD record read after a directly executed cursor is closed is SQL_NO_DATA in the capture (no SQLSTATE); the host returns HY007 (conflict 2, resolved).
- `get_desc_rec_ird_after_prepared_close_cursor` - closing an executed prepared statement's cursor restores the prepared IRD, so the record read succeeds (captured LengthPtr 10; host OCTET_LENGTH 4, conflict 1 resolved).
- `get_desc_rec_negative_buffer_length` - BufferLength -1 on the character field is SQL_ERROR/HY009 in the capture; the host follows the SQLGetDescField parity rule and returns HY090 (conflict 3, resolved).
- `get_desc_rec_zero_buffer_length` - BufferLength 0 writes no text, returns StringLengthPtr 11, SQL_SUCCESS_WITH_INFO/01004.
- `get_desc_rec_invalid_handle` - a null descriptor handle is SQL_INVALID_HANDLE (Driver Manager; reference-only).
- `get_desc_rec_wrong_handle_type` - a statement handle passed as SQLHDESC is SQL_INVALID_HANDLE (Driver Manager; reference-only).

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"text": "...", "stringLength": n, "type": n, "subType": n, "length": n, "precision": n, "scale": n, "nullable": n}` with only the fields whose output pointer was non-null present.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `get_desc_rec_ird_after_prepare`: SQLGetDescRec(ird, 1) | SQL_SUCCESS | - | return, result; "customer_id", 11, type 4, subType 0, length 10 (capture; host OCTET_LENGTH 4), precision 10, scale 0, nullable 0 |
| `get_desc_rec_ird_after_execute`: SQLGetDescRec(ird, 1) | SQL_SUCCESS | - | return, result; same as after prepare (capture length 10; host 4) |
| `get_desc_rec_ird_datetime_subtype`: SQLGetDescRec(ird, 6) | SQL_SUCCESS | - | return, result; "created_at", 10, type 9, subType 3, length 23 (capture; host OCTET_LENGTH 16), precision 3, scale 3, nullable 0 |
| `get_desc_rec_ard_after_bind_col`: SQLGetDescRec(ard, 1) | SQL_SUCCESS | - | return, result; stringLength 0, type 1, subType 0, length 32 |
| `get_desc_rec_apd_after_bind_param`: SQLGetDescRec(apd, 1) | SQL_SUCCESS | - | return, result; stringLength 0, type -16, subType 0, length 4 |
| `get_desc_rec_explicit_round_trip`: SET CONCISE_TYPE 4, OCTET_LENGTH 4 | SQL_SUCCESS | - | return (x2) |
| `get_desc_rec_explicit_round_trip`: SQLGetDescRec(desc, 1) | SQL_SUCCESS | - | return, result; stringLength 0, type 4, subType 0, length 4 |
| `get_desc_rec_explicit_defaults`: SET COUNT 2; SQLGetDescRec(desc, 2) | SQL_SUCCESS | - | return; return, result; stringLength 0, type 99 |
| `get_desc_rec_name_truncation`: SQLGetDescRec(ird, 1, BufferLength 4) | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "cus", stringLength 11 |
| `get_desc_rec_null_output_pointers`: all output pointers null | SQL_SUCCESS | - | return |
| `get_desc_rec_null_name_returns_length`: Name null | SQL_SUCCESS | - | return, result; stringLength 11 |
| `get_desc_rec_undefined_application_fields`: ARD NAME/NULLABLE, APD NAME/NULLABLE | SQL_SUCCESS | - | return (x2) |
| `get_desc_rec_bookmark_rec_number_ird`: SQLGetDescRec(ird, 0) | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_bookmark_rec_number_ipd`: SQLGetDescRec(ipd, 0) | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_bookmark_rec_number_application`: ARD record 0 | SQL_ERROR (captured; host SQL_SUCCESS, bookmark record) | 07009 (capture; host none) | return, sql_state |
| `get_desc_rec_bookmark_rec_number_application`: APD record 0 | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_bookmark_rec_number_application`: explicit descriptor record 0 | SQL_SUCCESS | - | return, sql_state |
| `get_desc_rec_negative_rec_number`: SQLGetDescRec(desc, -1) | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_past_count`: explicit record 5, IRD record 8 | SQL_NO_DATA | - | return (x2) |
| `get_desc_rec_ird_before_prepare`: SQLGetDescRec(ird, 1) | SQL_NO_DATA | - (capture; host HY007, conflict 2 resolved) | return, sql_state |
| `get_desc_rec_ird_after_close_cursor`: SQLGetDescRec(ird, 1) | SQL_NO_DATA | - (capture; host HY007, conflict 2 resolved) | return, sql_state |
| `get_desc_rec_ird_after_prepared_close_cursor`: SQLGetDescRec(ird, 1) | SQL_SUCCESS | - | return, result; same as after prepare (capture length 10; host 4) |
| `get_desc_rec_negative_buffer_length`: SQLGetDescRec(ird, 1, BufferLength -1) | SQL_ERROR | HY009 (capture; host HY090, conflict 3 resolved) | return, sql_state |
| `get_desc_rec_zero_buffer_length`: SQLGetDescRec(ird, 1, BufferLength 0) | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "", stringLength 11 |
| `get_desc_rec_invalid_handle`: null handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `get_desc_rec_wrong_handle_type`: statement handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |

Setup (non-asserted) steps: allocate ENV/DBC/STM/DESC; connect; SQLPrepare /
SQLExecDirect / SQLExecute / SQLCloseCursor; SQLBindCol / SQLBindParameter;
the owning statement's SQLGetStmtAttr handle reads. Setup return codes are
skipped by `step_matches`.

`SQLGetDescRec` reports only its seven fixed record fields (Name, Type,
SubType, Length, Precision, Scale, Nullable); the additive `ColumnDetail`
fields (ADR 0033 / Phase 10 Slice 1) are not exposed by this entrypoint, and a
result with `detail` present or absent produces identical seven-field outputs.
The detail fields are observable through `SQLGetDescField`/`SQLColAttribute`.

## Replay plan
- `DriverApi` method needed in `test-harness/src/lib.rs`:
  - `get_desc_rec(&self, desc: SQLHDESC, rec: SQLSMALLINT, name: Option<&mut [u8]>, buffer_length: SQLSMALLINT, string_length: Option<&mut SQLSMALLINT>, type_: Option<&mut SQLSMALLINT>, sub_type: Option<&mut SQLSMALLINT>, length: Option<&mut SQLLEN>, precision: Option<&mut SQLSMALLINT>, scale: Option<&mut SQLSMALLINT>, nullable: Option<&mut SQLSMALLINT>) -> SQLRETURN`. `None` passes a null output pointer; `buffer_length` is the recorded `bufferLength`. Implement it on both `DriverApi` impls with the matching FFI call.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - Add `SQLGetDescRec` to `SUPPORTED_CALLS` (it is already in `KNOWN_CALLS`, added by the fixture commit so the catalog validates).
  - Resolve `args.handle` through the existing `handle()` names (`desc`, `ard`, `apd`, `ird`, `ipd`, `stmt`, `null`).
  - Dispatch on the recorded pointer-presence args (`name`, `stringLength`, `type`, `subType`, `length`, `precision`, `scale`, `nullable`): allocate a buffer for `"buffer"` and pass null for `"null"`. Build `{"text", "stringLength"}` from `bufferLength` (decode ANSI, stop at the NUL) and `{"type", "subType", "length", "precision", "scale", "nullable"}` from the numeric outputs actually read.
  - Read diagnostics from `SQL_HANDLE_DESC` on the descriptor handle, matching the capture.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds (8 explicit entries; the captured values stay unchanged). All 21 flex/portable scenarios began as auto-pending because `SQLGetDescRec` was in `KNOWN_CALLS` but not yet in `SUPPORTED_CALLS`; once the replay arm landed, the eight below stay pending and the rest replay. The eight carry an explicit reason in `test-harness/src/function_baseline_replay.rs` so the coder knows not to turn them green:
  - conflict 1 (LengthPtr on the IRD returns SQL_DESC_LENGTH in the capture; the host returns SQL_DESC_OCTET_LENGTH): `get_desc_rec_ird_after_prepare` (10 vs 4), `get_desc_rec_ird_after_execute` (10 vs 4), `get_desc_rec_ird_datetime_subtype` (23 vs 16), `get_desc_rec_ird_after_prepared_close_cursor` (10 vs 4);
  - conflict 2 (a not-prepared/executed IRD has no SQLSTATE in the capture; the host returns HY007): `get_desc_rec_ird_before_prepare`, `get_desc_rec_ird_after_close_cursor`;
  - conflict 3 (a negative BufferLength is HY009 in the capture; the host returns HY090, the SQLGetDescField parity rule): `get_desc_rec_negative_buffer_length`;
  - conflict 9 (record 0 on the populated implicit ARD is 07009 in the capture; the host accepts the bookmark record with SQL_SUCCESS per ADR 0010 decision 14): `get_desc_rec_bookmark_rec_number_application`. The APD record-0 (`07009`) and explicit-descriptor record-0 (`SQL_SUCCESS`) legs still match the capture, and they remain host-only covered by the ABI test `set_desc_bookmark_record_through_the_dll` (APD/IPD record 0 `07009`, explicit record 0 accepted) plus `get_desc_bookmark_record_through_the_dll` (IRD/ARD record 0 read), so coverage does not silently vanish.
- **Closeout `DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit`
  (record 0, reference-first).** ODBC 3.5 makes record 0 the bookmark record
  and its `07009` text names only the IPD and the bookmarks-off IRD, so the
  host accepts implicit/explicit ARD record 0 with `SQL_SUCCESS` (ADR 0010
  decision 14) and rejects implicit APD/IPD record 0 with `SQL_ERROR`/`07009`;
  SQLSRV32's `07009` on the populated implicit ARD stays a documented deviation
  in both `get_desc_rec_bookmark_rec_number_application` and the wide twin
  `get_desc_rec_w_bookmark_rec_number_application` (spec
  `docs/test-specs/phase-5/sql-get-desc-rec-w.md`), which stay explicit
  `PENDING_REPLAY` entries; no scenario, capture, or baseline changes. Existing
  ABI coverage in `sdk/abi-tests/tests/statement_descriptor.rs`:
  `get_desc_rec_through_the_dll` and `get_desc_rec_w_through_the_dll` (explicit
  descriptor record 0 `SQL_SUCCESS`, IRD record 0 `SQL_ERROR`),
  `get_desc_bookmark_record_through_the_dll` (bookmarks-on IRD/ARD record 0),
  and `set_desc_bookmark_record_through_the_dll` (SET path: implicit ARD and
  explicit record 0 accepted, APD/IPD `07009`). The coder adds
  `get_desc_rec_bookmark_record_through_the_dll` in
  `sdk/abi-tests/tests/statement_descriptor.rs` pinning, for both
  `SQLGetDescRec` and `SQLGetDescRecW` on a statement with a bound column
  (`SQLBindCol(1)`) and bookmarks off: implicit ARD record 0 `SQL_SUCCESS`
  (default TYPE `SQL_C_DEFAULT` 99, OCTET_LENGTH 0), implicit APD and IPD
  record 0 `SQL_ERROR`/`07009` (SQLSTATE read on `SQL_HANDLE_DESC`), explicit
  descriptor record 0 `SQL_SUCCESS`, and IRD record 0 `SQL_ERROR`/`07009`.
- When the replay arm lands, add `SQLGetDescRec` to `SUPPORTED_CALLS` (it stays in `KNOWN_CALLS`), implement `DriverApi::get_desc_rec`, and add only the 13 golden names below to `replayable_scenarios_are_the_expected_set`. The eight explicit entries stay pending on the recorded deviations.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome (21 flex/portable; the other 2 are `dm`):
  - golden targets once the replay arm lands, unaffected by the conflicts (13): `get_desc_rec_ard_after_bind_col`, `get_desc_rec_apd_after_bind_param`, `get_desc_rec_explicit_round_trip`, `get_desc_rec_explicit_defaults`, `get_desc_rec_name_truncation`, `get_desc_rec_null_output_pointers`, `get_desc_rec_null_name_returns_length`, `get_desc_rec_undefined_application_fields`, `get_desc_rec_bookmark_rec_number_ird`, `get_desc_rec_bookmark_rec_number_ipd`, `get_desc_rec_negative_rec_number`, `get_desc_rec_past_count`, `get_desc_rec_zero_buffer_length`.
  - explicit `PENDING_REPLAY` on the recorded deviations (8): `get_desc_rec_ird_after_prepare`, `get_desc_rec_ird_after_execute`, `get_desc_rec_ird_datetime_subtype`, `get_desc_rec_ird_after_prepared_close_cursor` (conflict 1); `get_desc_rec_ird_before_prepare`, `get_desc_rec_ird_after_close_cursor` (conflict 2); `get_desc_rec_negative_buffer_length` (conflict 3); `get_desc_rec_bookmark_rec_number_application` (conflict 9).
  - never replayed (`portability: dm`, reference-only): `get_desc_rec_invalid_handle`, `get_desc_rec_wrong_handle_type`.

## Conflicts / pending
No capture was changed and `test-data/expected/*` was regenerated only by
appending the 23 scenarios. Items 1-3 and 5 are reference/capture conflicts or
reference gaps resolved reference-first by the architect; their captured values
are kept as explicit `PENDING_REPLAY` entries. Items 4, 6-8 follow the capture
or are host rules, and item 9 records the bookmark-record capture deviation.

1. `LengthPtr` on the IRD - **resolved (reference-first).** The reference says
   `LengthPtr` returns SQL_DESC_OCTET_LENGTH. The capture returns
   SQL_DESC_LENGTH: INT record 1 gives 10 while SQLGetDescField reports
   SQL_DESC_LENGTH 10 and SQL_DESC_OCTET_LENGTH 4; DATETIME record 6 gives 23
   rather than the 16-octet SQL_TIMESTAMP_STRUCT. On an explicit descriptor the
   same call returns 4, matching the SQL_DESC_OCTET_LENGTH that was set (its
   SQL_DESC_LENGTH is 0), so SQLSRV32 is internally inconsistent between the
   IRD and explicit records. The host returns SQL_DESC_OCTET_LENGTH on every
   descriptor type, matching SQLGetDescField; the four IRD scenarios
   (`get_desc_rec_ird_after_prepare`, `get_desc_rec_ird_after_execute`,
   `get_desc_rec_ird_datetime_subtype`, and
   `get_desc_rec_ird_after_prepared_close_cursor`) are explicit
   `PENDING_REPLAY` entries recording the captured SQL_DESC_LENGTH values.
2. HY007 for an unpopulated IRD - **resolved (reference-first).** The
   reference's SQLSTATE table lists HY007 when the IRD's statement is not
   prepared or executed, and the Returns prose allows SQL_NO_DATA when a
   prepared or executed statement has no open cursor. SQLSRV32 returns
   SQL_NO_DATA and posts no SQLSTATE for both `get_desc_rec_ird_before_prepare`
   and `get_desc_rec_ird_after_close_cursor`; the analogous SQLGetDescField
   captures emit HY007. The host reuses the established SQLGetDescField rule
   and returns SQL_NO_DATA with HY007, so both scenarios are explicit
   `PENDING_REPLAY` entries. A prepared statement's IRD read after its cursor
   is closed still succeeds (item 6).
3. Negative `BufferLength` - **resolved (host parity rule).** The
   SQLGetDescRec page states no rule and lists neither HY090 nor HY009.
   SQLSRV32/the Driver Manager returns SQL_ERROR/HY009 ("Invalid argument
   value") for BufferLength -1; the companion SQLGetDescField page and its
   capture use HY090 for the same character-buffer rule. The host returns
   SQL_ERROR/HY090, so `get_desc_rec_negative_buffer_length` is an explicit
   `PENDING_REPLAY` entry recording the captured HY009.
4. Explicit-descriptor NAME/NULLABLE writes - **resolved, capture is
   reference-consistent.** SQLSRV32 returns HY091 ("Descriptor type out of
   range") for SQLSetDescField NAME and NULLABLE on an explicit descriptor
   because an unassigned explicit descriptor is not yet known to be an IRD or
   IPD, and NAME/NULLABLE are Unused for ARD/APD. The round-trip scenario uses
   only the application record fields that are accepted; the two failed writes
   were probes and are not in the baseline.
5. Bookmark record 0 - **resolved (reference-first; capture deviation).**
   RecNumber 0 is 07009 on the populated IRD and IPD. On the application
   descriptors the reference's 07009 text names only the IPD and the
   bookmarks-off IRD and makes ARD record 0 the bookmark record, so the host
   accepts record 0 on the populated implicit ARD and on an explicit descriptor
   (`SQL_SUCCESS`, ADR 0010 decision 14) while the APD stays `07009`. SQLSRV32
   also returns 07009 for the populated ARD, so
   `get_desc_rec_bookmark_rec_number_application` is an explicit
   `PENDING_REPLAY` entry recording that leg; the APD and explicit-descriptor
   legs match the host (item 9).
6. Prepared IRD reads - **follow the capture.** SQLSRV32 fills the IRD from
   SQLPrepare and keeps it after an executed prepared statement's cursor is
   closed, so those record reads succeed (SQL_SUCCESS) even though the Returns
   prose would allow SQL_NO_DATA; there is no conflict-2 HY007 case here. This
   matches the recorded SQLGetDescField decision (`docs/archive/deferred.md`,
   2026-12-05). `get_desc_rec_ird_after_prepared_close_cursor` is still an
   explicit `PENDING_REPLAY` entry for the item-1 `LengthPtr` deviation.
7. Unknown non-null descriptor handles - **host rule.** They cannot be
   captured (the Windows Driver Manager access-violates outside its handle
   table); only the null and wrong-type probes are captured. The host contract
   is SQL_INVALID_HANDLE for a stale or bogus token.
8. Diagnostics handle - **follow the capture (no PENDING_REPLAY).** SQLSRV32
   posts SQLGetDescRec SQLSTATEs on SQL_HANDLE_DESC/the descriptor handle; the
   replay reads diagnostics from the descriptor. This matches the recorded
   SQLGetDescField decision.
9. Populated implicit ARD record 0 - **capture deviation (reference-first)**
   (`DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit`).
   Found by the coder while reinterpreting the record model for task
   `9-bookmark-descriptor-record`. SQLSRV32 returns SQL_ERROR/07009 for
   `SQLGetDescRec(ARD, 0)` with bookmarks off, but ODBC 3.5 makes record 0 the
   bookmark record and the host accepts it with SQL_SUCCESS (ADR 0010 decision
   14); the APD record 0 stays 07009 and an explicitly allocated descriptor
   record 0 is accepted. `get_desc_rec_bookmark_rec_number_application` and
   its wide twin are explicit `PENDING_REPLAY` entries; the deviation is
   recorded in `docs/archive/deferred.md`.
