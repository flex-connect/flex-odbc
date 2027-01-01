# SQLGetDescRecW (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescrec-function?view=sql-server-ver17
- ANSI precedent: `docs/test-specs/phase-5/sql-get-desc-rec.md`
- Wide descriptor precedent: `docs/test-specs/phase-5/sql-get-desc-field-w.md`

## Reference digest
Verbatim from the SQLGetDescRec page above (fetched once; do not refetch this
session).

The page defines only the ANSI entrypoint: the signature names `SQLCHAR *Name`
and there is no separate `SQLGetDescRecW` signature, W-form argument, or byte
rule on the page. The wide form is the ODBC Unicode mapping of this signature
(`SQLCHAR *` becomes `SQLWCHAR *`; every other argument is unchanged). The
argument rules say *BufferLength* is the length of the `*Name` buffer "in
characters" and *StringLengthPtr* returns "the number of characters", so for
the W form the counted unit is the `SQLWCHAR` (16-bit) unit. The capture below
confirms that rule for this entrypoint: NAME `"café😀"` (six `SQLWCHAR` units)
reports `StringLengthPtr` 6, not 12, unlike `SQLGetDescFieldW`'s byte counts.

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

## Scenarios
- `get_desc_rec_w_ird_names_after_execute` - wide IRD NAME after `SQLExecDirectW`; alias `"café😀"` (six units) reports `StringLengthPtr` 6, proving the wide form counts `SQLWCHAR` units, not bytes.
- `get_desc_rec_w_ird_metadata_after_execute` - numeric IRD record 1 parity through the wide form: "customer_id", type 4, subType 0, length 10 (captured SQL_DESC_LENGTH), precision 10, scale 0, nullable 0.
- `get_desc_rec_w_ird_datetime_subtype` - record 6 (created_at DATETIME): type 9, subType 3, length 23 (captured SQL_DESC_LENGTH), precision 3, scale 3, nullable 0.
- `get_desc_rec_w_ard_after_bind_col` - wide ARD record 1 after `SQLBindCol(SQL_C_CHAR, 32)`: stringLength 0, type 1, subType 0, length 32.
- `get_desc_rec_w_apd_after_bind_param` - wide APD record 1 after `SQLBindParameter(SQL_C_SLONG)`: stringLength 0, type -16, subType 0, length 4.
- `get_desc_rec_w_explicit_round_trip` - explicit descriptor CONCISE_TYPE INTEGER plus OCTET_LENGTH 4 read back: type 4, subType 0, length 4.
- `get_desc_rec_w_explicit_defaults` - record 2 inside SQL_DESC_COUNT but never written reports the application default type 99.
- `get_desc_rec_w_name_truncation` - `BufferLength` 4 units on NAME "customer_id" returns "cus", `StringLengthPtr` 11, `SQL_SUCCESS_WITH_INFO`/01004.
- `get_desc_rec_w_null_output_pointers` - every output pointer null returns `SQL_SUCCESS` and writes nothing (`result` empty).
- `get_desc_rec_w_null_name_returns_length` - a null Name still returns the untruncated unit count (11) in `StringLengthPtr`.
- `get_desc_rec_w_undefined_application_fields` - NAME and NULLABLE on ARD and APD records return `SQL_SUCCESS` with undefined values.
- `get_desc_rec_w_bookmark_rec_number_ird` - `RecNumber` 0 on the IRD with bookmarks off is `SQL_ERROR`/07009.
- `get_desc_rec_w_bookmark_rec_number_ipd` - a record field on the IPD at the bookmark record is `SQL_ERROR`/07009.
- `get_desc_rec_w_bookmark_rec_number_application` - record 0 on the APD is 07009 and on an explicit descriptor is `SQL_SUCCESS`; the capture also returns 07009 for the populated implicit ARD, but the host accepts the bookmark record (`SQL_SUCCESS`) per ADR 0010 decision 14, so the scenario stays `PENDING_REPLAY`.
- `get_desc_rec_w_negative_rec_number` - `RecNumber` -1 is `SQL_ERROR`/07009.
- `get_desc_rec_w_past_count` - `RecNumber` past SQL_DESC_COUNT (empty explicit descriptor record 5, executed IRD record 8) is `SQL_NO_DATA`.
- `get_desc_rec_w_ird_before_prepare` - an IRD record read before prepare is `SQL_NO_DATA` with no captured SQLSTATE; the host returns HY007 (conflict 2).
- `get_desc_rec_w_ird_after_close_cursor` - an IRD record read after a directly executed cursor is closed is `SQL_NO_DATA` with no captured SQLSTATE; the host returns HY007 (conflict 2).
- `get_desc_rec_w_ird_after_prepared_close_cursor` - closing an executed prepared statement's cursor restores the prepared IRD; the record read succeeds with captured length 10 (host 4, conflict 1).
- `get_desc_rec_w_negative_buffer_length` - `BufferLength` -1 on the wide Name is `SQL_ERROR`/HY009 in the capture; the host follows the SQLGetDescField parity rule and returns HY090 (conflict 3).
- `get_desc_rec_w_zero_buffer_length` - `BufferLength` 0 writes no text, returns `StringLengthPtr` 11, `SQL_SUCCESS_WITH_INFO`/01004.
- `get_desc_rec_w_odd_buffer_length` - `BufferLength` 7 (odd) is tolerated: text "custom" (six units plus NUL), `StringLengthPtr` 11, 01004.
- `get_desc_rec_w_truncation_across_surrogate` - 4-unit astral-first NAME "😀ab" with `BufferLength` 2 truncates to one unit, the lone high surrogate (decoded U+FFFD), `StringLengthPtr` 4, 01004.
- `get_desc_rec_w_invalid_handle` - a null descriptor handle is `SQL_INVALID_HANDLE` (Driver Manager; reference-only).
- `get_desc_rec_w_wrong_handle_type` - a statement handle passed as SQLHDESC is `SQL_INVALID_HANDLE` (Driver Manager; reference-only).

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"text": "...", "stringLength": n, "type": n, "subType": n, "length": n, "precision": n, "scale": n, "nullable": n}` with only the fields whose output pointer was non-null present.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `get_desc_rec_w_ird_names_after_execute`: SQLGetDescRecW(ird, 1) | SQL_SUCCESS | - | return, result; text "café😀", stringLength 6 |
| `get_desc_rec_w_ird_metadata_after_execute`: SQLGetDescRecW(ird, 1) | SQL_SUCCESS | - | return, result; "customer_id", 11, type 4, subType 0, length 10 (capture; host 4), precision 10, scale 0, nullable 0 |
| `get_desc_rec_w_ird_datetime_subtype`: SQLGetDescRecW(ird, 6) | SQL_SUCCESS | - | return, result; "created_at", 10, type 9, subType 3, length 23 (capture; host 16), precision 3, scale 3, nullable 0 |
| `get_desc_rec_w_ard_after_bind_col`: SQLGetDescRecW(ard, 1) | SQL_SUCCESS | - | return, result; stringLength 0, type 1, subType 0, length 32 |
| `get_desc_rec_w_apd_after_bind_param`: SQLGetDescRecW(apd, 1) | SQL_SUCCESS | - | return, result; stringLength 0, type -16, subType 0, length 4 |
| `get_desc_rec_w_explicit_round_trip`: SET CONCISE_TYPE 4, OCTET_LENGTH 4 | SQL_SUCCESS | - | return (x2) |
| `get_desc_rec_w_explicit_round_trip`: SQLGetDescRecW(desc, 1) | SQL_SUCCESS | - | return, result; stringLength 0, type 4, subType 0, length 4 |
| `get_desc_rec_w_explicit_defaults`: SET COUNT 2; SQLGetDescRecW(desc, 2) | SQL_SUCCESS | - | return; return, result; stringLength 0, type 99 |
| `get_desc_rec_w_name_truncation`: SQLGetDescRecW(ird, 1, BufferLength 4) | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "cus", stringLength 11 |
| `get_desc_rec_w_null_output_pointers`: all output pointers null | SQL_SUCCESS | - | return, result; {} |
| `get_desc_rec_w_null_name_returns_length`: Name null | SQL_SUCCESS | - | return, result; stringLength 11 |
| `get_desc_rec_w_undefined_application_fields`: ARD NAME/NULLABLE, APD NAME/NULLABLE | SQL_SUCCESS | - | return (x2) |
| `get_desc_rec_w_bookmark_rec_number_ird`: SQLGetDescRecW(ird, 0) | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_w_bookmark_rec_number_ipd`: SQLGetDescRecW(ipd, 0) | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_w_bookmark_rec_number_application`: ARD record 0 | SQL_ERROR (captured; host SQL_SUCCESS, bookmark record) | 07009 (capture; host none) | return, sql_state |
| `get_desc_rec_w_bookmark_rec_number_application`: APD record 0 | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_w_bookmark_rec_number_application`: explicit descriptor record 0 | SQL_SUCCESS | - | return, sql_state |
| `get_desc_rec_w_negative_rec_number`: SQLGetDescRecW(desc, -1) | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_rec_w_past_count`: explicit record 5, IRD record 8 | SQL_NO_DATA | - | return (x2) |
| `get_desc_rec_w_ird_before_prepare`: SQLGetDescRecW(ird, 1) | SQL_NO_DATA | - (capture; host HY007, conflict 2) | return, sql_state |
| `get_desc_rec_w_ird_after_close_cursor`: SQLGetDescRecW(ird, 1) | SQL_NO_DATA | - (capture; host HY007, conflict 2) | return, sql_state |
| `get_desc_rec_w_ird_after_prepared_close_cursor`: SQLGetDescRecW(ird, 1) | SQL_SUCCESS | - | return, result; same as after execute (capture length 10; host 4) |
| `get_desc_rec_w_negative_buffer_length`: SQLGetDescRecW(ird, 1, BufferLength -1) | SQL_ERROR | HY009 (capture; host HY090, conflict 3) | return, sql_state |
| `get_desc_rec_w_zero_buffer_length`: SQLGetDescRecW(ird, 1, BufferLength 0) | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "", stringLength 11 |
| `get_desc_rec_w_odd_buffer_length`: SQLGetDescRecW(ird, 1, BufferLength 7) | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "custom", stringLength 11 |
| `get_desc_rec_w_truncation_across_surrogate`: SQLGetDescRecW(ird, 1, BufferLength 2) | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text U+FFFD, stringLength 4 |
| `get_desc_rec_w_invalid_handle`: null handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `get_desc_rec_w_wrong_handle_type`: statement handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |

Setup (non-asserted) steps: allocate ENV/DBC/STM/DESC; connect; SQLPrepare /
SQLExecute / SQLExecDirect / SQLExecDirectW / SQLCloseCursor; SQLBindCol /
SQLBindParameter; the owning statement's SQLGetStmtAttr handle reads. Setup
return codes are skipped by `step_matches`. The two aliased scenarios use
SQLExecDirectW because the ANSI code page cannot encode U+1F600.

`SQLGetDescRecW` reports only its seven fixed record fields (Name, Type,
SubType, Length, Precision, Scale, Nullable); the additive `ColumnDetail`
fields (ADR 0033 / Phase 10 Slice 1) are not exposed by this entrypoint, and a
result with `detail` present or absent produces identical seven-field outputs.
The detail fields are observable through `SQLGetDescFieldW`/`SQLColAttributeW`.

## Replay plan
- Units decision: the reference page says `BufferLength` and `StringLengthPtr`
  count "characters", and the capture agrees that `SQLGetDescRecW` counts
  **`SQLWCHAR` (16-bit) units** for the Name buffer. NAME "café😀" (six units)
  reports `StringLengthPtr` 6, NAME "customer_id" (11 units) reports 11,
  `BufferLength` 4 yields three units ("cus"), and `BufferLength` 7 yields six
  units ("custom"). This differs from `SQLGetDescFieldW`'s byte counts; the
  queue goal's SQLWCHAR-unit wording is confirmed for this entrypoint. No unit
  conflict. Truncation copies `min(available, BufferLength - 1)` whole units
  and NUL-terminates, exactly the reference rule; a straddling surrogate pair is
  split at the unit boundary (BufferLength 2 keeps the lone high surrogate),
  which follows the capture and the `SQLGetDescFieldW` precedent.
- `DriverApi` method needed in `test-harness/src/lib.rs`:
  - `get_desc_rec_w(&self, desc: SQLHDESC, rec: SQLSMALLINT, name: Option<&mut [u16]>, buffer_length: SQLSMALLINT, string_length: Option<&mut SQLSMALLINT>, type_: Option<&mut SQLSMALLINT>, sub_type: Option<&mut SQLSMALLINT>, length: Option<&mut SQLLEN>, precision: Option<&mut SQLSMALLINT>, scale: Option<&mut SQLSMALLINT>, nullable: Option<&mut SQLSMALLINT>) -> SQLRETURN`.
    `None` passes a null output pointer; `buffer_length` is the recorded unit
    count. Implement it on both `DriverApi` impls (library and DLL) with the
    matching FFI call.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - `SQLGetDescRecW` is already in `KNOWN_CALLS` (added by the fixture commit so
    the catalog validates). Add it to `SUPPORTED_CALLS` when the method lands.
  - Resolve `args.handle` through the existing handle names (`desc`, `ard`,
    `apd`, `ird`, `ipd`, `stmt`, `null`); dispatch on the recorded
    pointer-presence args (`name`, `stringLength`, `type`, `subType`, `length`,
    `precision`, `scale`, `nullable`). Allocate a `u16` buffer of
    `bufferLength` units (at least one) for `"buffer"` and pass null for
    `"null"`; build `{"text", ...}` by decoding UTF-16LE up to the first NUL
    unit and the numeric outputs from the pointers actually read.
  - Read diagnostics from `SQL_HANDLE_DESC` on the descriptor handle, matching
    the capture.
- Replay test location and scenario filter:
  `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock`
  (mock sidecar) plus the in-module tests
  `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`,
  `explicit_pending_entries_still_fail_replay`, and
  `replayable_scenarios_are_the_expected_set`. Run
  `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds (7 explicit entries; the values stay
  unchanged). All 23 flex/portable scenarios began as auto-pending because
  `SQLGetDescRecW` was in `KNOWN_CALLS` but not yet in `SUPPORTED_CALLS`; once
  the replay arm landed, the seven below stay pending and the rest replay. The
  seven carry an explicit reason so the coder knows not to turn them green:
  - conflict 1 (`LengthPtr` on the IRD returns SQL_DESC_LENGTH in the capture;
    the host returns SQL_DESC_OCTET_LENGTH): `get_desc_rec_w_ird_metadata_after_execute`
    (10 vs 4), `get_desc_rec_w_ird_datetime_subtype` (23 vs 16),
    `get_desc_rec_w_ird_after_prepared_close_cursor` (10 vs 4);
  - conflict 2 (a not-prepared/executed IRD has no SQLSTATE in the capture; the
    host returns HY007): `get_desc_rec_w_ird_before_prepare`,
    `get_desc_rec_w_ird_after_close_cursor`;
  - conflict 3 (a negative BufferLength is HY009 in the capture; the host
    returns HY090, the SQLGetDescField parity rule):
    `get_desc_rec_w_negative_buffer_length`;
  - conflict 9 (record 0 on the populated implicit ARD is 07009 in the capture;
    the host accepts the bookmark record with SQL_SUCCESS per ADR 0010 decision
    14): `get_desc_rec_w_bookmark_rec_number_application`. The APD record-0
    (`07009`) and explicit-descriptor record-0 (`SQL_SUCCESS`) legs still match
    the capture and are host-only covered by the ABI test
    `set_desc_bookmark_record_through_the_dll` (APD/IPD record 0 `07009`,
    explicit record 0 accepted) plus `get_desc_bookmark_record_through_the_dll`
    (IRD/ARD record 0 read), so coverage does not silently vanish.
- When the replay arm lands, add `SQLGetDescRecW` to `SUPPORTED_CALLS` (it stays
  in `KNOWN_CALLS`), implement `DriverApi::get_desc_rec_w`, and add only the 16
  golden names below to `replayable_scenarios_are_the_expected_set`. The seven
  explicit entries stay pending on the recorded deviations.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact
  SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome (23 flex/portable; the other 2 are `dm`):
  - golden targets once the replay arm lands, unaffected by the conflicts (16):
    `get_desc_rec_w_ird_names_after_execute`,
    `get_desc_rec_w_ard_after_bind_col`,
    `get_desc_rec_w_apd_after_bind_param`,
    `get_desc_rec_w_explicit_round_trip`,
    `get_desc_rec_w_explicit_defaults`,
    `get_desc_rec_w_name_truncation`,
    `get_desc_rec_w_null_output_pointers`,
    `get_desc_rec_w_null_name_returns_length`,
    `get_desc_rec_w_undefined_application_fields`,
    `get_desc_rec_w_bookmark_rec_number_ird`,
    `get_desc_rec_w_bookmark_rec_number_ipd`,
    `get_desc_rec_w_negative_rec_number`,
    `get_desc_rec_w_past_count`,
    `get_desc_rec_w_zero_buffer_length`,
    `get_desc_rec_w_odd_buffer_length`,
    `get_desc_rec_w_truncation_across_surrogate`.
  - explicit `PENDING_REPLAY` on the recorded deviations (7):
    `get_desc_rec_w_ird_metadata_after_execute`,
    `get_desc_rec_w_ird_datetime_subtype`,
    `get_desc_rec_w_ird_after_prepared_close_cursor` (conflict 1);
    `get_desc_rec_w_ird_before_prepare`,
    `get_desc_rec_w_ird_after_close_cursor` (conflict 2);
    `get_desc_rec_w_negative_buffer_length` (conflict 3);
    `get_desc_rec_w_bookmark_rec_number_application` (conflict 9).
  - never replayed (`portability: dm`, reference-only):
    `get_desc_rec_w_invalid_handle`, `get_desc_rec_w_wrong_handle_type`.

## Conflicts / pending
No capture was changed and `test-data/expected/*` was regenerated only by
appending the 25 scenarios. Items 1-3 and 9 repeat the established ANSI
SQLGetDescRec deviations; items 4-8 follow the reference or the capture. The
item-9 deviation is recorded in `docs/archive/deferred.md` under SQLGetDescRec.

1. `LengthPtr` on the IRD - **follow the established ANSI resolution
   (reference-first).** The reference maps `LengthPtr` to SQL_DESC_OCTET_LENGTH;
   SQLSRV32 returns SQL_DESC_LENGTH (INT 10, DATETIME 23) and an explicit
   descriptor returns the stored octet length (4). The host returns
   SQL_DESC_OCTET_LENGTH on every descriptor type, matching SQLGetDescField, so
   the three IRD length scenarios are explicit `PENDING_REPLAY` entries. See
   `docs/test-specs/phase-5/sql-get-desc-rec.md` conflict 1.
2. HY007 for an unpopulated IRD - **follow the established ANSI resolution
   (reference-first).** The reference's SQLSTATE table lists HY007 when the
   IRD's statement is not prepared or executed; SQLSRV32 returns SQL_NO_DATA
   and posts no SQLSTATE. The host reuses the SQLGetDescField rule (SQL_NO_DATA
   with HY007), so `get_desc_rec_w_ird_before_prepare` and
   `get_desc_rec_w_ird_after_close_cursor` are explicit `PENDING_REPLAY`
   entries. See the ANSI spec conflict 2.
3. Negative `BufferLength` - **host parity rule.** The SQLGetDescRec page states
   no rule and lists neither HY090 nor HY009. SQLSRV32/the Driver Manager
   returns SQL_ERROR/HY009; the host follows the SQLGetDescField parity rule
   and returns HY090, so `get_desc_rec_w_negative_buffer_length` is an explicit
   `PENDING_REPLAY` entry. See the ANSI spec conflict 3.
4. Name units - **resolved, reference and capture agree.** The wide Name counts
   `SQLWCHAR` units in `BufferLength` and `StringLengthPtr`; it does not inherit
   `SQLGetDescFieldW`'s byte counts.
5. Truncation across a surrogate pair - **follow the capture.** The reference
   specifies 01004 but is silent on surrogate boundaries. SQLSRV32 with
   `BufferLength` 2 writes the lone high surrogate (decoded U+FFFD,
   `StringLengthPtr` 4), so the host mirrors the unit-boundary split exactly as
   for `SQLGetDescFieldW`. No `PENDING_REPLAY` entry.
6. Odd `BufferLength` - **follow the capture.** The page says "characters" and
   defines no even-length rule or odd-value SQLSTATE; SQLSRV32 tolerates 7 and
   keeps six whole units. The host treats the length as units and copies
   `BufferLength - 1` whole units. No `PENDING_REPLAY` entry.
7. Descriptor diagnostics - **follow the capture (ANSI precedent).** SQLSRV32
   posts SQLGetDescRecW SQLSTATEs on SQL_HANDLE_DESC/the descriptor handle; the
   replay reads diagnostics from the descriptor.
8. Unknown non-null descriptor handles - **host rule.** They cannot be captured
   (the Windows Driver Manager access-violates outside its handle table); only
   the null and wrong-type probes are captured. The host contract is
   SQL_INVALID_HANDLE for a stale or bogus token.
9. Populated implicit ARD record 0 - **capture deviation (reference-first).**
   SQLSRV32 returns SQL_ERROR/07009 for `SQLGetDescRecW(ARD, 0)` with bookmarks
   off, but ODBC 3.5 makes record 0 the bookmark record and the host accepts it
   with SQL_SUCCESS (ADR 0010 decision 14); the APD record 0 stays 07009 and an
   explicitly allocated descriptor record 0 is accepted.
   `get_desc_rec_w_bookmark_rec_number_application` is an explicit
   `PENDING_REPLAY` entry. See the ANSI spec conflict 9.
